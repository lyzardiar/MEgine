//! Multi-bone skeletal constraints and 3D foot grounding IK in model space.

use crate::ik3d::{AimConstraint3D, TwoBoneIk3D, joint_parent_model};
use crate::skeleton::{normalize_joint_rotation, slerp_joint_rotation};
use crate::{JointPose, Skeleton};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Component, bevy_ecs};

fn valid_parent_inverse(parent_model: Mat4) -> Option<Mat4> {
    let det = parent_model.determinant();
    (det.is_finite() && det.abs() > 1e-12).then(|| parent_model.inverse())
}

fn joint_model(skeleton: &Skeleton, poses: &[JointPose], joint: usize) -> Option<Mat4> {
    Some(joint_parent_model(skeleton, poses, joint)? * poses.get(joint)?.to_mat4())
}

fn smooth_alpha(speed: f32, dt: f32) -> f32 {
    if !speed.is_finite() || speed <= 0.0 {
        1.0
    } else if !dt.is_finite() || dt <= 0.0 {
        0.0
    } else {
        (1.0 - (-speed * dt).exp()).clamp(0.0, 1.0)
    }
}

fn valid_rotation(q: Quat) -> Option<Quat> {
    let len_sq = q.length_squared();
    (q.is_finite() && len_sq.is_finite() && len_sq > 1e-12).then(|| q / len_sq.sqrt())
}

fn valid_weight(weight: f32) -> Option<f32> {
    if !weight.is_finite() {
        return None;
    }
    let w = weight.clamp(0.0, 1.0);
    (w > 0.0).then_some(w)
}

fn clamp_normal_tilt(normal: Vec3, max_deg: f32) -> Vec3 {
    let Some(n) = normal.try_normalize().filter(|v| v.is_finite()) else {
        return Vec3::Y;
    };
    let max_rad = if max_deg.is_finite() { max_deg.clamp(0.0, 89.0).to_radians() } else { 0.0 };
    let dot = n.dot(Vec3::Y).clamp(-1.0, 1.0);
    let angle = dot.acos();
    if angle <= max_rad || angle <= 1e-6 {
        return n;
    }
    match (n - Vec3::Y * dot).try_normalize() {
        Some(tangent) => (Vec3::Y * max_rad.cos() + tangent * max_rad.sin()).normalize(),
        None => Vec3::Y,
    }
}

/// Follows a source joint's translation and/or rotation in model space with optional offsets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParentConstraint3D {
    pub joint: usize,
    pub source_joint: usize,
    pub weight: f32,
    pub affect_translation: bool,
    pub affect_rotation: bool,
    pub translation_offset: Vec3,
    pub rotation_offset: Quat,
}

impl ParentConstraint3D {
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        let Some(weight) = valid_weight(self.weight) else { return false; };
        if self.joint == self.source_joint
            || self.joint >= poses.len()
            || self.source_joint >= poses.len()
            || (!self.affect_translation && !self.affect_rotation)
            || !self.translation_offset.is_finite()
            || !self.rotation_offset.is_finite()
        {
            return false;
        }
        let Some(source_model) = joint_model(skeleton, poses, self.source_joint) else { return false; };
        if valid_parent_inverse(source_model).is_none() {
            return false;
        }
        let Some(parent_model) = joint_parent_model(skeleton, poses, self.joint) else { return false; };
        let Some(inv_parent) = valid_parent_inverse(parent_model) else { return false; };

        let (_, src_rot_raw, src_pos) = source_model.to_scale_rotation_translation();
        let Some(src_rot) = valid_rotation(src_rot_raw) else { return false; };
        if !src_pos.is_finite() {
            return false;
        }
        let (_, parent_rot_raw, _) = parent_model.to_scale_rotation_translation();
        let Some(parent_rot) = valid_rotation(parent_rot_raw) else { return false; };

        let pose = poses[self.joint];
        let mut applied = false;
        if self.affect_translation {
            let desired_model_pos = src_pos + src_rot * self.translation_offset;
            let local_pos = inv_parent.transform_point3(desired_model_pos);
            if local_pos.is_finite() {
                poses[self.joint].translation = pose.translation.lerp(local_pos, weight);
                applied = true;
            }
        }
        if self.affect_rotation {
            let offset_rot = normalize_joint_rotation(self.rotation_offset);
            let desired_model_rot = normalize_joint_rotation(src_rot * offset_rot);
            let local_rot = normalize_joint_rotation(parent_rot.conjugate() * desired_model_rot);
            if local_rot.is_finite() {
                let cur_rot = normalize_joint_rotation(pose.rotation);
                poses[self.joint].rotation = slerp_joint_rotation(cur_rot, local_rot, weight);
                applied = true;
            }
        }
        applied
    }
}

