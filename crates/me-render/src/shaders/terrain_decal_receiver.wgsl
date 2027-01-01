// Non-GL receiver output matching pbr_decal_receivers.wgsl.
struct TerrainReceiverOut {
    @location(0) color: vec4<f32>,
    @location(1) layer: vec4<f32>,
};

fn terrain_oct_encode(v_in: vec3<f32>) -> vec2<f32> {
    let len2 = dot(v_in, v_in);
    let v = select(vec3<f32>(0.0, 1.0, 0.0), v_in * inverseSqrt(max(len2, 1e-12)), len2 > 1e-12);
    let inv_l1 = 1.0 / max(abs(v.x) + abs(v.y) + abs(v.z), 1e-6);
    var p = v.xy * inv_l1;
    if (v.z < 0.0) {
        let sx = select(-1.0, 1.0, p.x >= 0.0);
        let sy = select(-1.0, 1.0, p.y >= 0.0);
        p = vec2<f32>((1.0 - abs(p.y)) * sx, (1.0 - abs(p.x)) * sy);
    }
    return p;
}

@fragment
fn fs_terrain_receiver(in: TerrainVsOut) -> TerrainReceiverOut {
    let mat = eval_terrain_material(in);
    let color = shade_terrain(in, mat);
    let layer_idx = f32(countTrailingZeros(u32(max(terrain.skirt_flags.z, 1.0))) + 1u);
    let oct = terrain_oct_encode(mat.normal);
    let rm = round(clamp(mat.roughness, 0.0, 1.0) * 63.0) * 32.0 + round(clamp(mat.metallic, 0.0, 1.0) * 31.0);
    return TerrainReceiverOut(color, vec4<f32>(layer_idx, oct.x, oct.y, rm));
}
