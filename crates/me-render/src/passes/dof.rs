//! Depth of Field render graph node (half-res CoC -> 16-tap disk gather -> full-res composite).

use super::*;
use super::fullscreen::{dont_care_color, make_fullscreen_pipe, run_fullscreen_pass, sampler_entry, tex_2d_entry, uniform_entry};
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
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-dof"),
            source: wgpu::ShaderSource::Wgsl(POST_DOF_WGSL.into()),
        });
        let float_tex = |b| tex_2d_entry(b, wgpu::TextureSampleType::Float { filterable: true }, false);
        let u = |b| uniform_entry(b, wgpu::ShaderStages::FRAGMENT);
        let s = |b| sampler_entry(b, wgpu::SamplerBindingType::Filtering);
        let make_bgl = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let coc_bgl = make_bgl("me-render-dof-coc-bgl", &[tex_2d_entry(0, wgpu::TextureSampleType::Depth, false), u(1)]);
        let dilate_bgl = make_bgl("me-render-dof-dilate-bgl", &[float_tex(3)]);
        let gather_bgl = make_bgl("me-render-dof-gather-bgl", &[u(1), float_tex(2), float_tex(3), s(4)]);
        let comp_bgl = make_bgl("me-render-dof-comp-bgl", &[u(1), float_tex(2), float_tex(3), s(4), float_tex(5)]);
        let make_pipe = |label: &'static str, bgl: &wgpu::BindGroupLayout, entry: &str| {
            let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            make_fullscreen_pipe(gpu, label, &shader, &layout, entry, wgpu::TextureFormat::Rgba16Float, None)
        };
        let coc_entry = if gpu.caps.backend == wgpu::Backend::Gl { "fs_dof_coc_gl" } else { "fs_dof_coc" };
        Self {
            coc_pipe: make_pipe("me-render-dof-coc-pipe", &coc_bgl, coc_entry),
            dilate_pipe: make_pipe("me-render-dof-dilate-pipe", &dilate_bgl, "fs_dof_coc_dilate"),
            gather_pipe: make_pipe("me-render-dof-gather-pipe", &gather_bgl, "fs_dof_gather"),
            comp_pipe: make_pipe("me-render-dof-comp-pipe", &comp_bgl, "fs_dof_composite"),
            coc_bgl,
            dilate_bgl,
            gather_bgl,
            comp_bgl,
        }
    }
}

pub(crate) struct DofPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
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

        let coc_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-coc-bg"),
            layout: &dof.coc_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        run_fullscreen_pass(ctx, "dof_coc_pass", "dof_coc_half", self.coc_id, false, &dof.coc_pipe, &coc_bg, load, &["main_depth", "frame globals"]);
        if ctx.is_stopped() { return; }

        let dilate_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-dilate-bg"),
            layout: &dof.dilate_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_view) }],
        });
        run_fullscreen_pass(ctx, "dof_coc_dilate_pass", "dof_coc_dilated_half", self.coc_dilated_id, false, &dof.dilate_pipe, &dilate_bg, load, &["dof_coc_half"]);
        if ctx.is_stopped() { return; }

        let gather_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-gather-bg"),
            layout: &dof.gather_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_dilated_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
            ],
        });
        run_fullscreen_pass(ctx, "dof_gather_pass", "dof_gather_half", self.gather_id, false, &dof.gather_pipe, &gather_bg, load, &["hdr_color", "dof_coc_dilated_half", "linear sampler", "frame globals"]);
        if ctx.is_stopped() { return; }

        let comp_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-comp-bg"),
            layout: &dof.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_dilated_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(gather_view) },
            ],
        });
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
