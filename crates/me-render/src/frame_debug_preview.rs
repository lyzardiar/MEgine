use crate::frame_debugger::{DepthMapping, FrameDebugPreviewOptions, InspectAttachmentKind};
use bytemuck::{Pod, Zeroable};
use me_gpu::{GpuDevice, OffscreenCaptureTarget, needs_srgb_encoding, wgpu};
use std::{future::Future, task::{Context, Poll, Waker}};
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PreviewUniform {
    size: [f32; 2],
    channel: u32,
    mode: u32,
    exposure: f32,
    range_min: f32,
    range_max: f32,
    decode_srgb: u32,
}

pub struct FrameDebugPreview {
    target: OffscreenCaptureTarget,
    pub(crate) error: Option<String>,
    pub(crate) attachment: Option<InspectAttachmentKind>,
    shader: wgpu::ShaderModule,
    color: Option<PreviewPipeline>,
    depth: Option<PreviewPipeline>,
    stencil: Option<PreviewPipeline>,
}

impl FrameDebugPreview {
    pub(crate) fn new(gpu: &GpuDevice, size: [u32; 2]) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Frame Debugger preview shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/frame_debug_preview.wgsl").into()),
        });
        Self { target: OffscreenCaptureTarget::new(gpu, size[0], size[1]), attachment: None, error: None, shader, color: None, depth: None, stencil: None }
    }

    pub fn view(&self) -> &wgpu::TextureView { &self.target.view }
    pub fn size(&self) -> [u32; 2] { [self.target.width, self.target.height] }
    pub fn attachment(&self) -> Option<InspectAttachmentKind> { self.attachment }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba8(&self, gpu: &GpuDevice) -> Result<Vec<u8>, me_gpu::GpuError> { self.target.readback_rgba8(gpu) }

    pub(crate) fn encode(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, source: &wgpu::TextureView,
        options: FrameDebugPreviewOptions, camera_depth: [f32; 2], orthographic: bool) {
        let (mode, [range_min, range_max]) = match options.depth {
            DepthMapping::AutoContrast { min, max } => (0, [min, max]),
            DepthMapping::Linear => (if orthographic { 2 } else { 1 }, camera_depth),
        };
        let uniform = PreviewUniform { size: self.size().map(|n| n as f32), channel: options.channel as u32, mode,
            exposure: options.exposure_ev.exp2(), range_min, range_max, decode_srgb: u32::from(needs_srgb_encoding(source.texture().format())) };
        let pipeline = match options.attachment {
            InspectAttachmentKind::Depth => &mut self.depth,
            InspectAttachmentKind::Stencil => &mut self.stencil,
            _ => &mut self.color,
        };
        let pipeline = pipeline.get_or_insert_with(|| PreviewPipeline::new(gpu, &self.shader, options.attachment));
        let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Frame Debugger preview uniform"), contents: bytemuck::bytes_of(&uniform), usage: wgpu::BufferUsages::UNIFORM,
        });
        // The parent texture may support sampling while this particular view does not.
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Frame Debugger preview source"), layout: &pipeline.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: pipeline.binding, resource: wgpu::BindingResource::TextureView(source) },
            ],
        });
        match std::pin::pin!(scope.pop()).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(None) => {}
            outcome => {
                self.error = Some(match outcome {
                    Poll::Ready(Some(error)) => error.to_string(),
                    _ => "texture binding validation is pending".into(),
                });
                return;
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("FrameDebugPreviewBlit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.target.view, depth_slice: None,
                resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline.render);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        self.attachment = Some(options.attachment);
    }
}

struct PreviewPipeline { layout: wgpu::BindGroupLayout, render: wgpu::RenderPipeline, binding: u32 }

impl PreviewPipeline {
    fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, kind: InspectAttachmentKind) -> Self {
        let (binding, texture_type, fragment) = match kind {
            InspectAttachmentKind::Depth => (2, wgpu::TextureSampleType::Depth, "fs_depth"),
            InspectAttachmentKind::Stencil => (3, wgpu::TextureSampleType::Uint, "fs_stencil"),
            _ => (1, wgpu::TextureSampleType::Float { filterable: false }, "fs_color"),
        };
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Frame Debugger preview layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
                wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                    ty: wgpu::BindingType::Texture { sample_type: texture_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } },
            ],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Frame Debugger preview pipeline layout"), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let render = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Frame Debugger preview pipeline"), layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some(fragment),
                compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        Self { layout, render, binding }
    }
}
