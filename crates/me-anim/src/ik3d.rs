//! Analytic two-bone skin IK in skeleton model space.

use crate::{JointPose, Skeleton, skeleton::{normalize_joint_rotation, slerp_joint_rotation}};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Component, bevy_ecs};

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
        let [root, mid, tip] = [self.root, self.mid, self.tip];
        let weight = self.weight.clamp(0.0, 1.0);
        if !weight.is_finite() || weight == 0.0 || root >= mid || mid >= tip || tip >= poses.len()
            || skeleton.joints.get(mid).and_then(|joint| joint.parent) != Some(root)
            || skeleton.joints.get(tip).and_then(|joint| joint.parent) != Some(mid) { return false; }
        let [a, b, c] = [poses[root], poses[mid], poses[tip]];
        if !uniform_positive(a.scale) || !uniform_positive(b.scale) { return false; }

        let mut parent_model = Mat4::IDENTITY;
        let mut index = root;
        while let Some(parent) = skeleton.joints[index].parent {
            if parent >= index { return false; }
            parent_model = poses[parent].to_mat4() * parent_model;
            index = parent;
        }
        let determinant = parent_model.determinant();
        if !determinant.is_finite() || determinant == 0.0 { return false; }
        let inv_parent = parent_model.inverse();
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
