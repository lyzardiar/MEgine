struct ShadowPassUniform {
    light_vp: mat4x4<f32>,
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
};

@group(0) @binding(0) var<uniform> shadow_u: ShadowPassUniform;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;
@group(0) @binding(2) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(3) var mat_sampler: sampler;
@group(0) @binding(4) var<storage, read> skin_matrices: array<mat4x4<f32>>;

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

@vertex
fn vs_shadow(
    @location(0) pos: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(instance_index) inst: u32,
) -> ShadowVsOut {
    let obj = objects[inst];
    return shadow_vout(obj.model * vec4<f32>(pos, 1.0), uv, inst, obj.uv_st);
}

@vertex
fn vs_shadow_skinned(
    @location(0) pos: vec3<f32>, @location(2) uv: vec2<f32>,
    @location(4) joints: vec4<u32>, @location(5) weights: vec4<f32>,
    @builtin(instance_index) inst: u32,
) -> ShadowVsOut {
    let obj = objects[inst];
    let world_skin = obj.model * compute_skin_mat(obj.skin_info, joints, weights);
    return shadow_vout(world_skin * vec4<f32>(pos, 1.0), uv, inst, obj.uv_st);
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
