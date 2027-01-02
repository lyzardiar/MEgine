use me_gpu::{GpuDevice, wgpu};

pub struct Surface {
    pub raw: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub render_format: wgpu::TextureFormat,
    intermediate: Option<SurfaceBlit>,
}

impl Surface {
    pub fn new(gpu: &GpuDevice, raw: wgpu::Surface<'static>, [width, height]: [u32; 2], previous: Option<wgpu::TextureFormat>, vsync: bool) -> Result<Self, String> {
        Self::new_reusing_blit(gpu, raw, [width, height], previous, vsync, None)
    }

    pub fn new_reusing_blit(
        gpu: &GpuDevice,
        raw: wgpu::Surface<'static>,
        [width, height]: [u32; 2],
        previous: Option<wgpu::TextureFormat>,
        vsync: bool,
        previous_blit: Option<SurfaceBlit>,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("Android surface requires a nonzero size".into());
        }
        let caps = raw.get_capabilities(&gpu.adapter);
        let srgb = caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb));
        let format = srgb.or_else(|| caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm)))
            .ok_or("Android surface has no RGBA8/BGRA8 format")?;
        let render_format = previous.unwrap_or_else(|| format.add_srgb_suffix());
        let can_view = format.add_srgb_suffix() == render_format
            && gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let direct = format == render_format || can_view;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { wgpu::CompositeAlphaMode::Opaque }
            else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Inherit) { wgpu::CompositeAlphaMode::Inherit }
            else { caps.alpha_modes.first().copied().ok_or("Android surface has no alpha mode")? };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format, width, height, present_mode: present_mode(vsync),
            desired_maximum_frame_latency: 2, alpha_mode, color_space: wgpu::SurfaceColorSpace::Srgb,
            view_formats: if can_view && format != render_format { vec![render_format] } else { vec![] },
        };
        raw.configure(&gpu.device, &config);
        let intermediate = (!direct).then(|| match previous_blit {
            Some(mut blit) if blit.surface_format == config.format && blit.render_format == render_format => {
                blit.resize(gpu, config.width, config.height);
                blit
            }
            _ => SurfaceBlit::new(gpu, &config, render_format),
        });
        Ok(Self { raw, config, render_format, intermediate })
    }

    pub fn into_parts(self) -> (wgpu::Surface<'static>, Option<SurfaceBlit>) {
        (self.raw, self.intermediate)
    }

    pub fn set_vsync(&mut self, gpu: &GpuDevice, vsync: bool) {
        let mode = present_mode(vsync);
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.raw.configure(&gpu.device, &self.config);
        }
    }

    pub fn draw(&self, gpu: &GpuDevice, frame: &wgpu::SurfaceTexture, draw: impl FnOnce(&wgpu::TextureView)) {
        if let Some(blit) = &self.intermediate {
            draw(&blit.view);
            blit.present(gpu, &frame.texture.create_view(&Default::default()));
        } else {
            let view = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.render_format), ..Default::default() });
            draw(&view);
        }
    }
}

fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync { wgpu::PresentMode::Fifo } else { wgpu::PresentMode::AutoNoVsync }
}

pub struct SurfaceBlit {
    surface_format: wgpu::TextureFormat,
    render_format: wgpu::TextureFormat,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

impl SurfaceBlit {
    fn create_target(
        gpu: &GpuDevice,
        pipeline: &wgpu::RenderPipeline,
        width: u32,
        height: u32,
        render_format: wgpu::TextureFormat,
    ) -> (wgpu::TextureView, wgpu::BindGroup) {
        let view = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("android-srgb-intermediate"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: render_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        }).create_view(&Default::default());
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("android-present-srgb"), layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        (view, bind)
    }

    fn new(gpu: &GpuDevice, config: &wgpu::SurfaceConfiguration, render_format: wgpu::TextureFormat) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("android-present-srgb"), source: wgpu::ShaderSource::Wgsl(include_str!("surface_blit.wgsl").into()),
        });
        let encode = [("encode_srgb", f64::from(!config.format.is_srgb()))];
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("android-present-srgb"), layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &encode, ..Default::default() },
                targets: &[Some(config.format.into())] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        let (view, bind) = Self::create_target(gpu, &pipeline, config.width, config.height, render_format);
        Self { surface_format: config.format, render_format, view, pipeline, bind }
    }

    fn resize(&mut self, gpu: &GpuDevice, width: u32, height: u32) {
        let (view, bind) = Self::create_target(gpu, &self.pipeline, width, height, self.render_format);
        self.view = view;
        self.bind = bind;
    }

    fn present(&self, gpu: &GpuDevice, target: &wgpu::TextureView) {
        let mut cmd = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = cmd.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([cmd.finish()]);
    }
}
