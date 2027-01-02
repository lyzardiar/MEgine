//! MEngine v2 Layer-4 Physics crate (`me-physics`), wrapping Rapier 3D & 2D.
//!
//! POD components and settings remain available even when `physics-2d` or `physics-3d`
//! runtime features are disabled, preserving scene binary layout compatibility.

#[cfg(feature = "physics-2d")]
mod colliders2d;
mod reflect_macros;
pub(crate) use reflect_macros::has_live_component;
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
mod sync_tick;
mod material2d;
pub use material2d::{PhysicsMaterial2DRegistry, effective_surface_material_2d};
#[cfg(feature = "physics-3d")]
mod colliders3d;
mod character3d;
mod cloth_softbody;
mod collider_geometry3d;
mod collider_geometry_view3d;
mod collider_primitives3d;
mod components2d;
mod components3d;
mod layer_matrix;
pub use layer_matrix::PhysicsLayerMatrix;
mod composite2d;
#[cfg(feature = "physics-2d")]
mod composite2d_geometry;
mod events2d;
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
mod script_motion;
mod events3d;
pub mod joint_binding;
pub mod relative_joint2d;
pub mod joints2d;
pub mod joints2d_extended;
#[cfg(feature = "physics-2d")]
pub mod joints2d_math;
pub mod joints3d;
pub mod joints3d_configurable;
#[cfg(feature = "physics-3d")]
mod joints3d_configurable_sync;
pub mod joints3d_extended;
pub mod ragdoll3d;
mod ragdoll3d_math;
#[cfg(feature = "physics-3d")]
mod ragdoll3d_runtime;
pub mod spherical_joint3d;
#[cfg(feature = "physics-3d")]
pub mod joints3d_math;
#[cfg(feature = "physics-3d")]
mod joints3d_sync;
pub mod one_way2d;
mod surface_effector2d;
#[cfg(feature = "physics-2d")]
pub mod polygon2d;
#[cfg(feature = "physics-2d")]
pub mod edge2d;
#[cfg(feature = "physics-2d")]
mod queries2d;
#[cfg(feature = "physics-2d")]
mod queries2d_sweep;
#[cfg(feature = "physics-3d")]
mod queries3d;
mod shape_queries3d;
pub mod tilemap_contract;
mod vehicle3d;
mod vehicle3d_solver;
mod xpbd;
#[cfg(feature = "physics-2d")]
mod transforms2d;
#[cfg(feature = "physics-3d")]
mod transforms3d;
#[cfg(feature = "physics-2d")]
pub mod world2d;
#[cfg(feature = "physics-3d")]
pub mod world3d;

#[cfg(not(feature = "physics-2d"))]
mod stub2d;
#[cfg(not(feature = "physics-2d"))]
pub use stub2d::*;

#[cfg(not(feature = "physics-3d"))]
mod stub3d;
#[cfg(not(feature = "physics-3d"))]
pub use stub3d::*;

#[cfg(all(test, feature = "physics-2d"))]
mod world2d_tests;
#[cfg(all(test, feature = "physics-2d"))]
mod joints2d_tests;
#[cfg(all(test, feature = "physics-2d"))]
mod joints2d_extended_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod joints3d_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod joints3d_extended_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod joints3d_configurable_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod ragdoll3d_tests;
#[cfg(all(test, feature = "physics-2d"))]
mod one_way2d_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod physics_3d_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod physics_3d_extended_tests;
#[cfg(all(test, feature = "physics-3d"))]
mod wave12_tests;
#[cfg(test)]
mod heightfield_tests;

