const INV_PI: f32 = 0.31830988618;
const INV_TAU: f32 = 0.15915494309;
const LOCAL_SHADOW_PLANE_EPSILON: f32 = 1.2e-7;

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>, // xyz direction, w enables directional shadow sampling
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>, // rgb=linear fog color, w=fog_density (0=disabled)
    env_post: vec4<f32>,  // x=exposure_ev, y=bloom_intensity, z=bloom_threshold, w=ssao_radius
    amb_ibl: vec4<f32>,   // x=ambient_intensity, y=ibl_intensity, z=shadow_texel_size, w=sky_exposure
    params: vec4<u32>,    // x=local_light_count, y=debug_mode, z=tonemap_mode, w=output flags (bits 0..3), probe count (bits 4..6)
    urp_params: vec4<f32>,// x=mip_lod_bias, y=ssao_intensity, z=ssao_direct_strength, w=cas_sharpness
    urp_extra: vec4<f32>, // x=shadow_softness, y=aa_enabled, z=solid_clear, w=additive_particles
    local_shadow_vp: array<array<mat4x4<f32>, 6>, 8>,
    clear_srgb: vec4<f32>,
    csm_vp: array<mat4x4<f32>, 3>,
    csm_splits: vec4<f32>,
    cam_forward: vec4<f32>,
    directional_shadow: vec4<f32>,
    reflection_probe: vec4<f32>,
    environment_mip_counts: vec2<u32>,
    surface_time: f32,
    emissive_scale: f32,
    extra_reflection_probes: array<vec4<f32>, 3>,
    dof_params: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
    motion_blur_params: vec4<f32>,
    light_layer_masks: vec4<u32>,
    color_grading_params: vec4<f32>,
    color_grading_lift: vec4<f32>,
    color_grading_gamma: vec4<f32>,
    color_grading_gain: vec4<f32>,
    vignette_params: vec4<f32>,
    vignette_color: vec4<f32>,
    reflection_probe_boxes_min: array<vec4<f32>, 4>,
    reflection_probe_boxes_max: array<vec4<f32>, 4>,
    sky_params: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_ground: vec4<f32>,
    wind_params: vec4<f32>,
    wind_extra: vec4<f32>,
    cluster_params_0: vec4<f32>,
    cluster_params_1: vec4<u32>,
    unjittered_view_proj: mat4x4<f32>,
    taa_jitter_params: vec4<f32>,
    taa_params: vec4<f32>,
    ssr_params_0: vec4<f32>,
    ssr_params_1: vec4<f32>,
    vol_fog_params_0: vec4<f32>,
    vol_fog_params_1: vec4<f32>,
    vol_fog_scatter: vec4<f32>,
};
struct GpuLocalLight {
    pos_range: vec4<f32>,
    color_intensity: vec4<f32>,
    dir_scale: vec4<f32>, // spot direction and cone scale, or point shadow weight in x with zero scale
    offset_shadow: vec4<f32>,
    layers: vec4<u32>,
};
struct GpuDrawObject {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    mr_model: vec4<f32>,  // x=metallic, y=roughness, z=shading_model, w=albedo_tex_layer
    emissive: vec4<f32>,  // xyz=emissive, w=normal_tex_layer
    uv_st: vec4<f32>,     // xy=tiling, zw=offset
    flags: vec4<f32>,     // x=receive_shadows(1/0), y=normal_scale, z=cast_shadows_mode, w=reserved
    tex_extra: vec4<f32>, // x=orm_tex_layer, y=emissive_tex_layer, z=alpha_cutoff, w=double_sided
    skin_info: vec4<u32>,
    lod_fade: vec4<f32>,  // x=cross-fade factor (0=solid, >0=outgoing keep, <0=incoming complement)
    wind_sway: vec4<f32>, // x=bend_amp, y=flutter_amp, z=height_pivot_y, w=phase_offset
    clearcoat_aniso: vec4<f32>,   // x=clearcoat, y=clearcoat_roughness, z=anisotropy, w=anisotropy_rotation
    subsurface_color: vec4<f32>,  // rgb=linear subsurface tint, w=subsurface_strength
    subsurface_params: vec4<f32>, // x=wrap, y=thickness, z=clearcoat_normal_tex_layer, w=reserved
    morph_info: vec4<u32>,        // x=delta_base, y=vertex_count, z=weight_offset, w=target_count
    lightmap_uv_st: vec4<f32>,    // xy=uv2 scale, zw=uv2 offset
    lightmap_params: vec4<f32>,   // x=enabled(0/1), y=slice, z=mode(0=IndirectOnly,1=FullBaked), w=intensity
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;
@group(0) @binding(2) var<storage, read> local_lights: array<GpuLocalLight>;
@group(0) @binding(3) var shadow_tex: texture_depth_2d;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;
@group(0) @binding(5) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(6) var normal_array: texture_2d_array<f32>;
@group(0) @binding(7) var mat_sampler: sampler;
@group(0) @binding(8) var orm_array: texture_2d_array<f32>;
@group(0) @binding(9) var emissive_array: texture_2d_array<f32>;
@group(0) @binding(10) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(11) var env_sampler: sampler;
@group(0) @binding(12) var local_shadow_array: texture_depth_2d_array;
@group(0) @binding(13) var<storage, read> skin_matrices: array<mat4x4<f32>>;
@group(0) @binding(14) var reflection_probe_tex: texture_2d<f32>;
@group(0) @binding(15) var<storage, read> cluster_grid: array<vec2<u32>>;
@group(0) @binding(16) var<storage, read> cluster_indices: array<u32>;
@group(0) @binding(17) var<storage, read> morph_deltas: array<MorphDeltaGpu>;
@group(0) @binding(18) var<storage, read> morph_weights: array<f32>;
@group(0) @binding(19) var lightmap_array: texture_2d_array<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) obj_idx: u32,
    @location(4) world_tangent: vec4<f32>,
    @location(5) uv2: vec2<f32>,
};

fn apply_foliage_wind(
    world_pos: vec3<f32>,
    local_pos: vec3<f32>,
    wind_sway: vec4<f32>,
    wind_params: vec4<f32>,
    wind_extra: vec4<f32>,
) -> vec3<f32> {
    if (wind_sway.x == 0.0 && wind_sway.y == 0.0) {
        return world_pos;
    }
    let h = max(local_pos.y - wind_sway.z, 0.0);
    let bend_mask = min(h * h, 4.0);
    let dir_xz = wind_params.xy;
    let speed = wind_params.z;
    let gust = wind_params.w;
    let turb = wind_extra.x;
    let t = wind_extra.y;
    let phase = dot(world_pos.xz, vec2<f32>(0.73, 0.41)) + wind_sway.w;
    let primary = sin(t * speed * 1.45 + phase);
    let gust_wave = sin(t * speed * 0.55 + dot(world_pos.xz, dir_xz) * 0.25 + wind_sway.w * 0.5) * gust;
    let bend = (primary + gust_wave) * wind_sway.x * bend_mask;
    let flutter = sin(t * speed * 5.2 + dot(local_pos, vec3<f32>(3.7, 2.3, 4.1)) + phase) * wind_sway.y * turb * min(h, 2.0);
    let side = vec2<f32>(-dir_xz.y, dir_xz.x);
    let disp_xz = dir_xz * bend + side * (flutter * 0.6);
    return world_pos + vec3<f32>(disp_xz.x, flutter * 0.35, disp_xz.y);
}

