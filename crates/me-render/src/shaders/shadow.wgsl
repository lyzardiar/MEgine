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
};
struct GpuDrawObject {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    mr_model: vec4<f32>,
    emissive: vec4<f32>,
    uv_st: vec4<f32>,
    flags: vec4<f32>,
    tex_extra: vec4<f32>, // x=orm_layer, y=emissive_layer, z=alpha_cutoff, w=double_sided
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;
@group(0) @binding(2) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(3) var mat_sampler: sampler;

struct ShadowVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) obj_idx: u32,
};

@vertex
fn vs_shadow(
    @location(0) pos: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(instance_index) inst: u32,
) -> ShadowVsOut {
    let obj = objects[inst];
    let world = obj.model * vec4<f32>(pos, 1.0);
    var out: ShadowVsOut;
    out.clip_pos = globals.light_vp * world;
    out.uv = uv * obj.uv_st.xy + obj.uv_st.zw;
    out.obj_idx = inst;
    return out;
}

@fragment
fn fs_shadow(in: ShadowVsOut) {
    let obj = objects[in.obj_idx];
    let cutoff = obj.tex_extra.z;
    if (cutoff > 0.001) {
        let albedo_layer = i32(obj.mr_model.w + 0.5);
        let alpha = obj.base_color.a * textureSample(albedo_array, mat_sampler, in.uv, albedo_layer).a;
        if (alpha < cutoff) {
            discard;
        }
    }
}
