// Unity URP Post-Processing & Renderer Features:
// 1. 5-Mip Dual-Kawase / Jimenez Anti-Flicker HDR Bloom (tight knee, zero midtone veiling haze)
// 2. Full-Resolution Depth-Continuity SSAO + True 16-bit Linear-Depth Bilateral 5x5 Blur
// 3. Final Perceptual FXAA Quality Subpixel Anti-Aliasing + AMD FidelityFX CAS Sharpening.

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>,
    env_post: vec4<f32>,   // x=exposure_ev, y=bloom_intensity, z=bloom_threshold, w=ssao_radius
    amb_ibl: vec4<f32>,
    params: vec4<u32>,     // x=local_light_count, y=debug_mode, z=tonemap_mode, w=output_is_srgb
    urp_params: vec4<f32>, // x=mip_lod_bias, y=ssao_intensity, z=ssao_direct_strength, w=cas_sharpness
    urp_extra: vec4<f32>,  // x=shadow_softness, y=aa_enabled, z=solid_clear, w=0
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

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));
    var uv = array<vec2<f32>, 3>(vec2<f32>(0.0, 2.0), vec2<f32>(2.0, 0.0), vec2<f32>(0.0, 0.0));
    var out: VsOut;
    out.clip_pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> globals: FrameGlobals;
@group(0) @binding(3) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(4) var env_sampler: sampler;

const INV_PI: f32 = 0.31830988618;
const INV_TAU: f32 = 0.15915494309;

fn dir_to_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    let u = atan2(d.z, d.x) * INV_TAU + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) * INV_PI;
    return vec2<f32>(u, v);
}

fn eval_sky_radiance(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0) + globals.taa_jitter_params.xy;
    let wp = globals.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let inverse_depth_axis = globals.inv_view_proj[2];
    let ray_dir = normalize(select(wp.xyz / max(abs(wp.w), 1e-5) - globals.camera_pos.xyz, inverse_depth_axis.xyz, inverse_depth_axis.w == 0.0));
    var sky = textureSampleLevel(env_hdr_tex, env_sampler, dir_to_equirect_uv(ray_dir), 0.0).rgb * globals.amb_ibl.w;
    let fog_d = globals.fog_color.w;
    if (globals.vol_fog_params_0.x > 0.5) {
        let density = globals.vol_fog_params_0.y;
        let g = clamp(globals.vol_fog_params_0.z, -0.9, 0.95);
        let falloff = max(globals.vol_fog_params_0.w, 0.0);
        let base_y = globals.vol_fog_params_1.x;
        let max_dist = max(globals.vol_fog_params_1.y, 1.0);
        let h0 = max(globals.camera_pos.y - base_y, 0.0);
        let d0 = density * exp(-h0 * falloff);
        let ky = max(ray_dir.y, 0.0) * falloff;
        let eff_len = select(max_dist, (1.0 - exp(-max_dist * ky)) / max(ky, 1e-4), ky > 1e-4);
        let transmittance = exp(-clamp(d0 * eff_len, 0.0, 20.0));
        let l_dir = normalize(-globals.dir_light_dir.xyz);
        let cos_t = dot(ray_dir, l_dir);
        let denom = max(1.0 + g * g - 2.0 * g * cos_t, 1e-4);
        let phase = (1.0 - g * g) / (4.0 * 3.14159265 * pow(denom, 1.5));
        let scatter_albedo = globals.vol_fog_scatter.rgb;
        let sun_in = globals.dir_light_color.rgb * globals.dir_light_color.w * phase * scatter_albedo;
        let amb_in = scatter_albedo * globals.vol_fog_scatter.w * globals.amb_ibl.x;
        sky = sky * transmittance + (sun_in + amb_in) * (1.0 - transmittance);
    } else if (fog_d > 0.0001) {
        let hz_band = exp(-max(ray_dir.y, 0.0) * 7.5);
        let dense_veil = clamp(fog_d * 4.0, 0.0, 0.85);
        let sky_fog = clamp(max(clamp(fog_d * 28.0, 0.0, 0.96) * hz_band, dense_veil), 0.0, 0.96);
        let l_dir = normalize(-globals.dir_light_dir.xyz);
        let sun_scatter = globals.dir_light_color.rgb
            * clamp(globals.dir_light_color.w * 0.14, 0.0, 0.55)
            * pow(max(dot(ray_dir, l_dir), 0.0), 6.0);
        sky = mix(sky, globals.fog_color.rgb + sun_scatter, sky_fog);
    }
    return sky;
}

