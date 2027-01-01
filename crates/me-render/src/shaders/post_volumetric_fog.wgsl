// Ray-marched Volumetric Exponential Height Fog:
// - Half-res quadratic-spaced raymarch with Jimenez IGN jitter
// - CSM directional shadow sampling + Henyey-Greenstein phase anisotropy
// - Local point/spot light scattering (up to 24 lights) + Beer-Lambert integration
// - Full-res bilateral depth-aware upsample and composite

const PI: f32 = 3.14159265359;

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
    taa_jitter_params: vec4<f32>,
    taa_params: vec4<f32>,
    ssr_params_0: vec4<f32>,
    ssr_params_1: vec4<f32>,
    vol_fog_params_0: vec4<f32>, // enabled, density, anisotropy, height_falloff
    vol_fog_params_1: vec4<f32>, // base_height, max_distance, step_count, shadow_strength
    vol_fog_scatter: vec4<f32>,  // scatter_rgb, ambient_intensity
};

struct GpuLocalLight {
    pos_range: vec4<f32>,
    color_intensity: vec4<f32>,
    dir_scale: vec4<f32>,
    offset_shadow: vec4<f32>,
    layers: vec4<u32>,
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

@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_tex: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var vol_fog_half_tex: texture_2d<f32>;
@group(0) @binding(5) var<storage, read> local_lights: array<GpuLocalLight>;
@group(0) @binding(6) var<uniform> globals: FrameGlobals;

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    return wp.xyz * inv_w;
}

fn view_distance(world_pos: vec3<f32>) -> f32 {
    let fwd_len = length(globals.cam_forward.xyz);
    let fwd = select(vec3<f32>(0.0, 0.0, -1.0), globals.cam_forward.xyz / max(fwd_len, 1e-5), fwd_len > 1e-4);
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
}

fn interleaved_gradient_noise(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(px), vec2<f32>(0.06711056, 0.00583715))));
}

fn henyey_greenstein(cos_theta: f32, g_in: f32) -> f32 {
    let g = clamp(g_in, -0.95, 0.95);
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4);
    return min((1.0 - g2) / (4.0 * PI * denom * sqrt(denom)), 4.0);
}

fn cascade_vp(c: u32) -> mat4x4<f32> {
    if (c == 0u) { return globals.light_vp; }
    if (c == 1u) { return globals.csm_vp[0]; }
    if (c == 2u) { return globals.csm_vp[1]; }
    return globals.csm_vp[2];
}

fn sample_csm_visibility(world_pos: vec3<f32>) -> f32 {
    if (globals.dir_light_dir.w < 0.5) {
        return 1.0;
    }
    let view_z = dot(world_pos - globals.camera_pos.xyz, globals.cam_forward.xyz);
    let is_atlas = globals.cam_forward.w >= 1.5;
    var c = 0u;
    if (is_atlas) {
        let splits = globals.csm_splits;
        if (view_z < splits.x) {
            c = 0u;
        } else if (view_z < splits.y) {
            c = 1u;
        } else if (view_z < splits.z) {
            c = 2u;
        } else if (view_z < splits.w) {
            c = 3u;
        } else {
            return 1.0;
        }
    } else if (globals.directional_shadow.w > 0.0 && view_z >= globals.directional_shadow.w) {
        return 1.0;
    }

    let lp = cascade_vp(c) * vec4<f32>(world_pos, 1.0);
    let ndc = lp.xyz / max(lp.w, 1e-5);
    let uv_local = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv_local.x <= 0.002 || uv_local.x >= 0.998 || uv_local.y <= 0.002 || uv_local.y >= 0.998 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let q_off = vec2<f32>(f32(c & 1u) * 0.5, f32(c >> 1u) * 0.5);
    let uv = select(uv_local, q_off + uv_local * 0.5, is_atlas);
    let full_texel = max(globals.amb_ibl.z, 1.0 / 4096.0);
    let pad = full_texel * 1.5;
    let uv_min = select(vec2<f32>(pad), q_off + vec2<f32>(pad), is_atlas);
    let uv_max = select(vec2<f32>(1.0 - pad), q_off + vec2<f32>(0.5 - pad), is_atlas);
    let clamped_uv = clamp(uv, uv_min, uv_max);
    return textureSampleCompareLevel(shadow_tex, shadow_sampler, clamped_uv, ndc.z - 0.0012);
}

fn local_cone_attenuation(light: GpuLocalLight, l_dir: vec3<f32>) -> f32 {
    let scale = light.dir_scale.w;
    if (scale == 0.0) {
        return 1.0;
    }
    let delta = dot(light.dir_scale.xyz, -l_dir) - light.offset_shadow.w;
    let soft = clamp(delta * max(scale, 0.0), 0.0, 1.0);
    let t = select(soft, step(0.0, delta), scale < 0.0);
    return t * t;
}

