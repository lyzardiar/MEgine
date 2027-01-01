//! Shared GPU pipelines, uniform/storage buffers, samplers, and 8-layer local shadow depth array
//! for `SceneRenderer`.

mod forward;
mod msaa;
pub(crate) use forward::ForwardMode;
use forward::ForwardPipelines;
use msaa::DepthResolve;

use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use crate::passes::{create_aux_bind_group_layouts, create_bloom_prefilter_bind_group_layout, create_pbr_bind_group_layout};
use bytemuck::{Pod, Zeroable};
use me_base::CookedVertex;
use me_gpu::resources::{SKIN_VERTEX_STRIDE, UV2_VERTEX_STRIDE};
use me_gpu::{wgpu, GpuDevice};

pub(crate) const MAX_LIGHTS: usize = 1024;
pub(crate) const MAX_DRAWS: usize = 16_384;
pub(crate) const MAX_LOCAL_SHADOWS: usize = 8;
pub(crate) const LOCAL_SHADOW_FACES: usize = 6;
pub(crate) type LocalShadowMatrices = [[Option<me_base::Mat4>; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
pub(crate) const MAX_CSM_CASCADES: usize = 4;
pub(crate) const SHADOW_SIZE_SW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_HW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_SW: u32 = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ShadowPassUniform {
    pub(crate) light_vp: [[f32; 4]; 4],
    pub(crate) wind_params: [f32; 4],
    pub(crate) wind_extra: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ShadowPassUniform>() == 96);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct FrameGlobals {
    pub(crate) view_proj: [[f32; 4]; 4],
    pub(crate) inv_view_proj: [[f32; 4]; 4],
    pub(crate) light_vp: [[f32; 4]; 4],
    pub(crate) camera_pos: [f32; 4],
    pub(crate) dir_light_dir: [f32; 4],
    pub(crate) dir_light_color: [f32; 4],
    pub(crate) fog_color: [f32; 4],
    pub(crate) env_post: [f32; 4],
    pub(crate) amb_ibl: [f32; 4],
    pub(crate) params: [u32; 4],
    pub(crate) urp_params: [f32; 4],
    pub(crate) urp_extra: [f32; 4],
    pub(crate) local_shadow_vp: [[[[f32; 4]; 4]; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(crate) clear_srgb: [f32; 4],
    pub(crate) csm_vp: [[[f32; 4]; 4]; 3],
    pub(crate) csm_splits: [f32; 4],
    pub(crate) cam_forward: [f32; 4],
    pub(crate) directional_shadow: [f32; 4], // strength, depth bias, normal bias (m), authored range (m)
    pub(crate) reflection_probe: [f32; 4], // center XYZ, radius in meters
    pub(crate) environment_mip_counts: [u32; 2], // global HDR, local probe
    pub(crate) surface_time: f32,
    pub(crate) emissive_scale: f32,
    // Append after the prefix shared with the post-processing shaders.
    pub(crate) extra_reflection_probes: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES - 1],
    pub(crate) dof_params: [f32; 4], // focus_distance, aperture(f-stop), max_blur_px, enabled
    pub(crate) prev_view_proj: [[f32; 4]; 4],
    pub(crate) motion_blur_params: [f32; 4], // intensity, sample_count, enabled, max_uv_step
    pub(crate) light_layer_masks: [u32; 4], // x = directional light's target layers
    pub(crate) color_grading_params: [f32; 4], // temperature, tint, contrast, saturation
    pub(crate) color_grading_lift: [f32; 4], // lift.r, lift.g, lift.b, enabled
    pub(crate) color_grading_gamma: [f32; 4], // gamma.r, gamma.g, gamma.b, 0.0
    pub(crate) color_grading_gain: [f32; 4], // gain.r, gain.g, gain.b, 0.0
    pub(crate) vignette_params: [f32; 4], // intensity, smoothness, roundness, enabled
    pub(crate) vignette_color: [f32; 4], // r, g, b, aspect
    pub(crate) reflection_probe_boxes_min: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES], // xyz=box_min, w=box_projection
    pub(crate) reflection_probe_boxes_max: [[f32; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES], // xyz=box_max, w=blend_distance
    pub(crate) sky_params: [f32; 4],  // enabled(0/1), rayleigh_strength, mie_strength, mie_anisotropy
    pub(crate) sky_zenith: [f32; 4],  // r, g, b, sun_disc_cos
    pub(crate) sky_horizon: [f32; 4], // r, g, b, sun_disc_intensity
    pub(crate) sky_ground: [f32; 4],  // r, g, b, sky_exposure
    pub(crate) wind_params: [f32; 4], // dir_x, dir_z, speed, gust_strength
    pub(crate) wind_extra: [f32; 4],  // turbulence, 0, 0, 0
    pub(crate) cluster_params_0: [f32; 4], // inv_screen_w, inv_screen_h, log_z_scale, log_z_bias
    pub(crate) cluster_params_1: [u32; 4], // grid_x, grid_y, grid_z, enabled(0/1)
    pub(crate) unjittered_view_proj: [[f32; 4]; 4],
    pub(crate) taa_jitter_params: [f32; 4], // curr_jx, curr_jy, prev_jx, prev_jy
    pub(crate) taa_params: [f32; 4],        // history_weight, sharpen_strength, enabled, history_valid
    pub(crate) ssr_params_0: [f32; 4],      // enabled, intensity, max_distance, max_roughness
    pub(crate) ssr_params_1: [f32; 4],      // thickness, max_steps, internal_w, internal_h
    pub(crate) vol_fog_params_0: [f32; 4],  // enabled, density, anisotropy, height_falloff
    pub(crate) vol_fog_params_1: [f32; 4],  // base_height, max_distance, step_count, shadow_strength
    pub(crate) vol_fog_scatter: [f32; 4],   // scatter_rgb, ambient_intensity
}

const _: () = {
    assert!(std::mem::offset_of!(FrameGlobals, dof_params) == 3744);
    assert!(std::mem::offset_of!(FrameGlobals, prev_view_proj) == 3760);
    assert!(std::mem::offset_of!(FrameGlobals, motion_blur_params) == 3824);
    assert!(std::mem::offset_of!(FrameGlobals, light_layer_masks) == 3840);
    assert!(std::mem::offset_of!(FrameGlobals, color_grading_params) == 3856);
    assert!(std::mem::offset_of!(FrameGlobals, color_grading_lift) == 3872);
    assert!(std::mem::offset_of!(FrameGlobals, color_grading_gamma) == 3888);
    assert!(std::mem::offset_of!(FrameGlobals, color_grading_gain) == 3904);
    assert!(std::mem::offset_of!(FrameGlobals, vignette_params) == 3920);
    assert!(std::mem::offset_of!(FrameGlobals, vignette_color) == 3936);
    assert!(std::mem::offset_of!(FrameGlobals, reflection_probe_boxes_min) == 3952);
    assert!(std::mem::offset_of!(FrameGlobals, reflection_probe_boxes_max) == 4016);
    assert!(std::mem::offset_of!(FrameGlobals, sky_params) == 4080);
    assert!(std::mem::offset_of!(FrameGlobals, sky_zenith) == 4096);
    assert!(std::mem::offset_of!(FrameGlobals, sky_horizon) == 4112);
    assert!(std::mem::offset_of!(FrameGlobals, sky_ground) == 4128);
    assert!(std::mem::offset_of!(FrameGlobals, wind_params) == 4144);
    assert!(std::mem::offset_of!(FrameGlobals, wind_extra) == 4160);
    assert!(std::mem::offset_of!(FrameGlobals, cluster_params_0) == 4176);
    assert!(std::mem::offset_of!(FrameGlobals, cluster_params_1) == 4192);
    assert!(std::mem::offset_of!(FrameGlobals, unjittered_view_proj) == 4208);
    assert!(std::mem::offset_of!(FrameGlobals, taa_jitter_params) == 4272);
    assert!(std::mem::offset_of!(FrameGlobals, taa_params) == 4288);
    assert!(std::mem::offset_of!(FrameGlobals, ssr_params_0) == 4304);
    assert!(std::mem::offset_of!(FrameGlobals, ssr_params_1) == 4320);
    assert!(std::mem::offset_of!(FrameGlobals, vol_fog_params_0) == 4336);
    assert!(std::mem::offset_of!(FrameGlobals, vol_fog_params_1) == 4352);
    assert!(std::mem::offset_of!(FrameGlobals, vol_fog_scatter) == 4368);
    assert!(std::mem::size_of::<FrameGlobals>() == 4384);
    assert!(std::mem::size_of::<FrameGlobals>() % 16 == 0);
};

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuLocalLight {
    pub(crate) pos_range: [f32; 4],
    pub(crate) color_intensity: [f32; 4],
    pub(crate) dir_scale: [f32; 4], // spot direction and cone scale, or point shadow weight in x with zero scale
    pub(crate) offset_shadow: [f32; 4], // angle offset, shadow slot, spot depth bias or point bias scale, point-light projection B coefficient or spot outer cosine
    pub(crate) layers: [u32; 4], // x = target layer mask
}

const _: () = assert!(std::mem::size_of::<GpuLocalLight>() == 80);

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuDrawObject {
    pub(crate) model: [[f32; 4]; 4],
    pub(crate) base_color: [f32; 4],
    pub(crate) mr_model: [f32; 4],
    pub(crate) emissive: [f32; 4],
    pub(crate) uv_st: [f32; 4],
    pub(crate) flags: [f32; 4],
    pub(crate) tex_extra: [f32; 4],
    pub(crate) skin_info: [u32; 4], // z = mesh_base_vertex (0 when local slice bound), w = scene layer bit
    pub(crate) lod_fade: [f32; 4],  // x = cross-fade factor (0=solid, >0=outgoing keep, <0=incoming complement)
    pub(crate) wind_sway: [f32; 4], // x=bend_amp, y=flutter_amp, z=height_pivot_y, w=phase_offset
    pub(crate) clearcoat_aniso: [f32; 4],   // x=clearcoat, y=clearcoat_roughness, z=anisotropy, w=anisotropy_rotation
    pub(crate) subsurface_color: [f32; 4],  // rgb=linear subsurface tint, w=subsurface_strength
    pub(crate) subsurface_params: [f32; 4], // x=wrap, y=thickness, z=clearcoat_normal_tex_layer, w=reserved
    pub(crate) morph_info: [u32; 4],        // x=delta_base, y=vertex_count, z=weight_offset, w=target_count
    pub(crate) lightmap_uv_st: [f32; 4],    // xy=uv2 scale, zw=uv2 offset
    pub(crate) lightmap_params: [f32; 4],   // x=enabled(0/1), y=slice, z=mode(0=IndirectOnly,1=FullBaked), w=intensity
}
const _: () = {
    assert!(std::mem::size_of::<CookedVertex>() == 48);
    assert!(std::mem::size_of::<GpuDrawObject>() == 304);
    assert!(std::mem::offset_of!(GpuDrawObject, skin_info) == 160);
    assert!(std::mem::offset_of!(GpuDrawObject, lod_fade) == 176);
    assert!(std::mem::offset_of!(GpuDrawObject, wind_sway) == 192);
    assert!(std::mem::offset_of!(GpuDrawObject, clearcoat_aniso) == 208);
    assert!(std::mem::offset_of!(GpuDrawObject, subsurface_color) == 224);
    assert!(std::mem::offset_of!(GpuDrawObject, subsurface_params) == 240);
    assert!(std::mem::offset_of!(GpuDrawObject, morph_info) == 256);
    assert!(std::mem::offset_of!(GpuDrawObject, lightmap_uv_st) == 272);
    assert!(std::mem::offset_of!(GpuDrawObject, lightmap_params) == 288);
};

const SHADOW_CORE_WGSL: &str = include_str!("shaders/shadow.wgsl");
const SKIN_PALETTE_WGSL: &str = include_str!("shaders/skin_palette.wgsl");
const MORPH_TARGETS_WGSL: &str = include_str!("shaders/morph_targets.wgsl");
const PBR_FORWARD_CORE_WGSL: &str = include_str!("shaders/pbr_forward.wgsl");
const PBR_ADVANCED_BRDF_WGSL: &str = include_str!("shaders/pbr_advanced_brdf.wgsl");
const PBR_REFLECTION_PROBES_WGSL: &str = include_str!("shaders/pbr_reflection_probes.wgsl");
const PBR_ALPHA_COVERAGE_WGSL: &str = include_str!("shaders/pbr_alpha_coverage.wgsl");
const PBR_DECAL_RECEIVERS_WGSL: &str = include_str!("shaders/pbr_decal_receivers.wgsl");
const PBR_WBOIT_WGSL: &str = include_str!("shaders/pbr_wboit.wgsl");
const PBR_POINT_SHADOW_COMPARE_WGSL: &str = include_str!("shaders/pbr_point_shadow_compare.wgsl");
#[cfg(not(target_arch = "wasm32"))]
const PBR_POINT_SHADOW_GATHER_WGSL: &str = include_str!("shaders/pbr_point_shadow_gather.wgsl");
const POST_BLOOM_SSAO_WGSL: &str = include_str!("shaders/post_bloom_ssao.wgsl");
const TONEMAP_AGX_WGSL: &str = include_str!("shaders/tonemap_agx.wgsl");

pub(crate) fn shadow_wgsl() -> String {
    [SHADOW_CORE_WGSL, SKIN_PALETTE_WGSL, MORPH_TARGETS_WGSL].join("\n")
}

pub(crate) fn pbr_forward_wgsl(backend: wgpu::Backend) -> String {
    compose_forward(backend, "fn me_surface_graph(uv: vec2<f32>, obj: GpuDrawObject, normal_dot_view: f32) -> SurfaceChannels { return tint_channels(vec3<f32>(1.0)); }")
}

#[cfg(feature = "surface-shader")]
pub(crate) fn pbr_forward_with_surface(backend: wgpu::Backend, program: &me_asset::surface_shader::Program, preview: bool) -> String {
    let hook = match program.graph() {
        Some(graph) => crate::surface_graph::forward_hook(graph, preview),
        None => format!("{}\nfn me_surface_graph(uv: vec2<f32>, obj: GpuDrawObject, normal_dot_view: f32) -> SurfaceChannels {{ return tint_channels(me_surface_tint(uv).rgb); }}\n", program.hook()),
    };
    compose_forward(backend, &hook)
}

fn compose_forward(backend: wgpu::Backend, surface: &str) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    let tail = match backend {
        wgpu::Backend::Vulkan | wgpu::Backend::Metal | wgpu::Backend::Dx12 => PBR_POINT_SHADOW_GATHER_WGSL,
        _ => PBR_POINT_SHADOW_COMPARE_WGSL,
    };
    #[cfg(target_arch = "wasm32")]
    let tail = {
        let _ = backend;
        PBR_POINT_SHADOW_COMPARE_WGSL
    };
    let receivers = if backend == wgpu::Backend::Gl { "" } else { PBR_DECAL_RECEIVERS_WGSL };
    let wboit = if backend == wgpu::Backend::Gl { "" } else { PBR_WBOIT_WGSL };
    [PBR_FORWARD_CORE_WGSL, PBR_ADVANCED_BRDF_WGSL, PBR_REFLECTION_PROBES_WGSL, SKIN_PALETTE_WGSL, MORPH_TARGETS_WGSL, tail, surface, PBR_ALPHA_COVERAGE_WGSL, receivers, wboit].join("\n")
}

#[cfg(test)]
mod tests {
    use super::{pbr_forward_wgsl, wgpu};
    use wgpu::naga::{Block, Module, ShaderStage, Statement, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    fn can_discard(module: &Module, block: &Block) -> bool {
        block.iter().any(|stmt| match stmt {
            Statement::Kill => true,
            Statement::Block(block) => can_discard(module, block),
            Statement::If { accept, reject, .. } => can_discard(module, accept) || can_discard(module, reject),
            Statement::Switch { cases, .. } => cases.iter().any(|case| can_discard(module, &case.body)),
            Statement::Loop { body, continuing, .. } => can_discard(module, body) || can_discard(module, continuing),
            Statement::Call { function, .. } => can_discard(module, &module.functions[*function].body),
            _ => false,
        })
    }

    #[cfg(feature = "surface-shader")]
    #[test]
    fn custom_surface_hook_validates_for_both_forward_backends() {
        use me_asset::surface_shader::graph::{Graph, compile_graph};
        let program = me_asset::surface_shader::Program::compile(
            "const RED = 0.7; @fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> { return vec4<f32>(RED, uv.x, 0.0, 0.0); }",
        ).unwrap();
        for program in [program, compile_graph(&Graph::default()).unwrap().program] {
            for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
                let source = super::pbr_forward_with_surface(backend, &program, false);
                let module = wgsl::parse_str(&source).unwrap_or_else(|error| panic!("{backend:?}: {}", error.emit_to_string(&source)));
                Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
                    .unwrap_or_else(|error| panic!("{backend:?}: {}", error.emit_to_string(&source)));
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pbr_forward_translates_to_gles() {
        use wgpu::naga::back::{glsl, pipeline_constants::process_overrides};

        let module = wgsl::parse_str(&pbr_forward_wgsl(wgpu::Backend::Gl)).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap();
        let options = glsl::Options { version: glsl::Version::Embedded { version: 310, is_webgl: false }, ..Default::default() };
        for entry in ["fs_main", "fs_opaque_msaa", "fs_main_a2c"] {
            let (module, info) = process_overrides(&module, &info, Some((ShaderStage::Fragment, entry)), &Default::default()).unwrap();
            let pipeline = glsl::PipelineOptions { shader_stage: ShaderStage::Fragment, entry_point: entry.into(), multiview: None };
            glsl::Writer::new(String::new(), &module, &info, &options, &pipeline, Default::default()).unwrap()
                .write().unwrap_or_else(|error| panic!("{entry}: {error}"));
        }
    }

    #[test]
    fn directional_pcf_uses_one_static_sample_per_disk_ring() {
        use wgpu::naga::{Expression, Literal};

        let module = wgsl::parse_str(&pbr_forward_wgsl(wgpu::Backend::Vulkan)).unwrap();
        let cascade = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some("sample_shadow_cascade")).unwrap().1;
        let mut taps = 0;
        // Each equal-area ring must have one constant offset. Keep the taps outside a dynamically indexed loop.
        for statement in cascade.body.iter() {
            let Statement::Call { function, arguments, .. } = statement else { continue };
            if module.functions[*function].name.as_deref() != Some("sample_directional_pcf_tap") { continue; }
            let Expression::Compose { components, .. } = &cascade.expressions[arguments[2]] else { panic!("expected a constant PCF offset") };
            let radius_squared = components.iter().map(|&h| match cascade.expressions[h] {
                Expression::Literal(Literal::F32(v)) => v * v,
                _ => panic!("expected a literal PCF coordinate"),
            }).sum::<f32>();
            assert_eq!((radius_squared * 16.0) as usize, taps);
            taps += 1;
        }
        assert_eq!(taps, 16);
    }

    #[test]
    fn tonemap_agx_and_frame_globals_shaders_validate() {
        let sources = [
            ("tonemap_agx", super::TONEMAP_AGX_WGSL),
            ("post_bloom_ssao", super::POST_BLOOM_SSAO_WGSL),
            ("post_dof", include_str!("shaders/post_dof.wgsl")),
            ("post_motion_blur", include_str!("shaders/post_motion_blur.wgsl")),
            ("decal_box", include_str!("shaders/decal_box.wgsl")),
            ("water_surface", include_str!("shaders/water_surface.wgsl")),
        ];
        for (name, source) in sources {
            let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
            Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
            let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals"))
                .unwrap_or_else(|| panic!("{name}: missing FrameGlobals struct"));
            let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("{name}: FrameGlobals is not a struct");
            };
            assert!(*span as usize <= std::mem::size_of::<super::FrameGlobals>(), "{name}: FrameGlobals exceeds host buffer");
            let offset_of = |field: &str| {
                members.iter().find(|m| m.name.as_deref() == Some(field))
                    .unwrap_or_else(|| panic!("{name}: missing FrameGlobals.{field}"))
                    .offset as usize
            };
            assert_eq!(offset_of("dof_params"), std::mem::offset_of!(super::FrameGlobals, dof_params), "{name}");
            assert_eq!(offset_of("prev_view_proj"), std::mem::offset_of!(super::FrameGlobals, prev_view_proj), "{name}");
            assert_eq!(offset_of("motion_blur_params"), std::mem::offset_of!(super::FrameGlobals, motion_blur_params), "{name}");
            assert_eq!(offset_of("light_layer_masks"), std::mem::offset_of!(super::FrameGlobals, light_layer_masks), "{name}");
            assert_eq!(offset_of("color_grading_params"), std::mem::offset_of!(super::FrameGlobals, color_grading_params), "{name}");
            assert_eq!(offset_of("color_grading_lift"), std::mem::offset_of!(super::FrameGlobals, color_grading_lift), "{name}");
            assert_eq!(offset_of("color_grading_gamma"), std::mem::offset_of!(super::FrameGlobals, color_grading_gamma), "{name}");
            assert_eq!(offset_of("color_grading_gain"), std::mem::offset_of!(super::FrameGlobals, color_grading_gain), "{name}");
            assert_eq!(offset_of("vignette_params"), std::mem::offset_of!(super::FrameGlobals, vignette_params), "{name}");
            assert_eq!(offset_of("vignette_color"), std::mem::offset_of!(super::FrameGlobals, vignette_color), "{name}");
            if matches!(name, "tonemap_agx" | "water_surface") {
                assert_eq!(*span as usize, std::mem::size_of::<super::FrameGlobals>(), "{name}: FrameGlobals byte size mismatch");
                assert_eq!(offset_of("sky_params"), std::mem::offset_of!(super::FrameGlobals, sky_params), "{name}");
                assert_eq!(offset_of("sky_zenith"), std::mem::offset_of!(super::FrameGlobals, sky_zenith), "{name}");
                assert_eq!(offset_of("sky_horizon"), std::mem::offset_of!(super::FrameGlobals, sky_horizon), "{name}");
                assert_eq!(offset_of("sky_ground"), std::mem::offset_of!(super::FrameGlobals, sky_ground), "{name}");
                assert_eq!(offset_of("wind_params"), std::mem::offset_of!(super::FrameGlobals, wind_params), "{name}");
                assert_eq!(offset_of("wind_extra"), std::mem::offset_of!(super::FrameGlobals, wind_extra), "{name}");
            }
        }
        let fwd_src = pbr_forward_wgsl(wgpu::Backend::Vulkan);
        let fwd_mod = wgsl::parse_str(&fwd_src).unwrap_or_else(|e| panic!("pbr_forward: {}", e.emit_to_string(&fwd_src)));
        let (_, ty) = fwd_mod.types.iter().find(|(_, t)| t.name.as_deref() == Some("FrameGlobals")).unwrap();
        let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("pbr_forward FrameGlobals not struct"); };
        assert_eq!(*span as usize, std::mem::size_of::<super::FrameGlobals>(), "pbr_forward: FrameGlobals byte size mismatch");
        let fwd_offset = |field: &str| {
            members.iter().find(|m| m.name.as_deref() == Some(field))
                .unwrap_or_else(|| panic!("pbr_forward: missing FrameGlobals.{field}"))
                .offset as usize
        };
        assert_eq!(fwd_offset("reflection_probe_boxes_min"), std::mem::offset_of!(super::FrameGlobals, reflection_probe_boxes_min));
        assert_eq!(fwd_offset("reflection_probe_boxes_max"), std::mem::offset_of!(super::FrameGlobals, reflection_probe_boxes_max));
        assert_eq!(fwd_offset("sky_params"), std::mem::offset_of!(super::FrameGlobals, sky_params));
        assert_eq!(fwd_offset("wind_extra"), std::mem::offset_of!(super::FrameGlobals, wind_extra));
        assert!(fwd_mod.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == "fs_wboit"));
        let wboit_comp = include_str!("shaders/wboit_composite.wgsl");
        let comp_mod = wgsl::parse_str(wboit_comp).unwrap_or_else(|e| panic!("wboit_composite: {}", e.emit_to_string(wboit_comp)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&comp_mod)
            .unwrap_or_else(|e| panic!("wboit_composite: {}", e.emit_to_string(wboit_comp)));
        let dof_mod = wgsl::parse_str(include_str!("shaders/post_dof.wgsl")).unwrap();
        assert!(dof_mod.entry_points.iter().any(|e| e.stage == ShaderStage::Fragment && e.name == "fs_dof_coc_dilate"));
    }

    #[test]
    fn decal_receiver_shader_validates_for_single_and_multisampled_depth() {
        let source = include_str!("shaders/decal_box.wgsl");
        let module = wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        for name in ["fs_decal", "fs_decal_msaa"] {
            let fragment = module.entry_points.iter().find(|entry| entry.stage == ShaderStage::Fragment && entry.name == name).unwrap();
            assert!(can_discard(&module, &fragment.function.body));
        }
    }

    #[test]
    fn gpu_draw_object_layout_matches_forward_and_shadow_shaders() {
        for (name, source) in [("pbr_forward", pbr_forward_wgsl(wgpu::Backend::Vulkan)), ("shadow", super::shadow_wgsl())] {
            let module = wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
            let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("GpuDrawObject"))
                .unwrap_or_else(|| panic!("{name}: missing GpuDrawObject"));
            let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("{name}: GpuDrawObject not struct"); };
            assert_eq!(*span as usize, std::mem::size_of::<super::GpuDrawObject>(), "{name}: GpuDrawObject size mismatch");
            let offset = members.iter().find(|m| m.name.as_deref() == Some("lod_fade"))
                .unwrap_or_else(|| panic!("{name}: missing GpuDrawObject.lod_fade")).offset as usize;
            assert_eq!(offset, std::mem::offset_of!(super::GpuDrawObject, lod_fade), "{name}: lod_fade offset mismatch");
            let sway_offset = members.iter().find(|m| m.name.as_deref() == Some("wind_sway"))
                .unwrap_or_else(|| panic!("{name}: missing GpuDrawObject.wind_sway")).offset as usize;
            assert_eq!(sway_offset, std::mem::offset_of!(super::GpuDrawObject, wind_sway), "{name}: wind_sway offset mismatch");
            let morph_offset = members.iter().find(|m| m.name.as_deref() == Some("morph_info"))
                .unwrap_or_else(|| panic!("{name}: missing GpuDrawObject.morph_info")).offset as usize;
            assert_eq!(morph_offset, std::mem::offset_of!(super::GpuDrawObject, morph_info), "{name}: morph_info offset mismatch");
            if name == "shadow" {
                let (_, su) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ShadowPassUniform")).expect("ShadowPassUniform");
                let wgpu::naga::TypeInner::Struct { members, span } = &su.inner else { panic!("ShadowPassUniform not struct"); };
                assert_eq!(*span as usize, std::mem::size_of::<super::ShadowPassUniform>());
                let su_off = |f: &str| members.iter().find(|m| m.name.as_deref() == Some(f)).unwrap().offset as usize;
                assert_eq!(su_off("wind_params"), std::mem::offset_of!(super::ShadowPassUniform, wind_params));
                assert_eq!(su_off("wind_extra"), std::mem::offset_of!(super::ShadowPassUniform, wind_extra));
            }
        }
    }

    #[test]
    fn pbr_fragment_discard_is_unreachable_from_opaque_msaa() {
        for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
            let source = pbr_forward_wgsl(backend);
            let module = wgsl::parse_str(&source).unwrap_or_else(|err| panic!("{backend:?}: {}", err.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
                .unwrap_or_else(|err| panic!("{backend:?}: {}", err.emit_to_string(&source)));
            for (name, expected, receiver) in [
                ("fs_opaque_msaa", false, false), ("fs_main", true, false), ("fs_main_a2c", true, false),
                ("fs_opaque_msaa_receiver", false, true), ("fs_main_receiver", true, true), ("fs_main_a2c_receiver", true, true),
            ] {
                let fragment = module.entry_points.iter().find(|entry| entry.stage == ShaderStage::Fragment && entry.name == name);
                if receiver && backend == wgpu::Backend::Gl {
                    assert!(fragment.is_none(), "GLES must omit {name}");
                    continue;
                }
                let fragment = fragment.unwrap_or_else(|| panic!("{backend:?}: missing fragment entry {name}"));
                assert_eq!(can_discard(&module, &fragment.function.body), expected, "{backend:?}: discard reachability from {name}");
            }
        }
    }
}

fn mesh_vertex_layouts(skinned: bool) -> &'static [Option<wgpu::VertexBufferLayout<'static>>] {
    const MESH_ATTRIBUTES: [wgpu::VertexAttribute; 4] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
    ];
    const SKIN_ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint16x4, offset: 0, shader_location: 4 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 5 },
    ];
    static VERTEX_LAYOUTS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CookedVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &MESH_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: SKIN_VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &SKIN_ATTRIBUTES,
        }),
    ];
    &VERTEX_LAYOUTS[..1 + usize::from(skinned)]
}