fn sample_bloom_hdr(uv: vec2<f32>) -> vec3<f32> {
    let hdr = textureSample(src_tex, src_sampler, uv);
    if (hdr.a < 1.0 && globals.urp_extra.z < 0.5) {
        let sky = eval_sky_radiance(uv);
        let cov = clamp(hdr.a, 0.0, 1.0);
        var additive = vec3<f32>(0.0);
        if (globals.urp_extra.w > 0.5 && hdr.a <= 0.0) {
            let hdr_clear = quantizeToF16(globals.clear_srgb.rgb);
            additive = max(hdr.rgb - hdr_clear, vec3<f32>(0.0));
        }
        return select(hdr.rgb, vec3<f32>(0.0), hdr.a <= 0.0) + sky * (1.0 - cov) + additive;
    }
    return hdr.rgb;
}

fn soft_threshold(c: vec3<f32>, threshold: f32) -> vec3<f32> {
    let safe_c = min(max(c, vec3<f32>(0.0)), vec3<f32>(24.0));
    let luma = max(safe_c.r, max(safe_c.g, safe_c.b));
    let knee = threshold * 0.45;
    let soft = clamp(luma - threshold + knee, 0.0, 2.0 * knee);
    let contrib = max(luma - threshold, (soft * soft) / max(4.0 * knee, 1e-4));
    return safe_c * (contrib / max(luma, 1e-4));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + l);
}

@fragment
fn fs_bloom_prefilter(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let th = globals.env_post.z;

    let a = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>(-2.0, -2.0) * t), th);
    let b = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 0.0, -2.0) * t), th);
    let c = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 2.0, -2.0) * t), th);
    let d = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>(-1.0, -1.0) * t), th);
    let e = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 1.0, -1.0) * t), th);
    let f = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>(-2.0,  0.0) * t), th);
    let g = soft_threshold(sample_bloom_hdr(in.uv), th);
    let h = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 2.0,  0.0) * t), th);
    let i = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>(-1.0,  1.0) * t), th);
    let j = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 1.0,  1.0) * t), th);
    let k = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>(-2.0,  2.0) * t), th);
    let l = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 0.0,  2.0) * t), th);
    let m = soft_threshold(sample_bloom_hdr(in.uv + vec2<f32>( 2.0,  2.0) * t), th);

    let g0 = (d + e + i + j) * 0.25;
    let g1 = (a + b + f + g) * 0.25;
    let g2 = (b + c + g + h) * 0.25;
    let g3 = (f + g + k + l) * 0.25;
    let g4 = (g + h + l + m) * 0.25;

    let w0 = karis_weight(g0) * 0.5;
    let w1 = karis_weight(g1) * 0.125;
    let w2 = karis_weight(g2) * 0.125;
    let w3 = karis_weight(g3) * 0.125;
    let w4 = karis_weight(g4) * 0.125;
    let col = (g0 * w0 + g1 * w1 + g2 * w2 + g3 * w3 + g4 * w4) / max(w0 + w1 + w2 + w3 + w4, 1e-4);
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_bloom_down(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let a = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0, -2.0) * t).rgb;
    let b = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -2.0) * t).rgb;
    let c = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0, -2.0) * t).rgb;
    let d = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0, -1.0) * t).rgb;
    let e = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0, -1.0) * t).rgb;
    let f = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  0.0) * t).rgb;
    let g = textureSample(src_tex, src_sampler, in.uv).rgb;
    let h = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  0.0) * t).rgb;
    let i = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-1.0,  1.0) * t).rgb;
    let j = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 1.0,  1.0) * t).rgb;
    let k = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-2.0,  2.0) * t).rgb;
    let l = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  2.0) * t).rgb;
    let m = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 2.0,  2.0) * t).rgb;
    var col = g * 0.125;
    col += (a + c + k + m) * 0.03125;
    col += (b + f + h + l) * 0.0625;
    col += (d + e + i + j) * 0.125;
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_bloom_up(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    var col = textureSample(src_tex, src_sampler, in.uv).rgb * 4.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  0.0)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  0.0)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -t.y)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  t.y)).rgb * 2.0;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb;
    col += textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb;
    return vec4<f32>(col * (0.78 / 16.0), 1.0);
}

