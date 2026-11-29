struct FrameGlobals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    params: vec4<u32>,
};
struct GpuDrawObject {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    mr_model: vec4<f32>,
    emissive: vec4<f32>,
    uv_st: vec4<f32>,
    flags: vec4<f32>,
};
@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;

@vertex
fn vs_shadow(@location(0) pos: vec3<f32>, @builtin(instance_index) inst: u32) -> @builtin(position) vec4<f32> {
    let world = objects[inst].model * vec4<f32>(pos, 1.0);
    return globals.light_vp * world;
}
