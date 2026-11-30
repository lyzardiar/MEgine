struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;

@vertex
fn vs_shadow(@location(0) world: vec2<f32>) -> @builtin(position) vec4<f32> {
    return u.view_proj * vec4<f32>(world, 0.0, 1.0);
}

@fragment
fn fs_shadow() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

struct PointVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) delta: vec2<f32>,
    @location(1) @interpolate(flat) radii: vec2<f32>,
    @location(2) @interpolate(flat) rgb_exponent: vec4<f32>,
    @location(3) @interpolate(flat) transmission: f32,
};

@vertex
fn vs_point(
    @builtin(vertex_index) index: u32,
    @location(0) center_radii: vec4<f32>,
    @location(1) rgb_exponent: vec4<f32>,
    @location(2) transmission: f32,
) -> PointVertex {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let delta = (corner * 2.0 - 1.0) * center_radii.w;
    let world = center_radii.xy + delta;
    return PointVertex(u.view_proj * vec4<f32>(world, 0.0, 1.0), delta, center_radii.zw, rgb_exponent, transmission);
}

fn attenuation(in: PointVertex) -> f32 {
    let d = length(in.delta);
    if (d >= in.radii.y) { return 0.0; }
    if (d <= in.radii.x) { return 1.0; }
    let t = (d - in.radii.x) / (in.radii.y - in.radii.x);
    return pow(max(0.0, 1.0 - t * t * (3.0 - 2.0 * t)), in.rgb_exponent.w);
}

@fragment
fn fs_point(in: PointVertex) -> @location(0) vec4<f32> {
    return vec4<f32>(in.rgb_exponent.rgb * attenuation(in), 0.0);
}

@fragment
fn fs_transmitted(in: PointVertex) -> @location(0) vec4<f32> {
    return vec4<f32>(in.rgb_exponent.rgb * (attenuation(in) * in.transmission), 0.0);
}