fn build_vout(pos: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>, tangent: vec4<f32>, inst: u32, vid: u32) -> VsOut {
    let obj = objects[inst];
    let mr = eval_morph_delta(vid, obj.skin_info.z, obj.morph_info, pos, normal);
    let mpos = mr.pos;
    let mnorm = mr.norm;
    let world_raw = obj.model * vec4<f32>(mpos, 1.0);
    let wind_extra = vec4<f32>(globals.wind_extra.x, globals.surface_time, 0.0, 0.0);
    let world = vec4<f32>(apply_foliage_wind(world_raw.xyz, mpos, obj.wind_sway, globals.wind_params, wind_extra), 1.0);
    let a = obj.model[0].xyz;
    let b = obj.model[1].xyz;
    let c = obj.model[2].xyz;
    let bc = cross(b, c);
    let cofactors = mat3x3<f32>(bc, cross(c, a), cross(a, b));
    let n = safe_skin_direction((cofactors * mnorm) * select(1.0, -1.0, dot(a, bc) < 0.0), mnorm);
    let t = safe_skin_direction((obj.model * vec4<f32>(tangent.xyz, 0.0)).xyz, tangent.xyz);
    return pack_vout(world, n, uv, vec4<f32>(t, tangent.w), inst, obj.uv_st);
}

fn pack_vout(world: vec4<f32>, normal: vec3<f32>, uv: vec2<f32>, tangent: vec4<f32>, inst: u32, uv_st: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.clip_pos = globals.view_proj * world;
    out.world_pos = world.xyz;
    out.world_normal = normal;
    out.uv = uv * uv_st.xy + uv_st.zw;
    out.obj_idx = inst;
    out.world_tangent = tangent;
    out.uv2 = uv;
    return out;
}

@vertex
fn vs_main(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    return build_vout(pos, normal, uv, tangent, inst, vid);
}

@vertex
fn vs_main_lightmapped(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
    @location(6) uv2: vec2<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    var out = build_vout(pos, normal, uv, tangent, inst, vid);
    out.uv2 = uv2;
    return out;
}

@vertex
fn vs_wire(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    var out = build_vout(pos, normal, uv, tangent, inst, vid);
    out.clip_pos.z = max(out.clip_pos.z - 0.00025 * out.clip_pos.w, 0.0);
    return out;
}

fn safe_skin_direction(value: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    if (dot(value, value) == 0.0) {
        return fallback;
    }
    return normalize(value);
}

fn build_skinned_vout(pos: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>, tangent: vec4<f32>, joints: vec4<u32>, weights: vec4<f32>, inst: u32, vid: u32) -> VsOut {
    let obj = objects[inst];
    let mr = eval_morph_delta(vid, obj.skin_info.z, obj.morph_info, pos, normal);
    let mpos = mr.pos;
    let mnorm = mr.norm;
    let world_skin = obj.model * compute_skin_mat(obj.skin_info, joints, weights);
    let a = world_skin[0].xyz;
    let b = world_skin[1].xyz;
    let c = world_skin[2].xyz;
    let bc = cross(b, c);
    let cofactors = mat3x3<f32>(bc, cross(c, a), cross(a, b));
    // After normalization only the determinant sign of the inverse transpose remains.
    let n = safe_skin_direction((cofactors * mnorm) * select(1.0, -1.0, dot(a, bc) < 0.0), mnorm);
    let t = safe_skin_direction((world_skin * vec4<f32>(tangent.xyz, 0.0)).xyz, tangent.xyz);
    let world_raw = world_skin * vec4<f32>(mpos, 1.0);
    let wind_extra = vec4<f32>(globals.wind_extra.x, globals.surface_time, 0.0, 0.0);
    let world = vec4<f32>(apply_foliage_wind(world_raw.xyz, mpos, obj.wind_sway, globals.wind_params, wind_extra), 1.0);
    return pack_vout(world, n, uv, vec4<f32>(t, tangent.w), inst, obj.uv_st);
}

@vertex
fn vs_main_skinned(
    @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>, @location(3) tangent: vec4<f32>,
    @location(4) joints: vec4<u32>, @location(5) weights: vec4<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    return build_skinned_vout(pos, normal, uv, tangent, joints, weights, inst, vid);
}

@vertex
fn vs_wire_skinned(
    @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>, @location(3) tangent: vec4<f32>,
    @location(4) joints: vec4<u32>, @location(5) weights: vec4<f32>,
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    var out = build_skinned_vout(pos, normal, uv, tangent, joints, weights, inst, vid);
    out.clip_pos.z = max(out.clip_pos.z - 0.00025 * out.clip_pos.w, 0.0);
    return out;
}

@fragment
fn fs_wire(in: VsOut) -> @location(0) vec4<f32> {
    if (globals.params.y == 4u) {
        return vec4<f32>(0.78, 0.86, 0.98, 1.0);
    }
    return vec4<f32>(0.04, 0.06, 0.10, 0.82);
}

fn dir_to_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    let u = atan2(d.z, d.x) * INV_TAU + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) * INV_PI;
    return vec2<f32>(u, v);
}

fn sample_env_hdr(dir: vec3<f32>, mip: f32) -> vec3<f32> {
    return textureSampleLevel(env_hdr_tex, env_sampler, dir_to_equirect_uv(dir), mip).rgb;
}

// Only marked mip-0 texels use the disk-free mip-1 radiance.
fn sample_env_specular_texel(coord: vec2<i32>, inv_extent: vec2<f32>) -> vec3<f32> {
    let texel = textureLoad(env_hdr_tex, coord, 0);
    if texel.a < 1.0 {
        let uv = (vec2<f32>(coord) + vec2<f32>(0.5)) * inv_extent;
        return textureSampleLevel(env_hdr_tex, env_sampler, uv, 1.0).rgb;
    }
    return texel.rgb;
}

fn sample_env_specular(dir: vec3<f32>, mip: f32) -> vec3<f32> {
    let uv = dir_to_equirect_uv(dir);
    let filtered = textureSampleLevel(env_hdr_tex, env_sampler, uv, mip);
    if mip >= 1.0 || filtered.a >= 1.0 {
        return filtered.rgb;
    }

    // Use the mip-0 texel centers, with the environment sampler's Repeat U and ClampToEdge V.
    let extent = vec2<i32>(textureDimensions(env_hdr_tex, 0));
    let inv_extent = vec2<f32>(1.0) / vec2<f32>(extent);
    let pixel = uv * vec2<f32>(extent) - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pixel));
    let weight = fract(pixel);
    let x0 = (base.x + extent.x) % extent.x;
    let x1 = (x0 + 1) % extent.x;
    let y0 = clamp(base.y, 0, extent.y - 1);
    let y1 = clamp(base.y + 1, 0, extent.y - 1);
    let top = mix(sample_env_specular_texel(vec2<i32>(x0, y0), inv_extent), sample_env_specular_texel(vec2<i32>(x1, y0), inv_extent), weight.x);
    var mip0 = top;
    if y1 != y0 && weight.y > 0.0 {
        let bottom = mix(sample_env_specular_texel(vec2<i32>(x0, y1), inv_extent), sample_env_specular_texel(vec2<i32>(x1, y1), inv_extent), weight.x);
        mip0 = mix(top, bottom, weight.y);
    }
    if mip == 0.0 {
        return mip0;
    }
    let mip1 = textureSampleLevel(env_hdr_tex, env_sampler, uv, 1.0).rgb;
    return mix(mip0, mip1, mip);
}

fn environment_mips(roughness: f32, mip_count: u32) -> vec2<f32> {
    let max_mip = f32(mip_count - 1u);
    let spec_max = min(6.0, max_mip);
    let spec_mip = clamp(roughness * (1.7 - 0.7 * roughness) * spec_max, 0.0, spec_max);
    return vec2<f32>(spec_mip, min(7.0, max_mip));
}

