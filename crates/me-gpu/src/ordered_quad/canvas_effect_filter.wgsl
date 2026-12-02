struct FilterRect {
    @location(0) edges: vec4<u32>,
    @location(1) width: f32,
};

struct FilterPoint {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) edges: vec4<i32>,
    @location(1) @interpolate(flat) width: f32,
};

@group(0) @binding(0) var coverage: texture_2d<f32>;
@group(0) @binding(1) var horizontal: texture_2d<f32>;

@vertex
fn vs_filter(@builtin(vertex_index) index: u32, rect: FilterRect) -> FilterPoint {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let pixel = mix(vec2<f32>(rect.edges.xy), vec2<f32>(rect.edges.zw), corner);
    let uv = pixel / vec2<f32>(textureDimensions(coverage));
    return FilterPoint(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0),
        vec4<i32>(rect.edges), rect.width);
}

@fragment
fn fs_horizontal(in: FilterPoint) -> @location(0) vec2<f32> {
    let p = vec2<i32>(in.position.xy);
    let lo = i32(floor(in.width));
    let hi = i32(ceil(in.width));
    var small = 0.0;
    var large = 0.0;
    for (var x = max(p.x - hi, in.edges.x); x <= min(p.x + hi, in.edges.z - 1); x += 1) {
        let alpha = textureLoad(coverage, vec2<i32>(x, p.y), 0).r;
        large = max(large, alpha);
        if (abs(x - p.x) <= lo) { small = max(small, alpha); }
    }
    return vec2<f32>(small, large);
}

@fragment
fn fs_vertical(in: FilterPoint) -> @location(0) f32 {
    let p = vec2<i32>(in.position.xy);
    let lo = i32(floor(in.width));
    let hi = i32(ceil(in.width));
    var small = 0.0;
    var large = 0.0;
    for (var y = max(p.y - hi, in.edges.y); y <= min(p.y + hi, in.edges.w - 1); y += 1) {
        let alpha = textureLoad(horizontal, vec2<i32>(p.x, y), 0).rg;
        large = max(large, alpha.g);
        if (abs(y - p.y) <= lo) { small = max(small, alpha.r); }
    }
    return max(mix(small, large, fract(in.width)) - textureLoad(coverage, p, 0).r, 0.0);
}
