@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) image: vec4<f32>,
    @location(2) @interpolate(flat) nearest: u32,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, @location(0) bounds: vec4<f32>,
      @location(1) clipped: vec4<f32>, @location(2) image: vec4<f32>,
      @location(3) nearest: u32) -> Vertex {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    var output: Vertex;
    output.position = vec4<f32>(bounds.xy + corner * bounds.zw, 0.0, 1.0);
    output.local = clipped.xy + corner * clipped.zw;
    output.image = image;
    output.nearest = nearest;
    return output;
}

fn premultiplied(p: vec2<i32>) -> vec4<f32> {
    let c = textureLoad(atlas, p, 0);
    return vec4<f32>(c.rgb * c.a, c.a);
}

@fragment
fn fs(in: Vertex) -> @location(0) vec4<f32> {
    // Preserve aspect, and clamp to texel centers so adjacent files never bleed through.
    let extent = in.image.zw;
    let texel = (in.local - 0.5) * max(extent.x, extent.y) + 0.5 * extent;
    if (any(texel < vec2<f32>(0.0)) || any(texel > extent)) {
        return vec4<f32>(0.021, 0.023, 0.026, 1.0);
    }
    let pixel = in.image.xy + clamp(texel, vec2<f32>(0.5), extent - 0.5);
    let grid = vec2<u32>(in.position.xy / 6.0);
    let bg = select(0.035, 0.083, (grid.x + grid.y) % 2u == 0u);
    if (in.nearest != 0u) {
        let c = textureLoad(atlas, vec2<i32>(pixel), 0);
        return vec4<f32>(mix(vec3<f32>(bg), c.rgb, c.a), 1.0);
    }
    let color = textureSampleLevel(atlas, filtering, pixel / vec2<f32>(textureDimensions(atlas)), 0.0);
    // Keep the fast hardware result in solid regions. At a translucent
    // boundary interpolate premultiplied texels so invisible RGB cannot bleed.
    if (color.a <= 0.0 || color.a >= 1.0) {
        return vec4<f32>(mix(vec3<f32>(bg), color.rgb, color.a), 1.0);
    }
    let coord = pixel - 0.5;
    let p0 = vec2<i32>(floor(coord));
    let p1 = min(p0 + vec2<i32>(1), vec2<i32>(in.image.xy + extent) - vec2<i32>(1));
    let t = fract(coord);
    let upper = mix(premultiplied(p0), premultiplied(vec2<i32>(p1.x, p0.y)), t.x);
    let lower = mix(premultiplied(vec2<i32>(p0.x, p1.y)), premultiplied(p1), t.x);
    let filtered = mix(upper, lower, t.y);
    return vec4<f32>(filtered.rgb + vec3<f32>(bg * (1.0 - filtered.a)), 1.0);
}
