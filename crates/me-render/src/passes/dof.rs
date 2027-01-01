//! Depth of Field render graph node (half-res CoC -> 16-tap disk gather -> full-res composite).

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const POST_DOF_WGSL: &str = include_str!("../shaders/post_dof.wgsl");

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
        let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };

        let coc_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-dof-coc-bgl"),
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
                uniform_entry(1),
            ],
        });
        let dilate_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-dof-dilate-bgl"),
            entries: &[tex_entry(3)],
        });
        let gather_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-dof-gather-bgl"),
            entries: &[uniform_entry(1), tex_entry(2), tex_entry(3), sampler_entry(4)],
        });
        let comp_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-dof-comp-bgl"),
            entries: &[uniform_entry(1), tex_entry(2), tex_entry(3), sampler_entry(4), tex_entry(5)],
        });

        let make_pipe = |label: &'static str, bgl: &wgpu::BindGroupLayout, entry: &str| {
            let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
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
            })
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

#[inline]
fn dont_care() -> wgpu::LoadOp<wgpu::Color> {
    // SAFETY: Fullscreen DOF passes overwrite every pixel with blending disabled and no discards.
    wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
}

fn run_fullscreen(
    ctx: &mut PassContext<'_, '_>,
    label: &'static str,
    target_name: &'static str,
    target_id: GraphResourceId,
    pipeline: &DebugPipeline,
    bind_group: &wgpu::BindGroup,
    bindings: &'static [&'static str],
) {
    let view = ctx.view(target_id).expect("dof output view");
    let desc = wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: dont_care(), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    };
    let info = ctx.data.is_some().then(|| {
        let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), target_name, "", None);
        info.color_graph_id = Some(target_id);
        info.color_full_write = true;
        info
    });
    let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
    pass.set_pipeline(&pipeline.raw);
    pass.set_bind_group(0, bind_group, &[]);
    encode_draw(ctx.data, &mut pass, DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) }, "post_fullscreen", label, Some(pipeline), bindings, None);
    close_pass(pass, info.as_ref());
    finish_pass(ctx, info);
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

        let coc_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-coc-bg"),
            layout: &dof.coc_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        run_fullscreen(ctx, "dof_coc_pass", "dof_coc_half", self.coc_id, &dof.coc_pipe, &coc_bg, &["main_depth", "frame globals"]);
        if ctx.is_stopped() { return; }

        let dilate_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-dof-dilate-bg"),
            layout: &dof.dilate_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(coc_view) },
            ],
        });
        run_fullscreen(ctx, "dof_coc_dilate_pass", "dof_coc_dilated_half", self.coc_dilated_id, &dof.dilate_pipe, &dilate_bg, &["dof_coc_half"]);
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
        run_fullscreen(ctx, "dof_gather_pass", "dof_gather_half", self.gather_id, &dof.gather_pipe, &gather_bg, &["hdr_color", "dof_coc_dilated_half", "linear sampler", "frame globals"]);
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
        run_fullscreen(ctx, "dof_composite_pass", "dof_color", self.out_id, &dof.comp_pipe, &comp_bg, &["hdr_color", "dof_coc_dilated_half", "dof_gather_half", "linear sampler", "frame globals"]);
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