// The CLI reserves two header colors in the top gutter of a lightmap (LM1).
// A regular emission texture with a black tint must still leave lighting alone.
fn static_irradiance(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let invalid = vec4<f32>(0.0, 0.0, 0.0, -1.0);
    let a = textureSampleLevel(emissive_array, mat_sampler, vec2<f32>(0.25, 0.03125), layer, 0.0);
    if any(abs(a - vec4<f32>(1.0, 0.0, 1.0, 77.0 / 255.0)) > vec4<f32>(0.001)) { return invalid; }
    let b = textureSampleLevel(emissive_array, mat_sampler, vec2<f32>(0.75, 0.03125), layer, 0.0);
    if any(abs(b - vec4<f32>(0.0, 1.0, 1.0, 49.0 / 255.0)) > vec4<f32>(0.001)) { return invalid; }
    // Use the padded interior at level zero so neither Repeat nor a coarse mip
    // brings the header into the UV island. RGB is linear after sRGB sampling.
    let texel = textureSampleLevel(emissive_array, mat_sampler, 0.125 + 0.75 * saturate(uv), layer, 0.0);
    return vec4<f32>(texel.rgb * 16.0, texel.a);
}

// Lazarov / Karis analytical GGX split-sum DFG approximation (fast & physically calibrated)
fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>( 1.0,  0.0425,  1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2<f32>(-1.04, 1.04) * a004 + r.zw;
}

fn min_direct_ggx_alpha(normal_dx: vec3<f32>, normal_dy: vec3<f32>, view_dx: vec3<f32>, view_dy: vec3<f32>) -> f32 {
    let normal_slope2 = dot(normal_dx, normal_dx) + dot(normal_dy, normal_dy);
    let view_slope2 = dot(view_dx, view_dx) + dot(view_dy, view_dy);
    // Estimate the half-vector slope as half the view slope for a fixed light direction.
    // Limit filtering to lobes with perceptual roughness below 0.2.
    return sqrt(min(0.5 * (normal_slope2 + 0.25 * view_slope2), 0.0016));
}

fn distribution_ggx(n_dot_h: f32, roughness: f32, min_alpha: f32) -> f32 {
    let noh = clamp(n_dot_h, 0.0, 1.0);
    let a = max(roughness * roughness, min_alpha);
    let a2 = a * a;
    // Factor 1 - NoH² to preserve the narrow peak near NoH = 1 in f32.
    let denom = (1.0 - noh) * (1.0 + noh) + a2 * noh * noh;
    let ratio = a / denom;
    return INV_PI * ratio * ratio;
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    let gv = n_dot_v / (n_dot_v * (1.0 - k) + k);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k);
    return gv * gl;
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_pbr(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    min_alpha: f32,
    energy_comp: vec3<f32>,
) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) { return vec3<f32>(0.0); }
    let n_dot_v = max(dot(n, v), 1e-4);
    // Backlit leaf cards can face the light with exactly opposing view and light vectors.
    let half_dir = v + l;
    let half_len_sq = dot(half_dir, half_dir);
    if (half_len_sq < 1e-8) { return albedo * ((1.0 - metallic) * 0.96 * INV_PI * n_dot_l); }
    let h = half_dir * inverseSqrt(half_len_sq);
    let n_dot_h = dot(n, h);
    let h_dot_v = max(dot(h, v), 0.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let d = distribution_ggx(n_dot_h, roughness, min_alpha);
    let g = geometry_smith(n_dot_v, n_dot_l, roughness);
    let f = fresnel_schlick(h_dot_v, f0);
    let spec = ((d * g * f) / max(4.0 * n_dot_v * n_dot_l, 1e-4)) * energy_comp;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo * INV_PI + spec) * n_dot_l;
}

fn eval_standard_blinn(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, metallic: f32, roughness: f32) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) { return vec3<f32>(0.0); }
    let h = normalize(v + l);
    let shininess = mix(128.0, 6.0, roughness);
    let spec_tint = mix(vec3<f32>(0.25), albedo, metallic);
    let spec = pow(max(dot(n, h), 0.0), shininess) * spec_tint * (1.0 - roughness * 0.75);
    return (albedo * (1.0 - metallic * 0.5) * INV_PI + spec) * n_dot_l;
}

fn cascade_vp(idx: u32) -> mat4x4<f32> {
    if (idx == 0u) { return globals.light_vp; }
    if (idx == 1u) { return globals.csm_vp[0]; }
    if (idx == 2u) { return globals.csm_vp[1]; }
    return globals.csm_vp[2];
}

fn sample_directional_pcf_tap(uv_center: vec2<f32>, rot: mat2x2<f32>, offset: vec2<f32>, uv_min: vec2<f32>, uv_max: vec2<f32>, compare_depth: f32) -> f32 {
    let tap_uv = clamp(uv_center + rot * offset, uv_min, uv_max);
    return textureSampleCompareLevel(shadow_tex, shadow_sampler, tap_uv, compare_depth);
}

fn sample_shadow_cascade(
    cascade_idx: u32,
    vp: mat4x4<f32>,
    world_pos: vec3<f32>,
    n: vec3<f32>,
    l_dir: vec3<f32>,
    frag_xy: vec2<f32>,
    is_foliage: bool,
    is_atlas: bool,
) -> f32 {
    let ndl = max(dot(n, l_dir), 0.0);
    var c_normal_scale = 3.10;
    var c_depth_scale = 1.65;
    if (cascade_idx == 0u) {
        c_normal_scale = 0.65;
        c_depth_scale = 0.85;
    } else if (cascade_idx == 1u) {
        c_normal_scale = 1.15;
        c_depth_scale = 1.00;
    } else if (cascade_idx == 2u) {
        c_normal_scale = 1.95;
        c_depth_scale = 1.25;
    }
    let n_mul = select(1.0, c_normal_scale, is_atlas);
    let d_mul = select(1.0, c_depth_scale, is_atlas);

    // For thin double-sided foliage, bias toward the sun so sun-away cards do not self-shadow into mud.
    let bias_dir = select(n, safe_skin_direction(mix(n, l_dir, 0.78), l_dir), is_foliage);
    // Authored bias is the grazing-angle reference. Keep the slope, foliage and cascade response.
    let normal_scale = select(1.0, globals.directional_shadow.z / 0.022, globals.directional_shadow.z >= 0.0);
    let normal_bias = select(mix(0.022, 0.006, ndl), 0.030, is_foliage) * n_mul * normal_scale;
    let lp = vp * vec4<f32>(world_pos + bias_dir * normal_bias, 1.0);
    let ndc = lp.xyz / max(lp.w, 1e-5);
    let uv_local = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv_local.x <= 0.002 || uv_local.x >= 0.998 || uv_local.y <= 0.002 || uv_local.y >= 0.998 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let softness = max(globals.urp_extra.x, 0.15);
    let full_texel = max(globals.amb_ibl.z, 1.0 / 4096.0);
    let texel = full_texel * 1.45 * softness;
    let depth_scale = select(1.0, globals.directional_shadow.y / 0.00032, globals.directional_shadow.y >= 0.0);
    let depth_bias = mix(0.00032, 0.00007, ndl) * d_mul * depth_scale;

    let q_off = vec2<f32>(f32(cascade_idx & 1u) * 0.5, f32(cascade_idx >> 1u) * 0.5);
    let uv_center = select(uv_local, q_off + uv_local * 0.5, is_atlas);
    let pad = full_texel * 1.5;
    let uv_min = select(vec2<f32>(pad), q_off + vec2<f32>(pad), is_atlas);
    let uv_max = select(vec2<f32>(1.0 - pad), q_off + vec2<f32>(0.5 - pad), is_atlas);

    // Per-pixel IGN rotation of a 16-tap equal-area Vogel disk eliminates stipple banding completely.
    let ign = fract(52.9829189 * fract(dot(floor(frag_xy), vec2<f32>(0.06711056, 0.00583715))));
    let angle = ign * 6.2831853;
    let ca = cos(angle) * texel;
    let sa = sin(angle) * texel;
    let rot = mat2x2<f32>(vec2<f32>(ca, sa), vec2<f32>(-sa, ca));
    let compare_depth = ndc.z - depth_bias;
    var sum = 0.0;
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.1768,  0.0000), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.2258,  0.2068), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.0346, -0.3938), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.2845,  0.3712), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.5222, -0.0924), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.4947, -0.3147), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.1655,  0.6155), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.3156, -0.6076), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.7037,  0.2225), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.7524,  0.1945), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.3771, -0.7191), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.1731,  0.8295), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.6787, -0.5696), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>( 0.8926, -0.2016), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.6203,  0.7204), uv_min, uv_max, compare_depth);
    sum += sample_directional_pcf_tap(uv_center, rot, vec2<f32>(-0.0890, -0.9800), uv_min, uv_max, compare_depth);
    let val = sum * 0.0625;
    if (!is_atlas || cascade_idx == 3u) {
        let edge = min(min(uv_local.x, 1.0 - uv_local.x), min(uv_local.y, 1.0 - uv_local.y));
        let fade = smoothstep(0.004, 0.06, edge);
        return mix(1.0, val, fade);
    }
    return val;
}

