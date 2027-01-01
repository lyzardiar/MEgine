//! Screen-Space Reflections (SSR) render graph pass node.

use super::*;
use super::fullscreen::{dont_care_color, make_fullscreen_pipe, run_fullscreen_pass, sampler_entry, tex_2d_entry, uniform_entry};
use me_gpu::GpuDevice;

const POST_SSR_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_ssr.wgsl"),
);

fn ssr_shader(include_msaa: bool) -> &'static str {
    if include_msaa {
        POST_SSR_WGSL
    } else {
        POST_SSR_WGSL.split_once("// MSAA only").expect("MSAA shader boundary").0
    }
}

pub(crate) struct SsrPipelines {
    bgl: wgpu::BindGroupLayout,
    trace_pipe: DebugPipeline,
    composite_pipe: DebugPipeline,
    resolve_bgl: wgpu::BindGroupLayout,
    resolve_pipe: DebugPipeline,
}

impl SsrPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let base_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-ssr"),
            source: wgpu::ShaderSource::Wgsl(ssr_shader(false).into()),
        });
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-ssr-bgl"),
            entries: &[
                tex_2d_entry(0, wgpu::TextureSampleType::Float { filterable: true }, false),
                tex_2d_entry(1, wgpu::TextureSampleType::Depth, false),
                tex_2d_entry(2, wgpu::TextureSampleType::Float { filterable: false }, false),
                tex_2d_entry(3, wgpu::TextureSampleType::Float { filterable: true }, false),
                sampler_entry(4, wgpu::SamplerBindingType::Filtering),
                uniform_entry(5, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssr-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let trace_pipe = make_fullscreen_pipe(gpu, "me-render-ssr-trace-pipe", &base_shader, &layout, "fs_ssr_trace", wgpu::TextureFormat::Rgba16Float, None);
        let composite_pipe = make_fullscreen_pipe(gpu, "me-render-ssr-composite-pipe", &base_shader, &layout, "fs_ssr_composite", wgpu::TextureFormat::Rgba16Float, None);

        let msaa_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-ssr-receiver-resolve"),
            source: wgpu::ShaderSource::Wgsl(resolve_wgsl().into()),
        });
        let resolve_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-ssr-receiver-resolve-bgl"),
            entries: &[tex_2d_entry(0, wgpu::TextureSampleType::Float { filterable: false }, true)],
        });
        let resolve_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssr-receiver-resolve-pl"),
            bind_group_layouts: &[Some(&resolve_bgl)],
            immediate_size: 0,
        });
        let resolve_pipe = make_fullscreen_pipe(gpu, "me-render-ssr-receiver-resolve-pipe", &msaa_shader, &resolve_pl, "fs_resolve_receiver_msaa", wgpu::TextureFormat::Rgba16Float, None);

        Self { bgl, trace_pipe, composite_pipe, resolve_bgl, resolve_pipe }
    }
}

fn resolve_wgsl() -> String {
    let tail = POST_SSR_WGSL.split_once("// MSAA only").expect("MSAA shader boundary").1;
    format!(
        "@vertex\nfn vs_full(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {{\n\
         var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));\n\
         return vec4<f32>(pos[vid], 0.0, 1.0);\n}}\n{tail}"
    )
}

pub(crate) struct SsrPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) receiver_id: GraphResourceId,
    pub(crate) receiver_resolved_id: Option<GraphResourceId>,
    pub(crate) opaque_copy_id: GraphResourceId,
    pub(crate) trace_half_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
    pub(crate) internal_size: [u32; 2],
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for SsrPassNode {
    fn name(&self) -> &str {
        "screen_space_reflections"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let ssr = self.pipelines.ssr(ctx.gpu);
        let hdr_view = ctx.view(self.hdr_id).expect("ssr hdr view");
        let opaque_copy_view = ctx.view(self.opaque_copy_id).expect("ssr opaque copy view");
        let depth_view = ctx.view(self.depth_id).expect("ssr depth view");
        let trace_view = ctx.view(self.trace_half_id).expect("ssr trace half view");
        let load = dont_care_color();

        let single_receiver_view = if let Some(resolved_id) = self.receiver_resolved_id {
            let msaa_view = ctx.view(self.receiver_id).expect("ssr receiver msaa view");
            let resolved_view = ctx.view(resolved_id).expect("ssr receiver resolved view");
            let rbg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-render-ssr-receiver-resolve-bg"),
                layout: &ssr.resolve_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(msaa_view) }],
            });
            let desc = wgpu::RenderPassDescriptor {
                label: Some("ssr_receiver_resolve_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: resolved_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            };
            let mut pass = ctx.encoder.begin_render_pass(&desc);
            pass.set_pipeline(&ssr.resolve_pipe.raw);
            pass.set_bind_group(0, &rbg, &[]);
            pass.draw(0..3, 0..1);
            resolved_view
        } else {
            ctx.view(self.receiver_id).expect("ssr receiver view")
        };

        ctx.encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo { texture: hdr_view.texture(), mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyTextureInfo { texture: opaque_copy_view.texture(), mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::Extent3d { width: self.internal_size[0], height: self.internal_size[1], depth_or_array_layers: 1 },
        );

        let make_bg = |label, trace_binding| ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &ssr.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(opaque_copy_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(single_receiver_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(trace_binding) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });

        let trace_bg = make_bg("me-render-ssr-trace-bg", opaque_copy_view);
        run_fullscreen_pass(ctx, "ssr_trace_half_pass", "ssr_trace_half", self.trace_half_id, false, &ssr.trace_pipe, &trace_bg, load, &["ssr_opaque_copy", "main_depth", "decal_receiver_layers", "ssr_opaque_copy", "linear sampler", "frame globals"]);
        if ctx.is_stopped() { return; }

        let comp_bg = make_bg("me-render-ssr-composite-bg", trace_view);
        run_fullscreen_pass(ctx, "ssr_composite_pass", "ssr_hdr", self.out_id, false, &ssr.composite_pipe, &comp_bg, load, &["ssr_opaque_copy", "main_depth", "decal_receiver_layers", "ssr_trace_half", "linear sampler", "frame globals"]);
    }
}

#[cfg(test)]
mod tests {
    use super::{POST_SSR_WGSL, resolve_wgsl, ssr_shader};
    use crate::pbr_resources::FrameGlobals;
    use me_gpu::wgpu::naga::{ShaderStage, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn post_ssr_wgsl_validates_and_matches_frame_globals() {
        let base = ssr_shader(false);
        let module = wgsl::parse_str(base).unwrap_or_else(|e| panic!("{}", e.emit_to_string(base)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(base)));
        let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals")).expect("FrameGlobals");
        let me_gpu::wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("not struct"); };
        assert_eq!(*span as usize, std::mem::size_of::<FrameGlobals>());
        let off = |f: &str| members.iter().find(|m| m.name.as_deref() == Some(f)).unwrap().offset as usize;
        assert_eq!(off("ssr_params_0"), std::mem::offset_of!(FrameGlobals, ssr_params_0));
        assert_eq!(off("ssr_params_1"), std::mem::offset_of!(FrameGlobals, ssr_params_1));
        for entry in ["fs_ssr_trace", "fs_ssr_composite"] {
            assert!(module.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == entry));
        }

        let res_src = resolve_wgsl();
        let res_mod = wgsl::parse_str(&res_src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&res_src)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&res_mod)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&res_src)));
        assert!(res_mod.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == "fs_resolve_receiver_msaa"));
        assert!(POST_SSR_WGSL.contains("// MSAA only"));
    }
}
