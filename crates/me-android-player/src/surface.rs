use me_gpu::{GpuDevice, wgpu};

pub struct Surface {
    pub raw: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub render_format: wgpu::TextureFormat,
    intermediate: Option<Intermediate>,
}

enum Intermediate {
    Blit(SurfaceBlit),
    Copy(wgpu::TextureView),
}

impl Surface {
    pub fn new(gpu: &GpuDevice, raw: wgpu::Surface<'static>, [width, height]: [u32; 2], previous: Option<wgpu::TextureFormat>) -> Result<Self, String> {
        let caps = raw.get_capabilities(&gpu.adapter);
        let srgb = caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb));
        let native_format = srgb.or_else(|| caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm)))
            .ok_or("Android surface has no RGBA8/BGRA8 format")?;
        let render_format = previous.unwrap_or_else(|| native_format.add_srgb_suffix());
        let adapter = gpu.adapter.get_info();
        let linear_format = render_format.remove_srgb_suffix();
        // Android gfxstream SwiftShader can present black frames from swapchain render attachments.
        // Render in sRGB offscreen, then copy the already encoded bytes to the UNORM swapchain.
        let copy_present = adapter.backend == wgpu::Backend::Vulkan && adapter.driver == "gfxstream" && adapter.name.contains("SwiftShader")
            && caps.formats.contains(&linear_format) && caps.usages.contains(wgpu::TextureUsages::COPY_DST);
        let format = if copy_present { linear_format } else { native_format };
        let can_view = !copy_present && format.add_srgb_suffix() == render_format
            && gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { wgpu::CompositeAlphaMode::Opaque }
            else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Inherit) { wgpu::CompositeAlphaMode::Inherit }
            else { caps.alpha_modes.first().copied().ok_or("Android surface has no alpha mode")? };
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if copy_present { usage |= wgpu::TextureUsages::COPY_DST; }
        let config = wgpu::SurfaceConfiguration {
            usage, format, width, height, present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2, alpha_mode, color_space: wgpu::SurfaceColorSpace::Srgb,
            view_formats: if can_view && format != render_format { vec![render_format] } else { vec![] },
        };
        raw.configure(&gpu.device, &config);
        let intermediate = if copy_present {
            tracing::info!(?format, ?render_format, "Android SwiftShader uses Vulkan surface copy");
            Some(Intermediate::Copy(intermediate_view(gpu, &config, render_format, wgpu::TextureUsages::COPY_SRC)))
        } else if format != render_format && !can_view {
            Some(Intermediate::Blit(SurfaceBlit::new(gpu, &config, render_format)))
        } else { None };
        Ok(Self { raw, config, render_format, intermediate })
    }

    pub fn draw(&self, gpu: &GpuDevice, frame: &wgpu::SurfaceTexture, draw: impl FnOnce(&wgpu::TextureView)) {
        match &self.intermediate {
            Some(Intermediate::Copy(view)) => {
                draw(view);
                let source = view.texture();
                let mut cmd = gpu.device.create_command_encoder(&Default::default());
                cmd.copy_texture_to_texture(source.as_image_copy(), frame.texture.as_image_copy(), source.size());
                gpu.queue.submit([cmd.finish()]);
            }
            Some(Intermediate::Blit(blit)) => {
                draw(&blit.view);
                blit.present(gpu, &frame.texture.create_view(&Default::default()));
            }
            None => {
                let view = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.render_format), ..Default::default() });
                draw(&view);
            }
        }
    }
}

fn intermediate_view(gpu: &GpuDevice, config: &wgpu::SurfaceConfiguration, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::TextureView {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("android-srgb-intermediate"),
        size: wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage, view_formats: &[],
    }).create_view(&Default::default())
}

struct SurfaceBlit {
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

impl SurfaceBlit {
    fn new(gpu: &GpuDevice, config: &wgpu::SurfaceConfiguration, render_format: wgpu::TextureFormat) -> Self {
        let view = intermediate_view(gpu, config, render_format, wgpu::TextureUsages::TEXTURE_BINDING);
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
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("android-present-srgb"), layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        Self { view, pipeline, bind }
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
