use crate::*;
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use std::collections::BTreeMap;

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn steps(app: &mut App, count: usize) {
    let dt = app.world.resource::<Time>().fixed_dt;
    for _ in 0..count { app.tick(dt); }
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }

fn position(app: &App, entity: Entity) -> Vec2 {
    app.world.get::<LocalTransform>(entity).unwrap().translation_vec().truncate()
}

fn fixed_body(app: &mut App, position: Vec3, angle_deg: f32) -> Entity {
    app.world.spawn((RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, Collider2D::default(), transform(position, angle_deg))).id()
}

fn transform(position: Vec3, angle_deg: f32) -> LocalTransform {
    LocalTransform::from_trs(position, Quat::from_rotation_z(angle_deg.to_radians()), Vec3::ONE)
}

fn binding(entity: Entity) -> RuntimeBodyBinding { RuntimeBodyBinding::Entity { entity, stable_id: 42 } }

#[test]
fn joints2d_fixed_f0_aligns_and_reenable_uses_current_pose() {
    let mut app = app([0.0, -9.81]);
    let b = fixed_body(&mut app, Vec3::new(2.0, 4.0, 0.0), -30.0);
    let a = app.world.spawn((transform(Vec3::new(4.0, 2.0, 0.0), 45.0), Collider2D::default(),
        FixedJoint2D { connected_body: binding(b), local_anchor_a: [0.5, 0.2], ..Default::default() })).id();
    assert!(app.world.get::<RigidBody2D>(a).is_some());
    assert!(app.world.get::<WorldTransform>(a).is_some());
    let initial = position(&app, a);
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).fixed_joint_handle(a).unwrap();
    assert_eq!((physics(&app).rigid_body_count(), physics(&app).joint_count()), (2, 1));
    let edit = effective_joint_gizmo_2d(&app.world, a, JointKind2D::Fixed).unwrap();
    let f0 = effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Fixed).unwrap();
    assert_eq!(edit, f0);
    assert!((f0.reference_angle_deg - 75.0).abs() < 1e-4);
    assert!(f0.world_anchor_a.distance(f0.world_anchor_b.unwrap()) < 1e-5);

    steps(&mut app, 90);
    assert!(initial.distance(position(&app, a)) < 1e-3);
    assert_eq!(physics(&app).fixed_joint_handle(a), Some(handle));
    let carried = effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Fixed).unwrap();
    assert!(carried.world_anchor_a.distance(carried.world_anchor_b.unwrap()) < 1e-3);
    assert!((carried.angle_a_rad.to_degrees() - 45.0).abs() < 0.01);

    let body = physics(&app).body_handle(a).unwrap();
    app.world.resource_mut::<PhysicsWorld2D>().rigid_body_set[body].sleep();
    app.world.get_mut::<FixedJoint2D>(a).unwrap().enabled = false;
    steps(&mut app, 1);
    assert_eq!(physics(&app).joint_count(), 0);
    assert!(position(&app, a).y < initial.y);
    assert!(!physics(&app).rigid_body_set[body].is_sleeping());
    steps(&mut app, 12);
    let lowered = position(&app, a);
    app.world.get_mut::<FixedJoint2D>(a).unwrap().enabled = true;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_ne!(physics(&app).fixed_joint_handle(a), Some(handle));
    let rebound = effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Fixed).unwrap();
    assert_ne!(rebound.local_anchor_b, f0.local_anchor_b);
    assert!(rebound.world_anchor_a.distance(rebound.world_anchor_b.unwrap()) < 1e-5);
    steps(&mut app, 12);
    assert!(lowered.distance(position(&app, a)) < 0.03);
    reset_physics_2d(&mut app.world, PhysicsSettings2D::default());
    assert_eq!((physics(&app).rigid_body_count(), physics(&app).joint_count()), (0, 0));
}

