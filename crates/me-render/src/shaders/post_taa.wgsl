// Temporal Anti-Aliasing (TAA) & Temporal Upscaling:
// - Closest-depth 3x3 dilation + exact unjittered depth-reprojection velocity
// - 5-tap Catmull-Rom bicubic history sampling
// - 3x3 YCoCg variance AABB clamping (gamma = 1.25)
// - Reinhard luminance compression firefly suppression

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
    taa_jitter_params: vec4<f32>, // curr_jx, curr_jy, prev_jx, prev_jy
    taa_params: vec4<f32>,        // history_weight, sharpen_strength, enabled, history_valid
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

@group(0) @binding(0) var hdr_in: texture_2d<f32>;
@group(0) @binding(1) var history_in: texture_2d<f32>;
@group(0) @binding(2) var depth_in: texture_depth_2d;
@group(0) @binding(3) var linear_sampler: sampler;
@group(0) @binding(4) var<uniform> globals: FrameGlobals;

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    let co = c.r - c.b;
    let tmp = c.b + co * 0.5;
    let cg = c.g - tmp;
    let y = tmp + cg * 0.5;
    return vec3<f32>(y, co, cg);
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let tmp = c.x - c.z * 0.5;
    let g = c.z + tmp;
    let b = tmp - c.y * 0.5;
    let r = b + c.y;
    return max(vec3<f32>(r, g, b), vec3<f32>(0.0));
}

fn luma_rec709(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn reinhard_compress(c: vec3<f32>) -> vec3<f32> {
    let safe = max(c, vec3<f32>(0.0));
    return safe / (1.0 + luma_rec709(safe));
}

fn reinhard_invert(c: vec3<f32>) -> vec3<f32> {
    return max(c, vec3<f32>(0.0)) / max(1.0 - luma_rec709(c), 1e-4);
}

// Fast 5-tap Catmull-Rom bicubic filter using bilinear hardware taps.
fn sample_catmull_rom_5tap(tex: texture_2d<f32>, samp: sampler, uv: vec2<f32>, dims: vec2<f32>) -> vec3<f32> {
    let inv_dims = 1.0 / max(dims, vec2<f32>(1.0));
    let sample_pos = uv * dims;
    let tex_pos1 = floor(sample_pos - 0.5) + 0.5;
    let f = sample_pos - tex_pos1;

    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);

    let w12 = w1 + w2;
    let offset12 = w2 / max(w12, vec2<f32>(1e-5));

    let p0 = (tex_pos1 - 1.0) * inv_dims;
    let p3 = (tex_pos1 + 2.0) * inv_dims;
    let p12 = (tex_pos1 + offset12) * inv_dims;

    let max_uv = vec2<f32>(1.0) - inv_dims * 0.5;
    let min_uv = inv_dims * 0.5;
    let c0 = textureSampleLevel(tex, samp, clamp(vec2<f32>(p12.x, p0.y), min_uv, max_uv), 0.0).rgb;
    let c1 = textureSampleLevel(tex, samp, clamp(vec2<f32>(p0.x, p12.y), min_uv, max_uv), 0.0).rgb;
    let c2 = textureSampleLevel(tex, samp, clamp(vec2<f32>(p12.x, p12.y), min_uv, max_uv), 0.0).rgb;
    let c3 = textureSampleLevel(tex, samp, clamp(vec2<f32>(p3.x, p12.y), min_uv, max_uv), 0.0).rgb;
    let c4 = textureSampleLevel(tex, samp, clamp(vec2<f32>(p12.x, p3.y), min_uv, max_uv), 0.0).rgb;

    let wt0 = w12.x * w0.y;
    let wt1 = w0.x * w12.y;
    let wt2 = w12.x * w12.y;
    let wt3 = w3.x * w12.y;
    let wt4 = w12.x * w3.y;
    let wt_sum = max(wt0 + wt1 + wt2 + wt3 + wt4, 1e-5);
    return max((c0 * wt0 + c1 * wt1 + c2 * wt2 + c3 * wt3 + c4 * wt4) / wt_sum, vec3<f32>(0.0));
}

fn clip_aabb_ycocg(hist: vec3<f32>, box_min: vec3<f32>, box_max: vec3<f32>) -> vec3<f32> {
    let center = 0.5 * (box_max + box_min);
    let extents = 0.5 * (box_max - box_min) + vec3<f32>(1e-5);
    let v_clip = hist - center;
    let v_unit = v_clip / extents;
    let a_unit = abs(v_unit);
    let max_unit = max(a_unit.x, max(a_unit.y, a_unit.z));
    if (max_unit > 1.0) {
        return center + v_clip / max_unit;
    }
    return hist;
}

