// 3D Water Surface shader: 2-octave Gerstner-like waves, depth-aware refraction,
// Beer-Lambert absorption, shoreline contact foam, Schlick Fresnel sky reflection,
// and directional sun GGX specular.

const WATER_INV_PI: f32 = 0.31830988618;
const WATER_INV_TAU: f32 = 0.15915494309;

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

struct WaterUniform {
    model: mat4x4<f32>,
    shallow_fade: vec4<f32>,   // rgb = shallow_color, w = depth_fade_distance
    deep_wave: vec4<f32>,      // rgb = deep_color, w = wave_speed
    wave_params: vec4<f32>,    // x = wave_scale, y = wave_amplitude, z = normal_strength, w = refraction_strength
    surface_params: vec4<f32>, // x = fresnel_power, y = specular_roughness, z = foam_depth, w = reserved
    foam_color: vec4<f32>,     // rgb = foam_color, w = reserved
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> waters: array<WaterUniform>;
@group(0) @binding(2) var opaque_tex: texture_2d<f32>;
@group(0) @binding(3) var depth_tex: texture_depth_2d;
@group(0) @binding(4) var env_hdr_tex: texture_2d<f32>;
@group(0) @binding(5) var linear_sampler: sampler;
@group(0) @binding(6) var env_sampler: sampler;

struct WaterVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) water_idx: u32,
};

fn wave_height(xz: vec2<f32>, t: f32, scale: f32, amp: f32) -> f32 {
    let k1 = vec2<f32>(0.85, 0.42) * scale;
    let k2 = vec2<f32>(-0.55, 1.15) * scale;
    let p1 = dot(xz, k1) + t * 1.45;
    let p2 = dot(xz, k2) - t * 1.95;
    let w1 = sin(p1) * 0.65;
    let w2 = sin(p2) * 0.35;
    return (w1 + w2) * amp;
}

fn wave_normal_world(xz: vec2<f32>, t: f32, scale: f32, amp: f32, strength: f32) -> vec3<f32> {
    let k1 = vec2<f32>(0.85, 0.42) * scale;
    let k2 = vec2<f32>(-0.55, 1.15) * scale;
    let p1 = dot(xz, k1) + t * 1.45;
    let p2 = dot(xz, k2) - t * 1.95;
    let d1 = cos(p1) * 0.65 * k1;
    let d2 = cos(p2) * 0.35 * k2;
    let s3 = sin(dot(xz, vec2<f32>(2.1, -1.7) * scale) + t * 2.8) * 0.08 * scale;
    let grad = (d1 + d2) * max(amp, 0.02) * 2.5 * strength + vec2<f32>(s3, -s3) * strength * 0.25;
    return normalize(vec3<f32>(-grad.x, 1.0, -grad.y));
}

@vertex
fn vs_water(
    @location(0) pos_uv: vec4<f32>,
    @builtin(instance_index) inst: u32,
) -> WaterVsOut {
    let w = waters[inst];
    let local_base = vec3<f32>(pos_uv.x, 0.0, pos_uv.y);
    let world_base = w.model * vec4<f32>(local_base, 1.0);
    let t = globals.surface_time * w.deep_wave.w;
    let h = wave_height(world_base.xz, t, max(w.wave_params.x, 0.05), w.wave_params.y);
    let world_pos = world_base.xyz + vec3<f32>(0.0, h, 0.0);
    var out: WaterVsOut;
    out.clip_pos = globals.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.uv = pos_uv.zw;
    out.water_idx = inst;
    return out;
}

fn water_dir_to_equirect_uv(dir: vec3<f32>) -> vec2<f32> {
    let d = normalize(dir);
    return vec2<f32>(atan2(d.z, d.x) * WATER_INV_TAU + 0.5, acos(clamp(d.y, -1.0, 1.0)) * WATER_INV_PI);
}

