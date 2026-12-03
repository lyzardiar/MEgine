struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var world: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;

@vertex
fn vs_main(@builtin(vertex_index) id: u32, @location(0) uv: vec2<f32>) -> VertexOut {
    // Keep the full-screen triangle free of dynamic local-array indexing on GLES.
    return VertexOut(vec4<f32>(select(-1.0, 3.0, id == 1u), select(1.0, -3.0, id == 2u), 0.0, 1.0), uv);
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(world, nearest, input.uv, 0.0);
}
