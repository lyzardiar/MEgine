const PI: f32 = 3.14159265359;

struct FrameGlobals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    camera_pos: vec4<f32>,
    dir_light_dir: vec4<f32>,
    dir_light_color: vec4<f32>,
    params: vec4<u32>,
};
struct GpuPointLight {
    pos_range: vec4<f32>,
    color_intensity: vec4<f32>,
};
struct GpuDrawObject {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    mr_model: vec4<f32>,
    emissive: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> objects: array<GpuDrawObject>;
@group(0) @binding(2) var<storage, read> point_lights: array<GpuPointLight>;
@group(0) @binding(3) var shadow_tex: texture_depth_2d;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) obj_idx: u32,
};

@vertex
fn vs_main(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) _tangent: vec4<f32>,
    @builtin(instance_index) inst: u32,
) -> VsOut {
    let obj = objects[inst];
    let world = obj.model * vec4<f32>(pos, 1.0);
    let n = normalize((obj.model * vec4<f32>(normal, 0.0)).xyz);
    var out: VsOut;
    out.clip_pos = globals.view_proj * world;
    out.world_pos = world.xyz;
    out.world_normal = n;
    out.uv = uv;
    out.obj_idx = inst;
    return out;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-5);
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

fn eval_pbr(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, metallic: f32, roughness: f32) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) { return vec3<f32>(0.0); }
    let n_dot_v = max(dot(n, v), 1e-4);
    let h = normalize(v + l);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let d = distribution_ggx(n_dot_h, roughness);
    let g = geometry_smith(n_dot_v, n_dot_l, roughness);
    let f = fresnel_schlick(h_dot_v, f0);
    let spec = (d * g * f) / max(4.0 * n_dot_v * n_dot_l, 1e-4);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * n_dot_l;
}

fn sample_shadow(world_pos: vec3<f32>, n: vec3<f32>) -> f32 {
    let lp = globals.light_vp * vec4<f32>(world_pos + n * 0.03, 1.0);
    let ndc = lp.xyz / max(lp.w, 1e-5);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    var sum = 0.0;
    let texel = 1.0 / 1024.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            sum += textureSampleCompare(shadow_tex, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel, ndc.z - 0.002);
        }
    }
    return sum / 9.0;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let obj = objects[in.obj_idx];
    let albedo = obj.base_color.rgb;
    let metallic = obj.mr_model.x;
    let roughness = obj.mr_model.y;
    let model_id = u32(obj.mr_model.z + 0.5);
    let debug_mode = globals.params.y;
    let n = normalize(in.world_normal);

    if (debug_mode == 1u) { return vec4<f32>(albedo, 1.0); }
    if (debug_mode == 2u) { return vec4<f32>(n * 0.5 + 0.5, 1.0); }
    if (debug_mode == 3u) {
        let d = clamp(in.clip_pos.z, 0.0, 1.0);
        return vec4<f32>(d, d, d, 1.0);
    }
    if (debug_mode == 5u) { return vec4<f32>(0.15, 0.35, 0.05, 1.0); }
    if (model_id == 2u) { return vec4<f32>(albedo + obj.emissive.rgb, obj.base_color.a); }

    let v = normalize(globals.camera_pos.xyz - in.world_pos);
    let l_dir = normalize(-globals.dir_light_dir.xyz);
    let shadow = sample_shadow(in.world_pos, n);

    var radiance = vec3<f32>(0.0);
    if (model_id == 1u) {
        let ndl = dot(n, l_dir) * shadow;
        let band = smoothstep(0.05, 0.12, ndl) * 0.7 + smoothstep(0.55, 0.62, ndl) * 0.3;
        let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.35;
        radiance += albedo * globals.dir_light_color.rgb * globals.dir_light_color.w * (0.25 + band) + vec3<f32>(rim);
    } else {
        radiance += eval_pbr(n, v, l_dir, albedo, metallic, roughness)
            * globals.dir_light_color.rgb * globals.dir_light_color.w * shadow;
    }

    let pt_count = globals.params.x;
    for (var i = 0u; i < pt_count; i++) {
        let pt = point_lights[i];
        let to_l = pt.pos_range.xyz - in.world_pos;
        let dist = length(to_l);
        if (dist < pt.pos_range.w) {
            let atten = pow(clamp(1.0 - dist / pt.pos_range.w, 0.0, 1.0), 2.0) / max(dist * dist, 0.25);
            radiance += eval_pbr(n, v, to_l / max(dist, 1e-4), albedo, metallic, roughness)
                * pt.color_intensity.rgb * pt.color_intensity.w * atten;
        }
    }

    let sky_t = n.y * 0.5 + 0.5;
    let ambient = mix(vec3<f32>(0.06, 0.05, 0.04), vec3<f32>(0.18, 0.24, 0.36), sky_t) * albedo;
    return vec4<f32>(radiance + ambient + obj.emissive.rgb, obj.base_color.a);
}
