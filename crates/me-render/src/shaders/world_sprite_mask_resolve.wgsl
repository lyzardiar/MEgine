@group(0) @binding(0) var world_color: texture_2d<f32>;
@group(0) @binding(1) var world_coverage: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_copy(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(world_color, vec2<i32>(position.xy), 0);
}

@fragment
fn fs_inside(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    if textureLoad(world_coverage, pixel, 0).r == 0.0 { discard; }
    return textureLoad(world_color, pixel, 0);
}

@fragment
fn fs_outside(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    if textureLoad(world_coverage, pixel, 0).r != 0.0 { discard; }
    return textureLoad(world_color, pixel, 0);
}
