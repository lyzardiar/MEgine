// Projected box decals rendered after opaque geometry and before transparent geometry.
// Reconstructs world position from the matching opaque depth sample, projects into decal local [-0.5, 0.5]^3,
// clips outside box bounds, applies grazing-angle fade, and blends into hdr_color using a simple
// directional Lambert + ambient approximation (v1).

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
    params: vec4<f32>,            // x=albedo_tex_layer, y=fade_angle
    layers: vec4<u32>,            // x=target layers
};

@group(0) @binding(0) var<uniform> globals: FrameGlobals;
@group(0) @binding(1) var<storage, read> decals: array<GpuDecal>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var albedo_array: texture_2d_array<f32>;
@group(0) @binding(4) var mat_sampler: sampler;
@group(0) @binding(5) var receivers: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) @interpolate(flat) decal_idx: u32,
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

fn shade_decal(decal: GpuDecal, uv_screen: vec2<f32>, scene_d: f32, layer_index: u32) -> vec4<f32> {
    let world_pos = reconstruct_world_pos(uv_screen, scene_d);

    // Compute screen-space surface normal before any discard so derivatives stay defined.
    let dpdx = dpdx(world_pos);
    let dpdy = dpdy(world_pos);
    let raw_n = cross(dpdy, dpdx);
    let n_len2 = dot(raw_n, raw_n);
    let normal = select(vec3<f32>(0.0, 1.0, 0.0), raw_n * inverseSqrt(max(n_len2, 1e-12)), n_len2 > 1e-12);

    if (scene_d >= 0.99995 || layer_index == 0u) { discard; }
    let receiver = 1u << (layer_index - 1u);
    if ((decal.layers.x & receiver) == 0u) { discard; }
    let local = decal.inv_model * vec4<f32>(world_pos, 1.0);
    if (abs(local.x) > 0.5 || abs(local.y) > 0.5 || abs(local.z) > 0.5) {
        discard;
    }

    let decal_uv = vec2<f32>(local.x + 0.5, 0.5 - local.y);
    let layer = i32(round(decal.params.x));
    let tex_sample = textureSampleLevel(albedo_array, mat_sampler, decal_uv, layer, 0.0);
    let albedo = tex_sample.rgb * decal.base_color.rgb;

    let proj_axis = normalize(decal.proj_axis_opacity.xyz);
    let align = abs(dot(normal, proj_axis));
    let fade_start = decal.params.y;
    let angle_fade = select(
        smoothstep(fade_start, min(fade_start + 0.2, 1.0), align),
        1.0,
        fade_start <= 0.001,
    );
    let alpha = clamp(tex_sample.a * decal.base_color.a * decal.proj_axis_opacity.w * angle_fade, 0.0, 1.0);
    if (alpha <= 0.001) {
        discard;
    }

    // Simple v1 lighting approximation: align normal with projector side, evaluate directional Lambert + ambient.
    let face_n = select(-normal, normal, dot(normal, proj_axis) >= 0.0);
    let light_dir = normalize(-globals.dir_light_dir.xyz);
    let ndotl = max(dot(face_n, light_dir), 0.0);
    let intensity = select(0.0, globals.dir_light_color.w, (globals.light_layer_masks.x & receiver) != 0u);
    let direct = globals.dir_light_color.rgb * intensity * ndotl * 0.31830988618;
    let ambient = vec3<f32>(globals.amb_ibl.x * 0.22);
    let lit = albedo * (direct + ambient);
    return vec4<f32>(lit, alpha);
}

@fragment
fn fs_decal(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / vec2<f32>(dims);
    return shade_decal(decals[in.decal_idx], uv, textureLoad(depth_tex, px, 0), u32(textureLoad(receivers, px, 0).r));
}

// MSAA only
@group(0) @binding(6) var depth_ms: texture_depth_multisampled_2d;
@group(0) @binding(7) var receivers_ms: texture_multisampled_2d<f32>;

@fragment
fn fs_decal_msaa(in: VsOut, @builtin(sample_index) sample: u32) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_ms));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), dims - vec2<i32>(1));
    let uv = (vec2<f32>(px) + vec2<f32>(0.5)) / vec2<f32>(dims);
    // Match color coverage, depth and layer before resolving the MSAA attachment.
    return shade_decal(decals[in.decal_idx], uv, textureLoad(depth_ms, px, i32(sample)), u32(textureLoad(receivers_ms, px, i32(sample)).r));
}
