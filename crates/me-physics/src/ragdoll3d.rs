//! Rig-independent ragdoll definitions, builder, and pose conversion math.

use crate::components3d::MIN_COLLIDER_SIZE_3D;
use crate::joints3d::JointAngleLimits3D;
use crate::spherical_joint3d::{ConeTwistLimits3D, cone_twist_basis_3d};
use me_base::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Opaque runtime handle identifying a ragdoll instance inside `PhysicsWorld3D`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RagdollHandle(pub u64);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum RagdollMode {
    #[default]
    Animated,
    Ragdoll,
    BlendingToAnimated,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RagdollBoneShape {
    /// Capsule centered at `collider_offset`, oriented along local `+Y` before `collider_rotation`.
    Capsule { half_height: f32, radius: f32 },
    /// Oriented box centered at `collider_offset`.
    Box { half_extents: Vec3 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum RagdollJointKind {
    #[default]
    ConeTwist,
    Hinge {
        /// Hinge axis in the child bone's local space.
        local_axis: Vec3,
        limits: JointAngleLimits3D,
    },
}

/// Caller-supplied bone description decoupled from `me-anim` / `me-scene`.
#[derive(Clone, Debug)]
pub struct RagdollBoneSource {
    pub name: String,
    pub parent: Option<usize>,
    /// Bone rest/bind transform in mesh/model space.
    pub bind_model_pose: Mat4,
    pub include: bool,
    pub shape_override: Option<RagdollBoneShape>,
    pub mass_override: Option<f32>,
    pub joint_limits: Option<ConeTwistLimits3D>,
    pub joint_kind: RagdollJointKind,
}

impl RagdollBoneSource {
    pub fn new(name: impl Into<String>, parent: Option<usize>, bind_model_pose: Mat4) -> Self {
        Self {
            name: name.into(),
            parent,
            bind_model_pose,
            include: true,
            shape_override: None,
            mass_override: None,
            joint_limits: None,
            joint_kind: RagdollJointKind::ConeTwist,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RagdollBuildConfig {
    pub default_mass_per_bone: f32,
    pub min_bone_length: f32,
    pub capsule_radius_ratio: f32,
    pub min_radius: f32,
    pub max_radius: f32,
    pub leaf_length: f32,
    pub default_limits: ConeTwistLimits3D,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub collision_layer: u8,
    pub collision_mask: u32,
    pub collide_connected: bool,
    pub can_sleep: bool,
}

impl Default for RagdollBuildConfig {
    fn default() -> Self {
        Self {
            default_mass_per_bone: 5.0,
            min_bone_length: 0.05,
            capsule_radius_ratio: 0.18,
            min_radius: 0.03,
            max_radius: 0.25,
            leaf_length: 0.18,
            default_limits: ConeTwistLimits3D::default(),
            friction: 0.6,
            restitution: 0.05,
            linear_damping: 0.15,
            angular_damping: 0.5,
            collision_layer: 0,
            collision_mask: u32::MAX,
            collide_connected: false,
            can_sleep: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RagdollBoneDef {
    pub bone_index: usize,
    pub name: String,
    pub parent_body_index: Option<usize>,
    pub shape: RagdollBoneShape,
    pub collider_offset: Vec3,
    pub collider_rotation: Quat,
    pub mass: f32,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub collision_layer: u8,
    pub collision_mask: u32,
    pub can_sleep: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RagdollJointDef {
    pub parent_body_index: usize,
    pub child_body_index: usize,
    pub local_anchor_parent: Vec3,
    pub local_frame_parent: Quat,
    pub local_anchor_child: Vec3,
    pub local_frame_child: Quat,
    pub collide_connected: bool,
    pub kind: RagdollJointKind,
    pub cone_twist_limits: ConeTwistLimits3D,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RagdollDefinition {
    pub bones: Vec<RagdollBoneDef>,
    pub joints: Vec<RagdollJointDef>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RagdollBuildError {
    NoIncludedBones,
    InvalidParentIndex { bone_index: usize, parent_index: usize },
    InvalidMass { bone_index: usize },
    InvalidShape { bone_index: usize },
    InvalidPose { bone_index: usize },
    PoseCountMismatch { expected: usize, actual: usize },
    VelocityCountMismatch { expected: usize, actual: usize },
    UnknownRagdoll,
    InvalidJointBodyIndex { joint_index: usize },
    ParentOrderViolation { child_body_index: usize, parent_body_index: usize },
    CyclicHierarchy { bone_index: usize },
}

impl fmt::Display for RagdollBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoIncludedBones => write!(f, "ragdoll has no included bones"),
            Self::InvalidParentIndex { bone_index, parent_index } => {
                write!(f, "bone {bone_index} references invalid parent {parent_index}")
            }
            Self::InvalidMass { bone_index } => write!(f, "bone {bone_index} has invalid mass"),
            Self::InvalidShape { bone_index } => write!(f, "bone {bone_index} has invalid shape"),
            Self::InvalidPose { bone_index } => write!(f, "bone {bone_index} has non-finite pose"),
            Self::PoseCountMismatch { expected, actual } => {
                write!(f, "expected {expected} bone poses, got {actual}")
            }
            Self::VelocityCountMismatch { expected, actual } => {
                write!(f, "expected {expected} bone velocities, got {actual}")
            }
            Self::UnknownRagdoll => write!(f, "unknown ragdoll handle"),
            Self::InvalidJointBodyIndex { joint_index } => {
                write!(f, "joint {joint_index} references an out-of-range body index")
            }
            Self::ParentOrderViolation { child_body_index, parent_body_index } => write!(
                f,
                "ragdoll body {child_body_index} must appear after parent {parent_body_index}"
            ),
            Self::CyclicHierarchy { bone_index } => {
                write!(f, "cyclic bone hierarchy detected at bone {bone_index}")
            }
        }
    }
}

impl std::error::Error for RagdollBuildError {}

/// World or model rigid pose without scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RagdollBonePose {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Default for RagdollBonePose {
    fn default() -> Self {
        Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY }
    }
}

impl RagdollBonePose {
    pub fn is_valid(self) -> bool {
        self.translation.is_finite()
            && self.rotation.is_finite()
            && self.rotation.length_squared() > 1e-12
    }
}

/// Bone pivot linear velocity (m/s) and angular velocity (rad/s) in world space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RagdollBoneVelocity {
    pub linear: Vec3,
    pub angular: Vec3,
}

/// Local TRS pose mirroring `me_anim::JointPose` without coupling `me-physics` to `me-anim`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RagdollLocalPose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for RagdollLocalPose {
    fn default() -> Self {
        Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE }
    }
}

impl RagdollLocalPose {
    #[inline]
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, normalize_quat(self.rotation), self.translation)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: normalize_quat(normalize_quat(self.rotation).slerp(normalize_quat(other.rotation), t)),
            scale: self.scale.lerp(other.scale, t),
        }
    }
}

#[inline]
fn normalize_quat(q: Quat) -> Quat {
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
    // Keep right-handed frame for rotation conversion.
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

fn shape_is_valid(shape: RagdollBoneShape) -> bool {
    match shape {
        RagdollBoneShape::Capsule { half_height, radius } => {
            half_height.is_finite()
                && half_height >= 0.0
                && radius.is_finite()
                && radius >= MIN_COLLIDER_SIZE_3D
        }
        RagdollBoneShape::Box { half_extents } => {
            half_extents.to_array().into_iter().all(|v| v.is_finite() && v >= MIN_COLLIDER_SIZE_3D)
        }
    }
}

fn topological_order(sources: &[RagdollBoneSource]) -> Result<Vec<usize>, RagdollBuildError> {
    let n = sources.len();
    // 0 = unvisited, 1 = visiting, 2 = done
    let mut state = vec![0u8; n];
    let mut order = Vec::with_capacity(n);
    let mut stack: Vec<(usize, bool)> = Vec::new();
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        stack.push((start, false));
        while let Some((idx, expanded)) = stack.pop() {
            if expanded {
                state[idx] = 2;
                order.push(idx);
                continue;
            }
            match state[idx] {
                2 => continue,
                1 => return Err(RagdollBuildError::CyclicHierarchy { bone_index: idx }),
                _ => {}
            }
            state[idx] = 1;
            stack.push((idx, true));
            if let Some(parent) = sources[idx].parent {
                if parent >= n {
                    return Err(RagdollBuildError::InvalidParentIndex {
                        bone_index: idx,
                        parent_index: parent,
                    });
                }
                if state[parent] == 1 {
                    return Err(RagdollBuildError::CyclicHierarchy { bone_index: parent });
                }
                if state[parent] == 0 {
                    stack.push((parent, false));
                }
            }
        }
    }
    Ok(order)
}

/// Build a topologically ordered `RagdollDefinition` from a rig-independent bone list.
pub fn build_ragdoll_definition(
    sources: &[RagdollBoneSource],
    config: &RagdollBuildConfig,
) -> Result<RagdollDefinition, RagdollBuildError> {
    let order = topological_order(sources)?;
    let mut poses = Vec::with_capacity(sources.len());
    for (bone_index, src) in sources.iter().enumerate() {
        let pose = pose_from_matrix_3d(src.bind_model_pose)
            .ok_or(RagdollBuildError::InvalidPose { bone_index })?;
        poses.push(pose);
    }

    // First direct child per bone determines segment length & capsule orientation.
    let mut first_child: Vec<Option<usize>> = vec![None; sources.len()];
    for (i, src) in sources.iter().enumerate() {
        if let Some(p) = src.parent
            && first_child[p].is_none()
            && (src.include || sources[p].include)
        {
            first_child[p] = Some(i);
        }
    }

    let mut bone_to_body: HashMap<usize, usize> = HashMap::new();
    let mut bones = Vec::new();
    let mut joints = Vec::new();

    for bone_index in order {
        let src = &sources[bone_index];
        if !src.include {
            continue;
        }
        let bone_pose = poses[bone_index];
        let mut parent_cursor = src.parent;
        let mut parent_body_index = None;
        while let Some(p) = parent_cursor {
            if let Some(&body_idx) = bone_to_body.get(&p) {
                parent_body_index = Some(body_idx);
                break;
            }
            parent_cursor = sources[p].parent;
        }

        let segment_vec = first_child[bone_index]
            .map(|c| poses[c].translation - bone_pose.translation)
            .filter(|v| v.is_finite() && v.length() >= config.min_bone_length.max(MIN_COLLIDER_SIZE_3D))
            .unwrap_or_else(|| bone_pose.rotation * Vec3::Y * config.leaf_length.max(MIN_COLLIDER_SIZE_3D));
        let seg_len = segment_vec.length().max(MIN_COLLIDER_SIZE_3D);
        let seg_dir_model = segment_vec / seg_len;
        let seg_dir_local = (bone_pose.rotation.conjugate() * seg_dir_model).normalize_or(Vec3::Y);

        let radius_floor = config.min_radius.max(MIN_COLLIDER_SIZE_3D);
        let radius_ceil = config.max_radius.max(radius_floor);
        let default_radius = (seg_len * config.capsule_radius_ratio)
            .clamp(radius_floor, radius_ceil)
            .min((seg_len * 0.45).max(MIN_COLLIDER_SIZE_3D));
        let default_half_height = ((seg_len - 2.0 * default_radius) * 0.5).max(0.0);

        let shape = src.shape_override.unwrap_or(RagdollBoneShape::Capsule {
            half_height: default_half_height,
            radius: default_radius,
        });
        if !shape_is_valid(shape) {
            return Err(RagdollBuildError::InvalidShape { bone_index });
        }

        let mass = src.mass_override.unwrap_or(config.default_mass_per_bone);
        if !mass.is_finite() || mass <= 0.0 {
            return Err(RagdollBuildError::InvalidMass { bone_index });
        }

        let collider_offset = seg_dir_local * (seg_len * 0.5);
        let collider_rotation = match shape {
            RagdollBoneShape::Capsule { .. } => normalize_quat(Quat::from_rotation_arc(Vec3::Y, seg_dir_local)),
            RagdollBoneShape::Box { .. } => Quat::IDENTITY,
        };

        let body_index = bones.len();
        bone_to_body.insert(bone_index, body_index);
        bones.push(RagdollBoneDef {
            bone_index,
            name: src.name.clone(),
            parent_body_index,
            shape,
            collider_offset,
            collider_rotation,
            mass,
            friction: config.friction.max(0.0),
            restitution: config.restitution.clamp(0.0, 1.0),
            linear_damping: config.linear_damping.max(0.0),
            angular_damping: config.angular_damping.max(0.0),
            collision_layer: config.collision_layer.min(31),
            collision_mask: config.collision_mask,
            can_sleep: config.can_sleep,
        });

        if let Some(parent_idx) = parent_body_index {
            let parent_bone_index = bones[parent_idx].bone_index;
            let parent_pose = poses[parent_bone_index];
            let local_anchor_parent =
                parent_pose.rotation.conjugate() * (bone_pose.translation - parent_pose.translation);
            let axis_model = match src.joint_kind {
                RagdollJointKind::ConeTwist => seg_dir_model,
                RagdollJointKind::Hinge { local_axis, .. } => {
                    let axis = bone_pose.rotation * local_axis;
                    if axis.is_finite() && axis.length_squared() > 1e-12 {
                        axis.normalize()
                    } else {
                        bone_pose.rotation * Vec3::X
                    }
                }
            };
            let shared_frame_model = cone_twist_basis_3d(axis_model);
            let local_frame_parent = normalize_quat(parent_pose.rotation.conjugate() * shared_frame_model);
            let local_frame_child = normalize_quat(bone_pose.rotation.conjugate() * shared_frame_model);
            let cone_twist_limits = src.joint_limits.unwrap_or(config.default_limits).sanitized();
            joints.push(RagdollJointDef {
                parent_body_index: parent_idx,
                child_body_index: body_index,
                local_anchor_parent,
                local_frame_parent,
                local_anchor_child: Vec3::ZERO,
                local_frame_child,
                collide_connected: config.collide_connected,
                kind: src.joint_kind,
                cone_twist_limits,
            });
        }
    }

    if bones.is_empty() {
        return Err(RagdollBuildError::NoIncludedBones);
    }

    let def = RagdollDefinition { bones, joints };
    def.validate()?;
    Ok(def)
}

impl RagdollDefinition {
    pub fn validate(&self) -> Result<(), RagdollBuildError> {
        if self.bones.is_empty() {
            return Err(RagdollBuildError::NoIncludedBones);
        }
        for (i, bone) in self.bones.iter().enumerate() {
            if !bone.mass.is_finite() || bone.mass <= 0.0 {
                return Err(RagdollBuildError::InvalidMass { bone_index: bone.bone_index });
            }
            if !shape_is_valid(bone.shape) {
                return Err(RagdollBuildError::InvalidShape { bone_index: bone.bone_index });
            }
            if let Some(p) = bone.parent_body_index
                && p >= i
            {
                return Err(RagdollBuildError::ParentOrderViolation {
                    child_body_index: i,
                    parent_body_index: p,
                });
            }
        }
        for (joint_index, joint) in self.joints.iter().enumerate() {
            if joint.parent_body_index >= self.bones.len()
                || joint.child_body_index >= self.bones.len()
                || joint.parent_body_index == joint.child_body_index
            {
                return Err(RagdollBuildError::InvalidJointBodyIndex { joint_index });
            }
        }
        Ok(())
    }

    pub fn body_index_for_bone(&self, bone_index: usize) -> Option<usize> {
        self.bones.iter().position(|bone| bone.bone_index == bone_index)
    }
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
