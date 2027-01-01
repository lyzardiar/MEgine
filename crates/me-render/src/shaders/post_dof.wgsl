// Thin-lens Depth of Field post-processing pass:
// 1. Half-resolution signed Circle of Confusion (CoC) from resolved single-sample main_depth.
// 2. Half-resolution 16-tap Vogel disk gather weighted by CoC (foreground bleed + sharp foreground guard).
// 3. Full-resolution composite preserving HDR alpha and empty-sky coverage.

@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var<uniform> globals: FrameGlobals;
@group(0) @binding(2) var hdr_tex: texture_2d<f32>;
@group(0) @binding(3) var coc_tex: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var gather_tex: texture_2d<f32>;

fn reconstruct_view_z(uv: vec2<f32>, depth: f32) -> f32 {
    let world_pos = reconstruct_world_pos_from_ivp(uv, depth, globals.inv_view_proj);
    let fwd = safe_normalize_vec3(globals.cam_forward.xyz, vec3<f32>(0.0, 0.0, -1.0));
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
}

fn compute_signed_coc(view_z: f32) -> f32 {
    let focus = max(globals.dof_params.x, 0.1);
    let f_stop = max(globals.dof_params.y, 1.0);
    // Camera FOV-aware focal scale normalized against 60 deg vertical FOV (cot(30 deg) = 1.73205).
    let fov_scale = clamp(abs(globals.view_proj[1][1]) / 1.7320508, 0.35, 3.0);
    let focal_scale = (2.8 / f_stop) * fov_scale;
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

// 5x5 max near-CoC dilation so out-of-focus foreground objects bleed softly onto background pixels.
// Output channels: (signed_coc, dilated_near_coc, view_z, abs_coc).
@fragment
fn fs_dof_coc_dilate(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(coc_tex));
    let max_px = dims - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let center = textureLoad(coc_tex, center_px, 0);
    var max_near = max(-center.r, 0.0);
    for (var dy = -2; dy <= 2; dy++) {
        for (var dx = -2; dx <= 2; dx++) {
            let spx = clamp(center_px + vec2<i32>(dx, dy), vec2<i32>(0), max_px);
            let s = textureLoad(coc_tex, spx, 0);
            max_near = max(max_near, max(-s.r, 0.0));
        }
    }
    return vec4<f32>(center.r, max_near, center.b, center.g);
}

fn karis_weight(rgb: vec3<f32>) -> f32 {
    let luma = dot(max(rgb, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + luma);
}

@fragment
fn fs_dof_gather(in: VsOut) -> @location(0) vec4<f32> {
    let hdr_dims = vec2<f32>(textureDimensions(hdr_tex));
    let inv_dims = 1.0 / max(hdr_dims, vec2<f32>(1.0));
    let solid = globals.urp_extra.z > 0.5;
    let coc_sample = textureSampleLevel(coc_tex, linear_sampler, in.uv, 0.0);
    let center_coc = coc_sample.r;
    let dilated_near = coc_sample.g;
    let center_abs = coc_sample.a;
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
    let c_karis = karis_weight(center_hdr.rgb);
    var far_rgb = center_hdr.rgb * center_valid * c_karis;
    var far_w = center_valid * c_karis;
    var near_rgb = vec3<f32>(0.0);
    var near_w = 0.0;
    var near_cov = select(0.0, max(-center_coc, 0.0), center_valid > 0.5);
    if (near_cov > 0.05) {
        let nw = near_cov * c_karis;
        near_rgb = center_hdr.rgb * nw;
        near_w = nw;
    }
    let gather_scale = max(max(center_abs, dilated_near), 0.25);

    for (var i = 0; i < 16; i++) {
        let tap = taps[i];
        let tap_r = length(tap);
        let suv = clamp(in.uv + tap * radius_uv * gather_scale, vec2<f32>(0.001), vec2<f32>(0.999));
        let s_hdr = textureSampleLevel(hdr_tex, linear_sampler, suv, 0.0);
        if (!solid && s_hdr.a <= 0.0) { continue; }
        let s_info = textureSampleLevel(coc_tex, linear_sampler, suv, 0.0);
        let s_coc = s_info.r;
        let s_abs = s_info.a;
        let kw = karis_weight(s_hdr.rgb);

        if (s_coc < -0.05 && s_abs >= tap_r * gather_scale * 0.40) {
            let w = clamp(s_abs * 1.25, 0.15, 1.25) * kw;
            near_rgb += s_hdr.rgb * w;
            near_w += w;
            near_cov = max(near_cov, s_abs);
        } else if (s_coc >= -0.05 && center_abs > 0.05 && s_abs >= tap_r * center_abs * 0.35) {
            let w = clamp(s_abs, 0.1, 1.0) * kw;
            far_rgb += s_hdr.rgb * w;
            far_w += w;
        }
    }

    let far_col = select(center_hdr.rgb, far_rgb / max(far_w, 1e-4), far_w > 1e-4);
    let near_alpha = select(0.0, clamp(max(near_cov, dilated_near * 0.85), 0.0, 1.0), near_w > 1e-4);
    let near_col = select(far_col, near_rgb / max(near_w, 1e-4), near_w > 1e-4);
    let combined = mix(far_col, near_col, near_alpha);
    return vec4<f32>(combined, near_alpha);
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
    let coc_info = textureSampleLevel(coc_tex, linear_sampler, in.uv, 0.0);
    let dilated_near = coc_info.g;
    let abs_coc = coc_info.a;
    let gathered = textureSampleLevel(gather_tex, linear_sampler, in.uv, 0.0);
    let far_blend = smoothstep(0.06, 0.35, abs_coc);
    let base_rgb = mix(sharp.rgb, gathered.rgb, far_blend);
    let near_blend = smoothstep(0.05, 0.32, max(dilated_near, gathered.a));
    let out_rgb = mix(base_rgb, gathered.rgb, near_blend);
    return vec4<f32>(out_rgb, sharp.a);
}