fn sample_shadow(world_pos: vec3<f32>, n: vec3<f32>, l_dir: vec3<f32>, frag_xy: vec2<f32>, is_foliage: bool) -> f32 {
    let view_z = dot(world_pos - globals.camera_pos.xyz, globals.cam_forward.xyz);
    if (globals.cam_forward.w < 1.5) {
        let range = globals.directional_shadow.w;
        if (range > 0.0 && view_z >= range) { return 1.0; }
        let sh = sample_shadow_cascade(0u, globals.light_vp, world_pos, n, l_dir, frag_xy, is_foliage, false);
        if (range <= 0.0) { return sh; }
        return mix(sh, 1.0, clamp((view_z / range - 0.86) / 0.14, 0.0, 1.0));
    }
    let splits = globals.csm_splits;
    var c = 3u;
    var split_far = splits.w;
    if (view_z < splits.x) {
        c = 0u;
        split_far = splits.x;
    } else if (view_z < splits.y) {
        c = 1u;
        split_far = splits.y;
    } else if (view_z < splits.z) {
        c = 2u;
        split_far = splits.z;
    } else if (view_z >= splits.w) {
        return 1.0;
    }
    let sh0 = sample_shadow_cascade(c, cascade_vp(c), world_pos, n, l_dir, frag_xy, is_foliage, true);
    let blend_start = split_far * 0.86;
    if (c < 3u && view_z > blend_start) {
        let t = clamp((view_z - blend_start) / max(split_far - blend_start, 1e-20), 0.0, 1.0);
        let sh1 = sample_shadow_cascade(c + 1u, cascade_vp(c + 1u), world_pos, n, l_dir, frag_xy, is_foliage, true);
        return mix(sh0, sh1, t);
    }
    if (c == 3u && view_z > blend_start) {
        let t = clamp((view_z - blend_start) / max(split_far - blend_start, 1e-20), 0.0, 1.0);
        return mix(sh0, 1.0, t);
    }
    return sh0;
}

fn local_cone_attenuation(light: GpuLocalLight, l_dir: vec3<f32>) -> f32 {
    let scale = light.dir_scale.w;
    let delta = dot(light.dir_scale.xyz, -l_dir) - light.offset_shadow.w;
    let offset = select(0.0, light.offset_shadow.x, scale == 0.0);
    let soft = clamp(delta * max(scale, 0.0) + offset, 0.0, 1.0);
    let t = select(soft, step(0.0, delta), scale < 0.0);
    return t * t;
}

fn local_shadow_pcf(slot: i32, uv: vec2<f32>, depth: f32, texel: f32) -> f32 {
    let offs = array<vec2<f32>, 9>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0,  0.0), vec2<f32>(0.0,  0.0), vec2<f32>(1.0,  0.0),
        vec2<f32>(-1.0,  1.0), vec2<f32>(0.0,  1.0), vec2<f32>(1.0,  1.0),
    );
    var sum = 0.0;
    for (var i = 0; i < 9; i++) {
        sum += textureSampleCompareLevel(local_shadow_array, shadow_sampler, uv + offs[i] * texel, slot, depth);
    }
    return sum * (1.0 / 9.0);
}

fn local_shadow_plane_weights(center: f32) -> vec4<f32> {
    let d = vec4<f32>(0.0, 1.0, 2.0, 3.0) - center;
    let zero = vec4<f32>(0.0);
    return (max(1.0 - abs(d + 0.90), zero) + max(1.0 - abs(d), zero) + max(1.0 - abs(d - 0.90), zero)) * (1.0 / 3.0);
}

fn local_shadow_plane_gradient(vp_x: vec3<f32>, vp_y: vec3<f32>, normal: vec3<f32>, scale: f32) -> vec2<f32> {
    return vec2<f32>(dot(vp_x, normal), -dot(vp_y, normal)) * (scale / dot(vp_x, vp_x));
}

fn local_shadow_plane_pcf(slot: i32, pixel: vec2<f32>, center: vec2<f32>, origin: vec2<f32>, side: f32, inv_width: f32, depth: f32, gradient: vec2<f32>) -> f32 {
    // Merge nine overlapping bilinear footprints into one tile-safe 4x4 window.
    let base = clamp(floor(center - 1.5) + 0.5, vec2<f32>(0.5), vec2<f32>(side - 3.5));
    let wx = local_shadow_plane_weights(center.x - base.x);
    let wy = local_shadow_plane_weights(center.y - base.y);
    let offsets = vec4<f32>(0.0, 1.0, 2.0, 3.0);
    let refs_x = vec4<f32>(depth + dot(gradient, base - pixel) - LOCAL_SHADOW_PLANE_EPSILON) + gradient.x * offsets;
    return local_shadow_plane_samples(slot, origin + base, inv_width, refs_x, gradient.y * offsets, wx, wy);
}

