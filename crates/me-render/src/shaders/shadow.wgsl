struct ShadowPassUniform {
    light_vp: mat4x4<f32>,
    wind_params: vec4<f32>, // xy = dir_xz, z = speed, w = gust_strength
    wind_extra: vec4<f32>,  // x = turbulence, y = surface_time, zw = reserved
};
struct GpuDrawObject {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    mr_model: vec4<f32>,
    emissive: vec4<f32>,
    uv_st: vec4<f32>,
    flags: vec4<f32>,
    tex_extra: vec4<f32>, // x=orm_layer, y=emissive_layer, z=alpha_cutoff, w=double_sided
    skin_info: vec4<u32>,
    lod_fade: vec4<f32>,
    wind_sway: vec4<f32>, // x=bend_amp, y=flutter_amp, z=height_pivot_y, w=phase_offset
    clearcoat_aniso: vec4<f32>,
    subsurface_color: vec4<f32>,
    subsurface_params: vec4<f32>,
    morph_info: vec4<u32>,
    lightmap_uv_st: vec4<f32>,
    lightmap_params: vec4<f32>,
    custom_params: array<vec4<f32>, 4>,
};

@group(0) @binding(0) var<uniform> shadow_u: ShadowPassUniform;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;
@group(0) @binding(2) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(3) var mat_sampler: sampler;
@group(0) @binding(4) var<storage, read> skin_matrices: array<mat4x4<f32>>;
@group(0) @binding(5) var<storage, read> morph_deltas: array<MorphDeltaGpu>;
@group(0) @binding(6) var<storage, read> morph_weights: array<f32>;

struct ShadowVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) obj_idx: u32,
};

@vertex
fn vs_shadow_clear(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 1.0, 1.0);
}

fn apply_foliage_wind(
    world_pos: vec3<f32>,
    local_pos: vec3<f32>,
    wind_sway: vec4<f32>,
    wind_params: vec4<f32>,
    wind_extra: vec4<f32>,
) -> vec3<f32> {
    if (wind_sway.x == 0.0 && wind_sway.y == 0.0) {
        return world_pos;
    }
    let h = max(local_pos.y - wind_sway.z, 0.0);
    let bend_mask = min(h * h, 4.0);
    let dir_xz = wind_params.xy;
    let speed = wind_params.z;
    let gust = wind_params.w;
    let turb = wind_extra.x;
    let t = wind_extra.y;
    let phase = dot(world_pos.xz, vec2<f32>(0.73, 0.41)) + wind_sway.w;
    let primary = sin(t * speed * 1.45 + phase);
    let gust_wave = sin(t * speed * 0.55 + dot(world_pos.xz, dir_xz) * 0.25 + wind_sway.w * 0.5) * gust;
    let bend = (primary + gust_wave) * wind_sway.x * bend_mask;
    let flutter = sin(t * speed * 5.2 + dot(local_pos, vec3<f32>(3.7, 2.3, 4.1)) + phase) * wind_sway.y * turb * min(h, 2.0);
    let side = vec2<f32>(-dir_xz.y, dir_xz.x);
    let disp_xz = dir_xz * bend + side * (flutter * 0.6);
    return world_pos + vec3<f32>(disp_xz.x, flutter * 0.35, disp_xz.y);
}

@vertex
fn vs_shadow(
    @location(0) pos: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> ShadowVsOut {
    let obj = objects[inst];
    let mr = eval_morph_delta(vid, obj.skin_info.z, obj.morph_info, pos, vec3<f32>(0.0, 1.0, 0.0));
    let world = obj.model * vec4<f32>(mr.pos, 1.0);
    let swayed = apply_foliage_wind(world.xyz, mr.pos, obj.wind_sway, shadow_u.wind_params, shadow_u.wind_extra);
    return shadow_vout(vec4<f32>(swayed, 1.0), uv, inst, obj.uv_st);
}

@vertex
fn vs_shadow_skinned(
    @location(0) pos: vec3<f32>, @location(2) uv: vec2<f32>,
    @location(4) joints: vec4<u32>, @location(5) weights: vec4<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> ShadowVsOut {
    let obj = objects[inst];
    let mr = eval_morph_delta(vid, obj.skin_info.z, obj.morph_info, pos, vec3<f32>(0.0, 1.0, 0.0));
    let world_skin = obj.model * compute_skin_mat(obj.skin_info, joints, weights);
    let world = world_skin * vec4<f32>(mr.pos, 1.0);
    let swayed = apply_foliage_wind(world.xyz, mr.pos, obj.wind_sway, shadow_u.wind_params, shadow_u.wind_extra);
    return shadow_vout(vec4<f32>(swayed, 1.0), uv, inst, obj.uv_st);
}

fn shadow_vout(world: vec4<f32>, uv: vec2<f32>, inst: u32, uv_st: vec4<f32>) -> ShadowVsOut {
    var out: ShadowVsOut;
    out.clip_pos = shadow_u.light_vp * world;
    out.uv = uv * uv_st.xy + uv_st.zw;
    out.obj_idx = inst;
    return out;
}

@fragment
fn fs_shadow(in: ShadowVsOut) {
    let obj = objects[in.obj_idx];
    let cutoff = obj.tex_extra.z;
    // Derivatives must be evaluated before the material-dependent alpha branch.
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    let fade = obj.lod_fade.x;
    if (fade != 0.0) {
        let p = vec2<u32>(in.clip_pos.xy) & vec2<u32>(3u);
        let q = p.x ^ p.y;
        let b = ((q & 1u) << 3u) | ((p.y & 1u) << 2u) | (q & 2u) | (p.y >> 1u);
        let thr = (f32(b) + 0.5) * 0.0625;
        if ((fade > 0.0 && thr >= fade) || (fade < 0.0 && thr < -fade)) { discard; }
    }
    if (cutoff > 0.001) {
        let albedo_layer = i32(obj.mr_model.w + 0.5);
        let alpha = obj.base_color.a * textureSampleGrad(albedo_array, mat_sampler, in.uv, albedo_layer, uv_dx, uv_dy).a;
        if (alpha < cutoff) {
            discard;
        }
    }
}
