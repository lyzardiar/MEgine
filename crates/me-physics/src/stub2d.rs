//! Lightweight no-op 2D physics stubs compiled when feature `physics-2d` is disabled.

use crate::{
    BuoyancyEffector2D, Collider2D, ColliderShape2D, CompositeCollider2D, DistanceJoint2D,
    FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointKind2D, JointLinearLimits2D,
    PhysicsEventKind, PhysicsSettings2D, PrismaticJoint2D, RelativeJoint2D, RigidBody2D,
    SpringJoint2D,
};
use me_base::{Mat4, Vec2};
use me_ecs::{Entity, LocalTransform, Resource, World, WorldTransform, bevy_ecs};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColliderSlot {
    Single,
    Chunk([i32; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter2D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

impl Default for QueryFilter2D {
    fn default() -> Self {
        Self { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsRayHit2D {
    pub entity: Entity,
    pub toi: f32,
    pub point: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsBoxCastHit2D {
    pub entity: Entity,
    pub distance: f32,
    pub center: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapsuleAxis2D {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsCapsuleCastHit2D {
    pub entity: Entity,
    pub distance: f32,
    pub center: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsCapsuleOverlapHit2D {
    pub entity: Entity,
    pub slot: ColliderSlot,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSweepHit2D {
    pub entity: Entity,
    pub slot: ColliderSlot,
    pub sub_shape_index: u32,
    pub toi: f32,
    pub point: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleOverlapProjection2D {
    pub point: Vec2,
    pub is_inside: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleCollisionLayers2D {
    pub solid_by_layer: [usize; 32],
    pub sensor_by_layer: [usize; 32],
    pub solid_tilemaps_by_layer: [usize; 32],
}

impl ParticleCollisionLayers2D {
    pub fn solid_mask(&self) -> u32 {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColliderRef2D(Entity, u64);

impl ColliderRef2D {
    pub fn to_token(self) -> String {
        format!("{}:{}", self.0.to_bits(), self.1)
    }
    pub fn from_token(_token: &str) -> Option<Self> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveCollider2D {
    pub shape: ColliderShape2D,
    pub center: Vec2,
    pub angle: f32,
}

pub fn effective_collider_2d(_collider: &Collider2D, _local: &LocalTransform, _world: &WorldTransform) -> Option<EffectiveCollider2D> {
    None
}

pub fn live_physics_transform_2d(_world: &World, _entity: Entity) -> (Mat4, bool) {
    (Mat4::IDENTITY, false)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveJointGizmo2D {
    pub active: bool,
    pub auto_configure_connected_anchor: bool,
    pub center_a: Vec2,
    pub center_b: Option<Vec2>,
    pub world_anchor_a: Vec2,
    pub world_anchor_b: Option<Vec2>,
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub angle_a_rad: f32,
    pub base_angle_rad: f32,
    pub limits: Option<JointAngleLimits2D>,
    pub world_axis_a: Vec2,
    pub world_axis_b: Option<Vec2>,
    pub linear_limits: Option<JointLinearLimits2D>,
    pub target_distance: Option<f32>,
    pub max_distance_only: bool,
}

pub fn effective_joint_gizmo_2d(_world: &World, _owner: Entity, _kind: JointKind2D) -> Option<EffectiveJointGizmo2D> {
    None
}

pub fn effective_runtime_joint_gizmo_2d(_world: &World, _owner: Entity, _kind: JointKind2D) -> Option<EffectiveJointGizmo2D> {
    None
}

pub fn joint_anchor_local_to_world_2d(_world: &World, _entity: Entity, _anchor: [f32; 2]) -> Option<Vec2> {
    None
}

pub fn joint_anchor_world_to_local_2d(_world: &World, _entity: Entity, _position: Vec2) -> Option<[f32; 2]> {
    None
}

pub fn wrap_joint_angle_2d(angle_rad: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = angle_rad % TAU;
    if angle <= -PI { angle + TAU } else if angle > PI { angle - TAU } else { angle }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompositeRing2D {
    pub vertices: Vec<[f32; 2]>,
    pub is_hole: bool,
    pub island: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompositeBuildError2D {
    EmptyUnion,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompositeIssue2D;
#[derive(Clone, Debug, PartialEq)]
pub struct CompositeMemberStatus2D;
#[derive(Clone, Debug, PartialEq)]
pub struct CompositeSnapshot2D;
#[derive(Clone, Debug, PartialEq)]
pub struct PolygonColliderDiagnostic2D;
#[derive(Clone, Debug, PartialEq)]
pub struct PolygonColliderIssue2D;
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeColliderDiagnostic2D;
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeColliderIssue2D;
#[derive(Clone, Debug, PartialEq)]
pub struct BuoyancyBodySample2D;
#[derive(Clone, Debug, PartialEq)]
pub struct BuoyancyImmersionSample2D;
#[derive(Clone, Debug, PartialEq)]
pub struct BuoyancyStepReport2D;
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeJointBindingIssue2D;
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeJointBodySample2D;
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeJointDiagnostic2D;
#[derive(Clone, Debug, PartialEq)]
pub struct RelativeJointReport2D;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeJointStatus2D {
    Inactive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyDisplayPose2D {
    pub position: Vec2,
    pub angle: f32,
}

impl BodyDisplayPose2D {
    pub fn interpolate(self, current: Self, _alpha: f32) -> Self {
        current
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyDisplaySample2D {
    pub previous: BodyDisplayPose2D,
    pub current: BodyDisplayPose2D,
    pub revision: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PhysicsStepEvents2D;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyMassProperties2D {
    pub mass: f32,
    pub local_center_of_mass: Vec2,
    pub world_center_of_mass: Vec2,
    pub inertia: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsBodySample2D;
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsContactSample2D;
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsRayProbe2D;
#[derive(Clone, Debug, Default)]
pub struct PhysicsStepSample2D {
    pub fixed_step: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPoint2D {
    pub self_entity: Entity,
    pub self_slot: ColliderSlot,
    pub other_entity: Entity,
    pub other_slot: ColliderSlot,
    pub point: Vec2,
    pub normal: Vec2,
    pub separation: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ContactQuery2D {
    pub self_slot: Option<ColliderSlot>,
    pub other_entity: Option<Entity>,
    pub layer_mask: u32,
}

impl Default for ContactQuery2D {
    fn default() -> Self {
        Self { self_slot: None, other_entity: None, layer_mask: u32::MAX }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColliderDistanceRef2D {
    pub entity: Entity,
    pub slot: ColliderSlot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColliderDistance2D {
    pub is_valid: bool,
    pub is_overlapped: bool,
    pub point_a: Vec2,
    pub point_b: Vec2,
    pub normal: Vec2,
    pub distance: f32,
}

#[derive(Clone, Default)]
pub struct ParticleQuerySnapshot2D;

impl ParticleQuerySnapshot2D {
    pub fn queries(&self) -> &Self {
        self
    }
    pub fn has_active_colliders(&self) -> bool {
        false
    }
    pub fn sweep_particle_2d(&self, _: Vec2, _: Vec2, _: f32, _: QueryFilter2D) -> Option<ParticleSweepHit2D> {
        None
    }
    pub fn project_particle_overlap_2d(&self, _: &ParticleSweepHit2D, _: Vec2) -> Option<ParticleOverlapProjection2D> {
        None
    }
}

#[derive(Resource, Default)]
pub struct PhysicsWorld2D;

impl PhysicsWorld2D {
    pub fn has_solid_particle_colliders_2d(&self) -> bool { false }
    pub fn particle_collision_layers_2d(&self) -> ParticleCollisionLayers2D { ParticleCollisionLayers2D::default() }
    pub fn sweep_particle_2d(&self, _: Vec2, _: Vec2, _: f32, _: QueryFilter2D) -> Option<ParticleSweepHit2D> { None }
    pub fn project_particle_overlap_2d(&self, _: &ParticleSweepHit2D, _: Vec2) -> Option<ParticleOverlapProjection2D> { None }
    pub fn raycast(&self, _: Vec2, _: Vec2, _: f32, _: bool, _: QueryFilter2D) -> Option<PhysicsRayHit2D> { None }
    pub fn raycast_filtered(&self, _: Vec2, _: Vec2, _: f32, _: bool, _: QueryFilter2D, _: impl FnMut(Entity) -> bool) -> Option<PhysicsRayHit2D> { None }
    pub fn raycast_all(&self, _: Vec2, _: Vec2, _: f32, _: bool, _: QueryFilter2D) -> Vec<PhysicsRayHit2D> { Vec::new() }
    pub fn overlap_point(&self, _: Vec2, _: QueryFilter2D) -> Vec<Entity> { Vec::new() }
    pub fn intersect_point(&self, _: Vec2, _: QueryFilter2D) -> Vec<Entity> { Vec::new() }
    pub fn box_cast(&self, _: Vec2, _: Vec2, _: f32, _: Vec2, _: f32, _: QueryFilter2D) -> Option<PhysicsBoxCastHit2D> { None }
    pub fn capsule_cast(&self, _: Vec2, _: Vec2, _: CapsuleAxis2D, _: f32, _: Vec2, _: f32, _: QueryFilter2D) -> Option<PhysicsCapsuleCastHit2D> { None }
    pub fn overlap_capsule(&self, _: Vec2, _: Vec2, _: CapsuleAxis2D, _: f32, _: QueryFilter2D) -> Vec<PhysicsCapsuleOverlapHit2D> { Vec::new() }
    pub fn settle_display_samples(&mut self) {}
    pub fn display_sample(&self, _: Entity) -> Option<BodyDisplaySample2D> { None }
    pub fn display_basis_angle(&self, _: Entity, _: f32) -> Option<f32> { None }
    pub fn linear_velocity(&self, _: Entity) -> Option<Vec2> { None }
    pub fn set_linear_velocity(&mut self, _: Entity, _: Vec2) -> bool { false }
    pub fn body_velocity(&self, _: Entity) -> Option<Vec2> { None }
    pub fn body_point_velocity(&self, _: Entity, _: Vec2, _: bool) -> Option<Vec2> { None }
    pub fn set_body_velocity(&mut self, _: Entity, _: Vec2) {}
    pub fn set_body_frozen(&mut self, _: Entity, _: bool) {}
    pub fn body_grounded(&self, _: Entity) -> bool { false }
    pub fn has_published_body_mass_properties(&self) -> bool { false }
    pub fn body_mass_properties(&self, _: Entity) -> Option<BodyMassProperties2D> { None }
    pub fn angular_velocity(&self, _: Entity) -> Option<f32> { None }
    pub fn set_angular_velocity(&mut self, _: Entity, _: f32) -> bool { false }
    pub fn apply_impulse(&mut self, _: Entity, _: Vec2) -> bool { false }
    pub fn apply_torque_impulse(&mut self, _: Entity, _: f32) -> bool { false }
    pub fn apply_force(&mut self, _: Entity, _: Vec2) -> bool { false }
    pub fn set_body_position(&mut self, _: Entity, _: Vec2) -> bool { false }
    pub fn set_body_rotation(&mut self, _: Entity, _: f32) -> bool { false }
    pub fn set_ignore_collision(&mut self, _: ColliderRef2D, _: ColliderRef2D, _: bool) -> bool { false }
    pub fn is_collision_ignored(&self, _: ColliderRef2D, _: ColliderRef2D) -> bool { false }
    pub fn get_collider_ref_2d(&self, _: &World, _: Entity) -> Option<ColliderRef2D> { None }
    pub fn ignore_collision_2d(&self, _: &World, _: ColliderRef2D, _: ColliderRef2D, _: bool) -> bool { false }
    pub fn can_allow_one_way_pass_through(_: &World, _: Entity, _: Option<Entity>, _: f32) -> bool { false }
    pub fn allow_one_way_pass_through(&mut self, _: &World, _: Entity, _: Option<Entity>, _: f32) -> bool { false }
    pub fn clear_one_way_pass_through(&mut self, _: Entity) -> bool { false }
    pub fn get_contacts(&self, _: &World, _: Entity, _: ContactQuery2D) -> Vec<ContactPoint2D> { Vec::new() }
    pub fn collider_distance_ref(&self, _: Entity) -> Option<ColliderDistanceRef2D> { None }
    pub fn collider_distance(&self, _: ColliderDistanceRef2D, _: ColliderDistanceRef2D) -> ColliderDistance2D { ColliderDistance2D::default() }
    pub fn joint_gizmo(&self, _: Entity, _: JointKind2D) -> Option<EffectiveJointGizmo2D> { None }
    pub fn fixed_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn hinge_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn distance_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn spring_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn prismatic_joint_handle(&self, _: Entity) -> Option<()> { None }
    pub fn hinge_angle_deg(&self, _: Entity) -> Option<f32> { None }
    pub fn hinge_angular_speed_deg(&self, _: Entity) -> Option<f32> { None }
    pub fn joint_distance(&self, _: Entity, _: JointKind2D) -> Option<f32> { None }
    pub fn prismatic_position(&self, _: Entity) -> Option<f32> { None }
    pub fn prismatic_speed(&self, _: Entity) -> Option<f32> { None }
    pub fn step_count(&self) -> u64 { 0 }
}

pub fn reset_physics_2d(_world: &mut World, _settings: PhysicsSettings2D) {}
pub fn set_physics_settings_2d(_world: &mut World, _settings: PhysicsSettings2D) {}
pub fn sync_bodies_and_colliders_2d(_world: &mut World) {}
pub fn refresh_display_bindings() {}
pub fn sample_physics_2d(
    _world: &World,
    _entities: &[Entity],
    _rays: &[(Vec2, Vec2, f32)],
    _contacts: &[(Entity, Entity)],
) -> PhysicsStepSample2D {
    PhysicsStepSample2D::default()
}

pub mod world2d {
    pub use super::{
        BodyDisplayPose2D, BodyDisplaySample2D, BodyMassProperties2D, BuoyancyBodySample2D,
        BuoyancyImmersionSample2D, BuoyancyStepReport2D, ColliderDistance2D, ColliderDistanceRef2D,
        ColliderRef2D, CompositeIssue2D, CompositeMemberStatus2D, CompositeSnapshot2D,
        ContactPoint2D, ContactQuery2D, EdgeColliderDiagnostic2D, EdgeColliderIssue2D,
        ParticleQuerySnapshot2D, PhysicsBodySample2D, PhysicsContactSample2D, PhysicsRayProbe2D,
        PhysicsStepEvents2D, PhysicsStepSample2D, PhysicsWorld2D, PolygonColliderDiagnostic2D,
        PolygonColliderIssue2D, RelativeJointBindingIssue2D, RelativeJointBodySample2D,
        RelativeJointDiagnostic2D, RelativeJointReport2D, RelativeJointStatus2D,
        refresh_display_bindings, reset_physics_2d, sample_physics_2d, set_physics_settings_2d,
        sync_bodies_and_colliders_2d,
    };
}

// Keep unused imports silent in stub builds without pulling Rapier types.
const _: fn(
    BuoyancyEffector2D,
    CompositeCollider2D,
    DistanceJoint2D,
    FixedJoint2D,
    HingeJoint2D,
    PhysicsEventKind,
    PrismaticJoint2D,
    RelativeJoint2D,
    RigidBody2D,
    SpringJoint2D,
) = |_, _, _, _, _, _, _, _, _, _| {};