/// Copies a source joint's model-space rotation with a local offset onto `joint`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotationConstraint3D {
    pub joint: usize,
    pub source_joint: usize,
    pub weight: f32,
    pub offset: Quat,
}

impl RotationConstraint3D {
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        let Some(weight) = valid_weight(self.weight) else { return false; };
        if self.joint == self.source_joint
            || self.joint >= poses.len()
            || self.source_joint >= poses.len()
            || !self.offset.is_finite()
        {
            return false;
        }
        let Some(source_model) = joint_model(skeleton, poses, self.source_joint) else { return false; };
        if valid_parent_inverse(source_model).is_none() {
            return false;
        }
        let Some(parent_model) = joint_parent_model(skeleton, poses, self.joint) else { return false; };
        if valid_parent_inverse(parent_model).is_none() {
            return false;
        }
        let (_, src_rot_raw, _) = source_model.to_scale_rotation_translation();
        let Some(src_rot) = valid_rotation(src_rot_raw) else { return false; };
        let (_, parent_rot_raw, _) = parent_model.to_scale_rotation_translation();
        let Some(parent_rot) = valid_rotation(parent_rot_raw) else { return false; };

        let offset_rot = normalize_joint_rotation(self.offset);
        let desired_model_rot = normalize_joint_rotation(src_rot * offset_rot);
        let local_rot = normalize_joint_rotation(parent_rot.conjugate() * desired_model_rot);
        if !local_rot.is_finite() {
            return false;
        }
        let cur_rot = normalize_joint_rotation(poses[self.joint].rotation);
        poses[self.joint].rotation = slerp_joint_rotation(cur_rot, local_rot, weight);
        true
    }
}

/// Copies a source joint's model-space position plus a model-space offset onto `joint`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionConstraint3D {
    pub joint: usize,
    pub source_joint: usize,
    pub weight: f32,
    pub offset: Vec3,
}

impl PositionConstraint3D {
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        let Some(weight) = valid_weight(self.weight) else { return false; };
        if self.joint == self.source_joint
            || self.joint >= poses.len()
            || self.source_joint >= poses.len()
            || !self.offset.is_finite()
        {
            return false;
        }
        let Some(source_model) = joint_model(skeleton, poses, self.source_joint) else { return false; };
        if valid_parent_inverse(source_model).is_none() {
            return false;
        }
        let Some(parent_model) = joint_parent_model(skeleton, poses, self.joint) else { return false; };
        let Some(inv_parent) = valid_parent_inverse(parent_model) else { return false; };

        let src_pos = source_model.w_axis.truncate();
        let desired_model_pos = src_pos + self.offset;
        if !desired_model_pos.is_finite() {
            return false;
        }
        let local_pos = inv_parent.transform_point3(desired_model_pos);
        if !local_pos.is_finite() {
            return false;
        }
        poses[self.joint].translation = poses[self.joint].translation.lerp(local_pos, weight);
        true
    }
}

/// Ordered rig constraint evaluated sequentially after base pose layers and root motion reset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoneConstraint3D {
    TwoBoneIk(TwoBoneIk3D),
    Aim(AimConstraint3D),
    Parent(ParentConstraint3D),
    Rotation(RotationConstraint3D),
    Position(PositionConstraint3D),
}

impl BoneConstraint3D {
    pub fn solve(&self, skeleton: &Skeleton, poses: &mut [JointPose]) -> bool {
        match self {
            Self::TwoBoneIk(c) => c.solve(skeleton, poses),
            Self::Aim(c) => c.solve(skeleton, poses),
            Self::Parent(c) => c.solve(skeleton, poses),
            Self::Rotation(c) => c.solve(skeleton, poses),
            Self::Position(c) => c.solve(skeleton, poses),
        }
    }
}

/// Configuration for one leg chain inside `FootGroundingIk3D`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootChain3D {
    pub hip: usize,
    pub knee: usize,
    pub ankle: usize,
    pub toe: Option<usize>,
    pub pole_offset: Vec3,
    pub foot_height: f32,
    pub foot_up_axis: Vec3,
    pub weight: f32,
}

