//! Temporal Anti-Aliasing (TAA) & Temporal Upscaling render graph pass node.

use super::*;
use super::fullscreen::{build_fullscreen_stage, dont_care_color, run_fullscreen_pass, sampler_entry, tex_2d_entry, uniform_entry};
use me_gpu::GpuDevice;

const POST_TAA_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_taa.wgsl"),
);

pub(crate) struct TaaPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
}

impl TaaPipelines {
    pub(crate) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-taa"),
            source: wgpu::ShaderSource::Wgsl(POST_TAA_WGSL.into()),
        });
        let float_tex = |b| tex_2d_entry(b, wgpu::TextureSampleType::Float { filterable: true }, false);
        let entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_taa_gl" } else { "fs_taa" };
        let (bgl, pipe) = build_fullscreen_stage(
            gpu,
            "me-render-taa-pipe",
            &shader,
            &[
                float_tex(0),
                float_tex(1),
                tex_2d_entry(2, wgpu::TextureSampleType::Depth, false),
                sampler_entry(3, wgpu::SamplerBindingType::Filtering),
                uniform_entry(4, wgpu::ShaderStages::FRAGMENT),
            ],
            entry,
            wgpu::TextureFormat::Rgba16Float,
            None,
            cache,
        );
        Self { bgl, pipe }
    }
}

pub(crate) struct TaaPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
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
        let bg = crate::pbr_pipeline::PbrBindGroupCache::taa(
            &self.bind_group_cache,
            ctx.gpu,
            &taa.bgl,
            ctx.view(self.hdr_id).expect("taa hdr view"),
            ctx.view(self.prev_history_id).expect("taa prev history view"),
            ctx.view(self.depth_id).expect("taa depth view"),
            &self.pipelines.linear_sampler,
            &self.pipelines.globals_buf,
        );
        run_fullscreen_pass(ctx, "taa_resolve_pass", "taa_history_out", self.out_id, false, &taa.pipe, &bg, dont_care_color(), &["hdr_color", "taa_history_in", "main_depth", "linear sampler", "frame globals"]);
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