fn mesh_vertex_layouts_uv2() -> &'static [Option<wgpu::VertexBufferLayout<'static>>] {
    const MESH_ATTRS: [wgpu::VertexAttribute; 4] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
    ];
    const UV2_ATTRS: [wgpu::VertexAttribute; 1] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 6 },
    ];
    static LAYOUTS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
        Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<CookedVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &MESH_ATTRS }),
        Some(wgpu::VertexBufferLayout { array_stride: UV2_VERTEX_STRIDE, step_mode: wgpu::VertexStepMode::Vertex, attributes: &UV2_ATTRS }),
    ];
    &LAYOUTS
}

const DIRECTIONAL_SHADOW_SLOPE_SCALE: f32 = 1.25;

fn make_shadow_pipeline(gpu: &GpuDevice, label: &'static str, shadow_pl: &wgpu::PipelineLayout, shadow_shader: &wgpu::ShaderModule, cull_mode: Option<wgpu::Face>, skinned: bool, slope_scale: f32) -> DebugPipeline {
    DebugPipeline::new(gpu, label, shadow_pipeline_descriptor(shadow_pl, shadow_shader, cull_mode, skinned, slope_scale))
}

fn shadow_pipeline_descriptor<'a>(shadow_pl: &'a wgpu::PipelineLayout, shadow_shader: &'a wgpu::ShaderModule, cull_mode: Option<wgpu::Face>, skinned: bool, slope_scale: f32) -> wgpu::RenderPipelineDescriptor<'a> {
    wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(shadow_pl),
        vertex: wgpu::VertexState {
            module: shadow_shader,
            entry_point: Some(if skinned { "vs_shadow_skinned" } else { "vs_shadow" }),
            compilation_options: Default::default(),
            buffers: mesh_vertex_layouts(skinned),
        },
        primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState { constant: 1, slope_scale, clamp: 0.0 },
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shadow_shader,
            entry_point: Some("fs_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: None,
    }
}

