// Multi-channel projected box decals rendered after opaque geometry and before transparent geometry.
// Reconstructs world position from depth, decodes receiver layer/normal/roughness/metallic,
// applies optional tangent-space normal and ORM maps, evaluates GGX direct sun + equirect IBL,
// and composites using Alpha (premultiplied), Multiply, or Additive blend pipelines.

const INV_PI: f32 = 0.31830988618;
const INV_TAU: f32 = 0.15915494309;
const DECAL_CH_ALBEDO: u32 = 1u;
const DECAL_CH_NORMAL: u32 = 2u;
const DECAL_CH_ROUGHNESS: u32 = 4u;
const DECAL_CH_METALLIC: u32 = 8u;
const DECAL_BLEND_MULTIPLY: u32 = 1u;
const DECAL_BLEND_ADDITIVE: u32 = 2u;

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    fog_color: vec4<f32>,
    env_post: vec4<f32>,
    amb_ibl: vec4<f32>,
    params: vec4<u32>,
    urp_params: vec4<f32>,
    urp_extra: vec4<f32>,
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
};

struct GpuDecal {
    model: mat4x4<f32>,
    inv_model: mat4x4<f32>,
    base_color: vec4<f32>,
    proj_axis_opacity: vec4<f32>, // xyz=world +Z axis, w=opacity
    params: vec4<f32>,            // x=fade_angle, y=normal_strength, z=roughness, w=metallic
    tex_layers: vec4<u32>,        // x=albedo_tex, y=normal_tex, z=orm_tex, w=channel_mask
    layers: vec4<u32>,            // x=target_layers, y=blend_mode
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> decals: array<GpuDecal>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(4) var mat_sampler: sampler;
@group(0) @binding(5) var receivers: texture_2d<f32>;
@group(0) @binding(8) var normal_array: texture_2d_array<f32>;
@group(0) @binding(9) var orm_array: texture_2d_array<f32>;
@group(0) @binding(10) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(11) var env_sampler: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) @interpolate(flat) decal_idx: u32,
};

struct DecalLighting {
    diffuse: vec3<f32>,
    spec: vec3<f32>,
    ndotl: f32,
};

@vertex
fn vs_decal(@location(0) pos: vec3<f32>, @builtin(instance_index) inst: u32) -> VsOut {
    let decal = decals[inst];
    let world = decal.model * vec4<f32>(pos, 1.0);
    return VsOut(globals.view_proj * world, inst);
}

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    return wp.xyz * inv_w;
}

fn decal_oct_decode(p: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(p.x, p.y, 1.0 - abs(p.x) - abs(p.y));
    if v.z < 0.0 {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        v.x = (1.0 - abs(p.y)) * sx;
        v.y = (1.0 - abs(p.x)) * sy;
    }
    let len2 = dot(v, v);
    return select(vec3<f32>(0.0, 1.0, 0.0), v * inverseSqrt(max(len2, 1e-12)), len2 > 1e-12);
}

fn decal_unpack_rm(packed: f32) -> vec2<f32> {
    let code = u32(clamp(round(packed), 0.0, 2047.0));
    let r = f32((code >> 5u) & 63u) / 63.0;
    let m = f32(code & 31u) / 31.0;
    return vec2<f32>(clamp(r, 0.045, 1.0), clamp(m, 0.0, 1.0));
}

fn dir_to_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    return vec2<f32>(atan2(d.z, d.x) * INV_TAU + 0.5, acos(clamp(d.y, -1.0, 1.0)) * INV_PI);
}

fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2<f32>(-1.04, 1.04) * a004 + r.zw;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let noh = clamp(n_dot_h, 0.0, 1.0);
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = (1.0 - noh) * (1.0 + noh) + a2 * noh * noh;
    let ratio = a / max(denom, 1e-6);
    return INV_PI * ratio * ratio;
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    return (n_dot_v / (n_dot_v * (1.0 - k) + k)) * (n_dot_l / (n_dot_l * (1.0 - k) + k));
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_decal_lighting(
    n: vec3<f32>,
    v: vec3<f32>,
    l_dir: vec3<f32>,
    sun_rad: vec3<f32>,
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
) -> DecalLighting {
    let n_dot_l = max(dot(n, l_dir), 0.0);
    let n_dot_v = max(dot(n, v), 1e-4);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);

    var direct_diff = vec3<f32>(0.0);
    var direct_spec = vec3<f32>(0.0);
    if (n_dot_l > 0.0) {
        let half_dir = v + l_dir;
        let half_len_sq = dot(half_dir, half_dir);
        if (half_len_sq < 1e-8) {
            direct_diff = albedo * ((1.0 - metallic) * 0.96 * INV_PI * n_dot_l) * sun_rad;
        } else {
            let h = half_dir * inverseSqrt(half_len_sq);
            let d = distribution_ggx(dot(n, h), roughness);
            let g = geometry_smith(n_dot_v, n_dot_l, roughness);
            let f = fresnel_schlick(max(dot(h, v), 0.0), f0);
            let spec = (d * g * f) / max(4.0 * n_dot_v * n_dot_l, 1e-4);
            let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
            direct_diff = kd * albedo * INV_PI * n_dot_l * sun_rad;
            direct_spec = spec * n_dot_l * sun_rad;
        }
    }

    let mip_count = max(globals.environment_mip_counts.x, 1u);
    let max_mip = f32(mip_count - 1u);
    let spec_max = min(6.0, max_mip);
    let spec_mip = clamp(roughness * (1.7 - 0.7 * roughness) * spec_max, 0.0, spec_max);
    let irr_mip = min(7.0, max_mip);

    let env_irr = textureSampleLevel(env_hdr_tex, env_sampler, dir_to_equirect_uv(n), irr_mip).rgb;
    let env_spec = textureSampleLevel(env_hdr_tex, env_sampler, dir_to_equirect_uv(reflect(-v, n)), spec_mip).rgb;
    let dfg = env_brdf_approx(roughness, n_dot_v);
    let f_ibl = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 5.0);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    let ibl_diff = kd_ibl * albedo * env_irr * globals.amb_ibl.x;
    let ibl_spec = env_spec * (f0 * dfg.x + vec3<f32>(dfg.y)) * globals.amb_ibl.y;

    return DecalLighting(direct_diff + ibl_diff, direct_spec + ibl_spec, n_dot_l);
}