#[test]
fn joints2d_hinge_clockwise_limit_and_force_based_motor() {
    let mut app = app([0.0, -9.81]);
    let b = fixed_body(&mut app, Vec3::ZERO, 0.0);
    let a = app.world.spawn((transform(Vec3::new(2.0, 0.0, 0.0), 0.0), Collider2D::default(),
        HingeJoint2D { connected_body: binding(b), local_anchor_a: [-2.0, 0.0], use_limits: true,
            limits: JointAngleLimits2D { min_angle_deg: -60.0, max_angle_deg: 0.0 }, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).hinge_joint_handle(a).unwrap();
    assert_eq!(physics(&app).hinge_angle_deg(a), Some(0.0));
    steps(&mut app, 25);
    assert!(physics(&app).hinge_angle_deg(a).unwrap() < -2.0);
    assert!(physics(&app).hinge_angular_speed_deg(a).unwrap() < 0.0);
    steps(&mut app, 135);
    let angle = physics(&app).hinge_angle_deg(a).unwrap();
    assert!((angle + 60.0).abs() < 2.0, "clockwise stop: {angle}");

    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    {
        let mut hinge = app.world.get_mut::<HingeJoint2D>(a).unwrap();
        hinge.reference_angle_deg = -15.0;
        hinge.use_limits = false;
        hinge.use_motor = true;
        hinge.motor = JointMotor2D { target_speed_deg: 90.0, max_torque: 1000.0 };
    }
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).hinge_joint_handle(a), Some(handle));
    assert!((physics(&app).hinge_angle_deg(a).unwrap() - angle - 15.0).abs() < 1e-3);
    steps(&mut app, 150);
    let speed = physics(&app).hinge_angular_speed_deg(a).unwrap();
    assert!(speed > 40.0 && speed < 95.0, "positive relative motor speed: {speed}");
    app.world.get_mut::<HingeJoint2D>(a).unwrap().motor.max_torque = 0.0;
    app.world.get_mut::<HingeJoint2D>(a).unwrap().motor.target_speed_deg = -90.0;
    steps(&mut app, 40);
    assert!(physics(&app).hinge_angular_speed_deg(a).unwrap() > 25.0, "a zero-torque motor cannot reverse the body");
    assert_eq!(physics(&app).hinge_joint_handle(a), Some(handle));
}

#[test]
fn joints2d_mirrored_anchor_math_and_hot_edits_share_the_applied_geometry() {
    let mut app = app([0.0; 2]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(1.0, 2.0, 0.0), Quat::from_rotation_z(0.4), Vec3::new(-2.0, 1.5, 1.0))).id();
    let b = app.world.spawn((ParentEntity(parent), LocalTransform::from_trs(Vec3::new(3.0, 0.0, 0.0), Quat::IDENTITY, Vec3::new(-1.0, 1.0, 1.0)),
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() })).id();
    let a = app.world.spawn((transform(Vec3::new(-1.0, 2.0, 0.0), 10.0), HingeJoint2D {
        connected_body: binding(b), local_anchor_a: [0.2, -0.5], reference_angle_deg: 25.0, use_limits: true,
        limits: JointAngleLimits2D { min_angle_deg: f32::NAN, max_angle_deg: f32::INFINITY }, ..Default::default()
    })).id();

    let editor = effective_joint_gizmo_2d(&app.world, a, JointKind2D::Hinge).unwrap();
    let p = joint_anchor_local_to_world_2d(&app.world, b, [0.25, 0.5]).unwrap();
    let expected = Vec2::new(1.0, 2.0) + Vec2::from_angle(0.4).rotate(Vec2::new(-6.5, 0.75));
    assert!(p.distance(expected) < 1e-5);
    let round_trip = joint_anchor_world_to_local_2d(&app.world, b, p).unwrap();
    assert!(Vec2::from_array(round_trip).distance(Vec2::new(0.25, 0.5)) < 1e-5);
    assert!(p.is_finite() && editor.world_anchor_a.distance(editor.world_anchor_b.unwrap()) < 1e-5);
    assert_eq!(editor.limits, Some(JointAngleLimits2D::default()));

    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).hinge_joint_handle(a).unwrap();
    assert_eq!(effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Hinge), Some(editor));
    app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] += 1.0;
    {
        let mut hinge = app.world.get_mut::<HingeJoint2D>(a).unwrap();
        hinge.local_anchor_a = [f32::NAN, 0.75];
        hinge.limits = JointAngleLimits2D { min_angle_deg: 20.0, max_angle_deg: 10.0 };
    }
    sync_bodies_and_colliders_2d(&mut app.world);
    let runtime = effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Hinge).unwrap();
    let edit = effective_joint_gizmo_2d(&app.world, a, JointKind2D::Hinge).unwrap();
    assert_eq!(physics(&app).hinge_joint_handle(a), Some(handle));
    assert!(runtime.world_anchor_a.distance(joint_anchor_local_to_world_2d(&app.world, a, [0.0, 0.75]).unwrap()) < 1e-5);
    assert_eq!(runtime.local_anchor_b, editor.local_anchor_b);
    assert_ne!(edit.local_anchor_b, runtime.local_anchor_b);
    assert_eq!(runtime.limits.unwrap(), JointAngleLimits2D { min_angle_deg: 20.0, max_angle_deg: 20.0 });

    app.world.get_mut::<HingeJoint2D>(a).unwrap().auto_configure_connected_anchor = false;
    app.world.get_mut::<HingeJoint2D>(a).unwrap().local_anchor_b = [0.25, 0.5];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).hinge_joint_handle(a), Some(handle));
    assert_eq!(effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Hinge).unwrap().local_anchor_b, [0.25, 0.5]);
}

