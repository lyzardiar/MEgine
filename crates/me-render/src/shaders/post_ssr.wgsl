// Screen-Space Reflections (SSR):
// - Reuses decal_receiver_layers MRT (R=layer, GB=octahedral normal, A=packed 6-bit R + 5-bit M)
// - Half-res linear raymarch with Jimenez IGN jitter + 5-step binary refinement
// - Full-res bilateral depth-aware Fresnel composite preserving forward IBL/probes on miss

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
    ssr_params_0: vec4<f32>, // enabled, intensity, max_distance, max_roughness
    ssr_params_1: vec4<f32>, // thickness, max_steps, internal_w, internal_h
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

@group(0) @binding(0) var opaque_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var receiver_tex: texture_2d<f32>;
@group(0) @binding(3) var ssr_trace_tex: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var<uniform> globals: FrameGlobals;

fn decal_oct_decode(p: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(p.x, p.y, 1.0 - abs(p.x) - abs(p.y));
    if (v.z < 0.0) {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        v.x = (1.0 - abs(p.y)) * sx;
        v.y = (1.0 - abs(p.x)) * sy;
    }
    let len2 = dot(v, v);
    return select(vec3<f32>(0.0, 1.0, 0.0), v * inverseSqrt(max(len2, 1e-12)), len2 > 1e-12);
}

fn decal_unpack_rm(packed: f32) -> vec2<f32> {
    let code = u32(clamp(round(packed), 0.0, 2047.0));
    let r = f32((code >> 5u) & 63u) / 63.0;
    let m = f32(code & 31u) / 31.0;
    return vec2<f32>(clamp(r, 0.045, 1.0), clamp(m, 0.0, 1.0));
}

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

fn project_uv_depth(world_pos: vec3<f32>) -> vec3<f32> {
    let clip = globals.view_proj * vec4<f32>(world_pos, 1.0);
    if (clip.w <= 1e-4) {
        return vec3<f32>(-1.0, -1.0, -1.0);
    }
    let ndc = clip.xyz / clip.w;
    return vec3<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, ndc.z);
}

fn edge_fade(uv: vec2<f32>) -> f32 {
    let e = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    return smoothstep(0.0, 0.08, e);
}

@fragment
fn fs_ssr_trace(in: VsOut) -> @location(0) vec4<f32> {
    if (globals.ssr_params_0.x < 0.5) {
        return vec4<f32>(0.0);
    }
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let max_px = max(dims - vec2<i32>(1), vec2<i32>(0));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let rec = textureLoad(receiver_tex, px, 0);
    if (rec.r < 0.5) {
        return vec4<f32>(0.0);
    }
    let depth = textureLoad(depth_tex, px, 0);
    if (depth >= 0.99995) {
        return vec4<f32>(0.0);
    }
    let rm = decal_unpack_rm(rec.a);
    let roughness = rm.x;
    let max_rough = max(globals.ssr_params_0.w, 0.05);
    if (roughness > max_rough) {
        return vec4<f32>(0.0);
    }

    let sample_uv = (vec2<f32>(px) + vec2<f32>(0.5)) / max(vec2<f32>(dims), vec2<f32>(1.0));
    let world_pos = reconstruct_world_pos(sample_uv, depth);
    let v_dir = normalize(globals.camera_pos.xyz - world_pos);
    let normal = decal_oct_decode(rec.gb);
    let r_dir = reflect(-v_dir, normal);
    let facing_dot = dot(r_dir, normal);
    if (facing_dot <= 0.0) {
        return vec4<f32>(0.0);
    }

    let max_dist = max(globals.ssr_params_0.z, 1.0);
    let base_thickness = max(globals.ssr_params_1.x, 0.01);
    let steps = clamp(i32(round(globals.ssr_params_1.y)), 8, 64);
    let step_len = max_dist / f32(steps);
    let jitter = interleaved_gradient_noise(in.clip_pos.xy);
    let origin = world_pos + normal * max(base_thickness * 0.15, 0.02);

    var prev_t = 0.0;
    var curr_t = step_len * (0.25 + jitter * 0.75);
    var hit = false;
    var hit_uv = vec2<f32>(0.0);
    var hit_t = max_dist;

    for (var i = 0; i < 64; i++) {
        if (i >= steps) { break; }
        let ray_pos = origin + r_dir * curr_t;
        let proj = project_uv_depth(ray_pos);
        if (proj.x < 0.0 || proj.x > 1.0 || proj.y < 0.0 || proj.y > 1.0 || proj.z <= 0.0 || proj.z >= 1.0) {
            break;
        }
        let spx = clamp(vec2<i32>(proj.xy * vec2<f32>(dims)), vec2<i32>(0), max_px);
        let scene_d = textureLoad(depth_tex, spx, 0);
        if (scene_d < 0.99995 && proj.z >= scene_d) {
            let ray_z = view_distance(ray_pos);
            let scene_z = view_distance(reconstruct_world_pos(proj.xy, scene_d));
            let dz = ray_z - scene_z;
            let thick = base_thickness * (1.0 + curr_t * 0.08);
            if (dz >= -0.02 && dz <= thick) {
                hit = true;
                var lo = prev_t;
                var hi = curr_t;
                for (var b = 0; b < 5; b++) {
                    let mid = 0.5 * (lo + hi);
                    let mp = project_uv_depth(origin + r_dir * mid);
                    let mpx = clamp(vec2<i32>(mp.xy * vec2<f32>(dims)), vec2<i32>(0), max_px);
                    let md = textureLoad(depth_tex, mpx, 0);
                    if (mp.z >= md) { hi = mid; } else { lo = mid; }
                }
                hit_t = hi;
                let hp = project_uv_depth(origin + r_dir * hi);
                hit_uv = clamp(hp.xy, vec2<f32>(0.0), vec2<f32>(1.0));
                break;
            }
        }
        prev_t = curr_t;
        curr_t += step_len;
    }

    if (!hit) {
        return vec4<f32>(0.0);
    }
    let hit_rgb = max(textureSampleLevel(opaque_tex, linear_sampler, hit_uv, 0.0).rgb, vec3<f32>(0.0));
    let rough_fade = smoothstep(max_rough, max_rough * 0.45, roughness);
    let dist_fade = smoothstep(max_dist, max_dist * 0.65, hit_t);
    let scr_fade = edge_fade(hit_uv);
    let fwd_len = length(globals.cam_forward.xyz);
    let cam_fwd = select(vec3<f32>(0.0, 0.0, -1.0), globals.cam_forward.xyz / max(fwd_len, 1e-5), fwd_len > 1e-4);
    let ray_fade = smoothstep(-0.35, 0.25, dot(r_dir, cam_fwd));
    let confidence = clamp(rough_fade * dist_fade * scr_fade * ray_fade, 0.0, 1.0);
    return vec4<f32>(hit_rgb, confidence);
}

