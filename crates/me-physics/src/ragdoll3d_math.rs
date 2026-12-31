//! Pure pose, velocity, blending, and skin-matrix conversion math for ragdolls.

use crate::ragdoll3d::{
    RagdollBonePose, RagdollBoneVelocity, RagdollDefinition, RagdollLocalPose,
};
use me_base::{Mat3, Mat4, Quat, Vec3};

#[inline]
pub(crate) fn normalize_quat(q: Quat) -> Quat {
    let len_sq = q.length_squared();
    if len_sq.is_finite() && len_sq > 1e-12 {
        let n = q * len_sq.sqrt().recip();
        if n.w < 0.0 { -n } else { n }
    } else {
        Quat::IDENTITY
    }
}

/// Extract an orthonormal rigid pose from a matrix, stripping positive/negative scale.
pub fn pose_from_matrix_3d(matrix: Mat4) -> Option<RagdollBonePose> {
    let translation = matrix.w_axis.truncate();
    if !translation.is_finite() {
        return None;
    }
    let x_col = matrix.x_axis.truncate();
    let y_col = matrix.y_axis.truncate();
    let z_col = matrix.z_axis.truncate();
    let x_len = x_col.length();
    if !x_len.is_finite() || x_len < 1e-6 {
        return None;
    }
    let x = x_col / x_len;
    let y_orth = y_col - x * x.dot(y_col);
    let y_len = y_orth.length();
    if !y_len.is_finite() || y_len < 1e-6 {
        return None;
    }
    let y = y_orth / y_len;
    let mut z = x.cross(y);
    if z.dot(z_col) < 0.0 {
        z = -z;
    }
    let basis = if x.cross(y).dot(z) < 0.0 {
        Mat3::from_cols(-x, y, z)
    } else {
        Mat3::from_cols(x, y, z)
    };
    let rotation = normalize_quat(Quat::from_mat3(&basis));
    if !rotation.is_finite() {
        return None;
    }
    Some(RagdollBonePose { translation, rotation })
}

/// Finite-difference bone pivot velocities from two consecutive world-space pose samples.
pub fn estimate_bone_velocities(
    previous: &[RagdollBonePose],
    current: &[RagdollBonePose],
    dt: f32,
) -> Vec<RagdollBoneVelocity> {
    if !dt.is_finite() || dt <= 1e-6 {
        return vec![RagdollBoneVelocity::default(); current.len()];
    }
    let inv_dt = dt.recip();
    current
        .iter()
        .enumerate()
        .map(|(i, curr)| {
            let Some(prev) = previous.get(i) else {
                return RagdollBoneVelocity::default();
            };
            let linear = (curr.translation - prev.translation) * inv_dt;
            let dq = normalize_quat(normalize_quat(curr.rotation) * normalize_quat(prev.rotation).conjugate());
            let angular = dq.to_scaled_axis() * inv_dt;
            RagdollBoneVelocity {
                linear: if linear.is_finite() { linear } else { Vec3::ZERO },
                angular: if angular.is_finite() { angular } else { Vec3::ZERO },
            }
        })
        .collect()
}

/// Convert simulated ragdoll body world poses into skeleton local TRS poses.
///
/// Unsimulated bones keep their existing local pose and follow their parent.
/// Original per-bone local scale is preserved to prevent drift or shear.
pub fn write_ragdoll_to_local_poses(
    bone_parents: &[Option<usize>],
    root_world_to_model: Mat4,
    root_world_rotation: Quat,
    definition: &RagdollDefinition,
    body_world_poses: &[RagdollBonePose],
    out_local_poses: &mut [RagdollLocalPose],
) {
    let n = bone_parents.len().min(out_local_poses.len());
    let inv_root_rot = normalize_quat(root_world_rotation).conjugate();
    let mut bone_to_body = vec![usize::MAX; n];
    for (body_idx, bone) in definition.bones.iter().enumerate() {
        if bone.bone_index < n && body_idx < body_world_poses.len() {
            bone_to_body[bone.bone_index] = body_idx;
        }
    }
    let mut model_matrices = vec![Mat4::IDENTITY; n];
    let mut model_rotations = vec![Quat::IDENTITY; n];

    for i in 0..n {
        let parent = bone_parents[i].filter(|&p| p < i);
        let body_idx = bone_to_body[i];
        if body_idx != usize::MAX {
            let body_pose = body_world_poses[body_idx];
            let model_pos = root_world_to_model.transform_point3(body_pose.translation);
            let model_rot = normalize_quat(inv_root_rot * normalize_quat(body_pose.rotation));
            let scale = out_local_poses[i].scale;
            let (local_pos, local_rot) = match parent {
                Some(p) => {
                    let local_pos = model_matrices[p].inverse().transform_point3(model_pos);
                    let local_rot = normalize_quat(model_rotations[p].conjugate() * model_rot);
                    (local_pos, local_rot)
                }
                None => (model_pos, model_rot),
            };
            out_local_poses[i] = RagdollLocalPose { translation: local_pos, rotation: local_rot, scale };
            let local_mat = out_local_poses[i].to_mat4();
            model_matrices[i] = match parent {
                Some(p) => model_matrices[p] * local_mat,
                None => local_mat,
            };
            model_rotations[i] = model_rot;
        } else {
            let local_mat = out_local_poses[i].to_mat4();
            let model_mat = match parent {
                Some(p) => model_matrices[p] * local_mat,
                None => local_mat,
            };
            model_matrices[i] = model_mat;
            model_rotations[i] = match parent {
                Some(p) => normalize_quat(model_rotations[p] * normalize_quat(out_local_poses[i].rotation)),
                None => normalize_quat(out_local_poses[i].rotation),
            };
        }
    }
}

/// Blend two local-pose buffers element-wise (`weight = 0` keeps `from`, `1` yields `to`).
pub fn blend_local_poses(
    from: &[RagdollLocalPose],
    to: &[RagdollLocalPose],
    weight: f32,
    out: &mut [RagdollLocalPose],
) {
    let n = from.len().min(to.len()).min(out.len());
    let w = weight.clamp(0.0, 1.0);
    for i in 0..n {
        out[i] = from[i].lerp(to[i], w);
    }
}

/// Evaluate mesh/model-space matrices and GPU skinning palette (`model * inverse_bind`).
pub fn evaluate_skin_matrices_3d(
    bone_parents: &[Option<usize>],
    local_poses: &[RagdollLocalPose],
    inverse_bind_matrices: &[Mat4],
    out_model: &mut Vec<Mat4>,
    out_palette: &mut Vec<Mat4>,
) {
    let n = bone_parents.len().min(local_poses.len()).min(inverse_bind_matrices.len());
    out_model.resize(n, Mat4::IDENTITY);
    out_palette.resize(n, Mat4::IDENTITY);
    for i in 0..n {
        let local = local_poses[i].to_mat4();
        let model = match bone_parents[i] {
            Some(p) if p < i => out_model[p] * local,
            _ => local,
        };
        out_model[i] = model;
        out_palette[i] = model * inverse_bind_matrices[i];
    }
}