#[test]
fn joints2d_invalid_pair_cleanup_wakes_and_preserves_remappable_bindings() {
    let mut app = app([0.0, -9.81]);
    let parent = app.world.spawn(SceneActive(true)).id();
    let b = fixed_body(&mut app, Vec3::ZERO, 0.0);
    app.world.entity_mut(b).insert(ParentEntity(parent));
    let a = app.world.spawn((transform(Vec3::Y, 0.0), Collider2D::default(), HingeJoint2D { connected_body: binding(b), ..Default::default() })).id();
    let sync = |app: &mut App| sync_bodies_and_colliders_2d(&mut app.world);
    sync(&mut app);
    let orig = physics(&app).hinge_joint_handle(a).unwrap();
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    sync(&mut app);
    assert_eq!((physics(&app).hinge_joint_handle(a), physics(&app).body_handle(b)), (None, None));
    assert_eq!(app.world.get::<HingeJoint2D>(a).unwrap().connected_body, binding(b));
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    sync(&mut app);
    assert_ne!(physics(&app).hinge_joint_handle(a).unwrap(), orig);

    app.world.get_mut::<RigidBody2D>(b).unwrap().enabled = false;
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 0);
    app.world.get_mut::<RigidBody2D>(b).unwrap().enabled = true;
    sync(&mut app);
    let pre_kind_change = physics(&app).hinge_joint_handle(a).unwrap();
    app.world.get_mut::<RigidBody2D>(b).unwrap().kind = BodyKind::KinematicPosition;
    sync(&mut app);
    assert_ne!(physics(&app).hinge_joint_handle(a).unwrap(), pre_kind_change);

    app.world.get_mut::<LocalTransform>(b).unwrap().scale[0] = 0.0;
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 0);
    app.world.get_mut::<LocalTransform>(b).unwrap().scale[0] = 1.0;
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 1);
    app.world.entity_mut(b).remove::<RigidBody2D>();
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 0);
    assert_eq!(app.world.get::<HingeJoint2D>(a).unwrap().connected_body, binding(b));
    app.world.entity_mut(b).insert(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() });
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 1);

    let body = physics(&app).body_handle(a).unwrap();
    app.world.resource_mut::<PhysicsWorld2D>().rigid_body_set[body].sleep();
    let position_before_delete = position(&app, a);
    app.world.despawn(b);
    steps(&mut app, 1);
    assert_eq!(physics(&app).hinge_angle_deg(a), None);
    assert_eq!(physics(&app).hinge_angular_speed_deg(a), None);
    assert_eq!(app.world.get::<HingeJoint2D>(a).unwrap().connected_body, RuntimeBodyBinding::Missing(42));
    assert!(position(&app, a).y < position_before_delete.y);
    let restored = fixed_body(&mut app, Vec3::ZERO, 0.0);
    app.world.get_mut::<HingeJoint2D>(a).unwrap().connected_body = binding(restored);
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 1);
    app.world.entity_mut(a).remove::<HingeJoint2D>();
    sync(&mut app);
    assert_eq!(physics(&app).joint_count(), 0);
}

