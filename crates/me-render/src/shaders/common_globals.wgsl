// Shared FrameGlobals / GpuLocalLight ABI definitions and pure math helpers.
// Composed at compile time via `concat!(include_str!(...), ...)` so every shader
// shares the exact 4384-byte FrameGlobals layout verified by Naga tests.

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>, // xyz direction, w enables directional shadow sampling
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>, // rgb=linear fog color, w=fog_density (0=disabled)
    env_post: vec4<f32>,  // x=exposure_ev, y=bloom_intensity, z=bloom_threshold, w=ssao_radius
    amb_ibl: vec4<f32>,   // x=ambient_intensity, y=ibl_intensity, z=shadow_texel_size, w=sky_exposure
    params: vec4<u32>,    // x=local_light_count, y=debug_mode, z=tonemap_mode, w=flags/probe count
    urp_params: vec4<f32>,// x=mip_lod_bias, y=ssao_intensity, z=ssao_direct_strength, w=cas_sharpness
    urp_extra: vec4<f32>, // x=shadow_softness, y=aa_enabled, z=solid_clear, w=additive_particles
    local_shadow_vp: array<array<mat4x4<f32>, 6>, 8>,
    clear_srgb: vec4<f32>,
    csm_vp: array<mat4x4<f32>, 3>,
    csm_splits: vec4<f32>,
    cam_forward: vec4<f32>,
    directional_shadow: vec4<f32>,
    reflection_probe: vec4<f32>,
    environment_mip_counts: vec2<u32>,
    surface_time: f32,
    emissive_scale: f32,
    extra_reflection_probes: array<vec4<f32>, 3>,
    dof_params: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    motion_blur_params: vec4<f32>,
    light_layer_masks: vec4<u32>,
    color_grading_params: vec4<f32>,
    color_grading_lift: vec4<f32>,
    color_grading_gamma: vec4<f32>,
    color_grading_gain: vec4<f32>,
    vignette_params: vec4<f32>,
    vignette_color: vec4<f32>,
    reflection_probe_boxes_min: array<vec4<f32>, 4>,
    reflection_probe_boxes_max: array<vec4<f32>, 4>,
    sky_params: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_ground: vec4<f32>,
    wind_params: vec4<f32>,
    wind_extra: vec4<f32>,
    cluster_params_0: vec4<f32>,
    cluster_params_1: vec4<u32>,
    unjittered_view_proj: mat4x4<f32>,
    taa_jitter_params: vec4<f32>,
    taa_params: vec4<f32>,
    ssr_params_0: vec4<f32>,
    ssr_params_1: vec4<f32>,
    vol_fog_params_0: vec4<f32>,
    vol_fog_params_1: vec4<f32>,
    vol_fog_scatter: vec4<f32>,
};

struct GpuLocalLight {
    pos_range: vec4<f32>,
    color_intensity: vec4<f32>,
    dir_scale: vec4<f32>, // spot direction and cone scale, or point shadow weight in x with zero scale
    offset_shadow: vec4<f32>,
    layers: vec4<u32>,
};

fn safe_normalize_vec3(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    if (len2 > 1e-12) {
        return v * inverseSqrt(len2);
    }
    return fallback;
}

fn interleaved_gradient_noise(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(px), vec2<f32>(0.06711056, 0.00583715))));
}

fn reconstruct_world_pos_from_ivp(uv: vec2<f32>, depth: f32, inv_vp: mat4x4<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = inv_vp * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    return wp.xyz * inv_w;
}
