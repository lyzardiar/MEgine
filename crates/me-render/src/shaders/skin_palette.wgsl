// Shared by the forward and shadow shader modules.
fn compute_skin_mat(skin_info: vec4<u32>, joints: vec4<u32>, weights: vec4<f32>) -> mat4x4<f32> {
    if (skin_info.y == 0u) {
        return skin_matrices[0u];
    }
    let base = skin_info.x;
    let max_j = skin_info.y - 1u;
    var m = mat4x4<f32>();
    if (weights.x > 0.0) { m += skin_matrices[base + min(joints.x, max_j)] * weights.x; }
    if (weights.y > 0.0) { m += skin_matrices[base + min(joints.y, max_j)] * weights.y; }
    if (weights.z > 0.0) { m += skin_matrices[base + min(joints.z, max_j)] * weights.z; }
    if (weights.w > 0.0) { m += skin_matrices[base + min(joints.w, max_j)] * weights.w; }
    return m;
}
