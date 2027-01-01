//! Lightweight no-op 3D physics stubs compiled when feature `physics-3d` is disabled.

use crate::{
    CharacterMovement3D, Collider3D, ColliderShape3D, JointAngleLimits3D, JointKind3D,
    PhysicsOverlapHit3D, PhysicsSettings3D, PhysicsShapeCastHit3D,
    joints3d::JointLinearLimits3D,
};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, Resource, World, bevy_ecs};

pub const MIN_JOINT_SCALE_3D: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter3D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

impl Default for QueryFilter3D {
    fn default() -> Self {
        Self { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsRayHit3D {
    pub entity: Option<Entity>,
    pub toi: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveCollider3D {
    pub shape: ColliderShape3D,
    pub center: Vec3,
    pub rotation: Quat,
}

pub fn effective_collider_3d(_world: &World, _entity: Entity, _collider: &Collider3D) -> Option<EffectiveCollider3D> {
    None
}

pub fn degenerate_scale_ancestor_3d(_world: &World, _entity: Entity) -> Option<Entity> {
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveJointGizmo3D {
    pub active: bool,
    pub auto_configure_connected_anchor: bool,
    pub center_a: Vec3,
    pub center_b: Option<Vec3>,
    pub world_anchor_a: Vec3,
    pub world_anchor_b: Option<Vec3>,
    pub world_frame_a: Quat,
    pub world_frame_b: Option<Quat>,
    pub world_axis_a: Vec3,
    pub world_axis_b: Option<Vec3>,
    pub local_anchor_b: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub reference_rotation: [f32; 4],
    pub reference_angle_deg: f32,
    pub limits: Option<JointAngleLimits3D>,
    pub linear_limits: Option<JointLinearLimits3D>,
    pub target_distance: Option<f32>,
    pub max_distance_only: bool,
}

pub fn effective_joint_gizmo_3d(_world: &World, _owner: Entity, _kind: JointKind3D) -> Option<EffectiveJointGizmo3D> {
    None
}

pub fn effective_runtime_joint_gizmo_3d(_world: &World, _owner: Entity, _kind: JointKind3D) -> Option<EffectiveJointGizmo3D> {
    None
}

pub fn joint_anchor_local_to_world_3d(_world: &World, _entity: Entity, _anchor: [f32; 3]) -> Option<Vec3> {
    None
}

pub fn joint_anchor_world_to_local_3d(_world: &World, _entity: Entity, _position: Vec3) -> Option<[f32; 3]> {
    None
}

pub fn wrap_joint_angle_3d(angle_rad: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = angle_rad % TAU;
    if angle <= -PI { angle + TAU } else if angle > PI { angle - TAU } else { angle }
}

pub fn compute_hinge_angle_rad_3d(_world_frame_b: Quat, _world_frame_a: Quat) -> f32 {
    0.0
}

#[derive(Resource, Default)]
pub struct PhysicsWorld3D;

impl PhysicsWorld3D {
    pub fn body_velocity(&self, _: Entity) -> Option<Vec3> { None }
    pub fn set_body_velocity(&mut self, _: Entity, _: Vec3) {}
    pub fn apply_impulse(&mut self, _: Entity, _: Vec3) -> bool { false }
    pub fn apply_force(&mut self, _: Entity, _: Vec3) -> bool { false }
    pub fn body_pose(&self, _: Entity) -> Option<(Vec3, Quat)> { None }
    pub fn body_mass(&self, _: Entity) -> Option<f32> { None }
    pub fn body_velocity_at_point(&self, _: Entity, _: Vec3) -> Option<Vec3> { None }
    pub fn apply_impulse_at_point(&mut self, _: Entity, _: Vec3, _: Vec3) -> bool { false }
    pub fn collider_primitives_snapshot(&self, _: Option<Entity>) -> Vec<crate::ColliderPrimitive3D> { Vec::new() }
    pub fn raycast(&self, _: Vec3, _: Vec3, _: f32) -> Option<PhysicsRayHit3D> { None }
    pub fn raycast_filtered(&self, _: Vec3, _: Vec3, _: f32, _: bool, _: QueryFilter3D) -> Option<PhysicsRayHit3D> { None }
    pub fn intersects_ray_filtered(&self, _: Vec3, _: Vec3, _: f32, _: bool, _: QueryFilter3D, _: impl Fn(Entity) -> bool) -> bool { false }
    pub fn raycast_all(&self, _: Vec3, _: Vec3, _: f32, _: bool, _: QueryFilter3D) -> Vec<PhysicsRayHit3D> { Vec::new() }
    pub fn shape_cast(&self, _: ColliderShape3D, _: Vec3, _: Quat, _: Vec3, _: f32, _: QueryFilter3D) -> Option<PhysicsShapeCastHit3D> { None }
    pub fn shape_cast_all(&self, _: ColliderShape3D, _: Vec3, _: Quat, _: Vec3, _: f32, _: QueryFilter3D) -> Vec<PhysicsShapeCastHit3D> { Vec::new() }
    pub fn overlap_shape(&self, _: ColliderShape3D, _: Vec3, _: Quat, _: QueryFilter3D) -> Vec<PhysicsOverlapHit3D> { Vec::new() }
    pub fn character_movement(&self, _: Entity) -> Option<CharacterMovement3D> { None }
    pub fn joint_gizmo(&self, _: Entity, _: JointKind3D) -> Option<EffectiveJointGizmo3D> { None }
    pub fn fixed_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn hinge_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn hinge_angle_deg(&self, _: Entity) -> Option<f32> { None }
    pub fn hinge_angular_speed_deg(&self, _: Entity) -> Option<f32> { None }
    pub fn distance_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn spring_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn prismatic_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn configurable_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn configurable_linear_offset(&self, _: Entity) -> Option<[f32; 3]> { None }
    pub fn configurable_angular_offset_deg(&self, _: Entity) -> Option<[f32; 3]> { None }
    pub fn configurable_reaction(&self, _: Entity) -> Option<crate::JointReaction3D> { None }
    pub fn reset_broken_joint_3d(&mut self, _: Entity, _: JointKind3D) {}
    pub fn joint_distance(&self, _: Entity, _: JointKind3D) -> Option<f32> { None }
    pub fn prismatic_position(&self, _: Entity) -> Option<f32> { None }
    pub fn prismatic_speed(&self, _: Entity) -> Option<f32> { None }
    pub fn create_ragdoll(&mut self, _: crate::RagdollDefinition) -> Result<crate::RagdollHandle, crate::RagdollBuildError> { Err(crate::RagdollBuildError::UnknownRagdoll) }
    pub fn remove_ragdoll(&mut self, _: crate::RagdollHandle) -> bool { false }
    pub fn ragdoll_mode(&self, _: crate::RagdollHandle) -> Option<crate::RagdollMode> { None }
    pub fn ragdoll_definition(&self, _: crate::RagdollHandle) -> Option<&crate::RagdollDefinition> { None }
    pub fn ragdoll_body_count(&self, _: crate::RagdollHandle) -> usize { 0 }
    pub fn ragdoll_joint_count(&self, _: crate::RagdollHandle) -> usize { 0 }
    pub fn enable_ragdoll(&mut self, _: crate::RagdollHandle, _: &[crate::RagdollBonePose], _: &[crate::RagdollBoneVelocity]) -> Result<(), crate::RagdollBuildError> { Err(crate::RagdollBuildError::UnknownRagdoll) }
    pub fn disable_ragdoll(&mut self, _: crate::RagdollHandle, _: f32, _: Option<Vec<crate::RagdollLocalPose>>) -> bool { false }
    pub fn advance_ragdoll_blend(&mut self, _: crate::RagdollHandle, _: f32, _: &[crate::RagdollLocalPose], _: &mut [crate::RagdollLocalPose]) -> Option<f32> { None }
    pub fn sample_ragdoll_poses(&self, _: crate::RagdollHandle) -> Option<Vec<crate::RagdollBonePose>> { None }
    pub fn sample_ragdoll_velocities(&self, _: crate::RagdollHandle) -> Option<Vec<crate::RagdollBoneVelocity>> { None }
    pub fn apply_ragdoll_impulse(&mut self, _: crate::RagdollHandle, _: usize, _: Vec3, _: Option<Vec3>) -> bool { false }
    pub fn ragdoll_joint_angles_deg(&self, _: crate::RagdollHandle, _: usize) -> Option<(f32, f32)> { None }
}

pub fn reset_physics_3d(_world: &mut World, _settings: PhysicsSettings3D) {}
pub fn set_physics_settings_3d(_world: &mut World, _settings: PhysicsSettings3D) {}
pub fn sync_bodies_and_colliders_3d(_world: &mut World) {}
pub fn move_character_3d(_world: &mut World, _entity: Entity, _displacement: Vec3) -> bool { false }

pub mod world3d {
    pub use super::{PhysicsWorld3D, move_character_3d, reset_physics_3d, set_physics_settings_3d, sync_bodies_and_colliders_3d};
}
