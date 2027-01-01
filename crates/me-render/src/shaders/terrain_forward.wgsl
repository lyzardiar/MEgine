const TERRAIN_INV_PI: f32 = 0.31830988618;
const TERRAIN_INV_TAU: f32 = 0.15915494309;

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

struct ShadowPassUniform {
    light_vp: mat4x4<f32>,
    wind_params: vec4<f32>,
    wind_extra: vec4<f32>,
};

struct TerrainUniform {
    model: mat4x4<f32>,
    inv_model_normal: mat4x4<f32>,
    size_height_res: vec4<f32>,     // x=size_x, y=size_z, z=max_height, w=resolution
    skirt_flags: vec4<f32>,         // x=skirt_depth, y=receive_shadows, z=receiver_layer_bit, w=reserved
    layer_albedo_rough: array<vec4<f32>, 4>, // rgb=linear albedo tint, a=roughness
    layer_tiling_tex: array<vec4<f32>, 4>,   // xy=uv tiling, z=albedo_tex_layer, w=normal_tex_layer
    layer_metallic: vec4<f32>,
    layer_blend: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(4) var normal_array: texture_2d_array<f32>;
@group(0) @binding(5) var mat_sampler: sampler;
@group(0) @binding(6) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(7) var env_sampler: sampler;

@group(1) @binding(0) var<uniform> terrain: TerrainUniform;
@group(1) @binding(1) var height_tex: texture_2d<f32>;
@group(1) @binding(2) var splat_tex: texture_2d<f32>;
@group(1) @binding(3) var splat_sampler: sampler;

@group(2) @binding(0) var<uniform> shadow_u: ShadowPassUniform;

struct TerrainVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) terrain_uv: vec2<f32>,
    @location(2) world_normal: vec3<f32>,
};

fn sample_height_tex_load(uv: vec2<f32>) -> f32 {
    let dims = vec2<i32>(textureDimensions(height_tex, 0));
    let max_c = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let coord = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(max_c);
    let c0 = vec2<i32>(floor(coord));
    let c1 = min(c0 + vec2<i32>(1, 1), max_c);
    let f = coord - vec2<f32>(c0);
    let h00 = textureLoad(height_tex, c0, 0).r;
    let h10 = textureLoad(height_tex, vec2<i32>(c1.x, c0.y), 0).r;
    let h01 = textureLoad(height_tex, vec2<i32>(c0.x, c1.y), 0).r;
    let h11 = textureLoad(height_tex, c1, 0).r;
    return mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
}

fn terrain_local_normal(uv: vec2<f32>) -> vec3<f32> {
    let res = max(terrain.size_height_res.w, 2.0);
    let du = 1.0 / (res - 1.0);
    let dx = terrain.size_height_res.x * du;
    let dz = terrain.size_height_res.y * du;
    let hl = sample_height_tex_load(uv - vec2<f32>(du, 0.0));
    let hr = sample_height_tex_load(uv + vec2<f32>(du, 0.0));
    let hd = sample_height_tex_load(uv - vec2<f32>(0.0, du));
    let hu = sample_height_tex_load(uv + vec2<f32>(0.0, du));
    return normalize(vec3<f32>((hl - hr) / max(2.0 * dx, 1e-4), 1.0, (hd - hu) / max(2.0 * dz, 1e-4)));
}

fn terrain_world_pos_and_uv(
    patch_vert: vec4<f32>,
    origin_scale_xz: vec4<f32>,
    uv_origin_scale: vec4<f32>,
    lod_skirt: vec4<f32>,
) -> array<vec4<f32>, 2> {
    let uv = clamp(uv_origin_scale.xy + patch_vert.xy * uv_origin_scale.zw, vec2<f32>(0.0), vec2<f32>(1.0));
    let lx = origin_scale_xz.x + patch_vert.x * origin_scale_xz.z;
    let lz = origin_scale_xz.y + patch_vert.y * origin_scale_xz.w;
    let h = sample_height_tex_load(uv);
    let skirt = select(0.0, max(lod_skirt.y, terrain.skirt_flags.x), patch_vert.z > 0.5);
    let local = vec4<f32>(lx, h - skirt, lz, 1.0);
    let world = terrain.model * local;
    return array<vec4<f32>, 2>(world, vec4<f32>(uv.x, uv.y, 0.0, 0.0));
}

