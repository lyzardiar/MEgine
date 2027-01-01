//! Temporal Anti-Aliasing (TAA) & Temporal Upscaling render graph pass node.

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const POST_TAA_WGSL: &str = include_str!("../shaders/post_taa.wgsl");

pub(crate) struct TaaPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
}

impl TaaPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-taa"),
            source: wgpu::ShaderSource::Wgsl(POST_TAA_WGSL.into()),
        });
        let tex_float = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-taa-bgl"),
            entries: &[
                tex_float(0),
                tex_float(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-taa-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_taa_gl" } else { "fs_taa" };
        let pipe = DebugPipeline::new(gpu, "me-render-taa-pipe", wgpu::RenderPipelineDescriptor {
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

pub(crate) struct TaaPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) prev_history_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for TaaPassNode {
    fn name(&self) -> &str {
        "taa_resolve"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let taa = self.pipelines.taa(ctx.gpu);
        let hdr_view = ctx.view(self.hdr_id).expect("taa hdr view");
        let prev_view = ctx.view(self.prev_history_id).expect("taa prev history view");
        let depth_view = ctx.view(self.depth_id).expect("taa depth view");
        let out_view = ctx.view(self.out_id).expect("taa output view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-taa-bg"),
            layout: &taa.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(prev_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        // SAFETY: Fullscreen pass overwrites every output pixel with blending disabled and no discards.
        let load = wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
        let desc = wgpu::RenderPassDescriptor {
            label: Some("taa_resolve_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "taa_history_out", "", None);
            info.color_graph_id = Some(self.out_id);
            info.color_full_write = true;
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        pass.set_pipeline(&taa.pipe.raw);
        pass.set_bind_group(0, &bg, &[]);
        encode_draw(
            ctx.data,
            &mut pass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "post_fullscreen",
            "taa_resolve_pass",
            Some(&taa.pipe),
            &["hdr_color", "taa_history_in", "main_depth", "linear sampler", "frame globals"],
            None,
        );
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

#[cfg(test)]
mod tests {
    use super::POST_TAA_WGSL;
    use crate::pbr_resources::FrameGlobals;
    use me_gpu::wgpu::naga::{ShaderStage, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn post_taa_wgsl_validates_and_matches_frame_globals() {
        let module = wgsl::parse_str(POST_TAA_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_TAA_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_TAA_WGSL)));
        let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals")).expect("FrameGlobals");
        let me_gpu::wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("not struct"); };
        assert_eq!(*span as usize, std::mem::size_of::<FrameGlobals>());
        let off = |f: &str| members.iter().find(|m| m.name.as_deref() == Some(f)).unwrap().offset as usize;
        assert_eq!(off("unjittered_view_proj"), std::mem::offset_of!(FrameGlobals, unjittered_view_proj));
        assert_eq!(off("taa_jitter_params"), std::mem::offset_of!(FrameGlobals, taa_jitter_params));
        assert_eq!(off("taa_params"), std::mem::offset_of!(FrameGlobals, taa_params));
        for entry in ["fs_taa", "fs_taa_gl"] {
            assert!(module.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == entry));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn post_taa_gl_translates_to_gles310() {
        use me_gpu::wgpu::naga::back::{glsl, pipeline_constants::process_overrides};
        let module = wgsl::parse_str(POST_TAA_WGSL).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
        let options = glsl::Options { version: glsl::Version::Embedded { version: 310, is_webgl: false }, ..Default::default() };
        let (module, info) = process_overrides(&module, &info, Some((ShaderStage::Fragment, "fs_taa_gl")), &Default::default()).unwrap();
        let pipeline = glsl::PipelineOptions { shader_stage: ShaderStage::Fragment, entry_point: "fs_taa_gl".into(), multiview: None };
        glsl::Writer::new(String::new(), &module, &info, &options, &pipeline, Default::default()).unwrap()
            .write().unwrap_or_else(|e| panic!("fs_taa_gl GLES 310: {e}"));
    }
}
