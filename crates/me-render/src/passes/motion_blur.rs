//! Camera motion blur render graph node (depth reprojection via `prev_view_proj`).

use super::*;
use super::fullscreen::{build_fullscreen_stage, dont_care_color, run_fullscreen_pass, sampler_entry, tex_2d_entry, uniform_entry};
use me_gpu::GpuDevice;

pub(crate) const POST_MOTION_BLUR_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_motion_blur.wgsl"),
);

pub(crate) struct MotionBlurPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
}

impl MotionBlurPipelines {
    pub(crate) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-motion-blur"),
            source: wgpu::ShaderSource::Wgsl(POST_MOTION_BLUR_WGSL.into()),
        });
        let entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_motion_blur_gl" } else { "fs_motion_blur" };
        let (bgl, pipe) = build_fullscreen_stage(
            gpu,
            "me-render-motion-blur-pipe",
            &shader,
            &[
                tex_2d_entry(0, wgpu::TextureSampleType::Depth, false),
                uniform_entry(1, wgpu::ShaderStages::FRAGMENT),
                tex_2d_entry(2, wgpu::TextureSampleType::Float { filterable: true }, false),
                sampler_entry(3, wgpu::SamplerBindingType::Filtering),
            ],
            entry,
            wgpu::TextureFormat::Rgba16Float,
            None,
            cache,
        );
        Self { bgl, pipe }
    }
}

pub(crate) struct MotionBlurPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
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
        let bg = crate::pbr_pipeline::PbrBindGroupCache::motion_blur(
            &self.bind_group_cache,
            ctx.gpu,
            &mb.bgl,
            ctx.view(self.depth_id).expect("depth view"),
            &self.pipelines.globals_buf,
            ctx.view(self.hdr_id).expect("hdr view"),
            &self.pipelines.linear_sampler,
        );
        run_fullscreen_pass(ctx, "motion_blur_pass", "motion_blur_color", self.out_id, false, &mb.pipe, &bg, dont_care_color(), &["main_depth", "frame globals", "hdr_color", "linear sampler"]);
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