// --- Bind Group for Depth SSAO Pass ---
@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var depth_sampler: sampler_comparison;

// GLSL cannot load raw depth texels. Preserve sky coverage with neutral AO.
@fragment
fn fs_depth_coverage(in: VsOut) -> @location(0) vec4<f32> {
    let sky = textureSampleCompareLevel(depth_tex, depth_sampler, in.uv, 0.99995);
    return vec4<f32>(1.0, 1000.0, 0.0, 1.0 - sky);
}

fn reconstruct_world_pos(
    uv: vec2<f32>,
    depth: f32,
    ivp0: vec4<f32>,
    ivp1: vec4<f32>,
    ivp2: vec4<f32>,
    ivp3: vec4<f32>,
) -> vec3<f32> {
    let ndc_x = uv.x * 2.0 - 1.0;
    let ndc_y = 1.0 - uv.y * 2.0;
    let wp = ivp0 * ndc_x + ivp1 * ndc_y + ivp2 * depth + ivp3;
    let inv_w = sign(wp.w) / max(abs(wp.w), 1e-5);
    return wp.xyz * inv_w;
}

@fragment
fn fs_ssao(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(depth_tex));
    let max_px = vec2<i32>(dims) - vec2<i32>(1);
    let px = clamp(vec2<i32>(in.uv * dims), vec2<i32>(0), max_px);
    let center_d = textureLoad(depth_tex, px, 0);
    if (center_d >= 0.99995) {
        return vec4<f32>(1.0, 1000.0, 0.0, 0.0);
    }
    let ivp0 = globals.inv_view_proj[0];
    let ivp1 = globals.inv_view_proj[1];
    let ivp2 = globals.inv_view_proj[2];
    let ivp3 = globals.inv_view_proj[3];
    let radius = globals.env_post.w;
    let center_pos = reconstruct_world_pos(in.uv, center_d, ivp0, ivp1, ivp2, ivp3);
    let view_dist = length(center_pos - globals.camera_pos.xyz);
    if (radius <= 0.001) {
        return vec4<f32>(1.0, view_dist, 0.0, 1.0);
    }
    let inv_dims = 1.0 / max(dims, vec2<f32>(1.0));
    let max_r = radius * 1.1;
    let max_r2 = max_r * max_r;
    let inv_max_r = 1.0 / max_r;

    // Symmetric min-delta normal reconstruction (picks continuous depth side at every silhouette/leaf edge!)
    let px_l = max(px - vec2<i32>(1, 0), vec2<i32>(0));
    let px_r = min(px + vec2<i32>(1, 0), max_px);
    let px_u = max(px - vec2<i32>(0, 1), vec2<i32>(0));
    let px_d = min(px + vec2<i32>(0, 1), max_px);
    let dl = textureLoad(depth_tex, px_l, 0);
    let dr = textureLoad(depth_tex, px_r, 0);
    let du = textureLoad(depth_tex, px_u, 0);
    let dd = textureLoad(depth_tex, px_d, 0);

    let use_r = (px.x == 0) || (px.x < max_px.x && abs(dr - center_d) < abs(center_d - dl));
    var dpdx: vec3<f32>;
    if (use_r) {
        dpdx = reconstruct_world_pos((vec2<f32>(px_r) + 0.5) * inv_dims, dr, ivp0, ivp1, ivp2, ivp3) - center_pos;
    } else {
        dpdx = center_pos - reconstruct_world_pos((vec2<f32>(px_l) + 0.5) * inv_dims, dl, ivp0, ivp1, ivp2, ivp3);
    }
    let use_d = (px.y == 0) || (px.y < max_px.y && abs(dd - center_d) < abs(center_d - du));
    var dpdy: vec3<f32>;
    if (use_d) {
        dpdy = reconstruct_world_pos((vec2<f32>(px_d) + 0.5) * inv_dims, dd, ivp0, ivp1, ivp2, ivp3) - center_pos;
    } else {
        dpdy = center_pos - reconstruct_world_pos((vec2<f32>(px_u) + 0.5) * inv_dims, du, ivp0, ivp1, ivp2, ivp3);
    }
    let cn = cross(dpdy, dpdx);
    let len2 = dot(cn, cn);
    if (len2 < 1e-12) {
        return vec4<f32>(1.0, view_dist, 0.0, 1.0);
    }
    let n = cn * inverseSqrt(len2);

    let aspect = dims.x / max(dims.y, 1.0);
    let base_r = clamp((radius * 0.34) / max(view_dist, 0.55), 0.002, 0.024);
    let screen_r = vec2<f32>(base_r / aspect, base_r);
    // Jimenez Interleaved Gradient Noise (clean high-frequency blue-like distribution, zero blotches!)
    let ign = fract(52.9829189 * fract(dot(floor(in.clip_pos.xy), vec2<f32>(0.06711056, 0.00583715))));
    let angle = ign * 6.2831853;
    let ca = cos(angle);
    let sa = sin(angle);
    let rot_r = mat2x2<f32>(vec2<f32>(ca, sa), vec2<f32>(-sa, ca));

    // 12-tap golden-angle Vogel disk with aspect-corrected screen radius for clean, noise-free contact AO.
    let taps = array<vec2<f32>, 12>(
        vec2<f32>( 0.2041,  0.0000), vec2<f32>(-0.2607,  0.2388),
        vec2<f32>( 0.0399, -0.4547), vec2<f32>( 0.3285,  0.4286),
        vec2<f32>(-0.6030, -0.1066), vec2<f32>( 0.5712, -0.3633),
        vec2<f32>(-0.1911,  0.7107), vec2<f32>(-0.3644, -0.7016),
        vec2<f32>( 0.8126,  0.2569), vec2<f32>(-0.8688,  0.2246),
        vec2<f32>( 0.4355, -0.8303), vec2<f32>( 0.1999,  0.9578),
    );
    var occ = 0.0;
    for (var i = 0; i < 12; i++) {
        let off = (rot_r * taps[i]) * screen_r;
        let suv = clamp(in.uv + off, vec2<f32>(0.002), vec2<f32>(0.998));
        let spx = clamp(vec2<i32>(suv * dims), vec2<i32>(0), max_px);
        let sd = textureLoad(depth_tex, spx, 0);
        if (sd >= 0.99995) { continue; }
        let spos = reconstruct_world_pos((vec2<f32>(spx) + vec2<f32>(0.5)) * inv_dims, sd, ivp0, ivp1, ivp2, ivp3);
        let diff = spos - center_pos;
        let dist2 = dot(diff, diff);
        if (dist2 > 0.0004 && dist2 < max_r2) {
            let inv_dist = inverseSqrt(dist2);
            let dist = dist2 * inv_dist;
            let nd = dot(n, diff * inv_dist);
            let range_fade = clamp(1.0 - dist * inv_max_r, 0.0, 1.0);
            occ += max(nd - 0.22, 0.0) * range_fade * range_fade;
        }
    }
    let ao = clamp(1.0 - (occ / 12.0) * 1.15, 0.62, 1.0);
    return vec4<f32>(ao, view_dist, 0.0, 1.0);
}

