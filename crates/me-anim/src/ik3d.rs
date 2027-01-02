//! Skeletal constraints in model space.

use crate::{JointPose, Skeleton, skeleton::{normalize_joint_rotation, slerp_joint_rotation}};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Component, bevy_ecs};

/// A temporary aim constraint on one joint of the entity's current skeleton.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AimConstraint3D {
    pub joint: usize,
    pub local_axis: Vec3,
    pub target: Vec3,
    pub weight: f32,
}

impl AimConstraint3D {
    /// Preserves the sampled translation and scale while aiming the joint's local axis at a model-space point.
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        let Some(weight) = valid_weight(self.weight) else { return false; };
        let Some(pose) = poses.get(self.joint).copied() else { return false; };
        let Some(parent_model) = joint_parent_model(skeleton, poses, self.joint) else { return false; };
        let Some(inv_parent) = valid_parent_inverse(parent_model) else { return false; };
        let rotation = normalize_joint_rotation(pose.rotation);
        let model_offset = self.target - parent_model.transform_point3(pose.translation);
        let target = inv_parent.transform_vector3(model_offset);
        let axis = pose.scale * self.local_axis;
        let (Some(from), Some(to)) = (axis.try_normalize().map(|axis| rotation * axis), target.try_normalize()) else { return false; };
        let aimed = Quat::from_rotation_arc(from, to) * rotation;
        poses[self.joint].rotation = slerp_joint_rotation(rotation, aimed, weight);
        true
    }
}

#[inline]
pub(crate) fn valid_weight(weight: f32) -> Option<f32> {
    if !weight.is_finite() {
        return None;
    }
    let w = weight.clamp(0.0, 1.0);
    (w > 0.0).then_some(w)
}

#[inline]
pub(crate) fn valid_parent_inverse(parent_model: Mat4) -> Option<Mat4> {
    let det = parent_model.determinant();
    if !det.is_finite() || det.abs() <= 1e-12 {
        return None;
    }
    let inv = parent_model.inverse();
    inv.is_finite().then_some(inv)
}

pub(crate) fn resolve_constraint_frames(
    skeleton: &Skeleton,
    poses: &[JointPose],
    source_joint: usize,
    joint: usize,
) -> Option<(Mat4, Mat4, Mat4)> {
    let source_model = joint_parent_model(skeleton, poses, source_joint)? * poses.get(source_joint)?.to_mat4();
    valid_parent_inverse(source_model)?;
    let parent_model = joint_parent_model(skeleton, poses, joint)?;
    let inv_parent = valid_parent_inverse(parent_model)?;
    Some((source_model, parent_model, inv_parent))
}

pub(crate) fn joint_parent_model(skeleton: &Skeleton, poses: &[JointPose], mut joint: usize) -> Option<Mat4> {
    let mut model = Mat4::IDENTITY;
    while let Some(parent) = skeleton.joints.get(joint)?.parent {
        if parent >= joint { return None; }
        model = poses.get(parent)?.to_mat4() * model;
        joint = parent;
    }
    Some(model)
}

pub(crate) fn eval_model_space(skeleton: &Skeleton, poses: &[JointPose], out: &mut Vec<Mat4>) {
    let n = skeleton.joints.len().min(poses.len());
    out.clear();
    out.resize(n, Mat4::IDENTITY);
    for i in 0..n {
        let local = poses[i].to_mat4();
        out[i] = match skeleton.joints[i].parent {
            Some(p) if p < i => out[p] * local,
            _ => local,
        };
    }
}

/// Rotates a direct three-joint chain toward a model-space target and bend pole.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TwoBoneIk3D {
    pub root: usize,
    pub mid: usize,
    pub tip: usize,
    pub target: Vec3,
    pub pole: Vec3,
    pub weight: f32,
}

