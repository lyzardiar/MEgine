// Resolve 4x MSAA Depth32Float into single-sample Depth32Float (closest subsample min-depth)
// for SSAO, depth coverage, and editor depth-tested overlays.

@group(0) @binding(0) var depth_ms: texture_depth_multisampled_2d;

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));
    return vec4<f32>(pos[vid], 0.0, 1.0);
}

@fragment
fn fs_resolve(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
    let dims = vec2<i32>(textureDimensions(depth_ms));
    let px = clamp(vec2<i32>(pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let d0 = textureLoad(depth_ms, px, 0);
    let d1 = textureLoad(depth_ms, px, 1);
    let d2 = textureLoad(depth_ms, px, 2);
    let d3 = textureLoad(depth_ms, px, 3);
    return min(min(d0, d1), min(d2, d3));
}