fn shade_decal(decal: GpuDecal, uv_screen: vec2<f32>, scene_d: f32, receiver_data: vec4<f32>) -> vec4<f32> {
    let world_pos = reconstruct_world_pos(uv_screen, scene_d);

    // Compute screen-space geometric normal before any discard so derivatives stay defined.
    let dpdx = dpdx(world_pos);
    let dpdy = dpdy(world_pos);
    let raw_n = cross(dpdy, dpdx);
    let n_len2 = dot(raw_n, raw_n);
    let geo_normal = select(vec3<f32>(0.0, 1.0, 0.0), raw_n * inverseSqrt(max(n_len2, 1e-12)), n_len2 > 1e-12);

    let layer_index = u32(receiver_data.r);
    if (scene_d >= 0.99995 || layer_index == 0u) { discard; }
    let receiver = 1u << (layer_index - 1u);
    if ((decal.layers.x & receiver) == 0u) { discard; }
    let local = decal.inv_model * vec4<f32>(world_pos, 1.0);
    if (abs(local.x) > 0.5 || abs(local.y) > 0.5 || abs(local.z) > 0.5) {
        discard;
    }

    let has_encoded = dot(receiver_data.gb, receiver_data.gb) >= 1e-8 || receiver_data.a != 0.0;
    let n_base = select(geo_normal, decal_oct_decode(receiver_data.gb), has_encoded);
    let rm_base = decal_unpack_rm(receiver_data.a);
    let r_base = rm_base.x;
    let m_base = rm_base.y;

    let proj_axis = normalize(decal.proj_axis_opacity.xyz);
    let align = abs(dot(n_base, proj_axis));
    let fade_start = decal.params.x;
    let angle_fade = select(
        smoothstep(fade_start, min(fade_start + 0.2, 1.0), align),
        1.0,
        fade_start <= 0.001,
    );

    let decal_uv = vec2<f32>(local.x + 0.5, 0.5 - local.y);
    let albedo_layer = i32(decal.tex_layers.x);
    let tex_sample = textureSampleLevel(albedo_array, mat_sampler, decal_uv, albedo_layer, 0.0);
    let albedo = tex_sample.rgb * decal.base_color.rgb;
    let alpha = clamp(tex_sample.a * decal.base_color.a * decal.proj_axis_opacity.w * angle_fade, 0.0, 1.0);
    if (alpha <= 0.001) {
        discard;
    }

    let mask = decal.tex_layers.w;
    let write_albedo = (mask & DECAL_CH_ALBEDO) != 0u;
    let write_normal = (mask & DECAL_CH_NORMAL) != 0u;
    let write_roughness = (mask & DECAL_CH_ROUGHNESS) != 0u;
    let write_metallic = (mask & DECAL_CH_METALLIC) != 0u;
    let normal_layer = decal.tex_layers.y;
    let orm_layer = decal.tex_layers.z;

    // Right-handed decal tangent basis projected onto the receiver surface plane.
    let x_raw = decal.model[0].xyz;
    let x_len2 = dot(x_raw, x_raw);
    var t_raw = vec3<f32>(0.0);
    if (x_len2 > 1e-8) {
        let x_dir = x_raw * inverseSqrt(x_len2);
        t_raw = x_dir - n_base * dot(x_dir, n_base);
    }
    if (dot(t_raw, t_raw) < 1e-6) {
        let y_raw = decal.model[1].xyz;
        let y_len2 = dot(y_raw, y_raw);
        if (y_len2 > 1e-8) {
            let y_dir = y_raw * inverseSqrt(y_len2);
            t_raw = y_dir - n_base * dot(y_dir, n_base);
        }
    }
    let fallback = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n_base.x) > 0.9);
    var t = normalize(fallback - n_base * dot(fallback, n_base));
    if (dot(t_raw, t_raw) >= 1e-6) {
        t = normalize(t_raw);
    }
    let b = normalize(cross(n_base, t));

    var n_final = n_base;
    if (write_normal && normal_layer > 0u) {
        let n_tex = textureSampleLevel(normal_array, mat_sampler, decal_uv, i32(normal_layer), 0.0).xyz;
        let n_xy = (n_tex.xy * 2.0 - vec2<f32>(1.0)) * decal.params.y;
        let n_z = max(n_tex.z * 2.0 - 1.0, 0.05);
        n_final = normalize(t * n_xy.x + b * n_xy.y + n_base * n_z);
    }

    var orm = vec3<f32>(1.0);
    if ((write_roughness || write_metallic) && orm_layer > 0u) {
        orm = textureSampleLevel(orm_array, mat_sampler, decal_uv, i32(orm_layer), 0.0).rgb;
    }
    let r_final = select(r_base, clamp(decal.params.z * orm.g, 0.045, 1.0), write_roughness);
    let m_final = select(m_base, clamp(decal.params.w * orm.b, 0.0, 1.0), write_metallic);

    let inv_d = globals.inv_view_proj[2];
    let v = normalize(select(globals.camera_pos.xyz - world_pos, -inv_d.xyz, inv_d.w == 0.0));
    let light_dir = normalize(-globals.dir_light_dir.xyz);
    let intensity = select(0.0, globals.dir_light_color.w, (globals.light_layer_masks.x & receiver) != 0u);
    let sun_rad = globals.dir_light_color.rgb * intensity;
    let blend_mode = decal.layers.y;

    if (!write_albedo) {
        // PBR-only decal: preserve underlying albedo hue while modulating specular & normal shading.
        let neutral = vec3<f32>(0.5);
        let base_l = eval_decal_lighting(n_base, v, light_dir, sun_rad, neutral, r_base, m_base);
        let new_l = eval_decal_lighting(n_final, v, light_dir, sun_rad, neutral, r_final, m_final);
        let spec_add = clamp(max(new_l.spec - base_l.spec, vec3<f32>(0.0)), vec3<f32>(0.0), vec3<f32>(65504.0));
        let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
        let darken = clamp(
            max(0.0, base_l.ndotl - new_l.ndotl) * 0.65
                + max(0.0, dot(base_l.spec, luma_w) - dot(new_l.spec, luma_w)) * 0.5,
            0.0,
            0.85,
        );
        if (blend_mode == DECAL_BLEND_ADDITIVE) {
            return vec4<f32>(spec_add, alpha);
        }
        if (blend_mode == DECAL_BLEND_MULTIPLY) {
            return vec4<f32>(vec3<f32>(0.0), darken * alpha);
        }
        return vec4<f32>(spec_add * alpha, darken * alpha);
    }

    if (blend_mode == DECAL_BLEND_MULTIPLY) {
        let mul_rgb = clamp(albedo, vec3<f32>(0.0), vec3<f32>(1.0));
        return vec4<f32>(mul_rgb * alpha, alpha);
    }

    let lit_l = eval_decal_lighting(n_final, v, light_dir, sun_rad, albedo, r_final, m_final);
    let lit = clamp(lit_l.diffuse + lit_l.spec, vec3<f32>(0.0), vec3<f32>(65504.0));
    if (blend_mode == DECAL_BLEND_ADDITIVE) {
        return vec4<f32>(lit, alpha);
    }
    // Premultiplied alpha composite.
    return vec4<f32>(lit * alpha, alpha);
}

@fragment
fn fs_decal(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / vec2<f32>(dims);
    return shade_decal(decals[in.decal_idx], uv, textureLoad(depth_tex, px, 0), textureLoad(receivers, px, 0));
}

// MSAA only
@group(0) @binding(6) var depth_ms: texture_depth_multisampled_2d;
@group(0) @binding(7) var receivers_ms: texture_multisampled_2d<f32>;

@fragment
fn fs_decal_msaa(in: VsOut, @builtin(sample_index) sample: u32) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_ms));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / vec2<f32>(dims);
    // Match color coverage, depth, layer, normal and R/M before resolving the MSAA attachment.
    return shade_decal(decals[in.decal_idx], uv, textureLoad(depth_ms, px, i32(sample)), textureLoad(receivers_ms, px, i32(sample)));
}