fn sample_local_shadow(slot: i32, world_pos: vec3<f32>, n: vec3<f32>, l_dir: vec3<f32>, light: GpuLocalLight, plane: vec4<f32>) -> f32 {
    let width = f32(textureDimensions(local_shadow_array).x);
    let inv_width = 1.0 / width;
    let texel = 0.90 * inv_width;
    if (light.dir_scale.w != 0.0) {
        let lp = globals.local_shadow_vp[slot][0] * vec4<f32>(world_pos, 1.0);
        if (lp.z <= 0.0 || lp.z >= lp.w) { return 1.0; }
        let ndc = lp.xyz / lp.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
        if (edge <= 0.005) { return 1.0; }
        let shadow = local_shadow_pcf(slot, uv, ndc.z - light.offset_shadow.z, texel);
        return mix(1.0, shadow, smoothstep(0.005, 0.06, edge));
    }
    if (light.dir_scale.x == 0.0) { return 1.0; }

    let ndl = max(dot(n, l_dir), 0.0);
    let biased = world_pos + n * mix(0.012, 0.003, ndl);
    let ray = biased - light.pos_range.xyz;
    let axes = abs(ray);
    let yz_major = max(axes.y, axes.z);
    let major = max(axes.x, yz_major);
    if (major <= 0.05) { return 1.0; }
    let depth_bias = mix(0.00018, 0.00004, ndl) * light.offset_shadow.z;
    let side = floor(width / 3.0);
    let plane_distance = dot(plane.xyz, ray);
    let use_plane = light.offset_shadow.w > 0.0 && abs(plane_distance) > max(1e-9, major * plane.w);
    let plane_scale = -2.0 * light.offset_shadow.w / (side * select(1.0, plane_distance, use_plane));
    // Sample the dominant face first. Only overlapping faces need another projection or a blend weight.
    let faces = select(vec3<i32>(0, 2, 4), vec3<i32>(1, 3, 5), ray < vec3<f32>(0.0));
    let prefer_z = axes.z > axes.y;
    let prefer_yz = yz_major > axes.x;
    var face = select(faces.x, select(faces.y, faces.z, prefer_z), prefer_yz);
    let primary = select(1u, select(2u, 4u, prefer_z), prefer_yz);
    let seam = 0.986 * major;
    let eligible = select(vec3<u32>(0u), vec3<u32>(1u, 2u, 4u), axes > vec3<f32>(seam));
    var pending = (eligible.x | eligible.y | eligible.z) & ~primary;
    var weight = 1.0;
    var sum = 0.0;
    var total = 0.0;
    loop {
        let vp = globals.local_shadow_vp[slot][face];
        let lp = vp * vec4<f32>(biased, 1.0);
        if (lp.z > 0.0 && lp.z < lp.w) {
            let ndc = lp.xyz / lp.w;
            let pixel = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * side;
            let origin = vec2<f32>(vec2<i32>(face % 3, face / 3)) * side;
            let center = clamp(pixel, vec2<f32>(1.5), vec2<f32>(side - 1.5));
            let uv = (origin + center) * inv_width;
            var gradient = vec2<f32>(0.0);
            var span = -1.0;
            if (use_plane) {
                let vp_x = vec3<f32>(vp[0].x, vp[1].x, vp[2].x);
                let vp_y = vec3<f32>(vp[0].y, vp[1].y, vp[2].y);
                gradient = local_shadow_plane_gradient(vp_x, vp_y, plane.xyz, plane_scale);
                span = dot(abs(gradient), abs(center - pixel) + 1.9);
            }
            var shadow: f32;
            if (span > 0.0 && span < min(ndc.z, 1.0 - ndc.z)) {
                shadow = local_shadow_plane_pcf(slot, pixel, center, origin, side, inv_width, ndc.z, gradient);
            } else {
                let bias = select(depth_bias, LOCAL_SHADOW_PLANE_EPSILON, span == 0.0);
                shadow = local_shadow_pcf(slot, uv, ndc.z - bias, texel);
            }
            sum += weight * shadow;
            total += weight;
        }
        if (pending == 0u) { break; }
        let axis = select(select(2u, 1u, (pending & 2u) != 0u), 0u, (pending & 1u) != 0u);
        pending &= pending - 1u;
        face = faces[axis];
        weight = smoothstep(seam, major, axes[axis]);
    }
    if (total == 0.0) { return 1.0; }
    return mix(1.0, sum / total, light.dir_scale.x);
}

// Count the same rasterized coverage as the forward pass, including fragments hidden by depth.
@fragment
fn fs_overdraw(in: VsOut) -> @location(0) vec4<f32> {
    let obj = objects[in.obj_idx];
    let bias_scale = exp2(globals.urp_params.x);
    let duv_dx = dpdx(in.uv) * bias_scale;
    let duv_dy = dpdy(in.uv) * bias_scale;
    let cutoff = obj.tex_extra.z;
    if (cutoff > 0.001) {
        let layer = i32(obj.mr_model.w + 0.5);
        var tex_a = 1.0;
        if (layer > 0) {
            tex_a = textureSampleGrad(albedo_array, mat_sampler, in.uv, layer, duv_dx, duv_dy).a;
        }
        if (obj.base_color.a * tex_a < cutoff) { discard; }
    }
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
}

fn clamp_hdr_output(lit: vec3<f32>) -> vec3<f32> {
    // Prevent overflow when the forward color is written to Rgba16Float.
    return clamp(lit, vec3<f32>(-65504.0), vec3<f32>(65504.0));
}

// Unconnected graph channels inherit the material. Negative values are reserved for inheritance.
struct SurfaceChannels {
    color: vec3<f32>,
    replace_base: bool,
    metallic: f32,
    roughness: f32,
    normal: vec3<f32>,
    emission: vec3<f32>,
    occlusion: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
    anisotropy: f32,
    subsurface: f32,
};

fn tint_channels(color: vec3<f32>) -> SurfaceChannels {
    return SurfaceChannels(color, false, -1.0, -1.0, vec3<f32>(-1.0), vec3<f32>(-1.0), -1.0, -1.0, -1.0, -2.0, -1.0);
}

// Compute gradients before alpha clipping so every path uses the original fragment quad.
struct ForwardSurface {
    duv_dx: vec2<f32>,
    duv_dy: vec2<f32>,
    receiver_plane: vec4<f32>,
    world_normal: vec3<f32>,
    view: vec3<f32>,
    min_alpha: f32,
    albedo: vec4<f32>,
    channels: SurfaceChannels,
};

fn prepare_surface(in: VsOut, front_facing: bool) -> ForwardSurface {
    let bias_scale = exp2(globals.urp_params.x);
    let duv_dx = dpdx(in.uv) * bias_scale;
    let duv_dy = dpdy(in.uv) * bias_scale;
    let plane_normal = cross(dpdx(in.world_pos), dpdy(in.world_pos));
    let receiver_plane = vec4<f32>(plane_normal, 0.001 * length(plane_normal));
    let world_normal = normalize(in.world_normal);
    // Affine inverse projection has a parallel view direction along clip-space depth.
    let inverse_depth_axis = globals.inv_view_proj[2];
    let orthographic = inverse_depth_axis.w == 0.0;
    let v = normalize(select(globals.camera_pos.xyz - in.world_pos, -inverse_depth_axis.xyz, orthographic));
    let min_alpha = min_direct_ggx_alpha(dpdx(world_normal), dpdy(world_normal), dpdx(v), dpdy(v));

    let obj = objects[in.obj_idx];
    let albedo_layer = i32(obj.mr_model.w + 0.5);
    var tex_albedo = vec4<f32>(1.0);
    if (albedo_layer > 0) {
        tex_albedo = textureSampleGrad(albedo_array, mat_sampler, in.uv, albedo_layer, duv_dx, duv_dy);
    }
    // Graph normal outputs can alter lighting after graph evaluation. Fresnel uses the geometric normal.
    let graph_normal = select(-world_normal, world_normal, front_facing);
    let graph = me_surface_graph(in.uv, obj, dot(graph_normal, v));
    let custom = graph.color;
    let tint = clamp(select(vec3<f32>(1.0), custom, custom == custom), vec3<f32>(0.0), vec3<f32>(1.0));
    let material = obj.base_color * tex_albedo;
    let rgb = select(material.rgb * tint, tint, graph.replace_base);
    return ForwardSurface(duv_dx, duv_dy, receiver_plane, world_normal, v, min_alpha, vec4<f32>(rgb, material.a), graph);
}

