//! Camera motion blur render graph node (depth reprojection via `prev_view_proj`).

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const POST_MOTION_BLUR_WGSL: &str = include_str!("../shaders/post_motion_blur.wgsl");

pub(crate) struct MotionBlurPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
}

impl MotionBlurPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-motion-blur"),
            source: wgpu::ShaderSource::Wgsl(POST_MOTION_BLUR_WGSL.into()),
        });
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-motion-blur-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-motion-blur-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_motion_blur_gl" } else { "fs_motion_blur" };
        let pipe = DebugPipeline::new(gpu, "me-render-motion-blur-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { bgl, pipe }
    }
}

pub(crate) struct MotionBlurPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for MotionBlurPassNode {
    fn name(&self) -> &str {
        "camera_motion_blur"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let mb = self.pipelines.motion_blur(ctx.gpu);
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let out_view = ctx.view(self.out_id).expect("motion blur output view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-motion-blur-bg"),
            layout: &mb.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
            ],
        });
        // SAFETY: Fullscreen pass overwrites every output pixel with blending disabled and no discards.
        let load = wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
        let desc = wgpu::RenderPassDescriptor {
            label: Some("motion_blur_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "motion_blur_color", "", None);
            info.color_graph_id = Some(self.out_id);
            info.color_full_write = true;
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        pass.set_pipeline(&mb.pipe.raw);
        pass.set_bind_group(0, &bg, &[]);
        encode_draw(ctx.data, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) }, "post_fullscreen", "motion_blur_pass", Some(&mb.pipe), &["main_depth", "frame globals", "hdr_color", "linear sampler"], None);
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

#[cfg(test)]
mod tests {
    use super::POST_MOTION_BLUR_WGSL;
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn post_motion_blur_wgsl_validates() {
        let module = wgsl::parse_str(POST_MOTION_BLUR_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_MOTION_BLUR_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_MOTION_BLUR_WGSL)));
    }
}
