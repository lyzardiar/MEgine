//! Screen-Space Reflections (SSR) render graph pass node.

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const POST_SSR_WGSL: &str = include_str!("../shaders/post_ssr.wgsl");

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
        let tex_entry = |binding, sample_type, multisampled| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled,
            },
            count: None,
        };
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-ssr-bgl"),
            entries: &[
                tex_entry(0, wgpu::TextureSampleType::Float { filterable: true }, false),
                tex_entry(1, wgpu::TextureSampleType::Depth, false),
                tex_entry(2, wgpu::TextureSampleType::Float { filterable: false }, false),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: true }, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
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
            label: Some("me-render-ssr-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let make_pipe = |label, shader: &wgpu::ShaderModule, pl: &wgpu::PipelineLayout, entry| {
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(pl),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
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
        let trace_pipe = make_pipe("me-render-ssr-trace-pipe", &base_shader, &layout, "fs_ssr_trace");
        let composite_pipe = make_pipe("me-render-ssr-composite-pipe", &base_shader, &layout, "fs_ssr_composite");

        let msaa_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-ssr-receiver-resolve"),
            source: wgpu::ShaderSource::Wgsl(resolve_wgsl().into()),
        });
        let resolve_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-ssr-receiver-resolve-bgl"),
            entries: &[tex_entry(0, wgpu::TextureSampleType::Float { filterable: false }, true)],
        });
        let resolve_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssr-receiver-resolve-pl"),
            bind_group_layouts: &[Some(&resolve_bgl)],
            immediate_size: 0,
        });
        let resolve_pipe = make_pipe("me-render-ssr-receiver-resolve-pipe", &msaa_shader, &resolve_pl, "fs_resolve_receiver_msaa");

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
        let out_view = ctx.view(self.out_id).expect("ssr output view");

        // 0. If MSAA 4x is active, resolve receiver MRT sample-0 so packed normal/R/M bits stay exact.
        let single_receiver_view = if let Some(resolved_id) = self.receiver_resolved_id {
            let msaa_view = ctx.view(self.receiver_id).expect("ssr receiver msaa view");
            let resolved_view = ctx.view(resolved_id).expect("ssr receiver resolved view");
            let rbg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-render-ssr-receiver-resolve-bg"),
                layout: &ssr.resolve_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(msaa_view) }],
            });
            // SAFETY: Fullscreen pass overwrites every output texel.
            let load = wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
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

        // 1. Copy opaque HDR scene color so trace & composite can sample it safely.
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

        // 2. Half-res linear + binary raymarch pass.
        // Bind opaque_copy_view as dummy slot 3 (unread by fs_ssr_trace) to share one BGL.
        let trace_bg = make_bg("me-render-ssr-trace-bg", opaque_copy_view);
        // SAFETY: Fullscreen pass overwrites every pixel.
        let load = wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
        let trace_desc = wgpu::RenderPassDescriptor {
            label: Some("ssr_trace_half_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: trace_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let trace_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&trace_desc, Some(ctx.node), "ssr_trace_half", "", None);
            info.color_graph_id = Some(self.trace_half_id);
            info.color_full_write = true;
            info
        });
        let mut tpass = begin_pass(ctx.encoder, ctx.data, trace_desc, trace_info.as_ref());
        tpass.set_pipeline(&ssr.trace_pipe.raw);
        tpass.set_bind_group(0, &trace_bg, &[]);
        encode_draw(
            ctx.data,
            &mut tpass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "post_fullscreen",
            "ssr_trace_half_pass",
            Some(&ssr.trace_pipe),
            &["ssr_opaque_copy", "main_depth", "decal_receiver_layers", "ssr_opaque_copy", "linear sampler", "frame globals"],
            None,
        );
        close_pass(tpass, trace_info.as_ref());
        finish_pass(ctx, trace_info);
        if ctx.is_stopped() { return; }

        // 3. Full-res bilateral depth-aware Fresnel composite.
        let comp_bg = make_bg("me-render-ssr-composite-bg", trace_view);
        let comp_desc = wgpu::RenderPassDescriptor {
            label: Some("ssr_composite_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let comp_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&comp_desc, Some(ctx.node), "ssr_hdr", "", None);
            info.color_graph_id = Some(self.out_id);
            info.color_full_write = true;
            info
        });
        let mut cpass = begin_pass(ctx.encoder, ctx.data, comp_desc, comp_info.as_ref());
        cpass.set_pipeline(&ssr.composite_pipe.raw);
        cpass.set_bind_group(0, &comp_bg, &[]);
        encode_draw(
            ctx.data,
            &mut cpass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "post_fullscreen",
            "ssr_composite_pass",
            Some(&ssr.composite_pipe),
            &["ssr_opaque_copy", "main_depth", "decal_receiver_layers", "ssr_trace_half", "linear sampler", "frame globals"],
            None,
        );
        close_pass(cpass, comp_info.as_ref());
        finish_pass(ctx, comp_info);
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
