fn local_shadow_plane_gather(slot: i32, uv: vec2<f32>, refs: vec4<f32>, weights: vec4<f32>) -> f32 {
    let depths = textureGather(local_shadow_array, env_sampler, uv, slot);
    return dot(select(vec4<f32>(0.0), vec4<f32>(1.0), refs <= depths), weights);
}

fn local_shadow_plane_samples(slot: i32, base: vec2<f32>, inv_width: f32, refs_x: vec4<f32>, refs_y: vec4<f32>, wx: vec4<f32>, wy: vec4<f32>) -> f32 {
    // Gather order is bottom-left, bottom-right, top-right, top-left.
    let uv = (base + 0.5) * inv_width;
    let step_uv = 2.0 * inv_width;
    return local_shadow_plane_gather(slot, uv, refs_x.xyyx + refs_y.yyxx, wx.xyyx * wy.yyxx)
        + local_shadow_plane_gather(slot, uv + vec2<f32>(step_uv, 0.0), refs_x.zwwz + refs_y.yyxx, wx.zwwz * wy.yyxx)
        + local_shadow_plane_gather(slot, uv + vec2<f32>(0.0, step_uv), refs_x.xyyx + refs_y.wwzz, wx.xyyx * wy.wwzz)
        + local_shadow_plane_gather(slot, uv + vec2<f32>(step_uv), refs_x.zwwz + refs_y.wwzz, wx.zwwz * wy.wwzz);
}