fn shade_surface(in: VsOut, front_facing: bool, surface: ForwardSurface, coverage: f32, opaque_msaa: bool) -> vec4<f32> {
    let obj = objects[in.obj_idx];
    let normal_layer = i32(obj.emissive.w + 0.5);
    let orm_layer = i32(obj.tex_extra.x + 0.5);
    let emissive_layer = i32(obj.tex_extra.y + 0.5);

    if (globals.params.y == 3u) {
        // For both forward-Z projections the xyz of row 2 points into the view.
        // Normalization removes the near/far scale, leaving axial distance in scene units.
        let vp = globals.view_proj;
        let forward = normalize(vec3<f32>(vp[0].z, vp[1].z, vp[2].z));
        let depth_units = dot(in.world_pos - globals.camera_pos.xyz, forward);
        // Display gray is 25%, 50%, 75% at 0, 10, 20 units. The signed curve
        // also distinguishes geometry behind an orthographic camera's eye.
        let offset = depth_units - 10.0;
        let gray = 0.5 + 0.5 * offset / (abs(offset) + 10.0);
        return vec4<f32>(vec3<f32>(gray), 1.0);
    }

    let graph = surface.channels;
    var orm = vec3<f32>(1.0);
    if (orm_layer > 0 && (graph.occlusion < 0.0 || graph.roughness < 0.0 || graph.metallic < 0.0)) {
        orm = textureSampleGrad(orm_array, mat_sampler, in.uv, orm_layer, surface.duv_dx, surface.duv_dy).rgb;
    }
    var emissive = vec3<f32>(0.0);
    if (graph.emission.x >= 0.0) {
        emissive = graph.emission * globals.emissive_scale;
    } else if (any(obj.emissive.rgb != vec3<f32>(0.0))) {
        if (emissive_layer > 0) {
            emissive = obj.emissive.rgb * textureSampleGrad(emissive_array, mat_sampler, in.uv, emissive_layer, surface.duv_dx, surface.duv_dy).rgb;
        } else {
            emissive = obj.emissive.rgb;
        }
    }

    let ao_map = select(orm.r, graph.occlusion, graph.occlusion >= 0.0);
    let roughness = clamp(select(obj.mr_model.y * orm.g, graph.roughness, graph.roughness >= 0.0), 0.045, 1.0);
    let metallic = clamp(select(obj.mr_model.x * orm.b, graph.metallic, graph.metallic >= 0.0), 0.0, 1.0);

    let albedo = surface.albedo.rgb;
    let model_id = u32(obj.mr_model.z + 0.5);
    let debug_mode = globals.params.y;

    let shadow_normal = select(-surface.world_normal, surface.world_normal, front_facing);
    // Foliage uses the authored canopy normal on both sides for lighting.
    let ng = select(shadow_normal, surface.world_normal, model_id == 4u);
    var n = ng;
    if (normal_layer > 0 || graph.normal.x >= 0.0) {
        let t_raw = in.world_tangent.xyz - ng * dot(in.world_tangent.xyz, ng);
        let t_len = length(t_raw);
        if (t_len > 1e-4) {
            var encoded_normal = graph.normal;
            if (encoded_normal.x < 0.0) {
                encoded_normal = textureSampleGrad(normal_array, mat_sampler, in.uv, normal_layer, surface.duv_dx, surface.duv_dy).xyz;
            }
            let raw_normal = encoded_normal * 2.0 - vec3<f32>(1.0);
            let n_scale = obj.flags.y;
            let tex_normal = vec3<f32>(raw_normal.x * n_scale, raw_normal.y * n_scale, raw_normal.z);
            let t = t_raw / t_len;
            let b = cross(ng, t) * select(1.0, in.world_tangent.w, abs(in.world_tangent.w) > 0.5);
            n = normalize(t * tex_normal.x + b * tex_normal.y + ng * max(tex_normal.z, 0.05));
        }
    }

    let is_transparent = !opaque_msaa && obj.flags.w > 0.5;
    if (debug_mode == 1u) { return vec4<f32>(albedo, coverage); }
    if (debug_mode == 2u) { return vec4<f32>(n * 0.5 + 0.5, coverage); }
    if (model_id == 2u) { return vec4<f32>(albedo + emissive, select(coverage, surface.albedo.a, is_transparent)); }

    let v = surface.view;
    let n_dot_v = max(dot(n, v), 1e-4);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let dfg = env_brdf_approx(roughness, n_dot_v);
    let energy_comp = vec3<f32>(1.0) + f0 * (1.0 / max(dfg.x + dfg.y, 0.05) - 1.0);

    let is_foliage = !opaque_msaa && obj.tex_extra.z > 0.001 && obj.tex_extra.w > 0.5 && metallic < 0.15;
    let clearcoat = clamp(select(obj.clearcoat_aniso.x, graph.clearcoat, graph.clearcoat >= 0.0), 0.0, 1.0);
    let clearcoat_roughness = clamp(select(obj.clearcoat_aniso.y, graph.clearcoat_roughness, graph.clearcoat_roughness >= 0.0), 0.045, 1.0);
    let anisotropy = clamp(select(obj.clearcoat_aniso.z, graph.anisotropy, graph.anisotropy >= -1.0), -1.0, 1.0);
    let anisotropy_rotation = obj.clearcoat_aniso.w;
    let subsurface_strength = clamp(select(obj.subsurface_color.w, graph.subsurface, graph.subsurface >= 0.0), 0.0, 1.0);
    let subsurface_color = obj.subsurface_color.rgb;
    let subsurface_wrap = clamp(obj.subsurface_params.x, 0.0, 1.0);
    let subsurface_thickness = max(obj.subsurface_params.y, 0.05);
    let cc_normal_layer = i32(obj.subsurface_params.z + 0.5);
    let use_aniso = abs(anisotropy) > 0.001;
    let use_clearcoat = clearcoat > 0.001;
    let use_sss = subsurface_strength > 0.001;
    var aniso_frame = AnisoFrame(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), roughness * roughness, roughness * roughness);
    if (use_aniso) {
        aniso_frame = build_aniso_frame(n, in.world_tangent, roughness, anisotropy, anisotropy_rotation);
    }
    var cc_n = ng;
    if (use_clearcoat && cc_normal_layer > 0) {
        let t_raw = in.world_tangent.xyz - ng * dot(in.world_tangent.xyz, ng);
        let t_len = length(t_raw);
        if (t_len > 1e-4) {
            let cc_enc = textureSampleGrad(normal_array, mat_sampler, in.uv, cc_normal_layer, surface.duv_dx, surface.duv_dy).xyz;
            let cc_raw = cc_enc * 2.0 - vec3<f32>(1.0);
            let t = t_raw / t_len;
            let b = cross(ng, t) * select(1.0, in.world_tangent.w, abs(in.world_tangent.w) > 0.5);
            cc_n = normalize(t * cc_raw.x + b * cc_raw.y + ng * max(cc_raw.z, 0.05));
        }
    }
    let receiver_layer = obj.skin_info.w;
    let sun_applies = (globals.light_layer_masks.x & receiver_layer) != 0u;
    let sun_intensity = select(0.0, globals.dir_light_color.w, sun_applies);
    let l_dir = normalize(-globals.dir_light_dir.xyz);
    // Back-facing GGX and Standard contribute zero. Keep grazing and invalid inputs on the shadow path.
    let sun_ndl = dot(n, l_dir);
    let skip_sun_shadow = !is_foliage && !use_sss && !use_clearcoat && model_id != 1u && sun_ndl >= -1.00001 && sun_ndl < -1e-5
        && abs(globals.directional_shadow.x) <= 1.0;
    var shadow = 1.0;
    if (sun_applies && obj.flags.x > 0.5 && globals.dir_light_dir.w > 0.5 && !skip_sun_shadow) {
        let visibility = sample_shadow(in.world_pos, shadow_normal, l_dir, in.clip_pos.xy, is_foliage);
        shadow = mix(1.0, visibility, globals.directional_shadow.x);
        if (is_foliage) {
            // Soften dense canopy self-shadowing so foliage interiors stay luminous rather than pitch-black.
            shadow = mix(0.32, 1.0, shadow);
        }
    }

    var radiance = vec3<f32>(0.0);
    if (model_id == 1u) {
        let ndl = dot(n, l_dir) * shadow;
        let band = smoothstep(0.05, 0.12, ndl) * 0.65 + smoothstep(0.55, 0.62, ndl) * 0.35;
        let rim = pow(1.0 - n_dot_v, 3.0) * 0.32;
        radiance += albedo * globals.dir_light_color.rgb * sun_intensity * (0.20 + band * 0.80) * INV_PI
            + vec3<f32>(rim) * albedo;
    } else if (model_id == 3u) {
        radiance += eval_standard_blinn(n, v, l_dir, albedo, metallic, roughness)
            * globals.dir_light_color.rgb * sun_intensity * shadow;
    } else {
        let sun_rad = globals.dir_light_color.rgb * sun_intensity;
        var sun_brdf = eval_pbr(n, v, l_dir, albedo, metallic, roughness, surface.min_alpha, energy_comp);
        if (use_aniso) {
            sun_brdf = eval_pbr_aniso(n, v, l_dir, albedo, metallic, roughness, surface.min_alpha, energy_comp, aniso_frame);
        }
        if (use_sss) {
            let sss = eval_subsurface_lobe(n, v, l_dir, subsurface_color * albedo, subsurface_wrap, subsurface_thickness);
            sun_brdf = mix(sun_brdf, sun_brdf + sss * (1.0 - metallic), subsurface_strength);
        }
        if (use_clearcoat) {
            let cc = eval_clearcoat_lobe(cc_n, v, l_dir, clearcoat_roughness, surface.min_alpha);
            sun_brdf = sun_brdf * (1.0 - clearcoat * cc.y) + vec3<f32>(cc.x * clearcoat);
        }
        radiance += sun_brdf * sun_rad * shadow;
        if (is_foliage) {
            // Wrapped diffuse + view-dependent backlit subsurface transmission for crisp, vibrant foliage.
            let raw_ndl = dot(n, l_dir);
            let wrap = 0.42;
            let wrap_ndl = clamp((raw_ndl + wrap) / ((1.0 + wrap) * (1.0 + wrap)), 0.0, 1.0);
            let extra_wrap = max(wrap_ndl - max(raw_ndl, 0.0), 0.0);
            let back_l = normalize(l_dir + n * 0.35);
            let sss = pow(clamp(dot(v, -back_l), 0.0, 1.0), 3.0) * 0.50 + max(-raw_ndl, 0.0) * 0.22;
            let trans_tint = albedo * (albedo * 0.35 + vec3<f32>(0.65));
            radiance += trans_tint * sun_rad * (extra_wrap * 0.55 + sss) * INV_PI * mix(0.42, 1.0, shadow);
        }
    }

    let use_clusters = globals.cluster_params_1.w != 0u;
    var cluster_offset = 0u;
    var local_count = globals.params.x;
    if (use_clusters) {
        let c_idx = cluster_tile_index(in.clip_pos.xy, in.world_pos);
        let c_entry = cluster_grid[c_idx];
        cluster_offset = c_entry.x;
        local_count = c_entry.y;
    }
    let recv_sh = obj.flags.x > 0.5;
    for (var k = 0u; k < local_count; k++) {
        var i = k;
        if (use_clusters) {
            i = cluster_indices[cluster_offset + k];
        }
        let pt = local_lights[i];
        if ((pt.layers.x & receiver_layer) == 0u) { continue; }
        let to_l = pt.pos_range.xyz - in.world_pos;
        let dist2 = dot(to_l, to_l);
        let range = pt.pos_range.w;
        if (dist2 < range * range) {
            let dist = sqrt(max(dist2, 1e-6));
            let ratio = dist / max(range, 1e-4);
            let window = clamp(1.0 - ratio * ratio * ratio * ratio, 0.0, 1.0);
            let l_pt = to_l / dist;
            // Both direct-light BRDFs vanish on the back side. Reject before any shadow fetches.
            if (!use_sss && !use_clearcoat && dot(n, l_pt) <= 0.0) { continue; }
            let cone = local_cone_attenuation(pt, l_pt);
            if (cone <= 0.0) { continue; }
            let atten = ((window * window) / (dist2 + 0.35)) * cone;
            var pt_shadow = 1.0;
            let slot = i32(pt.offset_shadow.y);
            if (recv_sh && slot >= 0) {
                pt_shadow = sample_local_shadow(slot, in.world_pos, shadow_normal, l_pt, pt, surface.receiver_plane);
            }
            if (model_id == 3u) {
                radiance += eval_standard_blinn(n, v, l_pt, albedo, metallic, roughness)
                    * pt.color_intensity.rgb * pt.color_intensity.w * atten * pt_shadow;
            } else {
                var pt_brdf = eval_pbr(n, v, l_pt, albedo, metallic, roughness, surface.min_alpha, energy_comp);
                if (use_aniso) {
                    pt_brdf = eval_pbr_aniso(n, v, l_pt, albedo, metallic, roughness, surface.min_alpha, energy_comp, aniso_frame);
                }
                if (use_sss) {
                    let sss = eval_subsurface_lobe(n, v, l_pt, subsurface_color * albedo, subsurface_wrap, subsurface_thickness);
                    pt_brdf = mix(pt_brdf, pt_brdf + sss * (1.0 - metallic), subsurface_strength);
                }
                if (use_clearcoat) {
                    let cc = eval_clearcoat_lobe(cc_n, v, l_pt, clearcoat_roughness, surface.min_alpha);
                    pt_brdf = pt_brdf * (1.0 - clearcoat * cc.y) + vec3<f32>(cc.x * clearcoat);
                }
                radiance += pt_brdf * pt.color_intensity.rgb * pt.color_intensity.w * atten * pt_shadow;
            }
        }
    }

    // Pure baked ORM occlusion (screen-space SSAO is applied cleanly to indirect lighting in PostFX!)
    let total_ao = clamp(ao_map, 0.22, 1.0);
    // Lagarde specular occlusion preserves sculpted crevices without muddying clean bright metals
    let spec_ao = clamp(pow(n_dot_v + total_ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + total_ao, 0.32, 1.0);

    // Mip 7 already integrates the incident hemisphere for this normal, including sky and ground.
    let env_mips = environment_mips(roughness, globals.environment_mip_counts.x);
    let irr_mip = env_mips.y;
    let f_ibl = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 5.0);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    var r_dir = reflect(-v, n);
    if (use_aniso) {
        r_dir = eval_aniso_reflection_dir(n, v, aniso_frame, roughness, anisotropy);
    }
    var env_irradiance = sample_env_hdr(n, irr_mip);
    var env_spec = sample_env_specular(r_dir, env_mips.x);
    var mapped = false;
    let lm_active = obj.lightmap_params.x >= 1.0 && (globals.params.w & 8u) == 0u;
    let lm_full_baked = lm_active && obj.lightmap_params.z >= 0.5;
    if (lm_active) {
        let lm_uv = clamp(in.uv2 * obj.lightmap_uv_st.xy + obj.lightmap_uv_st.zw, vec2<f32>(0.0), vec2<f32>(1.0));
        let lm_slice = i32(obj.lightmap_params.y + 0.5);
        let lm_rgb = textureSampleLevel(lightmap_array, env_sampler, lm_uv, lm_slice, 0.0).rgb * max(obj.lightmap_params.w, 0.0);
        env_irradiance = lm_rgb;
        mapped = true;
    } else if emissive_layer > 0 && model_id == 0u && (globals.params.w & 8u) == 0u && all(obj.emissive.rgb == vec3<f32>(0.0)) && graph.emission.x < 0.0 {
        let baked = static_irradiance(in.uv, emissive_layer);
        mapped = baked.a >= 0.0;
        if mapped { env_irradiance = mix(env_irradiance, baked.rgb, baked.a); }
    }
    let probe_count = (globals.params.w >> 4u) & 7u;
    var p_blend = ProbeBlend(0u, 0u, 0.0, 0.0);
    if probe_count > 0u {
        p_blend = probe_blend(in.world_pos, probe_count);
        if p_blend.a > 0.0 {
            let probe_mips = environment_mips(roughness, globals.environment_mip_counts.y);
            let t = p_blend.b / (p_blend.a + p_blend.b);
            let weight = min(p_blend.a + p_blend.b, 1.0);
            // Moving receivers sample the SH9 bands at their current world position.
            // A static map replaces only that diffuse term, never the specular probe.
            if !mapped {
                let diffuse_uv = dir_to_equirect_uv(n);
                var probe_diffuse = sample_probe(diffuse_uv, probe_mips.y, p_blend.first, probe_count);
                if p_blend.b > 0.0 {
                    probe_diffuse = mix(probe_diffuse, sample_probe(diffuse_uv, probe_mips.y, p_blend.second, probe_count), t);
                }
                env_irradiance = mix(env_irradiance, probe_diffuse, weight);
            }
            let spec_uv_a = probe_spec_uv(in.world_pos, r_dir, p_blend.first);
            var probe_spec = sample_probe(spec_uv_a, probe_mips.x, p_blend.first, probe_count);
            if p_blend.b > 0.0 {
                let spec_uv_b = probe_spec_uv(in.world_pos, r_dir, p_blend.second);
                probe_spec = mix(probe_spec, sample_probe(spec_uv_b, probe_mips.x, p_blend.second, probe_count), t);
            }
            env_spec = mix(env_spec, probe_spec, weight);
        }
    }
    let live_diff_scale = select(1.0, 0.0, lm_full_baked);
    let diff_scale = select(globals.amb_ibl.x, 1.0, lm_active);
    let ibl_diffuse = kd_ibl * albedo * env_irradiance * diff_scale * total_ao;
    let ibl_spec = env_spec * (f0 * dfg.x + vec3<f32>(dfg.y)) * energy_comp * globals.amb_ibl.y * spec_ao;
    var cc_atten = 1.0;
    var cc_ibl = vec3<f32>(0.0);
    if (use_clearcoat) {
        let cc_ndv = max(dot(cc_n, v), 1e-4);
        let cc_f_ibl = fresnel_schlick(cc_ndv, vec3<f32>(0.04)).x;
        let cc_dfg = env_brdf_approx(clearcoat_roughness, cc_ndv);
        let cc_env_mips = environment_mips(clearcoat_roughness, globals.environment_mip_counts.x);
        let cc_r = reflect(-v, cc_n);
        var cc_spec = sample_env_specular(cc_r, cc_env_mips.x);
        if (probe_count > 0u && p_blend.a > 0.0) {
            let p_mips = environment_mips(clearcoat_roughness, globals.environment_mip_counts.y);
            let p_uv_a = probe_spec_uv(in.world_pos, cc_r, p_blend.first);
            var p_spec = sample_probe(p_uv_a, p_mips.x, p_blend.first, probe_count);
            if (p_blend.b > 0.0) {
                let p_uv_b = probe_spec_uv(in.world_pos, cc_r, p_blend.second);
                p_spec = mix(p_spec, sample_probe(p_uv_b, p_mips.x, p_blend.second, probe_count), p_blend.b / (p_blend.a + p_blend.b));
            }
            cc_spec = mix(cc_spec, p_spec, min(p_blend.a + p_blend.b, 1.0));
        }
        cc_ibl = cc_spec * (0.04 * cc_dfg.x + cc_dfg.y) * globals.amb_ibl.y * spec_ao * clearcoat;
        cc_atten = 1.0 - clearcoat * cc_f_ibl;
    }

    var lit = radiance * live_diff_scale + (ibl_diffuse + ibl_spec) * cc_atten + cc_ibl + emissive;
    let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
    // Dampen SSAO influence on thin alpha-cutout foliage to avoid gritty soot inside canopies & grass.
    let indirect_ratio = clamp(dot(ibl_diffuse, luma_w) / max(dot(lit, luma_w), 1e-4), 0.0, 1.0)
        * select(1.0, 0.25, is_foliage);
    let fog_d = globals.fog_color.w;
    if (fog_d > 0.0001) {
        let view_vec = in.world_pos - globals.camera_pos.xyz;
        var view_dist: f32;
        var view_dir: vec3<f32>;
        if (globals.inv_view_proj[2].w == 0.0) {
            view_dir = -v;
            view_dist = max(dot(view_vec, view_dir), 0.0);
        } else {
            view_dist = length(view_vec);
            view_dir = view_vec / max(view_dist, 1e-4);
        }
        let height_falloff = exp(-max(in.world_pos.y - globals.camera_pos.y + 4.0, 0.0) * 0.018);
        let fog_eff = fog_d * mix(0.55, 1.15, height_falloff);
        let fog_f = clamp(1.0 - exp(-pow(view_dist * fog_eff, 2.0)), 0.0, 1.0);
        let sun_amount = max(dot(view_dir, l_dir), 0.0);
        let sun_scatter = globals.dir_light_color.rgb * clamp(sun_intensity * 0.14, 0.0, 0.55) * pow(sun_amount, 6.0);
        lit = mix(lit, globals.fog_color.rgb + sun_scatter, fog_f);
    }
    lit = clamp_hdr_output(lit);
    if (is_transparent) {
        let fresnel_a = pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 4.0);
        let out_a = clamp(mix(surface.albedo.a, max(surface.albedo.a, 0.68), fresnel_a * 0.65), 0.04, 0.96);
        return vec4<f32>(lit, out_a);
    }
    if (opaque_msaa || (globals.params.w & 2u) != 0u) { return vec4<f32>(lit, coverage); }
    // Encode exact indirect diffuse ratio in `1.0 + indirect_ratio` (`Rgba16Float`) so URP SSAO
    // occludes ambient IBL cleanly without smearing dark soot over sunlit surfaces or highlights!
    return vec4<f32>(lit, 1.0 + indirect_ratio);
}