fn make_fullscreen_pipeline(gpu: &GpuDevice, label: &'static str, layout: &wgpu::PipelineLayout, shader: &wgpu::ShaderModule, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> DebugPipeline {
    DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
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
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

const CAPTURE_RESOLVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub(crate) struct SharedPipelines {
    shadow_pipelines: [[std::sync::OnceLock<DebugPipeline>; 2]; 2],
    shadow_clear_pipeline: std::sync::OnceLock<wgpu::RenderPipeline>,
    point_shadow_pipelines: [[std::sync::OnceLock<DebugPipeline>; 2]; 2],
    shadow_pl: wgpu::PipelineLayout,
    shadow_shader: wgpu::ShaderModule,
    directional_shadow_depth_pipeline: std::sync::OnceLock<DebugPipeline>,
    pub(crate) forward: ForwardPipelines,
    overdraw_pipelines: std::sync::OnceLock<[[DebugPipeline; 2]; 2]>,
    depth_resolve: std::sync::OnceLock<DepthResolve>,
    dof_pipelines: std::sync::OnceLock<crate::passes::DofPipelines>,
    motion_blur_pipelines: std::sync::OnceLock<crate::passes::MotionBlurPipelines>,
    taa_pipelines: std::sync::OnceLock<crate::passes::TaaPipelines>,
    ssr_pipelines: std::sync::OnceLock<crate::passes::SsrPipelines>,
    volumetric_fog_pipelines: std::sync::OnceLock<crate::passes::VolumetricFogPipelines>,
    decal_pipelines: [std::sync::OnceLock<crate::passes::DecalPipelines>; 2],
    water_pipelines: std::sync::OnceLock<crate::passes::WaterPipelines>,
    wboit_pipelines: std::sync::OnceLock<crate::passes::WboitPipelines>,
    terrain_pipelines: std::sync::OnceLock<crate::passes::TerrainPipelines>,
    dynamic_mesh_pipelines: std::sync::OnceLock<crate::dynamic_mesh::DynamicMeshPipelines>,
    pub(crate) ssao_pipeline: DebugPipeline,
    pub(crate) ssao_blur_pipeline: DebugPipeline,
    pub(crate) bloom_prefilter_pipeline: DebugPipeline,
    pub(crate) bloom_down_pipeline: DebugPipeline,
    pub(crate) bloom_up_pipeline: DebugPipeline,
    pub(crate) tonemap_pipeline: DebugPipeline,
    resolve_pipeline: DebugPipeline,
    resolve_capture_pipeline: Option<std::sync::OnceLock<DebugPipeline>>,
    post_pl: wgpu::PipelineLayout,
    post_shader: wgpu::ShaderModule,
    pub(crate) shadow_bgl: wgpu::BindGroupLayout,
    pub(crate) pbr_bgl: wgpu::BindGroupLayout,
    pub(crate) post_tex_bgl: wgpu::BindGroupLayout,
    pub(crate) bloom_prefilter_bgl: wgpu::BindGroupLayout,
    pub(crate) ssao_bgl: wgpu::BindGroupLayout,
    pub(crate) tonemap_bgl: wgpu::BindGroupLayout,
    pub(crate) shadow_sampler: wgpu::Sampler,
    pub(crate) linear_sampler: wgpu::Sampler,
    pub(crate) ssao_sampler: wgpu::Sampler,
    pub(crate) env_sampler: wgpu::Sampler,
    pub(crate) globals_buf: wgpu::Buffer,
    pub(crate) objects_buf: wgpu::Buffer,
    pub(crate) lights_buf: wgpu::Buffer,
    pub(crate) clustered_lights: crate::clustered_lights::ClusteredLightBuffers,
    pub(crate) dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES],
    pub(crate) local_shadow_vp_bufs: [[wgpu::Buffer; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(crate) _local_shadow_tex: wgpu::Texture,
    pub(crate) local_shadow_array_view: wgpu::TextureView,
    pub(crate) local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS],
}

impl SharedPipelines {
    pub(crate) fn shadow_clear_pipeline(&self, gpu: &GpuDevice) -> &wgpu::RenderPipeline {
        self.shadow_clear_pipeline.get_or_init(|| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-shadow-clear-pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &self.shadow_shader,
                entry_point: Some("vs_shadow_clear"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        }))
    }

    pub(crate) fn shadow_pipeline(&self, gpu: &GpuDevice, two_sided: bool, skinned: bool) -> &DebugPipeline {
        const LABELS: [[&str; 2]; 2] = [
            ["me-render-shadow-pipe", "me-render-shadow-skinned-pipe"],
            ["me-render-shadow-2s-pipe", "me-render-shadow-skinned-2s-pipe"],
        ];
        let (side, skin) = (usize::from(two_sided), usize::from(skinned));
        self.shadow_pipelines[side][skin].get_or_init(|| {
            make_shadow_pipeline(gpu, LABELS[side][skin], &self.shadow_pl, &self.shadow_shader, (!two_sided).then_some(wgpu::Face::Back), skinned, DIRECTIONAL_SHADOW_SLOPE_SCALE)
        })
    }

    pub(crate) fn point_shadow_pipeline(&self, gpu: &GpuDevice, two_sided: bool, skinned: bool) -> &DebugPipeline {
        const LABELS: [[&str; 2]; 2] = [
            ["me-render-point-shadow-pipe", "me-render-point-shadow-skinned-pipe"],
            ["me-render-point-shadow-2s-pipe", "me-render-point-shadow-skinned-2s-pipe"],
        ];
        let (side, skin) = (usize::from(two_sided), usize::from(skinned));
        self.point_shadow_pipelines[side][skin].get_or_init(|| {
            make_shadow_pipeline(gpu, LABELS[side][skin], &self.shadow_pl, &self.shadow_shader, (!two_sided).then_some(wgpu::Face::Back), skinned, 0.0)
        })
    }

    pub(crate) fn directional_shadow_depth_pipeline(&self, gpu: &GpuDevice) -> &DebugPipeline {
        self.directional_shadow_depth_pipeline.get_or_init(|| {
            let mut descriptor = shadow_pipeline_descriptor(&self.shadow_pl, &self.shadow_shader, Some(wgpu::Face::Back), false, DIRECTIONAL_SHADOW_SLOPE_SCALE);
            descriptor.fragment = None;
            DebugPipeline::new(gpu, "me-render-shadow-depth-only-pipe", descriptor)
        })
    }

    #[cfg(test)]
    pub(crate) fn directional_shadow_depth_pipeline_initialized(&self) -> bool {
        self.directional_shadow_depth_pipeline.get().is_some()
    }

    pub(crate) fn depth_resolve(&self, gpu: &GpuDevice) -> &DepthResolve {
        self.depth_resolve.get_or_init(|| DepthResolve::new(gpu))
    }

    pub(crate) fn dof(&self, gpu: &GpuDevice) -> &crate::passes::DofPipelines {
        self.dof_pipelines.get_or_init(|| crate::passes::DofPipelines::new(gpu))
    }

    pub(crate) fn motion_blur(&self, gpu: &GpuDevice) -> &crate::passes::MotionBlurPipelines {
        self.motion_blur_pipelines.get_or_init(|| crate::passes::MotionBlurPipelines::new(gpu))
    }

    pub(crate) fn taa(&self, gpu: &GpuDevice) -> &crate::passes::TaaPipelines {
        self.taa_pipelines.get_or_init(|| crate::passes::TaaPipelines::new(gpu))
    }

    pub(crate) fn ssr(&self, gpu: &GpuDevice) -> &crate::passes::SsrPipelines {
        self.ssr_pipelines.get_or_init(|| crate::passes::SsrPipelines::new(gpu))
    }

    pub(crate) fn volumetric_fog(&self, gpu: &GpuDevice) -> &crate::passes::VolumetricFogPipelines {
        self.volumetric_fog_pipelines.get_or_init(|| crate::passes::VolumetricFogPipelines::new(gpu))
    }

    pub(crate) fn decals(&self, gpu: &GpuDevice, msaa: bool) -> &crate::passes::DecalPipelines {
        self.decal_pipelines[usize::from(msaa)].get_or_init(|| crate::passes::DecalPipelines::new(gpu, msaa))
    }

    pub(crate) fn water(&self, gpu: &GpuDevice) -> &crate::passes::WaterPipelines {
        self.water_pipelines.get_or_init(|| crate::passes::WaterPipelines::new(gpu))
    }

    pub(crate) fn wboit(&self, gpu: &GpuDevice) -> &crate::passes::WboitPipelines {
        self.wboit_pipelines.get_or_init(|| crate::passes::WboitPipelines::new(gpu))
    }

    pub(crate) fn terrain(&self, gpu: &GpuDevice) -> &crate::passes::TerrainPipelines {
        self.terrain_pipelines.get_or_init(|| crate::passes::TerrainPipelines::new(gpu))
    }

    pub(crate) fn terrain_if_init(&self) -> Option<&crate::passes::TerrainPipelines> {
        self.terrain_pipelines.get()
    }

    pub(crate) fn dynamic_meshes(&self) -> &crate::dynamic_mesh::DynamicMeshPipelines {
        self.dynamic_mesh_pipelines.get_or_init(crate::dynamic_mesh::DynamicMeshPipelines::new)
    }

    pub(crate) fn dynamic_meshes_if_init(&self) -> Option<&crate::dynamic_mesh::DynamicMeshPipelines> {
        self.dynamic_mesh_pipelines.get()
    }

    pub(crate) fn overdraw_pipelines(&self, gpu: &GpuDevice) -> &[[DebugPipeline; 2]; 2] {
        self.overdraw_pipelines.get_or_init(|| {
            let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("me-render-overdraw"),
                source: wgpu::ShaderSource::Wgsl(pbr_forward_wgsl(gpu.caps.backend).into()),
            });
            let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("me-render-overdraw-pl"),
                bind_group_layouts: &[Some(&self.pbr_bgl)],
                immediate_size: 0,
            });
            std::array::from_fn(|double_sided| std::array::from_fn(|skinned| {
                DebugPipeline::new(gpu, "me-render-overdraw-pipe", wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(if skinned == 1 { "vs_main_skinned" } else { "vs_main" }),
                        compilation_options: Default::default(),
                        buffers: mesh_vertex_layouts(skinned == 1),
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: (double_sided == 0).then_some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::Always),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_overdraw"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: Some(wgpu::BlendState {
                                color: wgpu::BlendComponent {
                                    src_factor: wgpu::BlendFactor::One,
                                    dst_factor: wgpu::BlendFactor::One,
                                    operation: wgpu::BlendOperation::Add,
                                },
                                alpha: wgpu::BlendComponent::REPLACE,
                            }),
                            write_mask: wgpu::ColorWrites::RED,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            }))
        })
    }

    pub(crate) fn resolve_pipeline(&self, gpu: &GpuDevice, output_format: wgpu::TextureFormat) -> &DebugPipeline {
        if output_format == CAPTURE_RESOLVE_FORMAT && let Some(pipeline) = &self.resolve_capture_pipeline {
            return pipeline.get_or_init(|| make_fullscreen_pipeline(gpu, "me-render-resolve-cas-fxaa", &self.post_pl, &self.post_shader, "fs_cas_fxaa", CAPTURE_RESOLVE_FORMAT, None));
        }
        &self.resolve_pipeline
    }

    pub(crate) fn new(
        gpu: &GpuDevice,
        output_format: wgpu::TextureFormat,
        env_sampler: wgpu::Sampler,
    ) -> Self {
        let local_sh_size = if gpu.caps.is_software { LOCAL_SHADOW_SIZE_SW } else { LOCAL_SHADOW_SIZE_HW };
        Self::with_local_shadow_size(gpu, output_format, env_sampler, local_sh_size)
    }

    #[cfg(feature = "surface-shader")]
    pub(crate) fn for_surface_preview(gpu: &GpuDevice, output_format: wgpu::TextureFormat, env_sampler: wgpu::Sampler) -> Self {
        // Forward shading still binds a depth array when the preview disables shadows.
        let mut shared = Self::with_local_shadow_size(gpu, output_format, env_sampler, 1);
        shared.forward.preview = true;
        shared
    }

    fn with_local_shadow_size(gpu: &GpuDevice, output_format: wgpu::TextureFormat, env_sampler: wgpu::Sampler, local_sh_size: u32) -> Self {
        let shadow_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-shadow"),
            source: wgpu::ShaderSource::Wgsl(shadow_wgsl().into()),
        });
        let post_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-bloom-ssao"),
            source: wgpu::ShaderSource::Wgsl(POST_BLOOM_SSAO_WGSL.into()),
        });
        let tm_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-agx"),
            source: wgpu::ShaderSource::Wgsl(TONEMAP_AGX_WGSL.into()),
        });

        let globals_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-globals"),
            size: std::mem::size_of::<FrameGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let objects_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-objects"),
            size: (MAX_DRAWS * std::mem::size_of::<GpuDrawObject>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lights_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-lights"),
            size: (MAX_LIGHTS * std::mem::size_of::<GpuLocalLight>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clustered_lights = crate::clustered_lights::ClusteredLightBuffers::new(gpu);
        let make_vp_buf = |label: &str| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<ShadowPassUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES] =
            std::array::from_fn(|i| make_vp_buf(&format!("me-render-dir-shadow-vp{i}")));
        let local_shadow_vp_bufs = std::array::from_fn(|slot| {
            std::array::from_fn(|face| make_vp_buf(&format!("me-render-local-shadow-vp{slot}-{face}")))
        });
        let local_shadow_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-local-shadow-array"),
            size: wgpu::Extent3d {
                width: local_sh_size,
                height: local_sh_size,
                depth_or_array_layers: MAX_LOCAL_SHADOWS as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let local_shadow_array_view = local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let make_layer_view = |layer: u32| {
            local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS] =
            std::array::from_fn(|i| make_layer_view(i as u32));

        let depth_compare = gpu.caps.backend == wgpu::Backend::Gl;
        let (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl) = create_aux_bind_group_layouts(gpu, depth_compare);
        let bloom_prefilter_bgl = create_bloom_prefilter_bind_group_layout(gpu);
        let pbr_bgl = create_pbr_bind_group_layout(gpu);

        let shadow_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-shadow-pl"),
            bind_group_layouts: &[Some(&shadow_bgl)],
            immediate_size: 0,
        });
        let forward = ForwardPipelines::new(gpu, &pbr_bgl);
        let post_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-post-pl"),
            bind_group_layouts: &[Some(&post_tex_bgl)],
            immediate_size: 0,
        });
        let bloom_prefilter_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-bloom-pre-pl"),
            bind_group_layouts: &[Some(&bloom_prefilter_bgl)],
            immediate_size: 0,
        });
        let ssao_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssao-pl"),
            bind_group_layouts: &[Some(&ssao_bgl)],
            immediate_size: 0,
        });
        let make_fullscreen_pipe = |label, layout, entry, format, blend| make_fullscreen_pipeline(gpu, label, layout, &post_shader, entry, format, blend);
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let ssao_entry = if depth_compare { "fs_depth_coverage" } else { "fs_ssao" };
        let ssao_pipeline = make_fullscreen_pipe("me-render-ssao-pipe", &ssao_pl, ssao_entry, wgpu::TextureFormat::Rgba16Float, None);
        let ssao_blur_pipeline = make_fullscreen_pipe("me-render-ssao-blur-pipe", &post_pl, "fs_ssao_blur", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_prefilter_pipeline = make_fullscreen_pipe("me-render-bloom-pre", &bloom_prefilter_pl, "fs_bloom_prefilter", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_down_pipeline = make_fullscreen_pipe("me-render-bloom-down", &post_pl, "fs_bloom_down", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_up_pipeline = make_fullscreen_pipe("me-render-bloom-up", &post_pl, "fs_bloom_up", wgpu::TextureFormat::Rgba16Float, Some(additive_blend));
        let resolve_pipeline = make_fullscreen_pipe("me-render-resolve-cas-fxaa", &post_pl, "fs_cas_fxaa", output_format, None);
        let resolve_capture_pipeline = (output_format != CAPTURE_RESOLVE_FORMAT).then(std::sync::OnceLock::new);

        let tm_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-tm-pl"),
            bind_group_layouts: &[Some(&tonemap_bgl)],
            immediate_size: 0,
        });
        let tonemap_pipeline = DebugPipeline::new(gpu, "me-render-tm-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&tm_pl),
            vertex: wgpu::VertexState {
                module: &tm_shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &tm_shader,
                entry_point: Some("fs_tonemap"),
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

        let shadow_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-shadow-sampler"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let linear_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let ssao_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-ssao-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            compare: depth_compare.then_some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        Self {
            shadow_pipelines: Default::default(),
            shadow_clear_pipeline: std::sync::OnceLock::new(),
            point_shadow_pipelines: Default::default(), shadow_pl, shadow_shader,
            forward, ssao_pipeline, ssao_blur_pipeline,
            directional_shadow_depth_pipeline: std::sync::OnceLock::new(),
            overdraw_pipelines: std::sync::OnceLock::new(),
            depth_resolve: std::sync::OnceLock::new(),
            dof_pipelines: std::sync::OnceLock::new(),
            motion_blur_pipelines: std::sync::OnceLock::new(),
            taa_pipelines: std::sync::OnceLock::new(),
            ssr_pipelines: std::sync::OnceLock::new(),
            volumetric_fog_pipelines: std::sync::OnceLock::new(),
            decal_pipelines: Default::default(),
            water_pipelines: std::sync::OnceLock::new(),
            wboit_pipelines: std::sync::OnceLock::new(),
            terrain_pipelines: std::sync::OnceLock::new(),
            dynamic_mesh_pipelines: std::sync::OnceLock::new(),
            bloom_prefilter_pipeline, bloom_down_pipeline, bloom_up_pipeline,
            tonemap_pipeline, resolve_pipeline, resolve_capture_pipeline, post_pl, post_shader,
            shadow_bgl, pbr_bgl, post_tex_bgl, bloom_prefilter_bgl, ssao_bgl, tonemap_bgl,
            shadow_sampler, linear_sampler, ssao_sampler, env_sampler,
            globals_buf, objects_buf, lights_buf, clustered_lights,
            dir_shadow_vp_bufs, local_shadow_vp_bufs,
            _local_shadow_tex: local_shadow_tex,
            local_shadow_array_view, local_shadow_layer_views,
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod variant_tests;
