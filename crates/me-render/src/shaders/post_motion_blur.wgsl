// Camera motion blur from depth reprojection using FrameGlobals.prev_view_proj.
// Note: v1 computes camera-only motion vectors; per-object velocity is not included.

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>,
    env_post: vec4<f32>,
    amb_ibl: vec4<f32>,
    params: vec4<u32>,
    urp_params: vec4<f32>,
    urp_extra: vec4<f32>,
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
    motion_blur_params: vec4<f32>, // x=intensity, y=sample_count, z=enabled, w=max_uv_step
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

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));
    var uv = array<vec2<f32>, 3>(vec2<f32>(0.0, 2.0), vec2<f32>(2.0, 0.0), vec2<f32>(0.0, 0.0));
    return VsOut(vec4<f32>(pos[vid], 0.0, 1.0), uv[vid]);
}

@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var<uniform> globals: FrameGlobals;
@group(0) @binding(2) var hdr_tex: texture_2d<f32>;
@group(0) @binding(3) var linear_sampler: sampler;

fn reconstruct_view_z(uv: vec2<f32>, depth: f32) -> f32 {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    let world_pos = wp.xyz * inv_w;
    let fwd_len = length(globals.cam_forward.xyz);
    let fwd = select(vec3<f32>(0.0, 0.0, -1.0), globals.cam_forward.xyz / max(fwd_len, 1e-5), fwd_len > 1e-4);
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
}

// McGuire 2012 soft-Z depth comparison: returns 1.0 when z_closer <= z_farther and 0.0 when
// z_closer >= z_farther + softness (reconstruct_view_z returns positive distances).
fn soft_depth_compare(z_closer: f32, z_farther: f32) -> f32 {
    let softness = max(0.05, min(z_closer, z_farther) * 0.04);
    return clamp(1.0 - (z_closer - z_farther) / softness, 0.0, 1.0);
}

fn cone_weight(dist: f32, vlen: f32) -> f32 {
    return clamp(1.0 - dist / max(vlen, 1e-5), 0.0, 1.0);
}

fn interleaved_gradient_noise(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(px), vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_motion_blur(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(hdr_tex));
    let max_px = vec2<i32>(dims) - vec2<i32>(1);
    let px = clamp(vec2<i32>(in.uv * dims), vec2<i32>(0), max_px);
    let center = textureLoad(hdr_tex, px, 0);
    let intensity = globals.motion_blur_params.x;
    if (intensity <= 0.001) {
        return center;
    }

    let raw_d = textureLoad(depth_tex, px, 0);
    let d = select(raw_d, 0.9999, raw_d >= 0.99995);
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, d, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    let world_pos = wp.xyz * inv_w;
    let center_z = select(reconstruct_view_z(in.uv, d), 10000.0, raw_d >= 0.99995);

    let curr_clip = globals.unjittered_view_proj * vec4<f32>(world_pos, 1.0);
    if (curr_clip.w <= 1e-4) {
        return center;
    }
    let curr_ndc = curr_clip.xy / curr_clip.w;
    let curr_uv = vec2<f32>(curr_ndc.x * 0.5 + 0.5, 0.5 - curr_ndc.y * 0.5);
    let prev_clip = globals.prev_view_proj * vec4<f32>(world_pos, 1.0);
    if (prev_clip.w <= 1e-4) {
        return center;
    }
    let prev_ndc = prev_clip.xy / prev_clip.w;
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    var velocity = (curr_uv - prev_uv) * intensity;

    let max_step = max(globals.motion_blur_params.w, 0.005);
    var vlen = length(velocity);
    if (vlen > max_step) {
        velocity = velocity * (max_step / vlen);
        vlen = max_step;
    }
    if (length(velocity * dims) < 0.25) {
        return center;
    }

    let solid = globals.urp_extra.z > 0.5;
    let sample_count = clamp(i32(round(globals.motion_blur_params.y)), 2, 16);
    let denom = max(f32(sample_count - 1), 1.0);
    let jitter = (interleaved_gradient_noise(in.clip_pos.xy) - 0.5) / denom;
    var sum_rgb = center.rgb;
    var sum_w = 1.0;

    for (var i = 0; i < 16; i++) {
        if (i >= sample_count) { break; }
        let t = (f32(i) / denom) - 0.5 + jitter;
        let suv = clamp(in.uv + velocity * t, vec2<f32>(0.001), vec2<f32>(0.999));
        let s = textureSampleLevel(hdr_tex, linear_sampler, suv, 0.0);
        if (!solid && s.a <= 0.0 && center.a > 0.0) { continue; }
        if (!solid && s.a > 0.0 && center.a <= 0.0) { continue; }

        let spx = clamp(vec2<i32>(suv * dims), vec2<i32>(0), max_px);
        let tap_raw_d = textureLoad(depth_tex, spx, 0);
        let tap_z = select(reconstruct_view_z(suv, tap_raw_d), 10000.0, tap_raw_d >= 0.99995);

        let dist = abs(t) * vlen;
        let fg_weight = soft_depth_compare(tap_z, center_z);
        let bg_weight = soft_depth_compare(center_z, tap_z);
        let same_depth = min(fg_weight, bg_weight);
        let cone = cone_weight(dist, vlen);
        // Foreground taps blur over background weighted by cone; background taps behind a closer
        // center must not bleed with a flat weight over the moving foreground silhouette.
        let w = clamp(fg_weight * cone * 0.65 + same_depth * (0.35 * cone + 0.15), 0.0, 1.0);
        sum_rgb += s.rgb * w;
        sum_w += w;
    }
    return vec4<f32>(sum_rgb / sum_w, center.a);
}

@fragment
fn fs_motion_blur_gl(in: VsOut) -> @location(0) vec4<f32> {
    // GLES cannot textureLoad raw depth texels; pass HDR color through unchanged.
    return textureSampleLevel(hdr_tex, linear_sampler, in.uv, 0.0);
}