@vertex
fn vs_terrain(
    @location(0) patch_vert: vec4<f32>,
    @location(1) origin_scale_xz: vec4<f32>,
    @location(2) uv_origin_scale: vec4<f32>,
    @location(3) lod_skirt: vec4<f32>,
) -> TerrainVsOut {
    let res = terrain_world_pos_and_uv(patch_vert, origin_scale_xz, uv_origin_scale, lod_skirt);
    let world = res[0];
    let uv = res[1].xy;
    let ln = terrain_local_normal(uv);
    let wn_raw = (terrain.inv_model_normal * vec4<f32>(ln, 0.0)).xyz;
    let wn = select(vec3<f32>(0.0, 1.0, 0.0), normalize(wn_raw), dot(wn_raw, wn_raw) > 1e-8);
    var out: TerrainVsOut;
    out.clip_pos = globals.view_proj * world;
    out.world_pos = world.xyz;
    out.terrain_uv = uv;
    out.world_normal = wn;
    return out;
}

@vertex
fn vs_terrain_shadow(
    @location(0) patch_vert: vec4<f32>,
    @location(1) origin_scale_xz: vec4<f32>,
    @location(2) uv_origin_scale: vec4<f32>,
    @location(3) lod_skirt: vec4<f32>,
) -> @builtin(position) vec4<f32> {
    let res = terrain_world_pos_and_uv(patch_vert, origin_scale_xz, uv_origin_scale, lod_skirt);
    return shadow_u.light_vp * res[0];
}

fn t_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    return vec2<f32>(atan2(d.z, d.x) * TERRAIN_INV_TAU + 0.5, acos(clamp(d.y, -1.0, 1.0)) * TERRAIN_INV_PI);
}

fn t_env_brdf_approx(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2<f32>(-1.04, 1.04) * a004 + r.zw;
}

fn t_cascade_vp(idx: u32) -> mat4x4<f32> {
    if (idx == 0u) { return globals.light_vp; }
    if (idx == 1u) { return globals.csm_vp[0]; }
    if (idx == 2u) { return globals.csm_vp[1]; }
    return globals.csm_vp[2];
}

fn t_sample_shadow_cascade(idx: u32, vp: mat4x4<f32>, world_pos: vec3<f32>, n: vec3<f32>, l_dir: vec3<f32>, is_atlas: bool) -> f32 {
    let ndl = max(dot(n, l_dir), 0.0);
    let normal_bias = mix(0.03, 0.008, ndl);
    let lp = vp * vec4<f32>(world_pos + n * normal_bias, 1.0);
    let ndc = lp.xyz / max(lp.w, 1e-5);
    let uv_local = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv_local.x <= 0.002 || uv_local.x >= 0.998 || uv_local.y <= 0.002 || uv_local.y >= 0.998 || ndc.z <= 0.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let q_off = vec2<f32>(f32(idx & 1u) * 0.5, f32(idx >> 1u) * 0.5);
    let uv = select(uv_local, q_off + uv_local * 0.5, is_atlas);
    let texel = max(globals.amb_ibl.z, 1.0 / 4096.0) * 1.25;
    let cmp = ndc.z - mix(0.0005, 0.00012, ndl);
    let s0 = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-texel, -texel), cmp);
    let s1 = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>( texel, -texel), cmp);
    let s2 = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-texel,  texel), cmp);
    let s3 = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>( texel,  texel), cmp);
    return (s0 + s1 + s2 + s3) * 0.25;
}

fn t_sample_shadow(world_pos: vec3<f32>, n: vec3<f32>, l_dir: vec3<f32>) -> f32 {
    if (terrain.skirt_flags.y < 0.5 || globals.dir_light_dir.w < 0.5) { return 1.0; }
    let view_z = dot(world_pos - globals.camera_pos.xyz, globals.cam_forward.xyz);
    if (globals.cam_forward.w < 1.5) {
        return t_sample_shadow_cascade(0u, globals.light_vp, world_pos, n, l_dir, false);
    }
    let splits = globals.csm_splits;
    var c = 3u;
    if (view_z < splits.x) { c = 0u; }
    else if (view_z < splits.y) { c = 1u; }
    else if (view_z < splits.z) { c = 2u; }
    else if (view_z >= splits.w) { return 1.0; }
    return t_sample_shadow_cascade(c, t_cascade_vp(c), world_pos, n, l_dir, true);
}

