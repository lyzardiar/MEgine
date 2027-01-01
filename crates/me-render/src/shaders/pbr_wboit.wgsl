// Weighted Blended Order-Independent Transparency (McGuire & Bavoil 2013).
// Appended to the forward shader module on non-GLES backends.

struct WboitOut {
    @location(0) accum: vec4<f32>,
    @location(1) reveal: f32,
};

@fragment
fn fs_wboit(in: VsOut, @builtin(front_facing) front_facing: bool) -> WboitOut {
    let surface = prepare_surface(in, front_facing);
    let shaded = fs_main_surface(in, front_facing, surface);
    let alpha = clamp(shaded.a, 0.0, 1.0);
    let view_z = max(dot(in.world_pos - globals.camera_pos.xyz, globals.cam_forward.xyz), 0.1);
    let z_term = pow(view_z * 0.2, 2.0) + pow(view_z * 0.005, 6.0);
    // Clamped to keep Rgba16Float accumulation free of Inf/NaN under bright HDR lights.
    let weight = clamp(alpha * clamp(10.0 / (1e-4 + z_term), 0.01, 250.0), 0.01, 250.0);
    let accum_rgb = clamp(shaded.rgb * alpha * weight, vec3<f32>(-60000.0), vec3<f32>(60000.0));
    let accum_a = clamp(alpha * weight, 0.0, 60000.0);
    return WboitOut(vec4<f32>(accum_rgb, accum_a), alpha);
}
