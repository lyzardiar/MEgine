struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;

fn project(xy: vec2<f32>) -> vec4<f32> {
    return u.view_proj * vec4<f32>(xy, 0.0, 1.0);
}

@vertex
fn vs_stencil(@location(0) xy: vec2<f32>) -> @builtin(position) vec4<f32> {
    return project(xy);
}

@fragment
fn fs_stencil() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

struct PointOut {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) radii: vec2<f32>,
    @location(2) @interpolate(flat) rgb_exponent: vec4<f32>,
    @location(3) @interpolate(flat) transmission_height: vec2<f32>,
};

@vertex
fn vs_point(@builtin(vertex_index) vid: u32, @location(0) center_radii: vec4<f32>,
    @location(1) rgb_exponent: vec4<f32>, @location(2) transmission_height: vec2<f32>) -> PointOut {
    let corner = vec2<f32>(f32(vid & 1u), f32(vid >> 1u)) * 2.0 - 1.0;
    let offset = corner * center_radii.w;
    return PointOut(project(center_radii.xy + offset), offset, center_radii.zw, rgb_exponent, transmission_height);
}

override shadowed: bool = false;

fn point_energy(in: PointOut) -> vec3<f32> {
    let d = length(in.offset);
    if (d >= in.radii.y) {
        return vec3<f32>(0.0);
    }
    var attenuation = 1.0;
    if (d > in.radii.x) {
        let t = (d - in.radii.x) / (in.radii.y - in.radii.x);
        attenuation = pow(max(0.0, 1.0 - t * t * (3.0 - 2.0 * t)), in.rgb_exponent.w);
    }
    let scale = select(1.0, in.transmission_height.x, shadowed);
    return in.rgb_exponent.rgb * (attenuation * scale);
}

@fragment
fn fs_point(in: PointOut) -> @location(0) vec4<f32> {
    return vec4<f32>(point_energy(in), 0.0);
}

struct DirectionalOut {
    @location(0) flat_energy: vec4<f32>,
    @location(1) basis_0: vec4<f32>,
    @location(2) basis_1: vec4<f32>,
    @location(3) basis_2: vec4<f32>,
};

@fragment
fn fs_stencil_directional() -> DirectionalOut {
    let zero = vec4<f32>(0.0);
    return DirectionalOut(zero, zero, zero, zero);
}

@fragment
fn fs_point_directional(in: PointOut) -> DirectionalOut {
    let energy = point_energy(in);
    let incoming = normalize(vec3<f32>(-in.offset, in.transmission_height.y));
    return DirectionalOut(
        vec4<f32>(energy, 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_0), 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_1), 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_2), 0.0),
    );
}
