// Local reflection probe blending, box projection, and stacked-band sampling helpers.

struct ProbeBlend {
    first: u32,
    second: u32,
    a: f32,
    b: f32,
};

fn probe_sphere(band: u32) -> vec4<f32> {
    if band == 0u { return globals.reflection_probe; }
    return globals.extra_reflection_probes[band - 1u];
}

fn box_project_reflection(pos: vec3<f32>, r: vec3<f32>, probe_pos: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>) -> vec3<f32> {
    let fallback_r = select(vec3<f32>(-1e-6), vec3<f32>(1e-6), r >= vec3<f32>(0.0));
    let safe_r = select(r, fallback_r, abs(r) < vec3<f32>(1e-6));
    let inv_r = 1.0 / safe_r;
    let t_max_planes = (bmax - pos) * inv_r;
    let t_min_planes = (bmin - pos) * inv_r;
    let t_far = max(t_max_planes, t_min_planes);
    let dist = min(min(t_far.x, t_far.y), t_far.z);
    if dist <= 0.0 { return r; }
    let corrected = (pos + r * dist) - probe_pos;
    let len = length(corrected);
    if len <= 1e-5 { return r; }
    return corrected / len;
}

fn probe_box_weight(pos: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>, blend_distance: f32) -> f32 {
    let half_ext = (bmax - bmin) * 0.5;
    let center = (bmax + bmin) * 0.5;
    let delta = half_ext - abs(pos - center);
    let edge_dist = min(min(delta.x, delta.y), delta.z);
    if edge_dist <= 0.0 { return 0.0; }
    if blend_distance <= 1e-4 { return 1.0; }
    return smoothstep(0.0, blend_distance, edge_dist);
}

fn probe_weight_band(pos: vec3<f32>, band: u32) -> f32 {
    let sphere = probe_sphere(band);
    if sphere.w <= 0.0 { return 0.0; }
    let bmin = globals.reflection_probe_boxes_min[band];
    if bmin.w > 0.5 {
        let bmax = globals.reflection_probe_boxes_max[band];
        return probe_box_weight(pos, bmin.xyz, bmax.xyz, bmax.w);
    }
    return 1.0 - smoothstep(0.0, 1.0, distance(pos, sphere.xyz) / sphere.w);
}

fn probe_spec_uv(pos: vec3<f32>, r_dir: vec3<f32>, band: u32) -> vec2<f32> {
    let bmin = globals.reflection_probe_boxes_min[band];
    if bmin.w > 0.5 {
        let bmax = globals.reflection_probe_boxes_max[band];
        let sphere = probe_sphere(band);
        return dir_to_equirect_uv(box_project_reflection(pos, r_dir, sphere.xyz, bmin.xyz, bmax.xyz));
    }
    return dir_to_equirect_uv(r_dir);
}

// Bands follow ascending slot order unless remapped. Strict comparison keeps ties stable.
fn probe_blend(pos: vec3<f32>, count: u32) -> ProbeBlend {
    var best = ProbeBlend(0u, 0u, probe_weight_band(pos, 0u), 0.0);
    for (var band = 1u; band < count; band++) {
        let weight = probe_weight_band(pos, band);
        if weight > best.a {
            best = ProbeBlend(band, best.first, weight, best.a);
        } else if weight > best.b {
            best.second = band;
            best.b = weight;
        }
    }
    return best;
}

fn sample_probe(uv: vec2<f32>, mip: f32, band: u32, count: u32) -> vec3<f32> {
    if count == 1u { return textureSampleLevel(reflection_probe_tex, env_sampler, uv, mip).rgb; }
    // Each prefiltered band is 256 rows at level 0. Keep Repeat U, clamp V to
    // texel centers in that band. Only the poles need separate trilinear taps.
    let inset = exp2(ceil(mip)) * (0.5 / 256.0);
    let v = clamp(uv.y, inset, 1.0 - inset);
    let coord = vec2<f32>(uv.x, (f32(band) + v) / f32(count));
    if v == uv.y || fract(mip) == 0.0 {
        return textureSampleLevel(reflection_probe_tex, env_sampler, coord, mip).rgb;
    }
    let fine_v = clamp(uv.y, inset * 0.5, 1.0 - inset * 0.5);
    let fine_coord = vec2<f32>(uv.x, (f32(band) + fine_v) / f32(count));
    let fine = textureSampleLevel(reflection_probe_tex, env_sampler, fine_coord, floor(mip)).rgb;
    let coarse = textureSampleLevel(reflection_probe_tex, env_sampler, coord, ceil(mip)).rgb;
    return mix(fine, coarse, fract(mip));
}
