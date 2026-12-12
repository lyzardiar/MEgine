//! One instanced draw for the hue ring, SV square and four channel gradients.
use me_gpu::{GpuDevice, wgpu};
use me_ui::PaintOutput;

pub(super) const WHEEL: u32 = 0x0ffe_0000;
pub(crate) fn slot(id: u32) -> bool { (WHEEL..WHEEL + 5).contains(&id) }

pub(crate) struct Painter {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    pub(crate) color: [f32; 4],
    pub(crate) hsv: [f32; 3],
    pub(crate) hsv_tracks: bool,
    srgb: bool,
}

impl Painter {
    pub(crate) fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Inspector color wheel"), source: wgpu::ShaderSource::Wgsl(include_str!("wheel.wgsl").into()),
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Inspector color wheel"), layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Color wheel uniforms"), size: 8 * 16, mapped_at_creation: false,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        Self { pipeline, buffer, bind, color: [1.0; 4], hsv: [0.0; 3], hsv_tracks: false, srgb: format.is_srgb() }
    }

    pub(crate) fn draw(&self, gpu: &GpuDevice, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2], paint: &PaintOutput) {
        let mut params = [[0.0_f32; 4]; 8];
        for view in paint.viewports.iter().filter(|v| slot(v.view_id)) {
            let r = view.rect;
            params[(view.view_id - WHEEL) as usize] = [r.x, r.y, r.width, r.height];
        }
        if params[..5].iter().all(|rect| rect[2] <= 0.0) { return; }
        params[5] = self.color;
        params[6][..3].copy_from_slice(&self.hsv);
        params[6][3] = f32::from(u8::from(self.hsv_tracks));
        params[7] = [size[0] as f32, size[1] as f32, u8::from(self.srgb) as f32, 0.0];
        gpu.queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&params));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Color wheel"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..4, 0..5);
    }
}
