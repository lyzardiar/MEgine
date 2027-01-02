//! Pixel-perfect world viewport and exact integer composition over the output target.

use crate::extract::{CameraClearFlags, CameraProjection, ExtractedCamera, ExtractedScene};
use crate::frame_camera::target_from_ndc;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPipeline, FrameDebug3d, begin_pass, close_pass, encode_draw};
use crate::sprite_pass::PixelGrid2D;
use me_base::{Mat4, Vec3};
use me_gpu::{wgpu, GpuDevice};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct PixelPerfectCamera2D {
    pub reference_resolution: [u32; 2],
    pub assets_pixels_per_unit: u32,
}

impl Default for PixelPerfectCamera2D {
    fn default() -> Self {
        Self { reference_resolution: [320, 180], assets_pixels_per_unit: 32 }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelPerfectLayout {
    pub scale: u32,
    pub offset: [i64; 2],
    pub world_size: [u32; 2],
    pub reference_resolution: [u32; 2],
    output_size: [u32; 2],
}

impl PixelPerfectLayout {
    /// Complete integer-scaled world rectangle, including any parts outside the output.
    pub fn world_rect(self) -> [i64; 4] {
        [self.offset[0], self.offset[1], i64::from(self.world_size[0]), i64::from(self.world_size[1])]
    }

    /// World pixels clipped from the left, right, top and bottom, respectively.
    pub fn crop(self) -> [u32; 4] {
        let [x, y, w, h] = self.world_rect();
        let [width, height] = self.output_size.map(i64::from);
        [(-x).max(0), (x + w - width).max(0), (-y).max(0), (y + h - height).max(0)].map(|edge| edge as u32)
    }

    /// Map the snapped world into the display rectangle for editor guides, clipped to visible pixels.
    pub fn editor_overlay(self, camera: &ExtractedCamera) -> (Mat4, [u32; 4]) {
        let (rect, visible) = self.rectangles();
        let (proj, view, _) = reference_projection(camera, self);
        (target_from_ndc(self.output_size, rect) * (proj * view), visible)
    }

    pub(crate) fn rectangles(self) -> ([i64; 4], [u32; 4]) {
        let min = self.offset.map(|axis| axis.max(0) as u32);
        let max = [0, 1].map(|axis| (self.offset[axis] + i64::from(self.world_size[axis])).min(i64::from(self.output_size[axis])) as u32);
        (self.world_rect(), [min[0], min[1], max[0] - min[0], max[1] - min[1]])
    }
}

impl ExtractedScene {
    /// The authored camera remains unchanged. The selected active camera is tested against the current frame and device.
    pub fn pixel_perfect_layout(&self, output: [u32; 2], max_texture_side: u32) -> Result<Option<PixelPerfectLayout>, &'static str> {
        if output.contains(&0) || self.active_camera.is_none() { return Ok(None); }
        self.camera.pixel_perfect_layout_for_target(output, max_texture_side, self.has_3d_draws())
    }

    /// The unscaled picture bounds used by the Scene camera guide.
    pub fn pixel_perfect_world_frame(&self, max_texture_side: u32) -> Option<[Vec3; 4]> {
        let layout = self.pixel_perfect_layout([1, 1], max_texture_side).ok()??;
        let grid = reference_grid(&self.camera, layout.reference_resolution);
        let ppu = f64::from(grid.ppu);
        let [w, h] = layout.reference_resolution.map(f64::from);
        let [left, right, bottom, top] = [grid.left, grid.left + w, grid.top - h, grid.top].map(|v| (v / ppu) as f32);
        let z = self.camera.position.z;
        Some([Vec3::new(left, bottom, z), Vec3::new(right, bottom, z), Vec3::new(right, top, z), Vec3::new(left, top, z)])
    }
}

impl ExtractedCamera {
    pub fn pixel_perfect_layout_for_target(self, output: [u32; 2], max_texture_side: u32, has_3d: bool) -> Result<Option<PixelPerfectLayout>, &'static str> {
        let Some(settings) = self.pixel_perfect_settings(max_texture_side, has_3d)? else { return Ok(None); };
        let [rw, rh] = settings.reference_resolution;
        let [width, height] = output;
        let scale = (width / rw).min(height / rh).max(1);
        let world_size = [rw * scale, rh * scale];
        let offset = [(i64::from(width) - i64::from(world_size[0])).div_euclid(2), (i64::from(height) - i64::from(world_size[1])).div_euclid(2)];
        Ok(Some(PixelPerfectLayout { scale, offset, world_size, reference_resolution: [rw, rh], output_size: output }))
    }

