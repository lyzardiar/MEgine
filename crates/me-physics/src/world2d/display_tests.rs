use super::*;
use std::f32::consts::PI;

const H: f32 = 1.0 / 64.0;

fn pose(x: f32, y: f32, degrees: f32) -> BodyDisplayPose2D {
    BodyDisplayPose2D { position: Vec2::new(x, y), angle: degrees.to_radians() }
}

fn assert_pose(actual: BodyDisplayPose2D, expected: BodyDisplayPose2D) {
    let angle_error = (actual.angle - expected.angle + PI).rem_euclid(2.0 * PI) - PI;
    assert!((actual.position - expected.position).length() < 1e-4 && angle_error.abs() < 0.01_f32.to_radians(), "{actual:?} != {expected:?}");
}

fn trajectory(kind: BodyKind, can_sleep: bool) -> (App, Entity, Entity) {
    let mut app = app([0.0, 0.0]);
    app.world.resource_mut::<Time>().fixed_dt = H;
    let actor = app.world.spawn((LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(170_f32.to_radians()), Vec3::ONE),
        RigidBody2D { kind, can_sleep, linear_velocity: [128.0, 64.0], angular_velocity: 20_f32.to_radians() / H, angular_damping: 0.0, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() })).id();
    let gate = app.world.spawn((LocalTransform::from_translation(Vec3::new(4.0, 2.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, is_sensor: true, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    // Rapier linearizes rotation per solver iteration. Keep the prescribed velocity and angle tolerance.
    assert!(app.world.resource_mut::<PhysicsWorld2D>().set_body_additional_solver_iterations(actor, 60));
    (app, actor, gate)
}

fn sample(app: &App, entity: Entity) -> BodyDisplaySample2D { physics(app).display_sample(entity).unwrap() }

fn assert_ray(app: &App, entity: Entity, center: Vec2) {
    let ray = physics(app).raycast(center + Vec2::Y * 2.0, Vec2::NEG_Y, 4.0, true, QueryFilter2D::default()).unwrap();
    assert_eq!(ray.entity, entity);
    assert!((ray.toi - 1.75).abs() < 1e-4);
    assert!((ray.point - center - Vec2::Y * 0.25).length() < 1e-4);
    assert!((ray.normal - Vec2::Y).length() < 1e-4);
}

fn set_local_pose(app: &mut App, actor: Entity, target: BodyDisplayPose2D) {
    *app.world.get_mut::<LocalTransform>(actor).unwrap() = LocalTransform::from_trs(target.position.extend(0.0), Quat::from_rotation_z(target.angle), Vec3::ONE);
}

#[test]
fn ri01_boot_zero_step_and_exact_half_turn() {
    let (mut app, actor, gate) = trajectory(BodyKind::Dynamic, false);
    assert!(physics(&app).display_sample(gate).is_none());
    let initial = sample(&app, actor);
    assert_eq!(initial.previous, initial.current);
    assert_pose(initial.current, pose(0.0, 0.0, 170.0));
    assert_eq!(pose(0.0, 0.0, 0.0).interpolate(pose(0.0, 0.0, 180.0), 0.5).angle, -PI * 0.5);
    app.tick(H * 0.5);
    assert_eq!(sample(&app, actor), initial);
    app.tick(H * 0.5);
    let step = sample(&app, actor);
    assert_eq!(step.previous, initial.current);
    assert_eq!(step.revision, initial.revision);
    assert_pose(step.current, pose(2.0, 1.0, -170.0));
    app.tick(H * 0.5);
    assert_eq!(sample(&app, actor), step);
    let half = step.previous.interpolate(step.current, 0.5);
    assert_pose(half, pose(1.0, 0.5, -180.0));
    assert_ray(&app, actor, step.current.position);
    assert!(physics(&app).raycast(half.position + Vec2::Y * 2.0, Vec2::NEG_Y, 4.0, true, QueryFilter2D::default()).is_none());
}

#[test]
fn ri02_03_catch_up_keeps_adjacent_poses_and_every_event_step() {
    for (delta, previous, current, alpha) in [(2.5, 1, 2, 0.5), (3.5, 2, 3, 0.5), (10.5, 7, 8, 0.0)] {
        let (mut app, actor, gate) = trajectory(BodyKind::Dynamic, false);
        let initial = sample(&app, actor);
        app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
        app.tick(delta * H);
        let actual = sample(&app, actor);
        let pn = |n: u64| pose(2.0 * n as f32, n as f32, 170.0 + 20.0 * n as f32);
        assert_pose(actual.previous, pn(previous));
        assert_pose(actual.current, pn(current));
        assert_eq!(actual.revision, initial.revision);
        assert_eq!(app.world.resource::<Time>().fixed_accumulator / H as f64, alpha);
        assert_ray(&app, actor, actual.current.position);
        let published = events(&app).triggers.clone();
        app.tick(0.0);
        assert_eq!(sample(&app, actor), actual);
        assert!(events(&app).triggers.is_empty());
        let capture = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
        assert_eq!(capture.iter().map(|entry| entry.step).collect::<Vec<_>>(), (1..=current).collect::<Vec<_>>());
        let trigger_events = capture.iter().flat_map(|entry| entry.events.triggers.iter().map(|event| (entry.step, *event))).collect::<Vec<_>>();
        let enter = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: gate, other: actor };
        let exit = TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter };
        assert_eq!(trigger_events, if current == 2 { vec![(2, enter)] } else { vec![(2, enter), (3, exit)] });
        assert_eq!(published, trigger_events.iter().map(|(_, event)| *event).collect::<Vec<_>>());
        assert!(app.world.resource_mut::<PhysicsWorld2D>().take_step_events().is_empty());
    }
}

#[test]
fn ri03_contact_events_have_fixed_step_and_direction() {
    let mut app = app([0.0, 0.0]);
    app.world.resource_mut::<Time>().fixed_dt = H;
    let actor = app.world.spawn((HierarchyOrder(1), LocalTransform::from_translation(Vec3::new(0.0, 10.0, 0.0)),
        RigidBody2D { can_sleep: false, ccd_enabled: true, linear_velocity: [128.0, 0.0], ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, friction: 0.0, restitution: 0.0, ..Default::default() })).id();
    let wall = app.world.spawn((HierarchyOrder(2), LocalTransform::from_translation(Vec3::new(4.0, 10.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.1, 2.0] }, friction: 0.0, restitution: 0.0, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    app.tick(H * 4.0);
    assert!(physics(&app).has_active_collision_pair(actor, wall));
    let first = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
    let enter = first.iter().flat_map(|entry| &entry.events.collisions).find(|event| event.kind == PhysicsEventKind::Enter).unwrap();
    assert_eq!((enter.entity_a, enter.entity_b), (actor, wall));
    assert!((enter.normal_a_to_b - Vec2::X).length() < 1e-4);
    {
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        physics.set_body_velocity(actor, Vec2::ZERO);
        assert!(physics.queue_body_pose_reset(actor, pose(-8.0, 10.0, 0.0)));
    }
    app.tick(H * 2.0);
    let last = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
    assert_eq!(last.iter().map(|entry| entry.step).collect::<Vec<_>>(), [5, 6]);
    assert!(last.iter().flat_map(|entry| &entry.events.collisions).any(|event| event.kind == PhysicsEventKind::Exit && (event.entity_a, event.entity_b) == (actor, wall)));
    app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(false);
    app.tick(H);
    assert!(app.world.resource_mut::<PhysicsWorld2D>().take_step_events().is_empty());
}

#[test]
fn ri03_ccd_crossing_keeps_both_events_in_one_step() {
    let mut app = app([0.0, 0.0]);
    app.world.resource_mut::<Time>().fixed_dt = H;
    let actor = app.world.spawn((RigidBody2D { ccd_enabled: true, linear_velocity: [256.0, 0.0], ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, ..Default::default() })).id();
    let gate = app.world.spawn((LocalTransform::from_translation(Vec3::new(2.0, 0.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, is_sensor: true, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    app.tick(H);
    let capture = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
    let enter = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: gate, other: actor };
    let exit = TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter };
    assert_eq!(capture[0].events.triggers, [enter, exit]);
    assert_eq!(capture[0].events.ordered_since(0, 0).collect::<Vec<_>>(), [crate::PhysicsEvent2D::Trigger(enter), crate::PhysicsEvent2D::Trigger(exit)]);
}

#[test]
fn ri04_dynamic_teleport_waits_for_fixed_step_then_restarts_history() {
    let (mut app, actor, gate) = trajectory(BodyKind::Dynamic, false);
    app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    app.tick(2.0 * H);
    let before = sample(&app, actor);
    let target = pose(40.0, 20.0, 90.0);
    let handle = physics(&app).body_handle(actor).unwrap();
    let (linear, angular) = {
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        let body = &mut physics.rigid_body_set[handle];
        let velocities = (body.linvel(), body.angvel());
        body.set_linvel(Vec2::ZERO, true);
        body.set_angvel(0.0, true);
        velocities
    };
    set_local_pose(&mut app, actor, target);
    app.tick(H * 0.5);
    assert_eq!(sample(&app, actor), before);
    assert_ray(&app, actor, before.current.position);
    app.tick(H * 0.5);
    let reset = sample(&app, actor);
    assert_ne!(reset.revision, before.revision);
    assert_eq!(reset.previous, reset.current);
    assert_pose(reset.current, target);
    assert_ray(&app, actor, target.position);
    assert!(physics(&app).raycast(before.current.position + Vec2::Y * 2.0, Vec2::NEG_Y, 4.0, true, QueryFilter2D::default()).is_none());
    let capture = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
    assert_eq!(capture[2].step, 3);
    assert_eq!(capture[2].events.triggers, [TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor: gate, other: actor }]);
    {
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        physics.rigid_body_set[handle].set_linvel(linear, true);
        physics.rigid_body_set[handle].set_angvel(angular, true);
    }
    app.tick(H * 1.5);
    let resumed = sample(&app, actor);
    assert_eq!(resumed.revision, reset.revision);
    assert_eq!(resumed.previous, reset.current);
    assert_pose(resumed.current, pose(42.0, 21.0, 110.0));
    assert_pose(resumed.previous.interpolate(resumed.current, 0.5), pose(41.0, 20.5, 100.0));
}

#[test]
fn ri04_teleport_in_catch_up_keeps_the_following_step() {
    let (mut app, actor, _) = trajectory(BodyKind::Dynamic, false);
    app.tick(2.0 * H);
    let before = sample(&app, actor);
    set_local_pose(&mut app, actor, pose(40.0, 20.0, 90.0));
    app.tick(2.5 * H);
    let actual = sample(&app, actor);
    assert_ne!(actual.revision, before.revision);
    assert_pose(actual.previous, pose(42.0, 21.0, 110.0));
    assert_pose(actual.current, pose(44.0, 22.0, 130.0));
}

#[test]
fn ri04_kinematic_target_and_explicit_reset_have_same_authority_but_different_history() {
    for explicit in [false, true] {
        let (mut app, actor, _) = trajectory(BodyKind::KinematicPosition, false);
        app.tick(2.0 * H);
        let before = sample(&app, actor);
        let target = pose(40.0, 20.0, 90.0);
        if explicit {
            assert!(app.world.resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(actor, target));
        } else {
            set_local_pose(&mut app, actor, target);
        }
        app.tick(H * 0.5);
        assert_eq!(sample(&app, actor), before);
        app.tick(H);
        let actual = sample(&app, actor);
        assert_pose(actual.current, target);
        assert_ray(&app, actor, target.position);
        let half = actual.previous.interpolate(actual.current, 0.5);
        if explicit {
            assert_ne!(actual.revision, before.revision);
            assert_eq!(actual.previous, actual.current);
            assert_pose(half, target);
        } else {
            assert_eq!(actual.revision, before.revision);
            assert_eq!(actual.previous, before.current);
            assert_pose(half, pose(22.0, 11.0, 150.0));
        }
        assert!((position(&app, actor).truncate() - target.position).length() < 1e-4);
    }
}

#[test]
fn ri05_sleep_collapses_only_on_entry_and_wake_starts_at_sleep_pose() {
    let (mut app, actor, _) = trajectory(BodyKind::Dynamic, true);
    app.tick(3.0 * H);
    let active = sample(&app, actor);
    let handle = physics(&app).body_handle(actor).unwrap();
    app.world.resource_mut::<PhysicsWorld2D>().rigid_body_set[handle].sleep();
    app.tick(H * 1.5);
    let sleeping = sample(&app, actor);
    assert_ne!(sleeping.revision, active.revision);
    assert_eq!(sleeping.previous, sleeping.current);
    assert_pose(sleeping.current, pose(6.0, 3.0, -130.0));
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    assert_ray(&app, actor, sleeping.current.position);
    app.tick(H);
    assert_eq!(sample(&app, actor), sleeping);
    {
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        let body = &mut physics.rigid_body_set[handle];
        body.set_linvel(Vec2::new(128.0, 64.0), true);
        body.set_angvel(20_f32.to_radians() / H, true);
    }
    app.tick(H);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(false));
    let awake = sample(&app, actor);
    assert_eq!(awake.revision, sleeping.revision);
    assert_eq!(awake.previous, sleeping.current);
    assert_pose(awake.current, pose(8.0, 4.0, -110.0));
    assert_pose(awake.previous.interpolate(awake.current, 0.5), pose(7.0, 3.5, -120.0));
    assert_ray(&app, actor, awake.current.position);
}

#[test]
fn hierarchy_activity_binding_and_type_changes_drop_old_history() {
    let (mut app, actor, _) = trajectory(BodyKind::Dynamic, false);
    let grandparent_a = app.world.spawn(LocalTransform::IDENTITY).id();
    let grandparent_b = app.world.spawn((LocalTransform::IDENTITY, SceneActive(true))).id();
    let parent = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(grandparent_a))).id();
    app.world.entity_mut(actor).insert(ParentEntity(parent));
    app.tick(H * 2.0);
    let first = sample(&app, actor);
    app.world.entity_mut(parent).insert(ParentEntity(grandparent_b));
    app.tick(0.0);
    let reparented = sample(&app, actor);
    assert_ne!(reparented.revision, first.revision);
    assert_eq!(reparented.previous, first.current);
    app.tick(0.0);
    assert_eq!(sample(&app, actor), reparented);
    app.tick(H);
    let reparented_commit = sample(&app, actor);
    assert_eq!(reparented_commit.previous, reparented_commit.current);
    assert_ne!(reparented_commit.current, reparented.current);
    app.tick(H);
    let continuous = sample(&app, actor);
    assert_eq!(continuous.previous, reparented_commit.current);
    assert_eq!(continuous.revision, reparented_commit.revision);
    app.world.get_mut::<SceneActive>(grandparent_b).unwrap().0 = false;
    app.tick(0.0);
    assert!(physics(&app).display_sample(actor).is_none());
    app.world.get_mut::<SceneActive>(grandparent_b).unwrap().0 = true;
    app.tick(H);
    let reactivated = sample(&app, actor);
    assert_eq!(reactivated.previous, reactivated.current);
    assert_ne!(reactivated.revision, first.revision);
    let body = *app.world.get::<RigidBody2D>(actor).unwrap();
    app.world.entity_mut(actor).remove::<RigidBody2D>().insert(body);
    app.tick(H);
    let rebound = sample(&app, actor);
    assert_ne!(rebound.revision, reactivated.revision);
    assert_eq!(rebound.previous, rebound.current);
    app.world.get_mut::<RigidBody2D>(actor).unwrap().kind = BodyKind::Fixed;
    app.tick(0.0);
    assert!(physics(&app).display_sample(actor).is_none());
    app.tick(H);
    let fixed = sample(&app, actor);
    assert_ne!(fixed.revision, rebound.revision);
    assert_eq!(fixed.previous, fixed.current);

    let target = pose(40.0, 20.0, 90.0);
    assert!(app.world.resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(actor, target));
    app.tick(H * 2.0);
    let reset = sample(&app, actor);
    assert_ne!(reset.revision, fixed.revision);
    assert_pose(reset.current, target);
    assert_eq!(reset.previous, reset.current);
    assert!((position(&app, actor).truncate() - target.position).length() < 1e-4);
    app.world.despawn(grandparent_b);
    app.tick(0.0);
    assert!(physics(&app).display_sample(actor).is_none());
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    assert!(physics(&app).display_sample(actor).is_none());
    assert!(app.world.resource_mut::<PhysicsWorld2D>().take_step_events().is_empty());
}