mod area_force2d;
pub use area_force2d::AreaDirectionalForce2D;
mod buoyancy_effector2d;
pub use buoyancy_effector2d::{BuoyancyEffector2D, BuoyancyStatus2D, BuoyancySurface2D, buoyancy_surface_2d};
#[cfg(feature = "physics-2d")]
pub use world2d::{BuoyancyBodySample2D, BuoyancyImmersionSample2D, BuoyancyStepReport2D};
mod constant_force2d;
pub use constant_force2d::ConstantForce2D;
pub use character3d::{CharacterController3D, CharacterMovement3D};
pub use cloth_softbody::{Cloth3D, ClothPinMode, ClothRuntime3D, SoftBody3D, SoftBodyRuntime3D, SoftBodyShape};
pub use collider_geometry3d::{ColliderGeometry3D, CompoundColliderPart3D};
pub use collider_geometry_view3d::{EffectiveColliderGeometry3D, EffectiveColliderGeometryError3D, effective_collider_geometry_3d, effective_collider_geometry_3d_result};
pub use collider_primitives3d::{ColliderPrimitive3D, ColliderPrimitiveShape3D};
pub use vehicle3d::{Vehicle3D, VehicleRuntime3D, WheelConfig3D, WheelState3D};
pub use vehicle3d_solver::{VehicleImpulse3D, VehicleWheelHit3D, ackermann_steer_angles, pacejka_magic_formula, solve_vehicle_step, sync_vehicle_visual_wheels, sync_vehicle_visual_wheels_by_name};
pub use xpbd::{XpbdBodyState, XpbdDistanceConstraint, XpbdStepParams, XpbdVolumeConstraint, build_cooked_vertices_from, step_xpbd, tet_signed_volume};
pub use components2d::{Collider2D, ColliderShape2D, MIN_COLLIDER_SIZE_2D, PhysicsSettings2D, RigidBody2D, RigidBodyInterpolation2D, SceneLayer};
pub use components3d::{BodyKind, Collider3D, ColliderMaterial3D, PhysicsCombine3D, PhysicsCombineRule3D, PhysicsMaterial3D, ColliderShape3D, MIN_COLLIDER_SIZE_3D, PhysicsSettings3D, RigidBody3D};
pub use composite2d::{CompositeCollider2D, CompositeMember2D};
pub use events2d::{CollisionEvent2D, PhysicsEvent2D, PhysicsEventKind, PhysicsEvents2D, TriggerEvent2D};
pub use events3d::{CollisionEvent3D, PhysicsEvent3D, PhysicsEvents3D, TriggerEvent3D};
pub use joint_binding::{JointSpringModel, RuntimeBodyBinding, SerializedBodyBinding};
pub use relative_joint2d::{RelativeBodyBinding2D, RelativeJoint2D, RelativeJointPose2D, RelativeJointSceneFilter2D,
    capture_relative_joint_offset_2d, wrap_relative_joint_angle_2d};
#[cfg(feature = "physics-2d")]
pub use world2d::{RelativeJointBindingIssue2D, RelativeJointBodySample2D, RelativeJointDiagnostic2D, RelativeJointReport2D, RelativeJointStatus2D};
pub use joints2d::{DistanceJoint2D, FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointKind2D, JointLinearLimits2D, JointLinearMotor2D, JointMotor2D, PrismaticJoint2D, SpringJoint2D};
#[cfg(feature = "physics-2d")]
pub use joints2d_math::{EffectiveJointGizmo2D, effective_joint_gizmo_2d, effective_runtime_joint_gizmo_2d, joint_anchor_local_to_world_2d, joint_anchor_world_to_local_2d, wrap_joint_angle_2d};
pub use joints3d::{
    ConfigurableJoint3D, DistanceJoint3D, FixedJoint3D, HingeJoint3D, JointAngleLimits3D,
    JointAngularLimit3D, JointDrive3D, JointKind3D, JointLinearLimit3D, JointLinearLimits3D,
    JointLinearMotor3D, JointMotion3D, JointMotor3D, JointReaction3D, PrismaticJoint3D,
    SerializedConfigurableJoint3D, SerializedDistanceJoint3D, SerializedFixedJoint3D,
    SerializedHingeJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D, SpringJoint3D,
    orthonormal_frame_3d, validate_configurable_axes,
};
pub use ragdoll3d::{
    RagdollBoneDef, RagdollBonePose, RagdollBoneShape, RagdollBoneSource, RagdollBoneVelocity,
    RagdollBuildConfig, RagdollBuildError, RagdollDefinition, RagdollHandle, RagdollJointDef,
    RagdollJointKind, RagdollLocalPose, RagdollMode, blend_local_poses, build_ragdoll_definition,
    estimate_bone_velocities, evaluate_skin_matrices_3d, pose_from_matrix_3d,
    write_ragdoll_to_local_poses,
};
pub use spherical_joint3d::{ConeTwistLimits3D, cone_twist_basis_3d, measure_cone_twist_angles_rad_3d};
#[cfg(feature = "physics-3d")]
pub use spherical_joint3d::build_spherical_joint_3d;
#[cfg(feature = "physics-3d")]
pub use joints3d_math::{EffectiveJointGizmo3D, MIN_JOINT_SCALE_3D, compute_hinge_angle_rad_3d, effective_joint_gizmo_3d, effective_runtime_joint_gizmo_3d,
    joint_anchor_local_to_world_3d, joint_anchor_world_to_local_3d, wrap_joint_angle_3d};
