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

    let prev_clip = globals.prev_view_proj * vec4<f32>(world_pos, 1.0);
    if (prev_clip.w <= 1e-4) {
        return center;
    }
    let prev_ndc = prev_clip.xy / prev_clip.w;
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    var velocity = (in.uv - prev_uv) * intensity;

    let max_step = max(globals.motion_blur_params.w, 0.005);
    let vlen = length(velocity);
    if (vlen > max_step) {
        velocity = velocity * (max_step / vlen);
    }
    if (length(velocity * dims) < 0.25) {
        return center;
    }

    let solid = globals.urp_extra.z > 0.5;
    let sample_count = clamp(i32(round(globals.motion_blur_params.y)), 2, 16);
    let denom = max(f32(sample_count - 1), 1.0);
    var sum_rgb = center.rgb;
    var sum_w = 1.0;

    for (var i = 0; i < 16; i++) {
        if (i >= sample_count) { break; }
        let t = (f32(i) / denom) - 0.5;
        let suv = clamp(in.uv + velocity * t, vec2<f32>(0.001), vec2<f32>(0.999));
        let s = textureSampleLevel(hdr_tex, linear_sampler, suv, 0.0);
        if (!solid && s.a <= 0.0 && center.a > 0.0) { continue; }
        if (!solid && s.a > 0.0 && center.a <= 0.0) { continue; }
        sum_rgb += s.rgb;
        sum_w += 1.0;
    }
    return vec4<f32>(sum_rgb / sum_w, center.a);
}

@fragment
fn fs_motion_blur_gl(in: VsOut) -> @location(0) vec4<f32> {
    // GLES cannot textureLoad raw depth texels; pass HDR color through unchanged.
    return textureSampleLevel(hdr_tex, linear_sampler, in.uv, 0.0);
}