@fragment
fn fs_taa(in: VsOut) -> @location(0) vec4<f32> {
    let internal_dims = vec2<f32>(textureDimensions(hdr_in));
    let max_px = vec2<i32>(internal_dims) - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.uv * internal_dims), vec2<i32>(0), max_px);
    let curr_center = textureSampleLevel(hdr_in, linear_sampler, in.uv, 0.0);
    let curr_rgb = max(curr_center.rgb, vec3<f32>(0.0));

    if (globals.taa_params.w < 0.5 || globals.taa_params.z < 0.5) {
        return vec4<f32>(curr_rgb, curr_center.a);
    }

    // 1. Closest depth in 3x3 internal neighborhood.
    var closest_depth = 1.0;
    var closest_px = center_px;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let p = clamp(center_px + vec2<i32>(dx, dy), vec2<i32>(0), max_px);
            let d = textureLoad(depth_in, p, 0);
            if (d < closest_depth) {
                closest_depth = d;
                closest_px = p;
            }
        }
    }

    // 2. Reconstruct world pos via jittered inv_view_proj, then compute unjittered velocity.
    let closest_uv = (vec2<f32>(closest_px) + vec2<f32>(0.5)) / max(internal_dims, vec2<f32>(1.0));
    let ndc = vec2<f32>(closest_uv.x * 2.0 - 1.0, 1.0 - closest_uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, closest_depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    let world_pos = wp.xyz * inv_w;

    let curr_clip = globals.unjittered_view_proj * vec4<f32>(world_pos, 1.0);
    let prev_clip = globals.prev_view_proj * vec4<f32>(world_pos, 1.0);
    if (curr_clip.w <= 1e-4 || prev_clip.w <= 1e-4) {
        return vec4<f32>(curr_rgb, curr_center.a);
    }
    let curr_uv_unjit = vec2<f32>(curr_clip.x / curr_clip.w * 0.5 + 0.5, 0.5 - curr_clip.y / curr_clip.w * 0.5);
    let prev_uv_unjit = vec2<f32>(prev_clip.x / prev_clip.w * 0.5 + 0.5, 0.5 - prev_clip.y / prev_clip.w * 0.5);
    let velocity = curr_uv_unjit - prev_uv_unjit;
    let prev_uv = in.uv - velocity;

    if (any(prev_uv < vec2<f32>(0.0)) || any(prev_uv > vec2<f32>(1.0))) {
        return vec4<f32>(curr_rgb, curr_center.a);
    }

    // 3. 5-tap Catmull-Rom bicubic history lookup.
    let hist_dims = vec2<f32>(textureDimensions(history_in));
    let hist_raw = sample_catmull_rom_5tap(history_in, linear_sampler, prev_uv, hist_dims);

    // 4. 3x3 YCoCg variance clamping (gamma = 1.25).
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let p = clamp(center_px + vec2<i32>(dx, dy), vec2<i32>(0), max_px);
            let s = rgb_to_ycocg(max(textureLoad(hdr_in, p, 0).rgb, vec3<f32>(0.0)));
            m1 += s;
            m2 += s * s;
        }
    }
    let mu = m1 * (1.0 / 9.0);
    let sigma = sqrt(max(m2 * (1.0 / 9.0) - mu * mu, vec3<f32>(0.0)));
    let gamma = 1.25;
    let hist_clamped_ycocg = clip_aabb_ycocg(rgb_to_ycocg(hist_raw), mu - gamma * sigma, mu + gamma * sigma);
    let hist_clamped = ycocg_to_rgb(hist_clamped_ycocg);

    // 5. Reinhard luminance compression for firefly suppression before blending.
    let weight = clamp(globals.taa_params.x, 0.0, 0.99);
    let curr_w = reinhard_compress(curr_rgb);
    let hist_w = reinhard_compress(hist_clamped);
    let blended = reinhard_invert(mix(curr_w, hist_w, weight));
    return vec4<f32>(blended, curr_center.a);
}

@fragment
fn fs_taa_gl(in: VsOut) -> @location(0) vec4<f32> {
    // GLES 3.1 fallback: bilinear resample without textureLoad on depth.
    return textureSampleLevel(hdr_in, linear_sampler, in.uv, 0.0);
}