struct TerrainMaterialSample {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    roughness: f32,
    metallic: f32,
};

fn eval_terrain_material(in: TerrainVsOut) -> TerrainMaterialSample {
    let res = max(terrain.size_height_res.w, 2.0);
    let splat_uv = (in.terrain_uv * (res - 1.0) + 0.5) / res;
    let splat_raw = textureSampleLevel(splat_tex, splat_sampler, splat_uv, 0.0);
    let ln = terrain_local_normal(in.terrain_uv);
    let wn_raw = (terrain.inv_model_normal * vec4<f32>(ln, 0.0)).xyz;
    let ng = select(vec3<f32>(0.0, 1.0, 0.0), normalize(wn_raw), dot(wn_raw, wn_raw) > 1e-8);
    let t_raw = vec3<f32>(1.0, 0.0, 0.0) - ng * ng.x;
    let tangent = select(vec3<f32>(1.0, 0.0, 0.0), normalize(t_raw), dot(t_raw, t_raw) > 1e-6);
    let bitangent = cross(tangent, ng);

    var w = max(splat_raw, vec4<f32>(0.0));
    let w_sum = w.x + w.y + w.z + w.w;
    w = select(vec4<f32>(1.0, 0.0, 0.0, 0.0), w / w_sum, w_sum > 1e-4);

    var albedo_acc = vec3<f32>(0.0);
    var n_acc = vec3<f32>(0.0);
    var rough_acc = 0.0;
    var metal_acc = 0.0;
    for (var i = 0; i < 4; i++) {
        let wi = w[i];
        let tile_tex = terrain.layer_tiling_tex[i];
        let uv = in.terrain_uv * tile_tex.xy;
        let a_layer = i32(tile_tex.z + 0.5);
        let n_layer = i32(tile_tex.w + 0.5);
        var col = terrain.layer_albedo_rough[i].rgb;
        if (a_layer > 0) {
            col *= textureSampleLevel(albedo_array, mat_sampler, uv, a_layer, 0.0).rgb;
        }
        var ln_tex = ng;
        if (n_layer > 0) {
            let enc = textureSampleLevel(normal_array, mat_sampler, uv, n_layer, 0.0).xyz * 2.0 - vec3<f32>(1.0);
            ln_tex = normalize(tangent * enc.x + bitangent * enc.y + ng * max(enc.z, 0.05));
        }
        albedo_acc += col * wi;
        n_acc += ln_tex * wi;
        rough_acc += terrain.layer_albedo_rough[i].a * wi;
        metal_acc += terrain.layer_metallic[i] * wi;
    }
    let n = select(ng, normalize(n_acc), dot(n_acc, n_acc) > 1e-6);
    return TerrainMaterialSample(albedo_acc, n, clamp(rough_acc, 0.045, 1.0), clamp(metal_acc, 0.0, 1.0));
}

