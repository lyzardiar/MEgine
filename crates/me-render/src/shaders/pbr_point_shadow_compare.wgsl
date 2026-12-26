fn local_shadow_plane_samples(slot: i32, base: vec2<f32>, inv_width: f32, refs_x: vec4<f32>, refs_y: vec4<f32>, wx: vec4<f32>, wy: vec4<f32>) -> f32 {
    let offsets = vec4<f32>(0.0, 1.0, 2.0, 3.0);
    let uv_x = (base.x + offsets) * inv_width;
    let uv_y = (base.y + offsets) * inv_width;
    var result = 0.0;
    for (var y = 0; y < 4; y++) {
        let weight = wy[y];
        if (weight == 0.0) { continue; }
        let ref_row = refs_x + refs_y[y];
        let sampled = vec4<f32>(
            textureSampleCompareLevel(local_shadow_array, shadow_sampler, vec2<f32>(uv_x.x, uv_y[y]), slot, ref_row.x),
            textureSampleCompareLevel(local_shadow_array, shadow_sampler, vec2<f32>(uv_x.y, uv_y[y]), slot, ref_row.y),
            textureSampleCompareLevel(local_shadow_array, shadow_sampler, vec2<f32>(uv_x.z, uv_y[y]), slot, ref_row.z),
            textureSampleCompareLevel(local_shadow_array, shadow_sampler, vec2<f32>(uv_x.w, uv_y[y]), slot, ref_row.w));
        result += weight * dot(wx, sampled);
    }
    return result;
}
