// Shared four-sample cutout coverage for the forward color and decal receiver outputs.

struct CutoutMsaaOut {
    @location(0) color: vec4<f32>,
    @builtin(sample_mask) mask: u32,
};

fn cutout_msaa(in: VsOut, front_facing: bool) -> CutoutMsaaOut {
    let res = fs_main_impl(in, front_facing);
    let cov = clamp(res.a, 0.0, 1.0);
    let count = u32(clamp(floor(cov * 4.0 + 0.5), 0.0, 4.0));
    if (count == 0u) {
        discard;
    }
    var base_mask = 0xFu;
    if (count == 1u) {
        base_mask = 0x1u;
    } else if (count == 2u) {
        base_mask = 0x5u;
    } else if (count == 3u) {
        base_mask = 0x7u;
    }
    let px = vec2<u32>(in.clip_pos.xy);
    let rot = ((px.x & 1u) + ((px.y & 1u) << 1u)) & 3u;
    let mask = ((base_mask << rot) | (base_mask >> (4u - rot))) & 0xFu;
    return CutoutMsaaOut(vec4<f32>(res.rgb, 1.0), mask);
}

@fragment
fn fs_main_a2c(in: VsOut, @builtin(front_facing) front_facing: bool) -> CutoutMsaaOut {
    return cutout_msaa(in, front_facing);
}
