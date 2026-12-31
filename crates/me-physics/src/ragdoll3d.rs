//! Rig-independent ragdoll definitions, builder, and pose conversion math.

use crate::components3d::MIN_COLLIDER_SIZE_3D;
use crate::joints3d::JointAngleLimits3D;
use crate::spherical_joint3d::{ConeTwistLimits3D, cone_twist_basis_3d};
use crate::ragdoll3d_math::normalize_quat;
pub use crate::ragdoll3d_math::{
    blend_local_poses, estimate_bone_velocities, evaluate_skin_matrices_3d, pose_from_matrix_3d,
    write_ragdoll_to_local_poses,
};
use me_base::{Mat4, Quat, Vec3};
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