    pub(crate) fn pixel_perfect_settings(self, max_texture_side: u32, has_3d_draws: bool) -> Result<Option<PixelPerfectCamera2D>, &'static str> {
        let Some(settings) = self.pixel_perfect_2d else { return Ok(None) };
        let [rw, rh] = settings.reference_resolution;
        if ![rw, rh, settings.assets_pixels_per_unit].into_iter().all(|n| (1..=4096).contains(&n)) {
            return Err("Reference Resolution and Assets PPU must be in 1..=4096");
        }
        if rw.max(rh) > max_texture_side { return Err("Reference Resolution exceeds the GPU texture limit"); }
        if self.projection != CameraProjection::Orthographic { return Err("Pixel Perfect requires an Orthographic camera"); }
        if self.clear_flags != CameraClearFlags::SolidColor { return Err("Pixel Perfect requires Solid Color clearing"); }
        if has_3d_draws { return Err("Pixel Perfect requires a scene with no 3D draws"); }
        let basis = self.view.transpose();
        if !basis.is_finite() || !self.position.is_finite() || basis.x_axis.truncate().distance(Vec3::X) > 1e-5
            || basis.y_axis.truncate().distance(Vec3::Y) > 1e-5 || basis.z_axis.truncate().distance(Vec3::Z) > 1e-5
        {
            return Err("Pixel Perfect requires an unrotated camera aligned to world XY");
        }
        Ok(Some(settings))
    }
}

fn reference_grid(camera: &ExtractedCamera, size: [u32; 2]) -> PixelGrid2D {
    let settings = camera.pixel_perfect_2d.expect("pixel-perfect layout requires camera settings");
    let [half_x, half_y] = size.map(|n| f64::from(n) * 0.5);
    let ppu = f64::from(settings.assets_pixels_per_unit);
    let center = [f64::from(camera.position.x), f64::from(camera.position.y)];
    let [left, top] = camera.camera_follow_bounds.map_or_else(
        || [(center[0] * ppu - half_x).round(), (center[1] * ppu + half_y).round()],
        |bounds| bounds.reference_edges(center, size, settings.assets_pixels_per_unit),
    );
    PixelGrid2D { left, top, ppu: settings.assets_pixels_per_unit }
}

pub(crate) fn reference_projection(camera: &ExtractedCamera, layout: PixelPerfectLayout) -> (Mat4, Mat4, PixelGrid2D) {
    let [half_x, half_y] = layout.reference_resolution.map(|n| f64::from(n) * 0.5);
    let grid = reference_grid(camera, layout.reference_resolution);
    let ppu = f64::from(grid.ppu);
    let mut proj = camera.proj;
    proj.x_axis.x = (ppu / half_x) as f32;
    proj.y_axis.y = (ppu / half_y) as f32;
    let view = Mat4::from_translation(Vec3::new(-((grid.left + half_x) / ppu) as f32, -((grid.top - half_y) / ppu) as f32, -camera.position.z));
    (proj, view, grid)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CompositeUniform {
    offset: [i32; 2],
    scale: i32,
    padding: i32,
}

struct ReferenceTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: [u32; 2],
    format: wgpu::TextureFormat,
}

struct SrgbWorldTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    encoded: wgpu::TextureView,
    encoded_format: wgpu::TextureFormat,
    size: [u32; 2],
    format: wgpu::TextureFormat,
}

struct CompositePipeline {
    pipeline: DebugPipeline,
    bindings: wgpu::BindGroupLayout,
}

#[derive(Default)]
pub(crate) struct PixelPerfectRenderer {
    reference: Option<ReferenceTarget>,
    srgb_world: Option<SrgbWorldTarget>,
    pipelines: HashMap<wgpu::TextureFormat, CompositePipeline>,
    uniform_slots: [Option<(wgpu::Buffer, CompositeUniform)>; 2],
    blit_bgs: Vec<(wgpu::TextureFormat, wgpu::Buffer, wgpu::TextureView, wgpu::BindGroup)>,
}