/// Ground contact sample supplied in model space for a single foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootGroundHit3D {
    pub grounded: bool,
    pub point_model: Vec3,
    pub normal_model: Vec3,
}

impl Default for FootGroundHit3D {
    fn default() -> Self {
        Self { grounded: false, point_model: Vec3::ZERO, normal_model: Vec3::Y }
    }
}

/// Persistent smoothing state for `FootGroundingIk3D`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FootGroundingState3D {
    pub pelvis_offset_y: f32,
    pub smoothed_hits: Vec<FootGroundHit3D>,
    pub animated_ankles: Vec<Option<[f32; 3]>>,
    pub last_applied_pelvis_drop: f32,
}

impl FootGroundingState3D {
    pub fn pre_ik_ankle(&self, foot_index: usize) -> Option<[f32; 3]> {
        self.animated_ankles.get(foot_index).copied().flatten()
    }
}

/// ECS component holding per-foot ground hits (populated externally by physics/raycasts) and smoothing state.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct FootGroundingHits3D {
    pub hits: Vec<FootGroundHit3D>,
    pub state: FootGroundingState3D,
}

/// Multi-foot grounding IK solver with pelvis drop and slope-aligned ankle rotation.
#[derive(Clone, Debug, PartialEq)]
pub struct FootGroundingIk3D {
    pub enabled: bool,
    pub pelvis: usize,
    pub max_pelvis_drop: f32,
    pub pelvis_smooth_speed: f32,
    pub foot_smooth_speed: f32,
    pub align_foot_rotation: bool,
    pub max_foot_tilt_deg: f32,
    pub weight: f32,
    pub feet: Vec<FootChain3D>,
}