@fragment
fn fs_ssr_composite(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(opaque_tex));
    let max_px = max(dims - vec2<i32>(1), vec2<i32>(0));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), max_px);
    let opaque = textureLoad(opaque_tex, px, 0);
    if (globals.ssr_params_0.x < 0.5) {
        return opaque;
    }
    let rec = textureLoad(receiver_tex, px, 0);
    if (rec.r < 0.5) {
        return opaque;
    }
    let center_d = textureLoad(depth_tex, px, 0);
    if (center_d >= 0.99995) {
        return opaque;
    }

    let half_dims = vec2<i32>(textureDimensions(ssr_trace_tex));
    let half_max = max(half_dims - vec2<i32>(1), vec2<i32>(0));
    let half_f = in.uv * vec2<f32>(half_dims) - vec2<f32>(0.5);
    let base = vec2<i32>(floor(half_f));
    let frac = fract(half_f);
    let center_z = view_distance(reconstruct_world_pos(in.uv, center_d));
    let inv_thresh = 1.0 / max(center_z * 0.05, 0.05);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dy = 0; dy <= 1; dy++) {
        for (var dx = 0; dx <= 1; dx++) {
            let hp = clamp(base + vec2<i32>(dx, dy), vec2<i32>(0), half_max);
            let huv = (vec2<f32>(hp) + vec2<f32>(0.5)) / max(vec2<f32>(half_dims), vec2<f32>(1.0));
            let dpx = clamp(vec2<i32>(huv * vec2<f32>(dims)), vec2<i32>(0), max_px);
            let hd = textureLoad(depth_tex, dpx, 0);
            let hz = view_distance(reconstruct_world_pos(huv, hd));
            let bil_w = select(1.0 - frac.x, frac.x, dx == 1) * select(1.0 - frac.y, frac.y, dy == 1);
            let dz = abs(hz - center_z) * inv_thresh;
            let w = bil_w / (1.0 + dz * dz * 8.0);
            acc += textureLoad(ssr_trace_tex, hp, 0) * w;
            wsum += w;
        }
    }
    let trace = acc / max(wsum, 1e-5);
    let confidence = clamp(trace.a, 0.0, 1.0);
    if (confidence <= 0.001) {
        return opaque;
    }

    let rm = decal_unpack_rm(rec.a);
    let metallic = rm.y;
    let normal = decal_oct_decode(rec.gb);
    let world_pos = reconstruct_world_pos(in.uv, center_d);
    let v_dir = normalize(globals.camera_pos.xyz - world_pos);
    let n_dot_v = clamp(dot(normal, v_dir), 0.0, 1.0);
    let f0 = mix(0.04, 0.85, metallic);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - n_dot_v, 5.0);
    let blend = clamp(confidence * fresnel * globals.ssr_params_0.y, 0.0, 0.90);
    return vec4<f32>(mix(opaque.rgb, trace.rgb, blend), opaque.a);
}

// MSAA only
@group(0) @binding(0) var receiver_msaa: texture_multisampled_2d<f32>;

@fragment
fn fs_resolve_receiver_msaa(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(receiver_msaa));
    let px = clamp(vec2<i32>(pos.xy), vec2<i32>(0), max(dims - vec2<i32>(1), vec2<i32>(0)));
    return textureLoad(receiver_msaa, px, 0);
}