fn water_eval_procedural_sky(ray_dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(ray_dir);
    let s = normalize(-globals.dir_light_dir.xyz);
    let rayleigh = globals.sky_params.y;
    let mie_strength = globals.sky_params.z;
    let g = clamp(globals.sky_params.w, 0.0, 0.99);
    let y = clamp(d.y, -1.0, 1.0);
    let horizon_t = pow(1.0 - max(y, 0.0), 2.6);
    var col = mix(globals.sky_zenith.rgb, globals.sky_horizon.rgb, horizon_t) * rayleigh;
    let mu = clamp(dot(d, s), -1.0, 1.0);
    let g2 = g * g;
    let hg = (1.0 - g2) / (4.0 * 3.14159265 * pow(max(1.0 + g2 - 2.0 * g * mu, 1e-4), 1.5));
    let sun_vis = smoothstep(-0.08, 0.08, s.y);
    let mie_tint = vec3<f32>(1.0, 0.95, 0.85);
    col += mie_tint * (mie_strength * min(hg, 8.0) * sun_vis);
    let disc_cos = globals.sky_zenith.w;
    let disc = smoothstep(disc_cos - 0.0008, disc_cos + 0.0002, mu);
    col += mie_tint * (disc * globals.sky_horizon.w * smoothstep(-0.04, 0.02, y) * sun_vis);
    if (y < 0.0) {
        let ground_t = smoothstep(0.0, -0.35, y);
        col = mix(globals.sky_horizon.rgb * rayleigh, globals.sky_ground.rgb * max(rayleigh, 0.25), ground_t);
    }
    return col * globals.sky_ground.w;
}

fn water_view_z(uv: vec2<f32>, depth: f32) -> f32 {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = globals.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let inv_w = select(1.0 / max(abs(wp.w), 1e-5), -1.0 / max(abs(wp.w), 1e-5), wp.w < 0.0);
    let world_pos = wp.xyz * inv_w;
    let fwd_len = length(globals.cam_forward.xyz);
    let fwd = select(vec3<f32>(0.0, 0.0, -1.0), globals.cam_forward.xyz / max(fwd_len, 1e-5), fwd_len > 1e-4);
    return max(dot(world_pos - globals.camera_pos.xyz, fwd), 0.05);
}

fn water_refract_uv(screen_uv: vec2<f32>, n: vec3<f32>, water_thickness: f32, w: WaterUniform) -> vec2<f32> {
    let refr_scale = w.wave_params.w * clamp(water_thickness / max(w.shallow_fade.w * 0.35, 0.25), 0.15, 1.0);
    return clamp(screen_uv + n.xz * refr_scale, vec2<f32>(0.001), vec2<f32>(0.999));
}

