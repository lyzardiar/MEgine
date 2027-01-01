struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var shadow_mask: texture_2d<f32>;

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

struct SoftMaskOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_soft_mask(@location(0) xy: vec2<f32>, @location(1) uv: vec2<f32>) -> SoftMaskOut {
    return SoftMaskOut(project(xy), uv);
}

@fragment
fn fs_soft_mask(in: SoftMaskOut) -> @location(0) vec4<f32> {
    // Penumbra triangle: (0,0) origin, (1,0) outer lit, (1,1) inner umbra.
    // Umbra triangle: (1,1) everywhere -> t = 1 -> transmission = 0.
    // WGSL requires edge0 < edge1 in smoothstep.
    let t = clamp(in.uv.y / max(in.uv.x, 1e-5), 0.0, 1.0);
    let transmission = 1.0 - smoothstep(0.0, 1.0, t);
    return vec4<f32>(transmission, transmission, transmission, transmission);
}

struct PointOut {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) radii: vec2<f32>,
    @location(2) @interpolate(flat) rgb_exponent: vec4<f32>,
    @location(3) @interpolate(flat) transmission_height: vec2<f32>,
    @location(4) @interpolate(flat) spot_dir_cos: vec4<f32>,
};

@vertex
fn vs_point(
    @builtin(vertex_index) vid: u32,
    @location(0) center_radii: vec4<f32>,
    @location(1) rgb_exponent: vec4<f32>,
    @location(2) transmission_height: vec2<f32>,
    @location(3) spot_dir_cos: vec4<f32>,
) -> PointOut {
    let corner = vec2<f32>(f32(vid & 1u), f32(vid >> 1u)) * 2.0 - 1.0;
    let offset = corner * center_radii.w;
    return PointOut(project(center_radii.xy + offset), offset, center_radii.zw, rgb_exponent, transmission_height, spot_dir_cos);
}

override shadowed: bool = false;

fn spot_factor(offset: vec2<f32>, spot_dir_cos: vec4<f32>) -> f32 {
    if (spot_dir_cos.z <= -1.5) {
        return 1.0;
    }
    let len = length(offset);
    if (len <= 1e-5) {
        return 1.0;
    }
    let cos_a = clamp(dot(offset / len, spot_dir_cos.xy), -1.0, 1.0);
    if (spot_dir_cos.w <= spot_dir_cos.z) {
        return select(0.0, 1.0, cos_a >= spot_dir_cos.z);
    }
    return smoothstep(spot_dir_cos.z, spot_dir_cos.w, cos_a);
}

fn point_base_energy(in: PointOut) -> vec3<f32> {
    let d = length(in.offset);
    if (d >= in.radii.y) {
        return vec3<f32>(0.0);
    }
    var attenuation = 1.0;
    if (d > in.radii.x) {
        let t = (d - in.radii.x) / (in.radii.y - in.radii.x);
        attenuation = pow(max(0.0, 1.0 - t * t * (3.0 - 2.0 * t)), in.rgb_exponent.w);
    }
    attenuation *= spot_factor(in.offset, in.spot_dir_cos);
    return in.rgb_exponent.rgb * attenuation;
}

fn point_energy(in: PointOut) -> vec3<f32> {
    let scale = select(1.0, in.transmission_height.x, shadowed);
    return point_base_energy(in) * scale;
}

fn soft_shadow_scale(frag_pos: vec2<f32>, transmission: f32) -> f32 {
    let mask = textureLoad(shadow_mask, vec2<i32>(frag_pos), 0).r;
    let strength = 1.0 - transmission;
    return mix(1.0, mask, strength);
}

@fragment
fn fs_point(in: PointOut) -> @location(0) vec4<f32> {
    return vec4<f32>(point_energy(in), 0.0);
}

@fragment
fn fs_point_soft(in: PointOut) -> @location(0) vec4<f32> {
    let scale = soft_shadow_scale(in.position.xy, in.transmission_height.x);
    return vec4<f32>(point_base_energy(in) * scale, 0.0);
}

struct DirectionalOut {
    @location(0) flat_energy: vec4<f32>,
    @location(1) basis_0: vec4<f32>,
    @location(2) basis_1: vec4<f32>,
    @location(3) basis_2: vec4<f32>,
};

fn directional_pack(energy: vec3<f32>, incoming: vec3<f32>) -> DirectionalOut {
    return DirectionalOut(
        vec4<f32>(energy, 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_0), 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_1), 0.0),
        vec4<f32>(energy * dot(incoming, LIGHT_BASIS_2), 0.0),
    );
}

@fragment
fn fs_stencil_directional() -> DirectionalOut {
    let zero = vec4<f32>(0.0);
    return DirectionalOut(zero, zero, zero, zero);
}

@fragment
fn fs_point_directional(in: PointOut) -> DirectionalOut {
    let energy = point_energy(in);
    let incoming = normalize(vec3<f32>(-in.offset, max(in.transmission_height.y, 0.05)));
    return directional_pack(energy, incoming);
}

@fragment
fn fs_point_directional_soft(in: PointOut) -> DirectionalOut {
    let scale = soft_shadow_scale(in.position.xy, in.transmission_height.x);
    let energy = point_base_energy(in) * scale;
    let incoming = normalize(vec3<f32>(-in.offset, max(in.transmission_height.y, 0.05)));
    return directional_pack(energy, incoming);
}

struct FreeformOut {
    @builtin(position) position: vec4<f32>,
    @location(0) dir_hint: vec2<f32>,
    @location(1) falloff: f32,
    @location(2) @interpolate(flat) rgb_exponent: vec4<f32>,
    @location(3) @interpolate(flat) transmission_height: vec2<f32>,
};

@vertex
fn vs_freeform(
    @location(0) xy: vec2<f32>,
    @location(1) dir_hint: vec2<f32>,
    @location(2) rgb_exponent: vec4<f32>,
    @location(3) falloff_trans_height: vec3<f32>,
) -> FreeformOut {
    return FreeformOut(project(xy), dir_hint, falloff_trans_height.x, rgb_exponent, falloff_trans_height.yz);
}

fn freeform_base_energy(in: FreeformOut) -> vec3<f32> {
    let attenuation = pow(clamp(in.falloff, 0.0, 1.0), in.rgb_exponent.w);
    return in.rgb_exponent.rgb * attenuation;
}

@fragment
fn fs_freeform(in: FreeformOut) -> @location(0) vec4<f32> {
    let scale = select(1.0, in.transmission_height.x, shadowed);
    return vec4<f32>(freeform_base_energy(in) * scale, 0.0);
}

@fragment
fn fs_freeform_soft(in: FreeformOut) -> @location(0) vec4<f32> {
    let scale = soft_shadow_scale(in.position.xy, in.transmission_height.x);
    return vec4<f32>(freeform_base_energy(in) * scale, 0.0);
}

@fragment
fn fs_freeform_directional(in: FreeformOut) -> DirectionalOut {
    let scale = select(1.0, in.transmission_height.x, shadowed);
    let energy = freeform_base_energy(in) * scale;
    let incoming = normalize(vec3<f32>(-in.dir_hint, max(in.transmission_height.y, 0.05)));
    return directional_pack(energy, incoming);
}

@fragment
fn fs_freeform_directional_soft(in: FreeformOut) -> DirectionalOut {
    let scale = soft_shadow_scale(in.position.xy, in.transmission_height.x);
    let energy = freeform_base_energy(in) * scale;
    let incoming = normalize(vec3<f32>(-in.dir_hint, max(in.transmission_height.y, 0.05)));
    return directional_pack(energy, incoming);
}
