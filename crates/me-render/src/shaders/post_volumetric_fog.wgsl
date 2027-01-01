// Ray-marched Volumetric Exponential Height Fog:
// - Half-res quadratic-spaced raymarch with Jimenez IGN jitter
// - CSM directional shadow sampling + Henyey-Greenstein phase anisotropy
// - Local point/spot light scattering (up to 24 lights) + Beer-Lambert integration
// - Full-res bilateral depth-aware upsample and composite

const PI: f32 = 3.14159265359;

@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_tex: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var vol_fog_half_tex: texture_2d<f32>;
@group(0) @binding(5) var<storage, read> local_lights: array<GpuLocalLight>;
@group(0) @binding(6) var<uniform> globals: FrameGlobals;

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    return reconstruct_world_pos_from_ivp(uv, depth, globals.inv_view_proj);
}

fn view_distance(world_pos: vec3<f32>) -> f32 {
    let fwd = safe_normalize_vec3(globals.cam_forward.xyz, vec3<f32>(0.0, 0.0, -1.0));
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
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

    let sun_dir = safe_normalize_vec3(-globals.dir_light_dir.xyz, vec3<f32>(0.0, 1.0, 0.0));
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
    // Preserve empty sky / clear-background pixels (hdr.a <= 0.0) so tonemap_agx applies analytical
    // sky fog without double-counting in-scattering as additive particle radiance.
    if (globals.vol_fog_params_0.x < 0.5 || hdr.a <= 0.0) {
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
    return vec4<f32>(hdr.rgb * fog.a + fog.rgb * cov, hdr.a);
}
