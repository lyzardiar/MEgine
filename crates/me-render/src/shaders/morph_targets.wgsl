// Shared by forward and shadow shader modules.
struct MorphDeltaGpu {
    dpos: vec4<f32>,
    dnorm: vec4<f32>,
};

struct MorphResult {
    pos: vec3<f32>,
    norm: vec3<f32>,
};

fn eval_morph_delta(
    vid: u32,
    base_vertex: u32,
    morph_info: vec4<u32>,
    pos: vec3<f32>,
    norm: vec3<f32>,
) -> MorphResult {
    if (morph_info.w == 0u || vid < base_vertex) {
        return MorphResult(pos, norm);
    }
    let local_v = vid - base_vertex;
    if (local_v >= morph_info.y) {
        return MorphResult(pos, norm);
    }
    var p = pos;
    var n = norm;
    let target_count = min(morph_info.w, 32u);
    for (var t = 0u; t < target_count; t = t + 1u) {
        let w = morph_weights[morph_info.z + t];
        if (abs(w) > 1e-5) {
            let d = morph_deltas[morph_info.x + t * morph_info.y + local_v];
            p = p + d.dpos.xyz * w;
            n = n + d.dnorm.xyz * w;
        }
    }
    let out_n = select(norm, normalize(n), dot(n, n) > 1e-8);
    return MorphResult(p, out_n);
}