// 17-tap exact-texel Linear-Depth-Aware Bilateral Blur (`src_tex.r = ao`, `src_tex.g = view_dist`).
// Uses integer textureLoad to prevent half-res bilinear occlusion bleeding across silhouettes & foliage.
@fragment
fn fs_ssao_blur(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(src_tex));
    let max_px = dims - vec2<i32>(1);
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let center_s = textureLoad(src_tex, px, 0);
    if (center_s.a < 0.2) {
        return center_s;
    }
    let center_ao = center_s.r;
    let center_z = max(center_s.g, 0.05);
    let inv_z_thresh = 1.0 / max(center_z * 0.04, 0.03);

    let offsets = array<vec2<i32>, 16>(
        vec2<i32>(-1,  0), vec2<i32>( 1,  0), vec2<i32>( 0, -1), vec2<i32>( 0,  1),
        vec2<i32>(-1, -1), vec2<i32>( 1, -1), vec2<i32>(-1,  1), vec2<i32>( 1,  1),
        vec2<i32>(-2,  0), vec2<i32>( 2,  0), vec2<i32>( 0, -2), vec2<i32>( 0,  2),
        vec2<i32>(-3,  0), vec2<i32>( 3,  0), vec2<i32>( 0, -3), vec2<i32>( 0,  3),
    );
    let spatial = array<f32, 16>(
        0.82, 0.82, 0.82, 0.82,
        0.67, 0.67, 0.67, 0.67,
        0.45, 0.45, 0.45, 0.45,
        0.22, 0.22, 0.22, 0.22,
    );

    var sum = center_ao;
    var wsum = 1.0;
    for (var i = 0; i < 16; i++) {
        let spx = clamp(px + offsets[i], vec2<i32>(0), max_px);
        let s = textureLoad(src_tex, spx, 0);
        if (s.a < 0.2) { continue; }
        let dz = (s.g - center_z) * inv_z_thresh;
        let dz2 = dz * dz;
        let w = spatial[i] / (1.0 + dz2 * (3.0 + dz2 * 4.0));
        sum += s.r * w;
        wsum += w;
    }
    return vec4<f32>(sum / wsum, center_z, 0.0, center_s.a);
}

