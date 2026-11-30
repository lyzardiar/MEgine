//! Session-owned normalization of the attachment at the replay cursor.

use crate::pbr_pipeline::frame_debug_3d::DebugPass;
use bytemuck::{Pod, Zeroable};
use me_gpu::{GpuDevice, wgpu};
use std::{fmt, future::Future, task::{Context, Poll, Waker}};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attachment {
    #[default]
    Color,
    Depth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Channel {
    #[default]
    Rgba,
    Rgb,
    R,
    G,
    B,
    A,
}

impl Channel {
    pub const ALL: [(Self, &'static str); 6] = [(Self::Rgba, "RGBA"), (Self::Rgb, "RGB"), (Self::R, "R"), (Self::G, "G"), (Self::B, "B"), (Self::A, "A")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewOptions {
    pub attachment: Attachment,
    pub channel: Channel,
    pub exposure: f32,
    pub depth_linear: bool,
    pub depth_range: [f32; 2],
    /// Consumed by the compositor when it displays the preserved RGBA alpha.
    pub checker: bool,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self { attachment: Attachment::Color, channel: Channel::Rgba, exposure: 0.0, depth_linear: false, depth_range: [0.0, 1.0], checker: false }
    }
}

/// Projection of the selected depth attachment, with the normal WGPU [0, 1] depth convention.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DepthProjection {
    Orthographic,
    Perspective { near: f32, far: f32 },
}

#[derive(Debug)]
pub enum PreviewError {
    MissingAttachment(Attachment),
    UnsampleableAttachment(&'static str),
    UnsupportedFormat(wgpu::TextureFormat),
    InvalidDepthProjection,
    InvalidView(String),
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingAttachment(attachment) => write!(f, "selected pass has no {attachment:?} attachment"),
            Self::UnsampleableAttachment(name) => write!(f, "attachment {name} must be stored, single-sampled and texture-bindable"),
            Self::UnsupportedFormat(format) => write!(f, "unsupported preview format {format:?}"),
            Self::InvalidDepthProjection => f.write_str("linear depth preview requires a valid captured depth projection"),
            Self::InvalidView(error) => write!(f, "invalid preview attachment view: {error}"),
        }
    }
}

impl std::error::Error for PreviewError {}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PreviewUniforms {
    size: [f32; 2],
    depth_range: [f32; 2],
    depth_planes: [f32; 2],
    exposure: f32,
    channel: u32,
}

struct PreviewPipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    texture_binding: u32,
}

impl PreviewPipeline {
    fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, depth: bool) -> Self {
        let (texture_binding, sample_type, fragment) = if depth {
            (2, wgpu::TextureSampleType::Depth, "fs_depth")
        } else {
            (1, wgpu::TextureSampleType::Float { filterable: false }, "fs_color")
        };
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame-debugger-preview-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: texture_binding, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                    ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                },
            ],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frame-debugger-preview-layout"), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("frame-debugger-preview-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: shader, entry_point: Some(fragment), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        });
        Self { layout, pipeline, texture_binding }
    }
}

/// The frozen session keeps one preview for presentation and re-encodes it when the cursor/options change.
pub struct FrameDebugPreview {
    color: PreviewPipeline,
    depth: PreviewPipeline,
    view: Option<wgpu::TextureView>,
}

impl FrameDebugPreview {
    pub fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frame-debugger-preview-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        Self { color: PreviewPipeline::new(gpu, &shader, false), depth: PreviewPipeline::new(gpu, &shader, true), view: None }
    }

    /// Append normalization inside the selected `FrameDebug3d::end_pass` callback.
    /// Use the returned view for presentation/readback after submitting the caller's encoder.
    pub fn encode(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>, options: PreviewOptions,
        depth_projection: Option<DepthProjection>) -> Result<&wgpu::TextureView, PreviewError> {
        let missing = PreviewError::MissingAttachment(options.attachment);
        let (src, size, format, sampleable, name, pipeline) = match options.attachment {
            Attachment::Color => {
                let color = pass.color.as_ref().ok_or(missing)?;
                (color.view, color.size(), color.format(), color.can_sample(), color.name, &self.color)
            }
            Attachment::Depth => {
                let depth = pass.depth.as_ref().ok_or(missing)?;
                (depth.view, depth.size(), depth.format(), depth.can_sample(), depth.name, &self.depth)
            }
        };
        // Use the actual pass view, preserving a bloom mip or a single layer of an array depth texture.
        if !sampleable {
            return Err(PreviewError::UnsampleableAttachment(name));
        }
        let format_supported = match options.attachment {
            Attachment::Color => matches!(format.sample_type(None, None), Some(wgpu::TextureSampleType::Float { .. })),
            Attachment::Depth => format == wgpu::TextureFormat::Depth32Float,
        };
        if !format_supported {
            return Err(PreviewError::UnsupportedFormat(format));
        }
        if self.view.as_ref().is_some_and(|view| view.texture() == src.texture()) {
            return Err(PreviewError::InvalidView("source aliases the session preview".into()));
        }

        let depth_range = if options.depth_range[0].is_finite() && options.depth_range[1].is_finite() {
            options.depth_range.map(|d| d.clamp(0.0, 1.0))
        } else {
            [0.0, 1.0]
        };
        let mut params = PreviewUniforms {
            size: size.map(|p| p as f32),
            depth_range: if depth_range[0] < depth_range[1] { depth_range } else { [0.0, 1.0] },
            depth_planes: [0.0; 2],
            exposure: if options.exposure.is_finite() { options.exposure.clamp(-6.0, 6.0) } else { 0.0 },
            channel: options.channel as u32,
        };
        if options.attachment == Attachment::Depth && options.depth_linear {
            params.depth_range = [0.0, 1.0];
            match depth_projection {
                Some(DepthProjection::Orthographic) => {}
                Some(DepthProjection::Perspective { near, far }) if near.is_finite() && far.is_finite() && near > 0.0 && far > near => {
                    params.depth_planes = [near, far];
                }
                _ => return Err(PreviewError::InvalidDepthProjection),
            }
        }

        // Each encoded blit owns its parameters until submit; no queue writes can replace them.
        let uniform = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame-debugger-preview-params"), contents: bytemuck::bytes_of(&params), usage: wgpu::BufferUsages::UNIFORM,
        });
        // wgpu exposes the parent texture's usage, while binding validation checks the view itself.
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let binding = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame-debugger-preview-bind"), layout: &pipeline.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: pipeline.texture_binding, resource: wgpu::BindingResource::TextureView(src) },
            ],
        });
        // Native wgpu completes bind-group validation synchronously, before any command is encoded.
        match std::pin::pin!(scope.pop()).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(None) => {}
            Poll::Ready(Some(error)) => return Err(PreviewError::InvalidView(error.to_string())),
            Poll::Pending => return Err(PreviewError::InvalidView("texture binding validation is pending".into())),
        }

        let [width, height] = size;
        if self.view.as_ref().is_none_or(|view| view.texture().width() != width || view.texture().height() != height) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frame-debugger-preview-rt"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            self.view = Some(texture.create_view(&Default::default()));
        }
        let view = self.view.as_ref().unwrap();
        let mut blit = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frame-debugger-preview-blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        blit.set_pipeline(&pipeline.pipeline);
        blit.set_bind_group(0, &binding, &[]);
        blit.draw(0..3, 0..1);
        Ok(view)
    }
}