#[test]
fn joints2d_contact_filter_only_closes_solid_overlap_and_reopens_stationary_pairs() {
    let mut app = app([0.0; 2]);
    let b = fixed_body(&mut app, Vec3::new(0.2, 0.0, 0.0), 0.0);
    let a = fixed_body(&mut app, Vec3::ZERO, 0.0);
    app.world.get_mut::<RigidBody2D>(a).unwrap().kind = BodyKind::KinematicPosition;
    let chunks = |half_extent| ComputedTileColliderChunks2D { chunks: BTreeMap::from([
        ([0, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([0.0; 2], [half_extent; 2])]) }),
    ]) };
    app.world.entity_mut(a).insert((HierarchyOrder(0), TilemapCollider2D { is_sensor: true, ..Default::default() }, chunks(0.6),
        FixedJoint2D { connected_body: binding(b), collide_connected: true, ..Default::default() }));
    app.world.entity_mut(b).insert((HierarchyOrder(1), TilemapCollider2D::default(), chunks(0.5)));
    steps(&mut app, 1);
    let contacts = |app: &App| -> Vec<_> {
        app.world.resource::<PhysicsEvents2D>().collisions.iter().map(|event| {
            assert_eq!((event.entity_a, event.entity_b), (a, b));
            event.kind
        }).collect()
    };
    let triggers = |app: &App| app.world.resource::<PhysicsEvents2D>().triggers.clone();
    let handle = physics(&app).fixed_joint_handle(a).unwrap();
    let sensor = physics(&app).chunk_collider_handle(a, [0, 0]).unwrap();
    let a_solid = physics(&app).collider_handles(a).find(|handle| *handle != sensor).unwrap();
    let b_solid = physics(&app).collider_handles(b).next().unwrap();
    let active_contact = |app: &App| physics(app).narrow_phase.contact_pair(a_solid, b_solid).is_some_and(|pair| pair.has_any_active_contact());
    assert!(active_contact(&app));
    assert_eq!(contacts(&app), [PhysicsEventKind::Enter]);
    assert_eq!(triggers(&app), [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: a, other: b }]);

    app.world.resource_mut::<PhysicsEvents2D>().clear();
    app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = false;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(contacts(&app), [PhysicsEventKind::Exit]);
    assert!(triggers(&app).is_empty());
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(contacts(&app), [PhysicsEventKind::Exit]);
    steps(&mut app, 1);
    assert!(!active_contact(&app));
    assert_eq!(physics(&app).narrow_phase.intersection_pair(sensor, b_solid), Some(true));
    assert!(contacts(&app).is_empty() && triggers(&app).is_empty());

    // A second joint with contacts disabled keeps the pair suppressed.
    app.world.entity_mut(b).insert(HingeJoint2D { connected_body: binding(a), ..Default::default() });
    app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = true;
    steps(&mut app, 1);
    assert!(!active_contact(&app));
    assert!(contacts(&app).is_empty() && triggers(&app).is_empty());
    app.world.entity_mut(b).remove::<HingeJoint2D>();
    steps(&mut app, 1);
    assert!(active_contact(&app));
    assert_eq!(contacts(&app), [PhysicsEventKind::Enter]);
    assert!(triggers(&app).is_empty());
    assert_eq!(physics(&app).fixed_joint_handle(a), Some(handle));

    // Closing and reopening before a solve still reopens the counted overlap.
    app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = false;
    sync_bodies_and_colliders_2d(&mut app.world);
    app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = true;
    sync_bodies_and_colliders_2d(&mut app.world);
    steps(&mut app, 1);
    assert_eq!(contacts(&app), [PhysicsEventKind::Enter]);
    assert!(triggers(&app).is_empty());

    app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = false;
    steps(&mut app, 1);
    assert_eq!(contacts(&app), [PhysicsEventKind::Exit]);
    app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 3.0;
    steps(&mut app, 1);
    assert!(contacts(&app).is_empty());
    assert_eq!(triggers(&app), [TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor: a, other: b }]);
    app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 0.2;
    steps(&mut app, 1);
    assert!(contacts(&app).is_empty());
    assert_eq!(triggers(&app), [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: a, other: b }]);
}

