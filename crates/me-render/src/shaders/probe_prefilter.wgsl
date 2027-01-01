//! GPU-resident equirectangular conversion, GGX specular prefilter, and cosine
//! irradiance integration for realtime reflection probes.
//!
//! Works across DX12, Vulkan, Metal, WebGPU, and GLES using fragment shaders only.
//! Face ordering and right-handed basis vectors match `reflection_probe/native.rs::FACES`
//! and `pbr_forward.wgsl::dir_to_equirect_uv` identically.

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

struct PrefilterUniforms {
    roughness: f32,
    sample_count: u32,
    mip_level: u32,
    _pad: u32,
};

@group(0) @binding(0) var src_faces: texture_2d_array<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> params: PrefilterUniforms;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    var uv = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(2.0, 0.0),
        vec2<f32>(0.0, 0.0),
    );
    var out: VsOut;
    out.clip_pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

// Inverse of `pbr_forward.wgsl::dir_to_equirect_uv`.
fn equirect_uv_to_dir(uv: vec2<f32>) -> vec3<f32> {
    let phi = (uv.x - 0.5) * TAU;
    let theta = clamp(uv.y, 0.0, 1.0) * PI;
    let sin_t = sin(theta);
    return vec3<f32>(sin_t * cos(phi), cos(theta), sin_t * sin(phi));
}

// Right-handed face projection matching `native.rs::FACES`:
//   0: (+X, up=+Y, right=+Z)
//   1: (-X, up=+Y, right=-Z)
//   2: (+Y, up=-Z, right=-X)
//   3: (-Y, up=+Z, right=-X)
//   4: (+Z, up=+Y, right=-X)
//   5: (-Z, up=+Y, right=+X)
fn sample_cubemap_faces(direction: vec3<f32>) -> vec3<f32> {
    let a = abs(direction);
    var layer: i32 = 0;
    var depth: f32 = 1.0;
    var right_c: f32 = 0.0;
    var neg_up_c: f32 = 0.0;

    if (a.x >= a.y && a.x >= a.z) {
        if (direction.x >= 0.0) {
            layer = 0;
            depth = direction.x;
            right_c = direction.z;
            neg_up_c = -direction.y;
        } else {
            layer = 1;
            depth = -direction.x;
            right_c = -direction.z;
            neg_up_c = -direction.y;
        }
    } else if (a.y >= a.z) {
        if (direction.y >= 0.0) {
            layer = 2;
            depth = direction.y;
            right_c = -direction.x;
            neg_up_c = direction.z;
        } else {
            layer = 3;
            depth = -direction.y;
            right_c = -direction.x;
            neg_up_c = -direction.z;
        }
    } else {
        if (direction.z >= 0.0) {
            layer = 4;
            depth = direction.z;
            right_c = -direction.x;
            neg_up_c = -direction.y;
        } else {
            layer = 5;
            depth = -direction.z;
            right_c = direction.x;
            neg_up_c = -direction.y;
        }
    }

    let inv_d = 1.0 / max(depth, 1e-6);
    let face_uv = clamp(
        vec2<f32>(right_c, neg_up_c) * (0.5 * inv_d) + vec2<f32>(0.5),
        vec2<f32>(0.0),
        vec2<f32>(1.0),
    );
    return max(textureSampleLevel(src_faces, src_sampler, face_uv, layer, 0.0).rgb, vec3<f32>(0.0));
}

fn radical_inverse_vdc(bits_in: u32) -> f32 {
    var bits = bits_in;
    bits = (bits << 16u) | (bits >> 16u);
    bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
    bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
    bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
    bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
    return f32(bits) * 2.3283064365386963e-10;
}

fn hammersley(i: u32, n: u32) -> vec2<f32> {
    return vec2<f32>(f32(i) / max(f32(n), 1.0), radical_inverse_vdc(i));
}

fn build_basis(n: vec3<f32>) -> mat3x3<f32> {
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tangent = normalize(cross(up, n));
    let bitangent = cross(n, tangent);
    return mat3x3<f32>(tangent, bitangent, n);
}

fn importance_sample_ggx(xi: vec2<f32>, basis: mat3x3<f32>, roughness: f32) -> vec3<f32> {
    let a = max(roughness * roughness, 0.001);
    let phi = TAU * xi.x;
    let cos_theta = sqrt((1.0 - xi.y) / max(1.0 + (a * a - 1.0) * xi.y, 1e-6));
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    let h_local = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
    return normalize(basis * h_local);
}

@fragment
fn fs_equirect_from_cube(in: VsOut) -> @location(0) vec4<f32> {
    let dir = equirect_uv_to_dir(in.uv);
    return vec4<f32>(sample_cubemap_faces(dir), 1.0);
}

@fragment
fn fs_prefilter_ggx(in: VsOut) -> @location(0) vec4<f32> {
    let n = equirect_uv_to_dir(in.uv);
    let basis = build_basis(n);
    let count = max(params.sample_count, 1u);
    let roughness = clamp(params.roughness, 0.02, 1.0);
    var prefiltered = vec3<f32>(0.0);
    var total_weight = 0.0;

    for (var i = 0u; i < count; i = i + 1u) {
        let xi = hammersley(i, count);
        let h = importance_sample_ggx(xi, basis, roughness);
        let l = normalize(2.0 * dot(n, h) * h - n);
        let n_dot_l = max(dot(n, l), 0.0);
        if (n_dot_l > 0.0) {
            prefiltered += sample_cubemap_faces(l) * n_dot_l;
            total_weight += n_dot_l;
        }
    }

    if (total_weight > 1e-5) {
        return vec4<f32>(prefiltered / total_weight, 1.0);
    }
    return vec4<f32>(sample_cubemap_faces(n), 1.0);
}

// Cosine-weighted hemisphere integral divided by PI so uniform radiance L = 1 evaluates to 1.0.
@fragment
fn fs_irradiance(in: VsOut) -> @location(0) vec4<f32> {
    let n = equirect_uv_to_dir(in.uv);
    let basis = build_basis(n);
    let count = max(params.sample_count, 1u);
    var sum = vec3<f32>(0.0);

    for (var i = 0u; i < count; i = i + 1u) {
        let xi = hammersley(i, count);
        let phi = TAU * xi.x;
        let sin_theta = sqrt(xi.y);
        let cos_theta = sqrt(max(1.0 - xi.y, 0.0));
        let sample_local = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
        let dir = normalize(basis * sample_local);
        sum += sample_cubemap_faces(dir);
    }

    return vec4<f32>(sum / f32(count), 1.0);
}