impl PixelPerfectRenderer {
    pub(crate) fn reference_target(&mut self, gpu: &GpuDevice, size: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
        if self.reference.as_ref().is_none_or(|target| target.size != size || target.format != format) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("pixel-perfect reference color"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.reference = Some(ReferenceTarget { _texture: texture, view, size, format });
            self.blit_bgs.clear();
        }
        self.reference.as_ref().unwrap().view.clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn composite(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, inter: &wgpu::TextureView, target: &wgpu::TextureView, layout: PixelPerfectLayout, format: wgpu::TextureFormat,
        debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        self.blit(gpu, encoder, inter, target, format, 0, CompositeUniform { offset: layout.offset.map(|v| v as i32), scale: layout.scale as i32, padding: 0 },
            "pixel_perfect_upscale", "pixel_perfect_blit", &["Integer offset and scale", "pixel-perfect reference color"], wgpu::LoadOp::Clear(wgpu::Color::BLACK), debug);
    }

    /// Render in an sRGB view for linear-light blending, then read the encoded bytes through its UNORM view.
    pub(crate) fn srgb_world_target(&mut self, gpu: &GpuDevice, size: [u32; 2], format: wgpu::TextureFormat) -> (wgpu::TextureView, wgpu::TextureView) {
        let srgb = format.add_srgb_suffix();
        if self.srgb_world.as_ref().is_none_or(|target| target.size != size || target.format != srgb || target.encoded_format != format) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("world sRGB composition"), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: srgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC, view_formats: &[format],
            });
            let view = texture.create_view(&Default::default());
            let encoded = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("encoded world color"), format: Some(format), usage: Some(wgpu::TextureUsages::TEXTURE_BINDING), ..Default::default()
            });
            self.srgb_world = Some(SrgbWorldTarget { _texture: texture, view, encoded, encoded_format: format, size, format: srgb });
            self.blit_bgs.clear();
        }
        let world = self.srgb_world.as_ref().unwrap();
        (world.view.clone(), world.encoded.clone())
    }

    pub(crate) fn resolve_srgb_world(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, encoded: &wgpu::TextureView,
        target: &wgpu::TextureView, format: wgpu::TextureFormat, load: wgpu::LoadOp<wgpu::Color>, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        self.blit(gpu, encoder, encoded, target, format, 1, CompositeUniform { offset: [0, 0], scale: 1, padding: 0 },
            "world_srgb_resolve", "world_srgb_blit", &["Integer offset and scale", "encoded world color"], load, debug);
    }

    #[allow(clippy::too_many_arguments)]
    fn blit(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, inter: &wgpu::TextureView, target: &wgpu::TextureView, format: wgpu::TextureFormat,
        slot: usize, uniforms: CompositeUniform, label: &'static str, draw: &'static str, inputs: &'static [&'static str], load: wgpu::LoadOp<wgpu::Color>, debug: &mut Option<&mut dyn FrameDebug3d>,
    ) {
        let pipeline = self.pipelines.entry(format).or_insert_with(|| CompositePipeline::new(gpu, format));
        let buffer = match &mut self.uniform_slots[slot] {
            Some((buf, last)) => {
                if last.offset != uniforms.offset || last.scale != uniforms.scale {
                    gpu.queue.write_buffer(buf, 0, bytemuck::bytes_of(&uniforms));
                    *last = uniforms;
                }
                buf.clone()
            }
            slot_opt => {
                let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("pixel-perfect composition uniforms"),
                    size: std::mem::size_of::<CompositeUniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&buf, 0, bytemuck::bytes_of(&uniforms));
                *slot_opt = Some((buf.clone(), uniforms));
                buf
            }
        };
        let bindings = if let Some(pos) = self.blit_bgs.iter().position(|(f, b, v, _)| *f == format && b == &buffer && v == inter) {
            if pos + 1 != self.blit_bgs.len() {
                let entry = self.blit_bgs.remove(pos);
                self.blit_bgs.push(entry);
            }
            self.blit_bgs.last().unwrap().3.clone()
        } else {
            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pixel-perfect composition textures"), layout: &pipeline.bindings,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(inter) },
                ],
            });
            if self.blit_bgs.len() >= 6 {
                self.blit_bgs.remove(0);
            }
            self.blit_bgs.push((format, buffer, inter.clone(), bg.clone()));
            bg
        };
        let info = debug.is_some().then(|| {
            let mut info = crate::frame_2d::color_pass(label, "target_color", target, load);
            info.color_full_write = uniforms.offset == [0, 0] && uniforms.scale == 1 && inter.texture().size() == target.texture().size();
            info
        });
        let mut pass = begin_pass(encoder, debug, wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        }, info.as_ref());
        pass.set_pipeline(&pipeline.pipeline.raw);
        pass.set_bind_group(0, &bindings, &[]);
        encode_draw(debug, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            draw, inputs[1], Some(&pipeline.pipeline), inputs, None);
        close_pass(pass, info.as_ref());
        if let (Some(debug), Some(info)) = (debug, info.as_ref()) {
            debug.end_pass(gpu, encoder, info);
        }
    }
}

impl CompositePipeline {
    fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pixel-perfect composition shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/pixel_perfect.wgsl").into()),
        });
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixel-perfect composition bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pixel-perfect composition pipeline layout"), bind_group_layouts: &[Some(&bindings)], immediate_size: 0,
        });
        let pipeline = DebugPipeline::new(gpu, "pixel-perfect integer resolve", wgpu::RenderPipelineDescriptor {
            label: None, layout: Some(&layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_main"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(), depth_stencil: None, multisample: wgpu::MultisampleState::default(), multiview_mask: None, cache: None,
        });
        Self { pipeline, bindings }
    }
}