pub use one_way2d::{OneWayPlatform2D, PassThroughTarget2D, effective_one_way_normal_2d};
pub use surface_effector2d::{SurfaceEffector2D, effective_surface_effector_direction_2d};
#[cfg(feature = "physics-2d")]
pub use queries2d::{PhysicsRayHit2D, QueryFilter2D};
#[cfg(feature = "physics-2d")]
mod box_cast2d;
#[cfg(feature = "physics-2d")]
pub use box_cast2d::PhysicsBoxCastHit2D;
#[cfg(feature = "physics-2d")]
mod capsule_cast2d;
#[cfg(feature = "physics-2d")]
pub use capsule_cast2d::{CapsuleAxis2D, PhysicsCapsuleCastHit2D, PhysicsCapsuleOverlapHit2D};
#[cfg(feature = "physics-2d")]
pub use colliders2d::ColliderSlot;
pub use ColliderSlot as ParticleColliderSlot2D;
#[cfg(feature = "physics-2d")]
pub use queries2d_sweep::{ParticleCollisionLayers2D, ParticleOverlapProjection2D, ParticleSweepHit2D};
#[cfg(feature = "physics-3d")]
pub use queries3d::{PhysicsRayHit3D, QueryFilter3D};
pub use shape_queries3d::{PhysicsOverlapHit3D, PhysicsShapeCastHit3D};
pub use tilemap_contract::{
    ComputedTileColliderChunks2D, SerializedTilemapCollider2D, TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TileColliderProvider2D, TilemapCollider2D,
};
#[cfg(feature = "physics-2d")]
pub use transforms2d::{EffectiveCollider2D, effective_collider_2d, live_physics_transform_2d};
#[cfg(feature = "physics-3d")]
pub use transforms3d::{EffectiveCollider3D, degenerate_scale_ancestor_3d, effective_collider_3d};
#[cfg(feature = "physics-2d")]
pub use world2d::{ColliderRef2D, ParticleQuerySnapshot2D, PhysicsWorld2D, reset_physics_2d, set_physics_settings_2d, sync_bodies_and_colliders_2d};
#[cfg(feature = "physics-2d")]
pub use world2d::{BodyDisplayPose2D, BodyDisplaySample2D, PhysicsStepEvents2D, refresh_display_bindings};
#[cfg(feature = "physics-2d")]
pub use world2d::{BodyMassProperties2D, PhysicsBodySample2D, PhysicsContactSample2D, PhysicsRayProbe2D, PhysicsStepSample2D, PolygonColliderDiagnostic2D, PolygonColliderIssue2D, sample_physics_2d};
#[cfg(feature = "physics-2d")]
pub use composite2d_geometry::{CompositeBuildError2D, CompositeRing2D};
#[cfg(feature = "physics-2d")]
pub use world2d::{CompositeIssue2D, CompositeMemberStatus2D, CompositeSnapshot2D};
#[cfg(feature = "physics-2d")]
pub use world2d::{ColliderDistance2D, ColliderDistanceRef2D};
#[cfg(feature = "physics-2d")]
pub use world2d::{ContactPoint2D, ContactQuery2D};
#[cfg(feature = "physics-2d")]
pub use world2d::{EdgeColliderDiagnostic2D, EdgeColliderIssue2D};
#[cfg(feature = "physics-3d")]
pub use world3d::{PhysicsWorld3D, move_character_3d, reset_physics_3d, set_physics_settings_3d, sync_bodies_and_colliders_3d};

use me_app::{App, Plugin, Stage};
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
use me_app::PhysicsFixedUpdate;
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
use me_ecs::{IntoScheduleConfigs, ResMut};

#[cfg(feature = "physics-2d")]
fn clear_physics_events_2d(mut events: ResMut<PhysicsEvents2D>) {
    events.clear();
}

