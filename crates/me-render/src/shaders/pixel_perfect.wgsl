struct CompositeUniform {
    offset: vec2<i32>,
    scale: i32,
    padding: i32,
};

@group(0) @binding(0) var<uniform> u: CompositeUniform;
@group(0) @binding(1) var world: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    // Keep the full-screen triangle free of dynamic local-array indexing on GLES.
    return vec4<f32>(select(-1.0, 3.0, id == 1u), select(-1.0, 3.0, id == 2u), 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let local = vec2<i32>(pixel.xy) - u.offset;
    let size = vec2<i32>(textureDimensions(world));
    if any(local < vec2<i32>(0)) || any(local >= size * u.scale) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return textureLoad(world, local / u.scale, 0);
}
