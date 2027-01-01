//! Ray-marched Volumetric Exponential Height Fog render graph pass node.

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const POST_VOL_FOG_WGSL: &str = include_str!("../shaders/post_volumetric_fog.wgsl");

pub(crate) struct VolumetricFogPipelines {
    bgl: wgpu::BindGroupLayout,
    march_pipe: DebugPipeline,
    composite_pipe: DebugPipeline,
}

impl VolumetricFogPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-volumetric-fog"),
            source: wgpu::ShaderSource::Wgsl(POST_VOL_FOG_WGSL.into()),
        });
        let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-vol-fog-bgl"),
            entries: &[
                tex_entry(0, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(1, wgpu::TextureSampleType::Depth),
                tex_entry(2, wgpu::TextureSampleType::Depth),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                tex_entry(4, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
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
            label: Some("me-render-vol-fog-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let make_pipe = |label, entry| DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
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
        Self {
            bgl,
            march_pipe: make_pipe("me-render-vol-fog-march-pipe", "fs_vol_fog_march"),
            composite_pipe: make_pipe("me-render-vol-fog-composite-pipe", "fs_vol_fog_composite"),
        }
    }
}

pub(crate) struct VolumetricFogPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) half_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for VolumetricFogPassNode {
    fn name(&self) -> &str {
        "volumetric_fog"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let vf = self.pipelines.volumetric_fog(ctx.gpu);
        let hdr_view = ctx.view(self.hdr_id).expect("vol fog hdr view");
        let depth_view = ctx.view(self.depth_id).expect("vol fog depth view");
        let shadow_view = ctx.view(self.shadow_id).expect("vol fog shadow view");
        let half_view = ctx.view(self.half_id).expect("vol fog half view");
        let out_view = ctx.view(self.out_id).expect("vol fog output view");

        let make_bg = |label, fog_tex| ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &vf.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shadow_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.pipelines.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(fog_tex) },
                wgpu::BindGroupEntry { binding: 5, resource: self.pipelines.lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });

        // 1. Half-res raymarch pass. Bind hdr_view as dummy slot 4 (unread by fs_vol_fog_march).
        let march_bg = make_bg("me-render-vol-fog-march-bg", hdr_view);
        // SAFETY: Fullscreen pass overwrites every pixel.
        let load = wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() });
        let march_desc = wgpu::RenderPassDescriptor {
            label: Some("vol_fog_march_half_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: half_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let march_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&march_desc, Some(ctx.node), "vol_fog_half", "", None);
            info.color_graph_id = Some(self.half_id);
            info.color_full_write = true;
            info
        });
        let mut mpass = begin_pass(ctx.encoder, ctx.data, march_desc, march_info.as_ref());
        mpass.set_pipeline(&vf.march_pipe.raw);
        mpass.set_bind_group(0, &march_bg, &[]);
        encode_draw(
            ctx.data,
            &mut mpass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "post_fullscreen",
            "vol_fog_march_half_pass",
            Some(&vf.march_pipe),
            &["hdr_color", "main_depth", "shadow_csm_depth", "shadow sampler", "hdr_color", "local_lights", "frame globals"],
            None,
        );
        close_pass(mpass, march_info.as_ref());
        finish_pass(ctx, march_info);
        if ctx.is_stopped() { return; }

        // 2. Full-res bilateral depth-aware upsample and composite.
        let comp_bg = make_bg("me-render-vol-fog-composite-bg", half_view);
        let comp_desc = wgpu::RenderPassDescriptor {
            label: Some("vol_fog_composite_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let comp_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&comp_desc, Some(ctx.node), "vol_fog_hdr", "", None);
            info.color_graph_id = Some(self.out_id);
            info.color_full_write = true;
            info
        });
        let mut cpass = begin_pass(ctx.encoder, ctx.data, comp_desc, comp_info.as_ref());
        cpass.set_pipeline(&vf.composite_pipe.raw);
        cpass.set_bind_group(0, &comp_bg, &[]);
        encode_draw(
            ctx.data,
            &mut cpass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "post_fullscreen",
            "vol_fog_composite_pass",
            Some(&vf.composite_pipe),
            &["hdr_color", "main_depth", "shadow_csm_depth", "shadow sampler", "vol_fog_half", "local_lights", "frame globals"],
            None,
        );
        close_pass(cpass, comp_info.as_ref());
        finish_pass(ctx, comp_info);
    }
}

#[cfg(test)]
mod tests {
    use super::POST_VOL_FOG_WGSL;
    use crate::pbr_resources::{FrameGlobals, GpuLocalLight};
    use me_gpu::wgpu::naga::{ShaderStage, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn post_volumetric_fog_wgsl_validates_and_matches_layouts() {
        let module = wgsl::parse_str(POST_VOL_FOG_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_VOL_FOG_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(POST_VOL_FOG_WGSL)));
        let (_, fg) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals")).expect("FrameGlobals");
        let me_gpu::wgpu::naga::TypeInner::Struct { members, span } = &fg.inner else { panic!("not struct"); };
        assert_eq!(*span as usize, std::mem::size_of::<FrameGlobals>());
        let off = |f: &str| members.iter().find(|m| m.name.as_deref() == Some(f)).unwrap().offset as usize;
        assert_eq!(off("vol_fog_params_0"), std::mem::offset_of!(FrameGlobals, vol_fog_params_0));
        assert_eq!(off("vol_fog_params_1"), std::mem::offset_of!(FrameGlobals, vol_fog_params_1));
        assert_eq!(off("vol_fog_scatter"), std::mem::offset_of!(FrameGlobals, vol_fog_scatter));

        let (_, ll) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("GpuLocalLight")).expect("GpuLocalLight");
        let me_gpu::wgpu::naga::TypeInner::Struct { span: ll_span, .. } = &ll.inner else { panic!("not struct"); };
        assert_eq!(*ll_span as usize, std::mem::size_of::<GpuLocalLight>());
        for entry in ["fs_vol_fog_march", "fs_vol_fog_composite"] {
            assert!(module.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == entry));
        }
    }
}