fn shade_terrain(in: TerrainVsOut, mat: TerrainMaterialSample) -> vec4<f32> {
    let debug_mode = globals.params.y;
    if (debug_mode == 1u) { return vec4<f32>(mat.albedo, 1.0); }
    if (debug_mode == 2u) { return vec4<f32>(mat.normal * 0.5 + 0.5, 1.0); }
    if (debug_mode == 3u) {
        let vp = globals.view_proj;
        let fwd = normalize(vec3<f32>(vp[0].z, vp[1].z, vp[2].z));
        let d = dot(in.world_pos - globals.camera_pos.xyz, fwd) - 10.0;
        let g = 0.5 + 0.5 * d / (abs(d) + 10.0);
        return vec4<f32>(vec3<f32>(g), 1.0);
    }

    let n = mat.normal;
    let inv_z = globals.inv_view_proj[2];
    let v = normalize(select(globals.camera_pos.xyz - in.world_pos, -inv_z.xyz, inv_z.w == 0.0));
    let n_dot_v = max(dot(n, v), 1e-4);
    let l_dir = normalize(-globals.dir_light_dir.xyz);
    let n_dot_l = max(dot(n, l_dir), 0.0);
    let f0 = mix(vec3<f32>(0.04), mat.albedo, mat.metallic);

    var radiance = vec3<f32>(0.0);
    if (n_dot_l > 0.0) {
        let vis = t_sample_shadow(in.world_pos, n, l_dir);
        let shadow = mix(1.0, vis, globals.directional_shadow.x);
        let h = normalize(v + l_dir);
        let noh = clamp(dot(n, h), 0.0, 1.0);
        let a = max(mat.roughness * mat.roughness, 0.002);
        let a2 = a * a;
        let denom = (1.0 - noh) * (1.0 + noh) + a2 * noh * noh;
        let ratio = a / max(denom, 1e-5);
        let d = TERRAIN_INV_PI * ratio * ratio;
        let r = mat.roughness + 1.0;
        let k = (r * r) * 0.125;
        let g = (n_dot_v / (n_dot_v * (1.0 - k) + k)) * (n_dot_l / (n_dot_l * (1.0 - k) + k));
        let f = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);
        let spec = (d * g * f) / max(4.0 * n_dot_v * n_dot_l, 1e-4);
        let kd = (vec3<f32>(1.0) - f) * (1.0 - mat.metallic);
        radiance = (kd * mat.albedo * TERRAIN_INV_PI + spec) * n_dot_l * globals.dir_light_color.rgb * globals.dir_light_color.w * shadow;
    }

    let max_mip = f32(max(globals.environment_mip_counts.x, 1u) - 1u);
    let irr_mip = min(7.0, max_mip);
    let spec_mip = clamp(mat.roughness * (1.7 - 0.7 * mat.roughness) * min(6.0, max_mip), 0.0, min(6.0, max_mip));
    let env_irr = textureSampleLevel(env_hdr_tex, env_sampler, t_equirect_uv(n), irr_mip).rgb;
    let env_spec = textureSampleLevel(env_hdr_tex, env_sampler, t_equirect_uv(reflect(-v, n)), spec_mip).rgb;
    let dfg = t_env_brdf_approx(mat.roughness, n_dot_v);
    let f_ibl = f0 + (max(vec3<f32>(1.0 - mat.roughness), f0) - f0) * pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 5.0);
    let ibl_diff = (vec3<f32>(1.0) - f_ibl) * (1.0 - mat.metallic) * mat.albedo * env_irr * globals.amb_ibl.x;
    let ibl_spec = env_spec * (f0 * dfg.x + vec3<f32>(dfg.y)) * globals.amb_ibl.y;
    var lit = radiance + ibl_diff + ibl_spec;

    let fog_d = globals.fog_color.w;
    if (fog_d > 0.0001) {
        let view_vec = in.world_pos - globals.camera_pos.xyz;
        let view_dist = select(length(view_vec), max(dot(view_vec, -v), 0.0), globals.inv_view_proj[2].w == 0.0);
        let hf = exp(-max(in.world_pos.y - globals.camera_pos.y + 4.0, 0.0) * 0.018);
        let fog_f = clamp(1.0 - exp(-pow(view_dist * fog_d * mix(0.55, 1.15, hf), 2.0)), 0.0, 1.0);
        let sun_scatter = globals.dir_light_color.rgb * clamp(globals.dir_light_color.w * 0.14, 0.0, 0.55)
            * pow(max(dot(normalize(view_vec), l_dir), 0.0), 6.0);
        lit = mix(lit, globals.fog_color.rgb + sun_scatter, fog_f);
    }
    lit = clamp(lit, vec3<f32>(-65504.0), vec3<f32>(65504.0));
    if ((globals.params.w & 2u) != 0u) { return vec4<f32>(lit, 1.0); }
    let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
    let indirect_ratio = clamp(dot(ibl_diff, luma_w) / max(dot(lit, luma_w), 1e-4), 0.0, 1.0);
    return vec4<f32>(lit, 1.0 + indirect_ratio);
}

@fragment
fn fs_terrain(in: TerrainVsOut) -> @location(0) vec4<f32> {
    let mat = eval_terrain_material(in);
    return shade_terrain(in, mat);
}
