// Thin-lens Depth of Field post-processing pass:
// 1. Half-resolution signed Circle of Confusion (CoC) from resolved single-sample main_depth.
// 2. Half-resolution 16-tap Vogel disk gather weighted by CoC (foreground bleed + sharp foreground guard).
// 3. Full-resolution composite preserving HDR alpha and empty-sky coverage.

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
    dof_params: vec4<f32>, // x=focus_distance, y=aperture(f-stop), z=max_blur_px, w=enabled
    prev_view_proj: mat4x4<f32>,
    motion_blur_params: vec4<f32>,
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
@group(0) @binding(3) var coc_tex: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var gather_tex: texture_2d<f32>;

fn reconstruct_view_z(uv: vec2<f32>, depth: f32) -> f32 {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    let world_pos = wp.xyz * inv_w;
    let fwd_len = length(globals.cam_forward.xyz);
    let fwd = select(vec3<f32>(0.0, 0.0, -1.0), globals.cam_forward.xyz / max(fwd_len, 1e-5), fwd_len > 1e-4);
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
}

fn compute_signed_coc(view_z: f32) -> f32 {
    let focus = max(globals.dof_params.x, 0.1);
    let f_stop = max(globals.dof_params.y, 1.0);
    let focal_scale = 2.8 / f_stop;
    return clamp(((view_z - focus) / max(view_z, 0.05)) * focal_scale, -1.0, 1.0);
}

@fragment
fn fs_dof_coc(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let max_px = dims - vec2<i32>(1);
    let base_px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let d00 = textureLoad(depth_tex, base_px, 0);
    let d10 = textureLoad(depth_tex, min(base_px + vec2<i32>(1, 0), max_px), 0);
    let d01 = textureLoad(depth_tex, min(base_px + vec2<i32>(0, 1), max_px), 0);
    let d11 = textureLoad(depth_tex, min(base_px + vec2<i32>(1, 1), max_px), 0);
    let closest_d = min(min(d00, d10), min(d01, d11));
    let center_d = d00;
    let is_sky = center_d >= 0.99995;
    let d = select(closest_d, 1.0, is_sky && closest_d >= 0.99995);
    let view_z = select(reconstruct_view_z(in.uv, d), 10000.0, d >= 0.99995);
    let signed_coc = compute_signed_coc(view_z);
    return vec4<f32>(signed_coc, abs(signed_coc), view_z, 1.0);
}

@fragment
fn fs_dof_coc_gl(_in: VsOut) -> @location(0) vec4<f32> {
    // GLES cannot textureLoad raw depth texels; keep neutral CoC cleanly on fallback.
    return vec4<f32>(0.0, 0.0, 10000.0, 1.0);
}

@fragment
fn fs_dof_gather(in: VsOut) -> @location(0) vec4<f32> {
    let hdr_dims = vec2<f32>(textureDimensions(hdr_tex));
    let inv_dims = 1.0 / max(hdr_dims, vec2<f32>(1.0));
    let solid = globals.urp_extra.z > 0.5;
    let center_coc = textureSampleLevel(coc_tex, linear_sampler, in.uv, 0.0).r;
    let center_abs = abs(center_coc);
    let center_hdr = textureSampleLevel(hdr_tex, linear_sampler, in.uv, 0.0);
    let max_blur_px = globals.dof_params.z;
    let radius_uv = max_blur_px * inv_dims;

    // 16-tap golden-angle Vogel disk.
    let taps = array<vec2<f32>, 16>(
        vec2<f32>( 0.1768,  0.0000), vec2<f32>(-0.2259,  0.2070),
        vec2<f32>( 0.0346, -0.3939), vec2<f32>( 0.2845,  0.3712),
        vec2<f32>(-0.5222, -0.0923), vec2<f32>( 0.4947, -0.3146),
        vec2<f32>(-0.1655,  0.6155), vec2<f32>(-0.3156, -0.6076),
        vec2<f32>( 0.7037,  0.2225), vec2<f32>(-0.7524,  0.1945),
        vec2<f32>( 0.3772, -0.7191), vec2<f32>( 0.1731,  0.8295),
        vec2<f32>(-0.6929, -0.5797), vec2<f32>( 0.9039, -0.2254),
        vec2<f32>(-0.2528,  0.9062), vec2<f32>(-0.8806,  0.4614),
    );

    let center_valid = select(1.0, 0.0, !solid && center_hdr.a <= 0.0);
    var sum_rgb = center_hdr.rgb * center_valid;
    var sum_w = center_valid;
    var fg_bleed = 0.0;
    let gather_scale = max(center_abs, 0.25);

    for (var i = 0; i < 16; i++) {
        let tap = taps[i];
        let tap_r = length(tap);
        let suv = clamp(in.uv + tap * radius_uv * gather_scale, vec2<f32>(0.001), vec2<f32>(0.999));
        let s_hdr = textureSampleLevel(hdr_tex, linear_sampler, suv, 0.0);
        if (!solid && s_hdr.a <= 0.0) { continue; }
        let s_coc = textureSampleLevel(coc_tex, linear_sampler, suv, 0.0).r;
        let s_abs = abs(s_coc);
        // Allow blurred foreground to bleed over background; reject sharp foreground bleeding onto blurred background.
        let fg_tap = s_coc < -0.05 && s_abs >= tap_r * gather_scale * 0.45;
        let bg_tap = s_coc >= -0.05 && center_abs > 0.05 && s_abs >= tap_r * center_abs * 0.35;
        if (fg_tap || bg_tap) {
            let w = select(clamp(s_abs, 0.1, 1.0), clamp(s_abs * 1.25, 0.15, 1.25), fg_tap);
            sum_rgb += s_hdr.rgb * w;
            sum_w += w;
            if (fg_tap) {
                fg_bleed = max(fg_bleed, s_abs);
            }
        }
    }

    let blurred = select(center_hdr.rgb, sum_rgb / max(sum_w, 1e-4), sum_w > 1e-4);
    return vec4<f32>(blurred, clamp(fg_bleed, 0.0, 1.0));
}

@fragment
fn fs_dof_composite(in: VsOut) -> @location(0) vec4<f32> {
    let hdr_dims = vec2<i32>(textureDimensions(hdr_tex));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(hdr_dims)), vec2<i32>(0), hdr_dims - vec2<i32>(1));
    let sharp = textureLoad(hdr_tex, px, 0);
    let solid = globals.urp_extra.z > 0.5;
    if (!solid && sharp.a <= 0.0) {
        return sharp;
    }
    let abs_coc = textureSampleLevel(coc_tex, linear_sampler, in.uv, 0.0).g;
    let gathered = textureSampleLevel(gather_tex, linear_sampler, in.uv, 0.0);
    let effective_coc = max(abs_coc, gathered.a * 0.85);
    let blend = smoothstep(0.06, 0.35, effective_coc);
    let out_rgb = mix(sharp.rgb, gathered.rgb, blend);
    return vec4<f32>(out_rgb, sharp.a);
}