#[test]
fn joints2d_registration_sorts_by_hierarchy_entity_bits_and_kind() {
    let mut app = app([0.0; 2]);
    let target = fixed_body(&mut app, Vec3::ZERO, 0.0);
    let mut owners = [0, 1, 1, 2].map(|order| {
        let entity = fixed_body(&mut app, Vec3::new(order as f32 + 3.0, 0.0, 0.0), 0.0);
        app.world.entity_mut(entity).insert(HierarchyOrder(order));
        (order, entity)
    });
    // The insert order is reversed and the first type inserted here is Hinge.
    for &(_, entity) in owners.iter().rev() {
        app.world.entity_mut(entity).insert(HingeJoint2D { connected_body: binding(target), ..Default::default() });
        app.world.entity_mut(entity).insert(FixedJoint2D { connected_body: binding(target), ..Default::default() });
    }
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).rigid_body_count(), 5);
    assert_eq!(physics(&app).joint_count(), 8);
    owners.sort_by_key(|&(order, entity)| (order, entity.to_bits()));
    let expected_handles: Vec<_> = owners.iter().flat_map(|&(_, entity)| [
        physics(&app).fixed_joint_handle(entity).unwrap().into_raw_parts().0,
        physics(&app).hinge_joint_handle(entity).unwrap().into_raw_parts().0,
    ]).collect();
    assert_eq!(expected_handles, (0..8).collect::<Vec<_>>());
    steps(&mut app, 1);
    assert_eq!(physics(&app).joint_count(), 8);
}

#[test]
fn joints2d_fixed_payload_follows_kinematic_carrier_with_manual_reference() {
    let mut app = app([0.0, -9.81]);
    let b = app.world.spawn((transform(Vec3::new(-9.0, 2.5, 0.0), 0.0), Collider2D::default(), RigidBody2D {
        kind: BodyKind::KinematicPosition, linear_velocity: [1.5, 0.0], ..Default::default()
    })).id();
    let a = app.world.spawn((transform(Vec3::new(-9.0, 1.0, 0.0), 0.0), Collider2D::default(), FixedJoint2D {
        connected_body: binding(b), auto_configure_connected_anchor: false, local_anchor_a: [0.0, 0.75],
        local_anchor_b: [0.0, -0.75], reference_angle_deg: 0.0, ..Default::default()
    })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).fixed_joint_handle(a);
    assert!(handle.is_some());
    steps(&mut app, 30);
    assert!(position(&app, a).distance(Vec2::new(-8.25, 1.0)) < 0.02, "F30: {}", position(&app, a));
    steps(&mut app, 60);
    assert!(position(&app, a).distance(Vec2::new(-6.75, 1.0)) < 0.02, "F90: {}", position(&app, a));

    app.world.get_mut::<FixedJoint2D>(a).unwrap().reference_angle_deg = 30.0;
    steps(&mut app, 30);
    let geometry = effective_runtime_joint_gizmo_2d(&app.world, a, JointKind2D::Fixed).unwrap();
    assert_eq!(physics(&app).fixed_joint_handle(a), handle);
    assert!((geometry.angle_a_rad.to_degrees() - 30.0).abs() < 0.5);
    assert!(geometry.world_anchor_a.distance(geometry.world_anchor_b.unwrap()) < 0.02);
}