#[cfg(feature = "physics-3d")]
fn clear_physics_events_3d(mut events: ResMut<PhysicsEvents3D>) {
    events.clear();
}

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn name(&self) -> &'static str {
        "me.physics"
    }

    fn build(&self, app: &mut App) {
        app.world.init_resource::<PhysicsMaterial2DRegistry>();
        app.world.init_resource::<PhysicsLayerMatrix>();
        app.insert_resource(PhysicsSettings3D::default())
            .insert_resource(PhysicsEvents3D::default())
            .insert_resource(PhysicsSettings2D::default())
            .insert_resource(PhysicsEvents2D::default());
        #[cfg(feature = "physics-3d")]
        {
            app.insert_resource(PhysicsWorld3D::default())
                .add_systems(Stage::First, clear_physics_events_3d)
                .register_type::<RigidBody3D>()
                .register_type::<FixedJoint3D>()
                .register_type::<HingeJoint3D>()
                .register_type::<DistanceJoint3D>()
                .register_type::<SpringJoint3D>()
                .register_type::<PrismaticJoint3D>()
                .register_type::<ConfigurableJoint3D>()
                .register_type::<JointMotion3D>()
                .register_type::<JointLinearLimit3D>()
                .register_type::<JointAngularLimit3D>()
                .register_type::<JointDrive3D>()
                .register_type::<JointAngleLimits3D>()
                .register_type::<JointLinearLimits3D>()
                .register_type::<JointMotor3D>()
                .register_type::<JointLinearMotor3D>()
                .register_type::<JointSpringModel>()
                .register_type::<ConeTwistLimits3D>();
        }
        #[cfg(feature = "physics-2d")]
        {
            app.insert_resource(PhysicsWorld2D::default())
                .add_systems(Stage::First, clear_physics_events_2d)
                .add_systems(Stage::PostUpdate, world2d::refresh_display_bindings.before(me_ecs::propagate_transforms_system));
            app.world.add_observer(world2d::remove_display_binding);
        }
        #[cfg(all(feature = "physics-2d", feature = "physics-3d"))]
        app.add_systems(
            Stage::FixedUpdate,
            (
                world3d::step_physics_3d_system,
                world2d::step_physics_2d_system,
            )
                .chain().in_set(PhysicsFixedUpdate),
        );
        #[cfg(all(feature = "physics-2d", not(feature = "physics-3d")))]
        app.add_systems(
            Stage::FixedUpdate,
            world2d::step_physics_2d_system.in_set(PhysicsFixedUpdate),
        );
        #[cfg(all(not(feature = "physics-2d"), feature = "physics-3d"))]
        app.add_systems(
            Stage::FixedUpdate,
            world3d::step_physics_3d_system.in_set(PhysicsFixedUpdate),
        );
        #[cfg(not(any(feature = "physics-2d", feature = "physics-3d")))]
        let _ = Stage::FixedUpdate;
    }
}

#[cfg(all(test, any(feature = "physics-2d", feature = "physics-3d")))]
mod tests {
    use super::*;
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};

    #[cfg(feature = "physics-3d")]
    #[test]
    fn rapier_3d_box_falls_onto_floor_and_raycast_hits() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);

        // Static floor at y = -0.5 (top surface at y = 0.0)
        app.world.spawn((
            LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Fixed,
                ..Default::default()
            },
            Collider3D {
                shape: ColliderShape3D::Cuboid {
                    half_extents: Vec3::new(20.0, 0.5, 20.0),
                },
                ..Default::default()
            },
        ));

        // Dynamic 1x1x1 box dropped from y = 4.0 (should rest near y = 0.5)
        let box_entity = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 4.0, 0.0)),
                WorldTransform::IDENTITY,
                RigidBody3D::default(),
                Collider3D::default(),
            ))
            .id();

        for _ in 0..120 {
            app.tick(1.0 / 60.0);
        }

        let pos = app.world.get::<LocalTransform>(box_entity).unwrap().translation;
        assert!(
            (pos[1] - 0.5).abs() < 0.15,
            "box should rest on floor near y=0.5, got y={}",
            pos[1]
        );

        let hit = app
            .world
            .resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0)
            .expect("raycast should hit resting box");
        assert_eq!(hit.entity, Some(box_entity));
        assert!((hit.point.y - 1.0).abs() < 0.2);
    }

    #[cfg(feature = "physics-2d")]
    #[test]
    fn rapier_2d_body_falls_under_gravity() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let e = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 10.0, 0.0)),
                WorldTransform::IDENTITY,
                RigidBody2D::default(),
                Collider2D {
                    shape: ColliderShape2D::Ball { radius: 0.5 },
                    ..Default::default()
                },
            ))
            .id();
        for _ in 0..30 {
            app.tick(1.0 / 60.0);
        }
        let y = app.world.get::<LocalTransform>(e).unwrap().translation[1];
        assert!(y < 9.0, "2D body should fall under gravity, got y={y}");
    }
}
