//! Depth of Field render graph node (half-res CoC -> 16-tap disk gather -> full-res composite).

use super::*;
use super::fullscreen::{build_fullscreen_stage, dont_care_color, run_fullscreen_pass, sampler_entry, tex_2d_entry, uniform_entry};
use me_gpu::GpuDevice;

pub(crate) const POST_DOF_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_dof.wgsl"),
);

pub(crate) struct DofPipelines {
    coc_bgl: wgpu::BindGroupLayout,
    dilate_bgl: wgpu::BindGroupLayout,
    gather_bgl: wgpu::BindGroupLayout,
    comp_bgl: wgpu::BindGroupLayout,
    coc_pipe: DebugPipeline,
    dilate_pipe: DebugPipeline,
    gather_pipe: DebugPipeline,
    comp_pipe: DebugPipeline,
}

impl DofPipelines {
    pub(crate) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-dof"),
            source: wgpu::ShaderSource::Wgsl(POST_DOF_WGSL.into()),
        });
        let float_tex = |b| tex_2d_entry(b, wgpu::TextureSampleType::Float { filterable: true }, false);
        let u = |b| uniform_entry(b, wgpu::ShaderStages::FRAGMENT);
        let s = |b| sampler_entry(b, wgpu::SamplerBindingType::Filtering);
        let fmt = wgpu::TextureFormat::Rgba16Float;
        let coc_entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_dof_coc_gl" } else { "fs_dof_coc" };
        let (coc_bgl, coc_pipe) = build_fullscreen_stage(gpu, "me-render-dof-coc-pipe", &shader, &[tex_2d_entry(0, wgpu::TextureSampleType::Depth, false), u(1)], coc_entry, fmt, None, cache);
        let (dilate_bgl, dilate_pipe) = build_fullscreen_stage(gpu, "me-render-dof-dilate-pipe", &shader, &[float_tex(3)], "fs_dof_coc_dilate", fmt, None, cache);
        let (gather_bgl, gather_pipe) = build_fullscreen_stage(gpu, "me-render-dof-gather-pipe", &shader, &[u(1), float_tex(2), float_tex(3), s(4)], "fs_dof_gather", fmt, None, cache);
        let (comp_bgl, comp_pipe) = build_fullscreen_stage(gpu, "me-render-dof-comp-pipe", &shader, &[u(1), float_tex(2), float_tex(3), s(4), float_tex(5)], "fs_dof_composite", fmt, None, cache);
        Self { coc_bgl, dilate_bgl, gather_bgl, comp_bgl, coc_pipe, dilate_pipe, gather_pipe, comp_pipe }
    }
}

pub(crate) struct DofPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) coc_id: GraphResourceId,
    pub(crate) coc_dilated_id: GraphResourceId,
    pub(crate) gather_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for DofPassNode {
    fn name(&self) -> &str {
        "dof_thin_lens"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let dof = self.pipelines.dof(ctx.gpu);
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let coc_view = ctx.view(self.coc_id).expect("dof coc view");
        let coc_dilated_view = ctx.view(self.coc_dilated_id).expect("dof coc dilated view");
        let gather_view = ctx.view(self.gather_id).expect("dof gather view");
        let load = dont_care_color();

        let coc_bg = crate::pbr_pipeline::PbrBindGroupCache::dof_coc(&self.bind_group_cache, ctx.gpu, &dof.coc_bgl, depth_view, &self.pipelines.globals_buf);
        run_fullscreen_pass(ctx, "dof_coc_pass", "dof_coc_half", self.coc_id, false, &dof.coc_pipe, &coc_bg, load, &["main_depth", "frame globals"]);
        if ctx.is_stopped() { return; }

        let dilate_bg = crate::pbr_pipeline::PbrBindGroupCache::dof_dilate(&self.bind_group_cache, ctx.gpu, &dof.dilate_bgl, coc_view);
        run_fullscreen_pass(ctx, "dof_coc_dilate_pass", "dof_coc_dilated_half", self.coc_dilated_id, false, &dof.dilate_pipe, &dilate_bg, load, &["dof_coc_half"]);
        if ctx.is_stopped() { return; }

        let gather_bg = crate::pbr_pipeline::PbrBindGroupCache::dof_gather(&self.bind_group_cache, ctx.gpu, &dof.gather_bgl, &self.pipelines.globals_buf, hdr_view, coc_dilated_view, &self.pipelines.linear_sampler);
        run_fullscreen_pass(ctx, "dof_gather_pass", "dof_gather_half", self.gather_id, false, &dof.gather_pipe, &gather_bg, load, &["hdr_color", "dof_coc_dilated_half", "linear sampler", "frame globals"]);
        if ctx.is_stopped() { return; }

        let comp_bg = crate::pbr_pipeline::PbrBindGroupCache::dof_comp(&self.bind_group_cache, ctx.gpu, &dof.comp_bgl, &self.pipelines.globals_buf, hdr_view, coc_dilated_view, &self.pipelines.linear_sampler, gather_view);
        run_fullscreen_pass(ctx, "dof_composite_pass", "dof_color", self.out_id, false, &dof.comp_pipe, &comp_bg, load, &["hdr_color", "dof_coc_dilated_half", "dof_gather_half", "linear sampler", "frame globals"]);
    }
}

#[cfg(test)]
mod tests {
    use super::POST_DOF_WGSL;
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn post_dof_wgsl_validates() {
        let module = wgsl::parse_str(POST_DOF_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_DOF_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_DOF_WGSL)));
    }
}