// --- Final URP Resolve Pass: Perceptual FXAA Quality + AMD FidelityFX CAS + Output Encoding ---
fn luma_rec709(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn srgb_to_linear_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.04045) {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

fn sample_fxaa_quality(uv: vec2<f32>, t: vec2<f32>) -> vec3<f32> {
    let rgb_m = textureSample(src_tex, src_sampler, uv).rgb;
    if (globals.urp_extra.y < 0.5) {
        return rgb_m;
    }
    let rgb_n = textureSample(src_tex, src_sampler, uv + vec2<f32>( 0.0, -t.y)).rgb;
    let rgb_s = textureSample(src_tex, src_sampler, uv + vec2<f32>( 0.0,  t.y)).rgb;
    let rgb_w = textureSample(src_tex, src_sampler, uv + vec2<f32>(-t.x,  0.0)).rgb;
    let rgb_e = textureSample(src_tex, src_sampler, uv + vec2<f32>( t.x,  0.0)).rgb;

    let l_m = luma_rec709(rgb_m);
    let l_n = luma_rec709(rgb_n);
    let l_s = luma_rec709(rgb_s);
    let l_w = luma_rec709(rgb_w);
    let l_e = luma_rec709(rgb_e);

    let l_min = min(l_m, min(min(l_n, l_s), min(l_w, l_e)));
    let l_max = max(l_m, max(max(l_n, l_s), max(l_w, l_e)));
    let l_range = l_max - l_min;
    if (l_range < max(0.0312, l_max * 0.085)) {
        return rgb_m;
    }

    let l_nw = luma_rec709(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-t.x, -t.y), 0.0).rgb);
    let l_ne = luma_rec709(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>( t.x, -t.y), 0.0).rgb);
    let l_sw = luma_rec709(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-t.x,  t.y), 0.0).rgb);
    let l_se = luma_rec709(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>( t.x,  t.y), 0.0).rgb);

    let dir_x = -((l_nw + l_ne) - (l_sw + l_se));
    let dir_y =  ((l_nw + l_sw) - (l_ne + l_se));
    let dir_reduce = max((l_nw + l_ne + l_sw + l_se) * (0.25 * 0.125), 1.0 / 128.0);
    let rcp_dir = 1.0 / (min(abs(dir_x), abs(dir_y)) + dir_reduce);
    let dir = clamp(vec2<f32>(dir_x, dir_y) * rcp_dir, vec2<f32>(-6.0), vec2<f32>(6.0)) * t;

    let rgb_a = 0.5 * (
        textureSampleLevel(src_tex, src_sampler, uv + dir * (1.0 / 3.0 - 0.5), 0.0).rgb +
        textureSampleLevel(src_tex, src_sampler, uv + dir * (2.0 / 3.0 - 0.5), 0.0).rgb
    );
    let rgb_b = rgb_a * 0.5 + 0.25 * (
        textureSampleLevel(src_tex, src_sampler, uv + dir * -0.5, 0.0).rgb +
        textureSampleLevel(src_tex, src_sampler, uv + dir *  0.5, 0.0).rgb
    );
    let l_b = luma_rec709(rgb_b);
    if (l_b < l_min || l_b > l_max) {
        return rgb_a;
    }
    return rgb_b;
}

