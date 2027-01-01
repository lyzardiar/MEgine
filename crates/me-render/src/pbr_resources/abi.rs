use me_base::CookedVertex;
use me_gpu::wgpu;
use bytemuck::{Pod, Zeroable};

pub(crate) const MAX_LIGHTS: usize = 1024;
pub(crate) const MAX_DRAWS: usize = 16_384;
pub(crate) const MAX_LOCAL_SHADOWS: usize = 8;
pub(crate) const LOCAL_SHADOW_FACES: usize = 6;
pub(crate) type LocalShadowMatrices = [[Option<me_base::Mat4>; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
pub(crate) const MAX_CSM_CASCADES: usize = 4;
pub(crate) const SHADOW_SIZE_SW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_HW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_SW: u32 = 512;

macro_rules! assert_offsets {
    ($ty:ty => $($field:ident: $off:expr),* $(,)?) => {
        $(assert!(std::mem::offset_of!($ty, $field) == $off);)*
    };
}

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
    assert_offsets!(FrameGlobals =>
        dof_params: 3744, prev_view_proj: 3760, motion_blur_params: 3824, light_layer_masks: 3840,
        color_grading_params: 3856, color_grading_lift: 3872, color_grading_gamma: 3888, color_grading_gain: 3904,
        vignette_params: 3920, vignette_color: 3936, reflection_probe_boxes_min: 3952, reflection_probe_boxes_max: 4016,
        sky_params: 4080, sky_zenith: 4096, sky_horizon: 4112, sky_ground: 4128,
        wind_params: 4144, wind_extra: 4160, cluster_params_0: 4176, cluster_params_1: 4192,
        unjittered_view_proj: 4208, taa_jitter_params: 4272, taa_params: 4288,
        ssr_params_0: 4304, ssr_params_1: 4320, vol_fog_params_0: 4336, vol_fog_params_1: 4352, vol_fog_scatter: 4368,
    );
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
    pub(crate) custom_params: [[f32; 4]; 4],
}

const _: () = {
    assert!(std::mem::size_of::<CookedVertex>() == 48);
    assert!(std::mem::size_of::<GpuDrawObject>() == 368);
    assert_offsets!(GpuDrawObject =>
        skin_info: 160, lod_fade: 176, wind_sway: 192, clearcoat_aniso: 208,
        subsurface_color: 224, subsurface_params: 240, morph_info: 256,
        lightmap_uv_st: 272, lightmap_params: 288, custom_params: 304,
    );
};

const COMMON_GLOBALS_WGSL: &str = include_str!("../shaders/common_globals.wgsl");
const SHADOW_CORE_WGSL: &str = include_str!("../shaders/shadow.wgsl");
const SKIN_PALETTE_WGSL: &str = include_str!("../shaders/skin_palette.wgsl");
const MORPH_TARGETS_WGSL: &str = include_str!("../shaders/morph_targets.wgsl");
const PBR_FORWARD_CORE_WGSL: &str = include_str!("../shaders/pbr_forward.wgsl");
const PBR_ADVANCED_BRDF_WGSL: &str = include_str!("../shaders/pbr_advanced_brdf.wgsl");
const PBR_REFLECTION_PROBES_WGSL: &str = include_str!("../shaders/pbr_reflection_probes.wgsl");
const PBR_ALPHA_COVERAGE_WGSL: &str = include_str!("../shaders/pbr_alpha_coverage.wgsl");
const PBR_DECAL_RECEIVERS_WGSL: &str = include_str!("../shaders/pbr_decal_receivers.wgsl");
const PBR_WBOIT_WGSL: &str = include_str!("../shaders/pbr_wboit.wgsl");
const PBR_POINT_SHADOW_COMPARE_WGSL: &str = include_str!("../shaders/pbr_point_shadow_compare.wgsl");
#[cfg(not(target_arch = "wasm32"))]
const PBR_POINT_SHADOW_GATHER_WGSL: &str = include_str!("../shaders/pbr_point_shadow_gather.wgsl");
pub(super) const POST_BLOOM_SSAO_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/post_bloom_ssao.wgsl"),
);
pub(super) const TONEMAP_AGX_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/common_fullscreen.wgsl"),
    "\n",
    include_str!("../shaders/tonemap_agx.wgsl"),
);

pub(crate) fn shadow_wgsl() -> String {
    [SHADOW_CORE_WGSL, SKIN_PALETTE_WGSL, MORPH_TARGETS_WGSL].join("\n")
}

pub(crate) fn pbr_forward_wgsl(backend: wgpu::Backend) -> String {
    compose_forward(
        backend,
        "fn me_surface_vertex_offset(local_pos: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>, me_obj: GpuDrawObject) -> vec3<f32> { return vec3<f32>(0.0); }\nfn me_surface_graph(uv: vec2<f32>, obj: GpuDrawObject, normal_dot_view: f32, world_pos: vec3<f32>, world_normal: vec3<f32>, view_dir: vec3<f32>, screen_pos: vec2<f32>, front_facing: bool) -> SurfaceChannels { return tint_channels(vec3<f32>(1.0)); }",
    )
}

#[cfg(feature = "surface-shader")]
pub(crate) fn pbr_forward_with_surface(backend: wgpu::Backend, program: &me_asset::surface_shader::Program, preview: bool) -> String {
    let hook = match program.graph() {
        Some(graph) => crate::surface_graph::forward_hook(graph, preview),
        None => format!(
            "{}\nfn me_surface_vertex_offset(local_pos: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>, me_obj: GpuDrawObject) -> vec3<f32> {{ return vec3<f32>(0.0); }}\nfn me_surface_graph(uv: vec2<f32>, obj: GpuDrawObject, normal_dot_view: f32, world_pos: vec3<f32>, world_normal: vec3<f32>, view_dir: vec3<f32>, screen_pos: vec2<f32>, front_facing: bool) -> SurfaceChannels {{ return tint_channels(me_surface_tint(uv).rgb); }}\n",
            program.hook()
        ),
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
    [COMMON_GLOBALS_WGSL, PBR_FORWARD_CORE_WGSL, PBR_ADVANCED_BRDF_WGSL, PBR_REFLECTION_PROBES_WGSL, SKIN_PALETTE_WGSL, MORPH_TARGETS_WGSL, tail, surface, PBR_ALPHA_COVERAGE_WGSL, receivers, wboit].join("\n")
}
