//! Ray-marched Volumetric Exponential Height Fog render graph pass node.

use super::*;
use super::fullscreen::{dont_care_color, make_fullscreen_pipe, run_fullscreen_pass, sampler_entry, storage_ro_entry, tex_2d_entry, uniform_entry};
use me_gpu::GpuDevice;

const POST_VOL_FOG_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_volumetric_fog.wgsl"),
);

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
        let float_tex = |b| tex_2d_entry(b, wgpu::TextureSampleType::Float { filterable: true }, false);
        let depth_tex = |b| tex_2d_entry(b, wgpu::TextureSampleType::Depth, false);
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-vol-fog-bgl"),
            entries: &[
                float_tex(0),
                depth_tex(1),
                depth_tex(2),
                sampler_entry(3, wgpu::SamplerBindingType::Comparison),
                float_tex(4),
                storage_ro_entry(5, wgpu::ShaderStages::FRAGMENT),
                uniform_entry(6, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-vol-fog-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        Self {
            march_pipe: make_fullscreen_pipe(gpu, "me-render-vol-fog-march-pipe", &shader, &layout, "fs_vol_fog_march", wgpu::TextureFormat::Rgba16Float, None),
            composite_pipe: make_fullscreen_pipe(gpu, "me-render-vol-fog-composite-pipe", &shader, &layout, "fs_vol_fog_composite", wgpu::TextureFormat::Rgba16Float, None),
            bgl,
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
        let load = dont_care_color();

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

        let march_bg = make_bg("me-render-vol-fog-march-bg", hdr_view);
        run_fullscreen_pass(ctx, "vol_fog_march_half_pass", "vol_fog_half", self.half_id, false, &vf.march_pipe, &march_bg, load, &["hdr_color", "main_depth", "shadow_csm_depth", "shadow sampler", "hdr_color", "local_lights", "frame globals"]);
        if ctx.is_stopped() { return; }

        let comp_bg = make_bg("me-render-vol-fog-composite-bg", half_view);
        run_fullscreen_pass(ctx, "vol_fog_composite_pass", "vol_fog_hdr", self.out_id, false, &vf.composite_pipe, &comp_bg, load, &["hdr_color", "main_depth", "shadow_csm_depth", "shadow sampler", "vol_fog_half", "local_lights", "frame globals"]);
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