@fragment
fn fs_cas_fxaa(in: VsOut) -> @location(0) vec4<f32> {
    if (globals.params.y == 3u || globals.params.y == 5u) {
        let dims = vec2<i32>(textureDimensions(src_tex));
        let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
        var color = textureLoad(src_tex, px, 0).rgb;
        if ((globals.params.w & 1u) != 0u) {
            color = vec3<f32>(srgb_to_linear_ch(color.r), srgb_to_linear_ch(color.g), srgb_to_linear_ch(color.b));
        }
        return vec4<f32>(color, 1.0);
    }
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    var col = sample_fxaa_quality(in.uv, t);

    // AMD FidelityFX Contrast Adaptive Sharpening (CAS)
    let sharp = globals.urp_params.w;
    if (sharp > 0.001) {
        let n = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0, -t.y)).rgb;
        let s = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( 0.0,  t.y)).rgb;
        let w = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  0.0)).rgb;
        let e = textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  0.0)).rgb;

        let mn = min(col, min(min(n, s), min(w, e)));
        let mx = max(col, max(max(n, s), max(w, e)));
        // CAS adaptive lobe weight: boosts low-contrast micro-detail while tapering to 0 on hard edges!
        let amp = clamp(min(mn, vec3<f32>(2.0) - mx) / max(mx, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
        let peak = -1.0 / mix(8.0, 5.0, clamp(sharp, 0.0, 1.0));
        let wt = sqrt(amp) * peak;
        let rcp_wt = 1.0 / (vec3<f32>(1.0) + 4.0 * wt);
        col = clamp(((n + s + w + e) * wt + col) * rcp_wt, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if ((globals.params.w & 1u) != 0u) {
        col = vec3<f32>(srgb_to_linear_ch(col.r), srgb_to_linear_ch(col.g), srgb_to_linear_ch(col.b));
    }
    if (globals.urp_extra.z > 0.5) {
        return vec4<f32>(col, textureSample(src_tex, src_sampler, in.uv).a);
    }
    return vec4<f32>(col, 1.0);
}
