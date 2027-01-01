const INV_PI: f32 = 0.31830988618;
const INV_TAU: f32 = 0.15915494309;

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>,
    env_post: vec4<f32>,   // x=exposure_ev, y=bloom_intensity, z=bloom_threshold, w=ssao_radius
    amb_ibl: vec4<f32>,    // x=ambient_intensity, y=ibl_intensity, z=shadow_texel_size, w=sky_exposure
    params: vec4<u32>,     // x=point_light_count, y=debug_mode, z=tonemap_mode, w=flags (1 sRGB, 2 MSAA, 4 skip tone curve)
    urp_params: vec4<f32>, // x=mip_lod_bias, y=ssao_intensity, z=ssao_direct_strength, w=cas_sharpness
    urp_extra: vec4<f32>,  // x=shadow_softness, y=aa_enabled, z=solid_clear, w=additive_particles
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
    color_grading_params: vec4<f32>, // x=temperature, y=tint, z=contrast, w=saturation
    color_grading_lift: vec4<f32>,   // xyz=lift, w=enabled
    color_grading_gamma: vec4<f32>,  // xyz=gamma, w=0
    color_grading_gain: vec4<f32>,   // xyz=gain, w=0
    vignette_params: vec4<f32>,      // x=intensity, y=smoothness, z=roundness, w=enabled
    vignette_color: vec4<f32>,       // rgb=color, w=aspect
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

@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var hdr_sampler: sampler;
@group(0) @binding(2) var<uniform> globals: FrameGlobals;
@group(0) @binding(3) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(4) var env_sampler: sampler;
@group(0) @binding(5) var bloom_tex: texture_2d<f32>;
@group(0) @binding(6) var ssao_tex: texture_2d<f32>;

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