@fragment
fn fs_vol_fog_march(in: VsOut) -> @location(0) vec4<f32> {
    if (globals.vol_fog_params_0.x < 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let max_px = max(dims - vec2<i32>(1), vec2<i32>(0));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let raw_d = textureLoad(depth_tex, px, 0);
    let is_sky = raw_d >= 0.99995;

    let max_distance = max(globals.vol_fog_params_1.y, 4.0);
    let cam_pos = globals.camera_pos.xyz;
    let sample_uv = (vec2<f32>(px) + vec2<f32>(0.5)) / max(vec2<f32>(dims), vec2<f32>(1.0));
    let far_world = reconstruct_world_pos(sample_uv, select(raw_d, 0.9999, is_sky));
    let to_pt = far_world - cam_pos;
    let pt_len = length(to_pt);
    let ray_dir = select(vec3<f32>(0.0, 0.0, -1.0), to_pt / max(pt_len, 1e-5), pt_len > 1e-4);
    let max_t = select(min(pt_len, max_distance), max_distance, is_sky);

    let density = max(globals.vol_fog_params_0.y, 0.0);
    let anisotropy = globals.vol_fog_params_0.z;
    let height_falloff = max(globals.vol_fog_params_0.w, 0.0);
    let base_height = globals.vol_fog_params_1.x;
    let step_count = clamp(i32(round(globals.vol_fog_params_1.z)), 8, 64);
    let shadow_strength = clamp(globals.vol_fog_params_1.w, 0.0, 1.0);
    let scatter_color = globals.vol_fog_scatter.rgb;
    let ambient_fill = globals.vol_fog_scatter.w * scatter_color * max(globals.amb_ibl.x, 0.0);

    let sun_dir = normalize(-globals.dir_light_dir.xyz);
    let sun_phase = henyey_greenstein(dot(ray_dir, sun_dir), anisotropy);
    let sun_radiance = globals.dir_light_color.rgb * globals.dir_light_color.a * scatter_color * sun_phase;
    let local_count = min(globals.params.x, 24u);
    let jitter = interleaved_gradient_noise(in.clip_pos.xy);
    let inv_steps = 1.0 / f32(step_count);

    var in_scatter = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var i = 0; i < 64; i++) {
        if (i >= step_count) { break; }
        let u0 = f32(i) * inv_steps;
        let u1 = f32(i + 1) * inv_steps;
        let t0 = max_t * u0 * u0;
        let t1 = max_t * u1 * u1;
        let dt = max(t1 - t0, 1e-4);
        let t = mix(t0, t1, jitter);
        let p = cam_pos + ray_dir * t;

        let sigma = density * exp(-max(p.y - base_height, 0.0) * height_falloff);
        if (sigma <= 1e-6) {
            continue;
        }

        let sun_vis = mix(1.0, sample_csm_visibility(p), shadow_strength);
        var step_light = ambient_fill + sun_radiance * sun_vis;

        for (var li = 0u; li < local_count; li++) {
            let light = local_lights[li];
            let to_light = light.pos_range.xyz - p;
            let dist2 = dot(to_light, to_light);
            let range = max(light.pos_range.w, 0.01);
            let range2 = range * range;
            if (dist2 >= range2) { continue; }
            let dist = sqrt(max(dist2, 1e-4));
            let l_dir = to_light / dist;
            let fade = clamp(1.0 - dist2 / range2, 0.0, 1.0);
            let atten = (fade * fade) / max(dist2, 0.25) * local_cone_attenuation(light, l_dir);
            let l_phase = henyey_greenstein(dot(ray_dir, l_dir), anisotropy * 0.5);
            step_light += light.color_intensity.rgb * light.color_intensity.a * scatter_color * (atten * l_phase);
        }

        let step_t = exp(-sigma * dt);
        in_scatter += transmittance * step_light * (1.0 - step_t);
        transmittance *= step_t;
        if (transmittance < 0.01) {
            break;
        }
    }

    return vec4<f32>(in_scatter, clamp(transmittance, 0.0, 1.0));
}

@fragment
fn fs_vol_fog_composite(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(hdr_tex));
    let max_px = max(dims - vec2<i32>(1), vec2<i32>(0));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let hdr = textureLoad(hdr_tex, px, 0);
    if (globals.vol_fog_params_0.x < 0.5) {
        return hdr;
    }

    let center_d = textureLoad(depth_tex, px, 0);
    let center_z = select(view_distance(reconstruct_world_pos(in.uv, center_d)), 10000.0, center_d >= 0.99995);
    let inv_thresh = 1.0 / max(center_z * 0.08, 0.2);

    let half_dims = vec2<i32>(textureDimensions(vol_fog_half_tex));
    let half_max = max(half_dims - vec2<i32>(1), vec2<i32>(0));
    let half_f = in.uv * vec2<f32>(half_dims) - vec2<f32>(0.5);
    let base = vec2<i32>(floor(half_f));
    let frac = fract(half_f);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dy = 0; dy <= 1; dy++) {
        for (var dx = 0; dx <= 1; dx++) {
            let hp = clamp(base + vec2<i32>(dx, dy), vec2<i32>(0), half_max);
            let huv = (vec2<f32>(hp) + vec2<f32>(0.5)) / max(vec2<f32>(half_dims), vec2<f32>(1.0));
            let dpx = clamp(vec2<i32>(huv * vec2<f32>(dims)), vec2<i32>(0), max_px);
            let hd = textureLoad(depth_tex, dpx, 0);
            let hz = select(view_distance(reconstruct_world_pos(huv, hd)), 10000.0, hd >= 0.99995);
            let bil_w = select(1.0 - frac.x, frac.x, dx == 1) * select(1.0 - frac.y, frac.y, dy == 1);
            let dz = abs(hz - center_z) * inv_thresh;
            let w = bil_w / (1.0 + dz * dz * 6.0);
            acc += textureLoad(vol_fog_half_tex, hp, 0) * w;
            wsum += w;
        }
    }
    let fog = acc / max(wsum, 1e-5);
    let cov = clamp(hdr.a, 0.0, 1.0);
    let out_rgb = select(hdr.rgb, hdr.rgb * fog.a + fog.rgb * cov, hdr.a > 0.0);
    return vec4<f32>(out_rgb, hdr.a);
}
