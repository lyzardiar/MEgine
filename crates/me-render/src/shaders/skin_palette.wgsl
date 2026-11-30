// Shared by the forward and shadow shader modules.
fn compute_skin_mat(skin_info: vec4<u32>, joints: vec4<u32>, weights: vec4<f32>) -> mat4x4<f32> {
    if (skin_info.y == 0u) {
        return skin_matrices[0u];
    }
    let indices = vec4<u32>(skin_info.x) + min(joints, vec4<u32>(skin_info.y - 1u));
    return skin_matrices[indices.x] * weights.x
         + skin_matrices[indices.y] * weights.y
         + skin_matrices[indices.z] * weights.z
         + skin_matrices[indices.w] * weights.w;
}
