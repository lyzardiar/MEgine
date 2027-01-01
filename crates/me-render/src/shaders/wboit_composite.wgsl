// Fullscreen composite for McGuire-Bavoil Weighted Blended OIT.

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

@group(0) @binding(0) var accum_tex: texture_2d<f32>;
@group(0) @binding(1) var reveal_tex: texture_2d<f32>;

@fragment
fn fs_wboit_composite(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(accum_tex));
    let px = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
    let reveal = textureLoad(reveal_tex, px, 0).r;
    if (reveal >= 0.9999) {
        discard;
    }
    let accum = textureLoad(accum_tex, px, 0);
    if (accum.a <= 1e-5) {
        discard;
    }
    let avg = clamp(accum.rgb / accum.a, vec3<f32>(0.0), vec3<f32>(65504.0));
    let coverage = clamp(1.0 - reveal, 0.0, 1.0);
    return vec4<f32>(avg, coverage);
}