// The 4x pipeline selects this entry only for depth-writing draws without alpha cutout.
// Keep discard out of its entire call graph so drivers can reject hidden fragments early.
@fragment
fn fs_opaque_msaa(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return shade_surface(in, front_facing, prepare_surface(in, front_facing), 1.0, true);
}

fn fs_main_surface(in: VsOut, front_facing: bool, surface: ForwardSurface) -> vec4<f32> {
    let obj = objects[in.obj_idx];
    let alpha_cutoff = obj.tex_extra.z;
    let msaa_active = (globals.params.w & 2u) != 0u;
    let alpha = surface.albedo.a;
    // WebGPU requires derivatives before the per-object cutoff and blend branches diverge.
    var alpha_width = 1.0;
    if (msaa_active) {
        alpha_width = max(fwidth(alpha), 1e-4);
    }
    let fade = obj.lod_fade.x;
    if (fade != 0.0) {
        let p = vec2<u32>(in.clip_pos.xy) & vec2<u32>(3u);
        let q = p.x ^ p.y;
        let b = ((q & 1u) << 3u) | ((p.y & 1u) << 2u) | (q & 2u) | (p.y >> 1u);
        let thr = (f32(b) + 0.5) * 0.0625;
        if ((fade > 0.0 && thr >= fade) || (fade < 0.0 && thr < -fade)) { discard; }
    }
    var a2c_alpha = 1.0;
    if (alpha_cutoff > 0.001) {
        if (msaa_active && obj.flags.w <= 0.5) {
            // Derivative-sharpened alpha for crisp hardware 4x Alpha-to-Coverage on foliage edges.
            a2c_alpha = clamp((alpha - alpha_cutoff) / alpha_width + 0.5, 0.0, 1.0);
            if (a2c_alpha <= 0.01) {
                discard;
            }
        } else if (alpha < alpha_cutoff) {
            discard;
        }
    }
    return shade_surface(in, front_facing, surface, a2c_alpha, false);
}

fn fs_main_impl(in: VsOut, front_facing: bool) -> vec4<f32> { return fs_main_surface(in, front_facing, prepare_surface(in, front_facing)); }

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> { return fs_main_impl(in, front_facing); }