impl TwoBoneIk3D {
    /// Updates only the root and middle rotations. Invalid and degenerate chains keep their pose.
    /// The root and middle joints require positive uniform local scale.
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        let Some(parent_model) = joint_parent_model(skeleton, poses, self.root) else { return false; };
        self.solve_with_parent_model(skeleton, poses, parent_model)
    }

    pub(crate) fn solve_with_parent_model(&self, skeleton: &Skeleton, poses: &mut [JointPose], parent_model: Mat4) -> bool {
        let [root, mid, tip] = [self.root, self.mid, self.tip];
        let Some(weight) = valid_weight(self.weight) else { return false; };
        if root >= mid || mid >= tip || tip >= poses.len()
            || skeleton.joints.get(mid).and_then(|joint| joint.parent) != Some(root)
            || skeleton.joints.get(tip).and_then(|joint| joint.parent) != Some(mid) { return false; }
        let [a, b, c] = [poses[root], poses[mid], poses[tip]];
        if !uniform_positive(a.scale) || !uniform_positive(b.scale) { return false; }

        let Some(inv_parent) = valid_parent_inverse(parent_model) else { return false; };
        let goal = inv_parent.transform_point3(self.target) - a.translation;
        let pole = inv_parent.transform_point3(self.pole) - a.translation;
        let (a_rot, b_rot) = (normalize_joint_rotation(a.rotation), normalize_joint_rotation(b.rotation));
        let upper = a_rot * (b.translation * a.scale.x);
        let lower = b_rot * (c.translation * (a.scale.x * b.scale.x));
        let (a_len, b_len) = (upper.length(), lower.length());
        if !goal.is_finite() || !pole.is_finite() || !a_len.is_finite() || !b_len.is_finite() || a_len <= 1e-6 || b_len <= 1e-6 { return false; }

        let aim = goal.try_normalize().or_else(|| (upper + a_rot * lower).try_normalize()).unwrap_or(upper / a_len);
        let project = |v: Vec3| (v - aim * aim.dot(v)).try_normalize();
        let bend = project(pole).or_else(|| project(upper)).unwrap_or_else(|| aim.any_orthonormal_vector());
        let distance = goal.length().clamp((a_len - b_len).abs(), a_len + b_len);
        let along = if distance > 0.0 { ((a_len * a_len - b_len * b_len) / distance + distance) * 0.5 } else { 0.0 };
        let along = along.clamp(-a_len, a_len);
        let elbow = aim * along + bend * (a_len * a_len - along * along).max(0.0).sqrt();
        let desired_lower = aim * distance - elbow;
        let (Some(elbow), Some(desired_lower)) = (elbow.try_normalize(), desired_lower.try_normalize()) else { return false; };
        let root_rotation = normalize_joint_rotation(Quat::from_rotation_arc(upper / a_len, elbow) * a_rot);
        let mid_rotation = Quat::from_rotation_arc(lower / b_len, root_rotation.conjugate() * desired_lower) * b_rot;
        poses[root].rotation = slerp_joint_rotation(a_rot, root_rotation, weight);
        poses[mid].rotation = slerp_joint_rotation(b_rot, mid_rotation, weight);
        true
    }
}

fn uniform_positive(scale: Vec3) -> bool { scale.is_finite() && scale.x > 0.0 && scale.abs_diff_eq(Vec3::splat(scale.x), scale.x * 1e-5) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Joint, SkinMatrices};

    #[test]
    fn aim_3d_uses_the_scaled_joint_axis_under_a_transformed_parent() {
        let parent = JointPose { translation: Vec3::X, rotation: Quat::from_rotation_z(0.4), scale: Vec3::new(2.0, 3.0, 4.0) };
        let child = JointPose { translation: Vec3::Y, scale: Vec3::new(1.0, 2.0, 3.0), ..Default::default() };
        let mut poses = [parent, child];
        let skeleton = Skeleton { joints: poses.iter().enumerate().map(|(index, &rest_pose)| Joint {
            name: index.to_string(), parent: index.checked_sub(1), rest_pose, inverse_bind_matrix: Mat4::IDENTITY,
        }).collect() };
        let origin = parent.to_mat4().transform_point3(child.translation);
        let aim = AimConstraint3D { joint: 1, local_axis: Vec3::X + Vec3::Y, target: origin + Vec3::Z, weight: 1.0 };
        assert!(aim.solve(&skeleton, &mut poses));
        assert_eq!(poses[1].translation, child.translation);
        assert_eq!(poses[1].scale, child.scale);
        let mut skin = SkinMatrices::default();
        skin.evaluate(&skeleton, &poses);
        assert!(skin.model_space[1].transform_vector3(aim.local_axis).normalize().abs_diff_eq(Vec3::Z, 1e-5));
        assert!(!AimConstraint3D { target: origin, ..aim }.solve(&skeleton, &mut poses));
    }
}