fn agx_default_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn tonemap_agx_base(val: vec3<f32>) -> vec3<f32> {
    let m1 = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let m2 = mat3x3<f32>(
        vec3<f32>( 1.19687900, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088,  1.15190313, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118,  1.15107367),
    );
    var v = max(m1 * max(val, vec3<f32>(1e-6)), vec3<f32>(1e-6));
    v = clamp((log2(v) - (-12.47393)) / (4.026069 - (-12.47393)), vec3<f32>(0.0), vec3<f32>(1.0));
    v = agx_default_contrast(v);
    return clamp(m2 * v, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Calibrated AgX Punchy look: crisp contrast + vibrant chroma without crushing midtone shadows
fn tonemap_agx_punchy(val: vec3<f32>) -> vec3<f32> {
    let base = tonemap_agx_base(val);
    let sloped = pow(max(base, vec3<f32>(0.0)), vec3<f32>(1.10));
    let luma = dot(sloped, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(vec3<f32>(luma) + (sloped - vec3<f32>(luma)) * 1.14, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Khronos PBR Neutral / Unity URP Neutral tonemapper (zero hue shift, exact sRGB encoding)
fn tonemap_urp_neutral(color: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.8 - 0.04;
    let desaturation = 0.15;
    var c = max(color, vec3<f32>(0.0));
    let x = min(c.r, min(c.g, c.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    c -= vec3<f32>(offset);
    let peak = max(c.r, max(c.g, c.b));
    if (peak >= start_compression) {
        let d = 1.0 - start_compression;
        let new_peak = 1.0 - d * d / (peak + d - start_compression);
        c *= new_peak / max(peak, 1e-5);
        let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
        c = mix(c, vec3<f32>(new_peak), g);
    }
    return linear_to_srgb(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
}

// Three.js ACESFilmicToneMapping (Stephen Hill RRT+ODT fitted matrices + exact sRGB encoding)
fn tonemap_aces_filmic(color: vec3<f32>) -> vec3<f32> {
    let aces_in = mat3x3<f32>(
        vec3<f32>(0.59719, 0.07600, 0.02840),
        vec3<f32>(0.35458, 0.90834, 0.13383),
        vec3<f32>(0.04823, 0.01566, 0.83777),
    );
    let aces_out = mat3x3<f32>(
        vec3<f32>( 1.60475, -0.10208, -0.00327),
        vec3<f32>(-0.53108,  1.10813, -0.07276),
        vec3<f32>(-0.07367, -0.00605,  1.07602),
    );
    let v = aces_in * (max(color, vec3<f32>(0.0)) * (1.0 / 0.6));
    let a = v * (v + vec3<f32>(0.0245786)) - vec3<f32>(0.000090537);
    let b = v * (0.983729 * v + vec3<f32>(0.4329510)) + vec3<f32>(0.238081);
    let mapped = clamp(aces_out * (a / max(b, vec3<f32>(1e-5))), vec3<f32>(0.0), vec3<f32>(1.0));
    return linear_to_srgb(mapped);
}

fn dir_to_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    let u = atan2(d.z, d.x) * INV_TAU + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) * INV_PI;
    return vec2<f32>(u, v);
}

fn evaluate_procedural_sky(ray_dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(ray_dir);
    let s = normalize(-globals.dir_light_dir.xyz);
    let rayleigh = globals.sky_params.y;
    let mie_strength = globals.sky_params.z;
    let g = clamp(globals.sky_params.w, 0.0, 0.99);
    let y = clamp(d.y, -1.0, 1.0);
    let horizon_t = pow(1.0 - max(y, 0.0), 2.6);
    var col = mix(globals.sky_zenith.rgb, globals.sky_horizon.rgb, horizon_t) * rayleigh;
    let mu = clamp(dot(d, s), -1.0, 1.0);
    let g2 = g * g;
    let hg = (1.0 - g2) / (4.0 * 3.14159265 * pow(max(1.0 + g2 - 2.0 * g * mu, 1e-4), 1.5));
    let sun_vis = smoothstep(-0.08, 0.08, s.y);
    let mie_tint = vec3<f32>(1.0, 0.95, 0.85);
    col += mie_tint * (mie_strength * min(hg, 8.0) * sun_vis);
    let disc_cos = globals.sky_zenith.w;
    let disc = smoothstep(disc_cos - 0.0008, disc_cos + 0.0002, mu);
    col += mie_tint * (disc * globals.sky_horizon.w * smoothstep(-0.04, 0.02, y) * sun_vis);
    if (y < 0.0) {
        let ground_t = smoothstep(0.0, -0.35, y);
        col = mix(globals.sky_horizon.rgb * rayleigh, globals.sky_ground.rgb * max(rayleigh, 0.25), ground_t);
    }
    return col * globals.sky_ground.w;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(c / 12.92, pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c > vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(c * 12.92, 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c > vec3<f32>(0.0031308));
}

fn display_srgb(col: vec3<f32>) -> vec3<f32> {
    if ((globals.params.w & 4u) != 0u) { return linear_to_srgb(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0))); }
    let mode = globals.params.z;
    if (mode == 0u) { return tonemap_urp_neutral(col); }
    if (mode == 1u) { return tonemap_agx_base(col); }
    if (mode == 2u) { return tonemap_agx_punchy(col); }
    return tonemap_aces_filmic(col);
}

fn apply_color_grading(rgb: vec3<f32>) -> vec3<f32> {
    if (globals.color_grading_lift.w < 0.5) {
        return rgb;
    }
    let temperature = globals.color_grading_params.x;
    let tint = globals.color_grading_params.y;
    let contrast = globals.color_grading_params.z;
    let saturation = globals.color_grading_params.w;
    let lift = globals.color_grading_lift.xyz;
    let gamma = globals.color_grading_gamma.xyz;
    let gain = globals.color_grading_gain.xyz;

    let wb = vec3<f32>(
        max(1.0 + temperature * 0.25 + tint * 0.10, 0.05),
        max(1.0 - tint * 0.20, 0.05),
        max(1.0 - temperature * 0.25 + tint * 0.10, 0.05),
    );
    var c = max(rgb * wb, vec3<f32>(0.0));

    // Lift / Gamma / Gain (ASC CDL-style in linear space).
    let linear_lgg = max(c * gain + lift, vec3<f32>(0.0));
    let gamma_exp = exp2(-gamma);
    c = select(pow(max(linear_lgg, vec3<f32>(1e-6)), gamma_exp), vec3<f32>(0.0), linear_lgg <= vec3<f32>(0.0));

    // Contrast around linear mid-gray (0.18).
    let pivot = vec3<f32>(0.18);
    c = max((c - pivot) * (1.0 + contrast) + pivot, vec3<f32>(0.0));

    // Saturation using Rec.709 luminance weights.
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = max(vec3<f32>(luma) + (c - vec3<f32>(luma)) * (1.0 + saturation), vec3<f32>(0.0));
    return c;
}

fn apply_vignette(rgb: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    if (globals.vignette_params.w < 0.5) {
        return rgb;
    }
    let intensity = globals.vignette_params.x;
    let smoothness = globals.vignette_params.y;
    let roundness = globals.vignette_params.z;
    let color = globals.vignette_color.rgb;
    let raw_aspect = globals.vignette_color.w;

    let d = abs(uv - vec2<f32>(0.5)) * 2.0;
    let asp = select(1.0, max(raw_aspect, 0.05), raw_aspect > 0.0);
    let aspect_scale = mix(1.0, asp, roundness);
    let dx = d.x * aspect_scale;
    let dy = d.y;
    let dist_circ = sqrt(dx * dx + dy * dy);
    let dist_box = max(d.x, d.y);
    let dist = mix(dist_box, dist_circ, roundness);
    let edge_start = max(1.0 - smoothness, 0.0);
    let edge_end = 1.0 + max(smoothness, 0.01) * 0.5;
    let vig = smoothstep(edge_start, edge_end, dist * (0.65 + intensity * 0.55));
    let factor = clamp(vig * intensity, 0.0, 1.0);
    return mix(rgb, color, factor);
}

fn clear_linear_with_glow(glow_srgb: vec3<f32>) -> vec3<f32> {
    return min(srgb_to_linear(globals.clear_srgb.rgb) + srgb_to_linear(glow_srgb), vec3<f32>(1.0));
}

@fragment
fn fs_tonemap(in: VsOut) -> @location(0) vec4<f32> {
    let hdr = textureSample(hdr_tex, hdr_sampler, in.uv);
    // Mesh depth is already encoded in display gray, with white for empty pixels.
    if (globals.params.y == 3u) { return hdr; }
    if (globals.params.y == 5u) {
        let colors = array<vec3<f32>, 5>(
            vec3<f32>(0.0), vec3<f32>(0.12, 0.45, 0.95), vec3<f32>(0.14, 0.85, 0.34),
            vec3<f32>(0.96, 0.78, 0.10), vec3<f32>(1.0, 0.22, 0.10)
        );
        let dims = vec2<i32>(textureDimensions(hdr_tex));
        let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
        let count = min(textureLoad(hdr_tex, px, 0).r, 4.0);
        return vec4<f32>(colors[u32(count)], 1.0);
    }
    let ssao_s = textureSample(ssao_tex, hdr_sampler, in.uv);
    var col = hdr.rgb;
    var coverage = 1.0;
    let solid = globals.urp_extra.z > 0.5;
    var additive = vec3<f32>(0.0);
    if globals.urp_extra.w > 0.5 && hdr.a <= 0.0 {
        // Additive radiance leaves the untouched background's coverage at zero.
        let hdr_clear = select(quantizeToF16(globals.clear_srgb.rgb), vec3<f32>(0.0), solid);
        additive = max(hdr.rgb - hdr_clear, vec3<f32>(0.0));
    }
    let additive_only = any(additive > vec3<f32>(1e-6));

    // Unity URP SSAO: occlude Indirect/IBL diffuse cleanly; protect direct sunlight & specular!
    let msaa_active = (globals.params.w & 2u) != 0u;
    if (hdr.a >= 1.0 && ssao_s.a > 0.2 && globals.env_post.w > 0.001) {
        let ao = ssao_s.r;
        let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let indirect_ratio = select(
            clamp(hdr.a - 1.0, 0.0, 1.0),
            clamp(1.0 / (1.0 + luma * 1.4), 0.15, 1.0),
            msaa_active,
        );
        let ssao_intensity = globals.urp_params.y;
        let direct_strength = globals.urp_params.z;
        let fog_fade = clamp(globals.fog_color.w * 5.0, 0.0, 0.90);
        let weight = clamp(mix(indirect_ratio, 1.0, direct_strength) * ssao_intensity * (1.0 - fog_fade), 0.0, 1.0);
        col *= mix(1.0, ao, weight);
    }

    let fog_d = globals.fog_color.w;
    if (hdr.a < 1.0 && solid) {
        coverage = clamp(hdr.a, 0.0, 1.0);
        col = select(col / max(coverage, 1e-5), additive, additive_only);
    } else if (hdr.a < 1.0) {
        let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0) + globals.taa_jitter_params.xy;
        let wp = globals.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
        let inverse_depth_axis = globals.inv_view_proj[2];
        let ray_dir = normalize(select(wp.xyz / max(abs(wp.w), 1e-5) - globals.camera_pos.xyz, inverse_depth_axis.xyz, inverse_depth_axis.w == 0.0));
        let sky_exp = globals.amb_ibl.w;
        var sky: vec3<f32>;
        if (globals.sky_params.x > 0.5) {
            sky = evaluate_procedural_sky(ray_dir);
        } else {
            sky = textureSampleLevel(env_hdr_tex, env_sampler, dir_to_equirect_uv(ray_dir), 0.0).rgb * sky_exp;
        }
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
            let tau = clamp(d0 * eff_len, 0.0, 20.0);
            let transmittance = exp(-tau);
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
        // Premultiplied-over compositing: ALPHA_BLENDING already scaled transparent col by hdr.a,
        // while empty sky pixels (hdr.a <= 0.0) may only hold additive particle radiance.
        let cov = clamp(hdr.a, 0.0, 1.0);
        col = select(col, vec3<f32>(0.0), hdr.a <= 0.0) + sky * (1.0 - cov) + additive;
    } else if (ssao_s.a < 0.02 && fog_d > 0.0001) {
        // Empty background pixels with opaque clear_color (depth == 1.0 -> exact ssao_s.a == 0.0).
        let sky_fog = clamp(fog_d * 8.0, 0.0, 0.92);
        col = mix(col, globals.fog_color.rgb, sky_fog);
    }

    if ((globals.params.w & 8u) != 0u) { return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0); }
    let bloom_i = globals.env_post.y;
    var bloom = vec3<f32>(0.0);
    if (bloom_i > 0.001) {
        bloom = textureSample(bloom_tex, hdr_sampler, in.uv).rgb * bloom_i * 0.85;
    }
    let has_bloom = any(bloom > vec3<f32>(0.0));
    let exposure = exp2(globals.env_post.x);
    if solid && coverage <= 0.0 && !additive_only {
        if !has_bloom { return globals.clear_srgb; }
        // Bloom adds display light without adding geometric coverage.
        let clear = clear_linear_with_glow(display_srgb(bloom * exposure));
        return vec4<f32>(linear_to_srgb(clear), globals.clear_srgb.a);
    }

    let graded_hdr = apply_color_grading((col + bloom) * exposure);
    let out_srgb = apply_vignette(display_srgb(graded_hdr), in.uv);
    if solid {
        if additive_only {
            return vec4<f32>(linear_to_srgb(clear_linear_with_glow(out_srgb)), globals.clear_srgb.a);
        }
        let background = globals.clear_srgb.a * (1.0 - coverage);
        let alpha = coverage + background;
        if background <= 0.0 {
            return vec4<f32>(out_srgb * coverage / max(alpha, 1e-5), alpha);
        }
        // Give the uncovered part of the pixel the same Bloom as the clear background.
        var clear = srgb_to_linear(globals.clear_srgb.rgb);
        if has_bloom { clear = clear_linear_with_glow(display_srgb(bloom * exposure)); }
        let foreground = srgb_to_linear(out_srgb) * coverage;
        return vec4<f32>(linear_to_srgb((foreground + clear * background) / alpha), alpha);
    }
    return vec4<f32>(out_srgb, 1.0);
}