impl FootGroundingIk3D {
    pub fn solve(
        &self,
        skeleton: &Skeleton,
        poses: &mut [JointPose],
        hits: &[FootGroundHit3D],
        state: &mut FootGroundingState3D,
        dt: f32,
    ) -> bool {
        if !self.enabled || !self.weight.is_finite() || self.weight <= 0.0 {
            *state = FootGroundingState3D::default();
            return false;
        }
        if self.pelvis >= poses.len() || self.feet.is_empty() {
            return false;
        }
        let Some(global_w) = valid_weight(self.weight) else {
            *state = FootGroundingState3D::default();
            return false;
        };
        let foot_alpha = smooth_alpha(self.foot_smooth_speed, dt);
        let pelvis_alpha = smooth_alpha(self.pelvis_smooth_speed, dt);

        if state.smoothed_hits.len() != self.feet.len() {
            state.smoothed_hits.resize(self.feet.len(), FootGroundHit3D::default());
        }
        if state.animated_ankles.len() != self.feet.len() {
            state.animated_ankles.resize(self.feet.len(), None);
        }

        let mut target_pelvis_drop = 0.0_f32;
        for (i, foot) in self.feet.iter().enumerate() {
            state.animated_ankles[i] = joint_model(skeleton, poses, foot.ankle)
                .map(|m| m.w_axis.truncate())
                .filter(|p| p.is_finite())
                .map(|p| p.to_array());
            if foot.hip >= poses.len() || foot.knee >= poses.len() || foot.ankle >= poses.len() {
                state.smoothed_hits[i] = FootGroundHit3D::default();
                continue;
            }
            let Some(ankle_arr) = state.animated_ankles[i] else {
                state.smoothed_hits[i] = FootGroundHit3D::default();
                continue;
            };
            let animated_ankle = Vec3::from_array(ankle_arr);
            let raw = hits.get(i).copied().unwrap_or_default();
            if raw.grounded && raw.point_model.is_finite() {
                let raw_normal = raw.normal_model.try_normalize().filter(|n| n.is_finite()).unwrap_or(Vec3::Y);
                let prev = state.smoothed_hits[i];
                let smoothed = if prev.grounded && prev.point_model.is_finite() {
                    let prev_n = prev.normal_model.try_normalize().filter(|n| n.is_finite()).unwrap_or(Vec3::Y);
                    FootGroundHit3D {
                        grounded: true,
                        point_model: prev.point_model.lerp(raw.point_model, foot_alpha),
                        normal_model: prev_n.lerp(raw_normal, foot_alpha).try_normalize().unwrap_or(Vec3::Y),
                    }
                } else {
                    FootGroundHit3D { grounded: true, point_model: raw.point_model, normal_model: raw_normal }
                };
                state.smoothed_hits[i] = smoothed;
                if foot.weight.is_finite() && foot.weight > 0.0 {
                    let foot_h = if foot.foot_height.is_finite() { foot.foot_height } else { 0.0 };
                    let desired_y = smoothed.point_model.y + foot_h;
                    let drop = (desired_y - animated_ankle.y).min(0.0) * foot.weight.clamp(0.0, 1.0);
                    target_pelvis_drop = target_pelvis_drop.min(drop);
                }
            } else {
                state.smoothed_hits[i] = FootGroundHit3D { grounded: false, point_model: animated_ankle, normal_model: Vec3::Y };
            }
        }

        let max_drop = if self.max_pelvis_drop.is_finite() { self.max_pelvis_drop.max(0.0) } else { 0.0 };
        target_pelvis_drop = target_pelvis_drop.clamp(-max_drop, 0.0);
        if !state.pelvis_offset_y.is_finite() {
            state.pelvis_offset_y = 0.0;
        }
        state.pelvis_offset_y += (target_pelvis_drop - state.pelvis_offset_y) * pelvis_alpha;
        let pelvis_drop = state.pelvis_offset_y * global_w;
        state.last_applied_pelvis_drop = 0.0;

        let mut any_applied = false;
        if pelvis_drop.abs() > 1e-6
            && let Some(inv_parent) = joint_parent_model(skeleton, poses, self.pelvis).and_then(valid_parent_inverse)
        {
            let local_offset = inv_parent.transform_vector3(Vec3::new(0.0, pelvis_drop, 0.0));
            if local_offset.is_finite() {
                poses[self.pelvis].translation += local_offset;
                state.last_applied_pelvis_drop = pelvis_drop;
                any_applied = true;
            }
        }

        for (i, foot) in self.feet.iter().enumerate() {
            let hit = state.smoothed_hits[i];
            if !hit.grounded || foot.hip >= poses.len() || foot.knee >= poses.len() || foot.ankle >= poses.len() {
                continue;
            }
            let Some(foot_w) = valid_weight(foot.weight) else { continue; };
            let w = (global_w * foot_w).clamp(0.0, 1.0);
            if w <= 0.0 {
                continue;
            }
            let (Some(knee_mat), Some(ankle_mat)) = (
                joint_model(skeleton, poses, foot.knee),
                joint_model(skeleton, poses, foot.ankle),
            ) else {
                continue;
            };
            let knee_pos = knee_mat.w_axis.truncate();
            let ankle_pos = ankle_mat.w_axis.truncate();
            let foot_h = if foot.foot_height.is_finite() { foot.foot_height } else { 0.0 };
            let target = Vec3::new(ankle_pos.x, hit.point_model.y + foot_h, ankle_pos.z);
            let pole_offset = if foot.pole_offset.is_finite() { foot.pole_offset } else { Vec3::Z };
            let ik = TwoBoneIk3D { root: foot.hip, mid: foot.knee, tip: foot.ankle, target, pole: knee_pos + pole_offset, weight: w };
            any_applied |= ik.solve(skeleton, poses);

            if self.align_foot_rotation
                && let Some(parent_model) = joint_parent_model(skeleton, poses, foot.ankle)
                && valid_parent_inverse(parent_model).is_some()
            {
                let (_, parent_rot_raw, _) = parent_model.to_scale_rotation_translation();
                let Some(parent_rot) = valid_rotation(parent_rot_raw) else { continue; };
                let clamped_normal = clamp_normal_tilt(hit.normal_model, self.max_foot_tilt_deg);
                let cur_local_rot = normalize_joint_rotation(poses[foot.ankle].rotation);
                let cur_model_rot = normalize_joint_rotation(parent_rot * cur_local_rot);
                let up_axis = foot.foot_up_axis.try_normalize().filter(|v| v.is_finite()).unwrap_or(Vec3::Y);
                let cur_up_model = (cur_model_rot * up_axis).try_normalize().unwrap_or(Vec3::Y);
                let swing = Quat::from_rotation_arc(cur_up_model, clamped_normal);
                let desired_model_rot = normalize_joint_rotation(swing * cur_model_rot);
                let desired_local_rot = normalize_joint_rotation(parent_rot.conjugate() * desired_model_rot);
                if desired_local_rot.is_finite() {
                    poses[foot.ankle].rotation = slerp_joint_rotation(cur_local_rot, desired_local_rot, w);
                    any_applied = true;
                }
            }
        }

        any_applied
    }
}