fn shade_water(in: WaterVsOut, water_thickness: f32, n: vec3<f32>, refr_uv: vec2<f32>) -> vec4<f32> {
    let w = waters[in.water_idx];
    let t = globals.surface_time * w.deep_wave.w;
    let v = normalize(globals.camera_pos.xyz - in.world_pos);
    let n_dot_v = clamp(dot(n, v), 0.001, 1.0);

    let bg = textureSampleLevel(opaque_tex, linear_sampler, refr_uv, 0.0).rgb;

    // Beer-Lambert shallow-to-deep absorption.
    let fade_dist = max(w.shallow_fade.w, 0.1);
    let absorb = 1.0 - exp(-water_thickness * (2.2 / fade_dist));
    let water_body = mix(w.shallow_fade.rgb, w.deep_wave.rgb, clamp(absorb, 0.0, 1.0));
    let underwater = mix(bg, water_body, clamp(0.18 + absorb * 0.78, 0.0, 0.96));

    // Schlick Fresnel reflection from procedural sky or environment HDR.
    let r_dir = normalize(reflect(-v, n));
    var sky_refl: vec3<f32>;
    if (globals.sky_params.x > 0.5) {
        sky_refl = water_eval_procedural_sky(r_dir);
    } else {
        sky_refl = textureSampleLevel(env_hdr_tex, env_sampler, water_dir_to_equirect_uv(r_dir), 0.0).rgb * globals.amb_ibl.w;
    }
    let f0 = 0.02;
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - n_dot_v, max(w.surface_params.x, 1.0)), 0.0, 0.95);

    // Directional sun GGX specular.
    let l_dir = normalize(-globals.dir_light_dir.xyz);
    let h = normalize(v + l_dir);
    let n_dot_l = max(dot(n, l_dir), 0.0);
    let n_dot_h = max(dot(n, h), 0.0);
    let rough = clamp(w.surface_params.y, 0.03, 1.0);
    let a = rough * rough;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    let d_ggx = a2 / max(3.14159265 * denom * denom, 1e-5);
    let spec = globals.dir_light_color.rgb * globals.dir_light_color.w * d_ggx * n_dot_l * fresnel * 0.35;

    var col = mix(underwater, sky_refl, fresnel) + spec;

    // Shoreline contact foam with gentle animated breakup.
    let foam_d = max(w.surface_params.z, 0.01);
    let foam_wave = 0.5 + 0.5 * sin(in.world_pos.x * 3.1 + in.world_pos.z * 2.4 - t * 2.2);
    let foam_mask = (1.0 - smoothstep(0.0, foam_d, water_thickness)) * mix(0.65, 1.0, foam_wave);
    col = mix(col, w.foam_color.rgb, clamp(foam_mask * 0.85, 0.0, 0.92));

    let fog_d = globals.fog_color.w;
    if (fog_d > 0.0001) {
        let dist = length(in.world_pos - globals.camera_pos.xyz);
        let fog_f = clamp(1.0 - exp(-pow(dist * fog_d, 2.0)), 0.0, 1.0);
        col = mix(col, globals.fog_color.rgb, fog_f);
    }

    let edge_alpha = smoothstep(0.0, 0.06, water_thickness);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(65504.0)), edge_alpha);
}

@fragment
fn fs_water(in: WaterVsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let scene_depth = textureLoad(depth_tex, px, 0);
    if (in.clip_pos.z > scene_depth) {
        discard;
    }
    let w = waters[in.water_idx];
    let screen_uv = clamp(in.clip_pos.xy / max(vec2<f32>(dims), vec2<f32>(1.0)), vec2<f32>(0.001), vec2<f32>(0.999));
    let sky_thickness = max(w.shallow_fade.w * 4.0, 24.0);
    let water_z = water_view_z(screen_uv, in.clip_pos.z);
    let thickness = select(
        max(water_view_z(screen_uv, scene_depth) - water_z, 0.0),
        sky_thickness,
        scene_depth >= 0.99995,
    );
    let t = globals.surface_time * w.deep_wave.w;
    let n = wave_normal_world(in.world_pos.xz, t, max(w.wave_params.x, 0.05), w.wave_params.y, w.wave_params.z);
    var refr_uv = water_refract_uv(screen_uv, n, thickness, w);
    let rpx = clamp(vec2<i32>(refr_uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
    let refr_d = textureLoad(depth_tex, rpx, 0);
    if (refr_d < in.clip_pos.z) {
        refr_uv = screen_uv;
    }
    return shade_water(in, thickness, n, refr_uv);
}

@fragment
fn fs_water_gl(in: WaterVsOut) -> @location(0) vec4<f32> {
    let w = waters[in.water_idx];
    let dims = vec2<f32>(textureDimensions(opaque_tex));
    let screen_uv = clamp(in.clip_pos.xy / max(dims, vec2<f32>(1.0)), vec2<f32>(0.001), vec2<f32>(0.999));
    let t = globals.surface_time * w.deep_wave.w;
    let n = wave_normal_world(in.world_pos.xz, t, max(w.wave_params.x, 0.05), w.wave_params.y, w.wave_params.z);
    let refr_uv = water_refract_uv(screen_uv, n, 0.5, w);
    return shade_water(in, 0.5, n, refr_uv);
}
