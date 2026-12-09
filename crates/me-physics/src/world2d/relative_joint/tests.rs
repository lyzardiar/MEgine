use super::*;
use crate::{BodyKind, Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, capture_relative_joint_offset_2d,
    reset_physics_2d, sync_bodies_and_colliders_2d, wrap_relative_joint_angle_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, SceneActive};
use std::f32::consts::PI;

const H: f32 = 1.0 / 64.0;
const A_ID: u64 = 10;
const B_ID: u64 = 20;
const U: Vec2 = Vec2::new(0.6, 0.8);

fn app(dt: f32) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    app.world.resource_mut::<Time>().fixed_dt = dt;
    app
}

fn transform(position: Vec2, degrees: f32) -> LocalTransform {
    LocalTransform::from_trs(position.extend(0.0), Quat::from_rotation_z(degrees.to_radians()), Vec3::ONE)
}

fn body(app: &mut App, id: u64, position: Vec2, degrees: f32, kind: BodyKind) -> Entity {
    app.world.spawn((SceneRecordId(id), transform(position, degrees),
        RigidBody2D { kind, can_sleep: false, angular_damping: 0.0, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [1.0; 2] }, density: 0.375, collision_mask: 0, ..Default::default() })).id()
}

fn binding(entity: Entity) -> RelativeBodyBinding2D { RelativeBodyBinding2D::Entity { entity, stable_id: B_ID } }

fn joint(connected_body: RelativeBodyBinding2D, linear_offset: [f32; 2], angular_offset_deg: f32) -> RelativeJoint2D {
    RelativeJoint2D { connected_body, linear_offset, angular_offset_deg, auto_configure_offset: false, correction_factor: 0.5,
        max_force: 1e6, max_torque: 1e6, ..Default::default() }
}

fn report(app: &App, owner: Entity) -> &RelativeJointReport2D { physics(app).relative_joint_report(owner).unwrap() }
fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }

fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!((actual - expected).abs() <= tolerance, "actual {actual}, expected {expected} (tolerance {tolerance})");
}

fn near_vec(actual: Vec2, expected: Vec2, tolerance: f32) {
    assert!(actual.distance(expected) <= tolerance, "actual {actual:?}, expected {expected:?} (tolerance {tolerance})");
}

fn motion(actual: RelativeJointBodySample2D, position: Vec2, angle: f32, linear: Vec2, angular: f32) {
    near_vec(actual.pose.position, position, 2e-5);
    near(wrap_relative_joint_angle_2d(actual.pose.angle_rad - angle), 0.0, 2e-5);
    near_vec(actual.linear_velocity, linear, 2e-4);
    near(actual.angular_velocity, angular, 2e-4);
    near(actual.mass, 1.5, 1e-5);
    near(actual.inertia, 1.0, 1e-5);
}

fn impulse(report: &RelativeJointReport2D, linear: Vec2, angular: f32) {
    near_vec(report.linear_impulse, linear, 3e-4);
    near(report.angular_impulse, angular, 3e-4);
    assert!(report.linear_impulse.length() <= report.settings.normalized().max_force * report.fixed_dt + 3e-4);
    assert!(report.angular_impulse.abs() <= report.settings.normalized().max_torque * report.fixed_dt + 3e-4);
}

#[test]
fn relative_joint_rj01_static_target() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::splat(2.0), 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::new(3.0, 4.0), 0.0, BodyKind::Fixed);
    app.world.entity_mut(a).insert(joint(binding(b), [1.0, -2.0], 90.0));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(report(&app, a).fixed_step, 0);
    impulse(report(&app, a), Vec2::ZERO, 0.0);
    let (mut previous_v, mut previous_w) = (0.0, 0.0);
    for (i, (x, v)) in [(3.0, 64.0), (3.5, 32.0), (3.75, 16.0), (3.875, 8.0)].into_iter().enumerate() {
        app.tick_fixed_once();
        let r = report(&app, a);
        assert_eq!((r.fixed_step, r.stable_id, r.status), (i as u64 + 1, Some(A_ID), RelativeJointStatus2D::Entity { entity: b, stable_id: B_ID }));
        near(r.fixed_dt, H, 1e-8);
        let w = PI * v / 4.0;
        motion(r.owner_body.unwrap(), Vec2::new(x, 2.0), (x - 2.0) * PI / 4.0, Vec2::X * v, w);
        let target = r.connected_body.unwrap();
        assert_eq!((target.pose.position, target.linear_velocity, target.angular_velocity), (Vec2::new(3.0, 4.0), Vec2::ZERO, 0.0));
        impulse(r, Vec2::X * (1.5 * (v - previous_v)), w - previous_w);
        assert_eq!(physics(&app).rigid_body_set[physics(&app).body_handle(a).unwrap()].additional_solver_iterations(), 0);
        (previous_v, previous_w) = (v, w);
    }
}

#[test]
fn relative_joint_rj02_current_kinematic_commands() {
    for rotating in [false, true] {
        let mut app = app(H);
        let start = Vec2::new(0.0, 4.0);
        let a = body(&mut app, A_ID, start, 90.0, BodyKind::Dynamic);
        let b = body(&mut app, B_ID, Vec2::new(1.0, 2.0), 90.0, BodyKind::KinematicPosition);
        app.world.entity_mut(a).insert(joint(binding(b), [2.0, 1.0], 0.0));
        sync_bodies_and_colliders_2d(&mut app.world);
        let linear = if rotating { Vec2::new(-2.0, -1.0) } else { Vec2::new(2.0, -1.0) };
        let mut config = app.world.get_mut::<RigidBody2D>(b).unwrap();
        config.linear_velocity = if rotating { [0.0; 2] } else { linear.to_array() };
        config.angular_velocity = if rotating { 1.0 } else { 0.0 };
        for n in 1..=if rotating { 1 } else { 4 } {
            app.tick_fixed_once();
            let r = report(&app, a);
            let w = if rotating { 1.0 } else { 0.0 };
            motion(r.owner_body.unwrap(), start + linear * H * n as f32, PI / 2.0 + w * H, linear, w);
            if n == 1 { impulse(r, linear * 1.5, w); }
        }
    }
}

#[test]
fn relative_joint_rj03_capture_and_angular_wrap() {
    let mut app = app(H);
    let start = Vec2::new(1.0, 2.0);
    let a = body(&mut app, A_ID, start, -170.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::new(3.0, 1.0), 90.0, BodyKind::Fixed);
    let owner = RelativeJointPose2D { position: start, angle_rad: (-170.0_f32).to_radians() };
    let mut connected = RelativeJointPose2D { position: Vec2::new(3.0, 1.0), angle_rad: PI / 2.0 };
    let (linear, angular) = capture_relative_joint_offset_2d(owner, connected).unwrap();
    near_vec(Vec2::from_array(linear), Vec2::new(1.0, 2.0), 1e-6);
    near(angular, 100.0, 1e-5);
    connected.position.x = 4.0;
    let (linear, angular) = capture_relative_joint_offset_2d(owner, connected).unwrap();
    near_vec(Vec2::from_array(linear), Vec2::new(1.0, 3.0), 1e-6);
    app.world.entity_mut(b).insert(transform(connected.position, 90.0));
    let settings = RelativeJoint2D { auto_configure_offset: true, ..joint(binding(b), linear, angular) };
    app.world.entity_mut(a).insert(settings);
    sync_bodies_and_colliders_2d(&mut app.world);
    let goal = settings.target_pose(connected).unwrap();
    near_vec(goal.position, start, 1e-6);
    near(wrap_relative_joint_angle_2d(goal.angle_rad - owner.angle_rad), 0.0, 1e-6);
    motion(report(&app, a).owner_body.unwrap(), start, owner.angle_rad, Vec2::ZERO, 0.0);
    app.tick_fixed_once();
    motion(report(&app, a).owner_body.unwrap(), start, owner.angle_rad, Vec2::ZERO, 0.0);
    app.world.entity_mut(b).insert(transform(Vec2::new(6.0, 1.0), 90.0));
    for (x, vx) in [(2.0, 64.0), (2.5, 32.0)] {
        app.tick_fixed_once();
        motion(report(&app, a).owner_body.unwrap(), Vec2::new(x, 2.0), owner.angle_rad, Vec2::X * vx, 0.0);
        assert_eq!(*app.world.get::<RelativeJoint2D>(a).unwrap(), settings);
    }
    let mut wrap_app = self::app(H);
    let a = body(&mut wrap_app, A_ID, Vec2::ZERO, 170.0, BodyKind::Dynamic);
    wrap_app.world.entity_mut(a).insert(joint(RelativeBodyBinding2D::World, [0.0; 2], -170.0));
    for (angle, speed) in [(-180.0_f32, 640.0_f32), (-175.0, 320.0)] {
        wrap_app.tick_fixed_once();
        motion(report(&wrap_app, a).owner_body.unwrap(), Vec2::ZERO, angle.to_radians(), Vec2::ZERO, speed.to_radians());
    }
    assert_eq!(wrap_relative_joint_angle_2d(PI), -PI);
}

fn capped() -> RelativeJoint2D {
    RelativeJoint2D { correction_factor: 1.0, max_force: 96.0, max_torque: 64.0, ..joint(RelativeBodyBinding2D::World, [6.0, 8.0], -90.0) }
}

#[test]
fn relative_joint_rj04_independent_limits_and_half_step() {
    for (dt, force, torque, steps) in [(H, true, true, 4), (H, false, true, 4), (H, true, false, 4), (H / 2.0, true, true, 2)] {
        let mut app = app(dt);
        let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
        let mut settings = capped();
        if !force { settings.max_force = 0.0; }
        if !torque { settings.max_torque = 0.0; }
        app.world.entity_mut(a).insert(settings);
        for n in 1..=steps {
            app.tick_fixed_once();
            let r = report(&app, a);
            let linear = if force { U * (dt / H) } else { Vec2::ZERO };
            let angular = if torque { -dt / H } else { 0.0 };
            let travel = dt * (n * (n + 1) / 2) as f32;
            near(r.fixed_dt, dt, 1e-8);
            motion(r.owner_body.unwrap(), travel * linear, travel * angular, n as f32 * linear, n as f32 * angular);
            impulse(r, 1.5 * linear, angular);
        }
    }
}

#[test]
fn relative_joint_rj05_disable_remove_and_restore() {
    for remove in [false, true] {
        let mut app = app(H);
        let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
        let settings = capped();
        app.world.entity_mut(a).insert(settings);
        for (i, (speed, travel)) in [(1.0, 1.0), (2.0, 3.0), (2.0, 5.0), (2.0, 7.0), (3.0, 10.0)].into_iter().enumerate() {
            if i == 2 {
                if remove { app.world.entity_mut(a).remove::<RelativeJoint2D>(); }
                else { app.world.get_mut::<RelativeJoint2D>(a).unwrap().enabled = false; }
            }
            if i == 4 { app.world.entity_mut(a).insert(settings); }
            app.tick_fixed_once();
            if remove && (2..4).contains(&i) {
                assert!(physics(&app).relative_joint_report(a).is_none());
                let sample = crate::sample_physics_2d(&app.world, &[], &[], &[a]).bodies[0].unwrap();
                near_vec(sample.position, U * H * travel, 2e-5);
                near_vec(sample.linear_velocity, U * speed, 2e-4);
                near(sample.angle, -H * travel, 2e-5);
                near(sample.angular_velocity, -speed, 2e-4);
                continue;
            }
            let r = report(&app, a);
            motion(r.owner_body.unwrap(), U * H * travel, -H * travel, U * speed, -speed);
            if (2..4).contains(&i) {
                assert_eq!(r.status, RelativeJointStatus2D::Disabled);
                impulse(r, Vec2::ZERO, 0.0);
            } else {
                impulse(r, 1.5 * U, -1.0);
            }
        }
    }
}

#[test]
fn relative_joint_rj06_world_and_invalid_binding_recovery() {
    use RelativeJointBindingIssue2D::*;
    for issue in [None, Some(MissingTarget), Some(SelfConnection), Some(TargetBodyDisabled), Some(TargetNoRigidBody), Some(HostInactive), Some(TargetFrozen)] {
        let mut app = app(H);
        let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
        let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Fixed);
        let mut target = binding(b);
        let b_config = *app.world.get::<RigidBody2D>(b).unwrap();
        match issue {
            None => target = RelativeBodyBinding2D::World,
            Some(MissingTarget) => {
                assert!(app.world.despawn(b));
                let wrong = body(&mut app, B_ID + 1, Vec2::splat(50.0), 0.0, BodyKind::Fixed);
                assert_ne!(wrong, b);
            }
            Some(SelfConnection) => target = RelativeBodyBinding2D::Entity { entity: a, stable_id: A_ID },
            Some(TargetBodyDisabled) => app.world.get_mut::<RigidBody2D>(b).unwrap().enabled = false,
            Some(TargetNoRigidBody) => { app.world.entity_mut(b).remove::<RigidBody2D>(); }
            Some(HostInactive) => { app.world.entity_mut(a).insert(SceneActive(false)); }
            Some(TargetFrozen) => {
                app.world.get_mut::<RigidBody2D>(b).unwrap().kind = BodyKind::Dynamic;
                sync_bodies_and_colliders_2d(&mut app.world);
                app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(b, true);
            }
            _ => unreachable!(),
        }
        app.world.entity_mut(a).insert(joint(target, [1.0, -1.0], -90.0));
        let mut recovered = b;
        if let Some(issue) = issue {
            for _ in 0..2 {
                app.tick_fixed_once();
                let r = report(&app, a);
                assert_eq!(r.status, RelativeJointStatus2D::Invalid(issue));
                assert_eq!(r.diagnostics, [RelativeJointDiagnostic2D::Binding(issue)]);
                assert_eq!(r.diagnostic_count, 1);
                assert_eq!(r.settings.linear_offset, [1.0, -1.0]);
                assert_eq!(r.settings.connected_body, if issue == MissingTarget { RelativeBodyBinding2D::Missing(B_ID) } else { target });
                impulse(r, Vec2::ZERO, 0.0);
                if let Some(body) = r.owner_body { motion(body, Vec2::ZERO, 0.0, Vec2::ZERO, 0.0); }
            }
            match issue {
                MissingTarget => recovered = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Fixed),
                SelfConnection => app.world.get_mut::<RelativeJoint2D>(a).unwrap().connected_body = binding(b),
                TargetBodyDisabled | TargetNoRigidBody | TargetFrozen => { app.world.entity_mut(b).insert(b_config); }
                HostInactive => { app.world.entity_mut(a).insert(SceneActive(true)); }
                _ => unreachable!(),
            }
        }
        let axis = Vec2::new(1.0, -1.0);
        for (distance, speed) in [(0.5, 32.0), (0.75, 16.0)] {
            app.tick_fixed_once();
            let r = report(&app, a);
            let expected = if issue.is_none() { RelativeJointStatus2D::World }
                else { RelativeJointStatus2D::Entity { entity: recovered, stable_id: B_ID } };
            assert_eq!(r.status, expected);
            assert_eq!(r.diagnostic_count, u64::from(issue.is_some()));
            assert!(r.diagnostics.is_empty());
            motion(r.owner_body.unwrap(), axis * distance, -PI * distance / 2.0, axis * speed, -PI * speed / 2.0);
            if issue.is_none() { assert_eq!(physics(&app).rigid_body_count(), 2); }
        }
    }
}

#[test]
fn relative_joint_rj07_reaction_speed_match_and_rotation_lock() {
    for factor in [0.5, 0.0] {
        let mut app = app(H);
        let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
        let b = body(&mut app, B_ID, Vec2::new(2.0, 0.0), 90.0, BodyKind::Dynamic);
        app.world.entity_mut(a).insert(RelativeJoint2D { correction_factor: factor, ..joint(binding(b), [0.0; 2], 0.0) });
        let (mut previous_v, mut previous_w) = (0.0, 0.0);
        for (distance, speed) in [(0.5, 32.0), (0.75, 16.0)] {
            app.tick_fixed_once();
            let r = report(&app, a);
            let x = Vec2::X * (2.0 * factor * distance);
            let v = speed * (2.0 * factor);
            let w = PI * v / 4.0;
            let angle = x.x * PI / 4.0;
            motion(r.owner_body.unwrap(), x, angle, Vec2::X * v, w);
            motion(r.connected_body.unwrap(), Vec2::X * 2.0 - x, PI / 2.0 - angle, -Vec2::X * v, -w);
            impulse(r, Vec2::X * (1.5 * (v - previous_v)), w - previous_w);
            (previous_v, previous_w) = (v, w);
        }
    }
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    app.world.get_mut::<RigidBody2D>(a).unwrap().lock_rotation = true;
    app.world.entity_mut(a).insert(joint(RelativeBodyBinding2D::World, [1.0, -1.0], -90.0));
    let axis = Vec2::new(1.0, -1.0);
    for (distance, speed) in [(0.5, 32.0), (0.75, 16.0)] {
        app.tick_fixed_once();
        let r = report(&app, a);
        motion(r.owner_body.unwrap(), axis * distance, 0.0, axis * speed, 0.0);
        assert_eq!(r.angular_impulse, 0.0);
    }
}

#[test]
fn relative_joint_rj07_off_center_linear_then_angular() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::Y, 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    app.world.get_mut::<RigidBody2D>(a).unwrap().linear_velocity = [2.0, 0.0];
    app.world.entity_mut(a).insert(RelativeJoint2D { correction_factor: 0.0, ..joint(binding(b), [0.0, 1.0], 0.0) });
    app.tick_fixed_once();
    let r = report(&app, a);
    let va = Vec2::X * (10.0 / 7.0);
    let vb = Vec2::X * (4.0 / 7.0);
    let w = -3.0 / 7.0;
    motion(r.owner_body.unwrap(), Vec2::Y + va * H, w * H, va, w);
    motion(r.connected_body.unwrap(), vb * H, w * H, vb, w);
    impulse(r, Vec2::X * (-6.0 / 7.0), w);
}

#[test]
fn relative_joint_stable_id_order_observes_previous_drive() {
    let mut app = app(H);
    let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let c = body(&mut app, 30, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let target = RelativeBodyBinding2D::Entity { entity: c, stable_id: 30 };
    let settings = RelativeJoint2D { correction_factor: 0.0, ..joint(target, [0.0; 2], 0.0) };
    app.world.get_mut::<RigidBody2D>(a).unwrap().linear_velocity = [3.0, 0.0];
    app.world.entity_mut(a).insert(settings);
    app.world.entity_mut(b).insert(settings);
    app.tick_fixed_once();
    near_vec(report(&app, a).owner_body.unwrap().linear_velocity, Vec2::X * 1.5, 2e-4);
    near_vec(report(&app, b).owner_body.unwrap().linear_velocity, Vec2::X * 0.75, 2e-4);
    near_vec(report(&app, b).connected_body.unwrap().linear_velocity, Vec2::X * 0.75, 2e-4);
}

#[test]
fn relative_joint_rj06_cross_scene_filter_rejects_live_and_recovered_binding() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Fixed);
    app.world.entity_mut(b).insert(crate::SceneLayer(1));
    app.world.insert_resource(RelativeJointSceneFilter2D(|world, owner, target| {
        world.get::<crate::SceneLayer>(owner) == world.get::<crate::SceneLayer>(target)
    }));
    app.world.entity_mut(a).insert(joint(binding(b), [1.0, 0.0], 0.0));
    app.tick_fixed_once();
    assert_eq!(report(&app, a).status, RelativeJointStatus2D::Invalid(RelativeJointBindingIssue2D::CrossScene));
    assert_eq!(report(&app, a).settings.connected_body, binding(b));
    app.world.get_mut::<RelativeJoint2D>(a).unwrap().connected_body = RelativeBodyBinding2D::Missing(B_ID);
    app.tick_fixed_once();
    assert_eq!(report(&app, a).status, RelativeJointStatus2D::Invalid(RelativeJointBindingIssue2D::MissingTarget));
    assert_eq!(report(&app, a).settings.connected_body, RelativeBodyBinding2D::Missing(B_ID));
    app.world.entity_mut(b).remove::<crate::SceneLayer>();
    app.tick_fixed_once();
    assert_eq!(report(&app, a).status, RelativeJointStatus2D::Entity { entity: b, stable_id: B_ID });
}

#[test]
fn relative_joint_rj06_disabled_owner_preserves_deleted_target_id() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Fixed);
    app.world.entity_mut(a).insert(RelativeJoint2D { enabled: false, ..joint(binding(b), [1.0, 0.0], 0.0) });
    assert!(app.world.despawn(b));
    app.tick_fixed_once();
    let r = report(&app, a);
    assert_eq!(r.status, RelativeJointStatus2D::Disabled);
    assert_eq!(r.settings.connected_body, RelativeBodyBinding2D::Missing(B_ID));
    assert_eq!(r.settings.linear_offset, [1.0, 0.0]);
    assert_eq!(r.diagnostic_count, 0);
    impulse(r, Vec2::ZERO, 0.0);
}

#[test]
fn relative_joint_contact_filter_combines_owners_and_keeps_sensor_events() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::X, 0.0, BodyKind::Dynamic);
    for entity in [a, b] { app.world.get_mut::<Collider2D>(entity).unwrap().collision_mask = u32::MAX; }
    let mut settings = RelativeJoint2D { max_force: 0.0, max_torque: 0.0, ..joint(binding(b), [0.0; 2], 0.0) };
    app.world.entity_mut(a).insert(settings);
    settings.connected_body = RelativeBodyBinding2D::Entity { entity: a, stable_id: A_ID };
    settings.collide_connected = true;
    app.world.entity_mut(b).insert(settings);
    let sample = |app: &App| crate::sample_physics_2d(&app.world, &[], &[], &[a, b]);
    app.tick_fixed_once();
    assert!(sample(&app).contacts.is_empty());
    app.world.get_mut::<RelativeJoint2D>(a).unwrap().enabled = false;
    app.tick_fixed_once();
    assert!(!sample(&app).contacts.is_empty());
    app.world.get_mut::<RelativeJoint2D>(b).unwrap().collide_connected = false;
    app.world.get_mut::<Collider2D>(a).unwrap().is_sensor = true;
    app.tick_fixed_once();
    let sample = sample(&app);
    assert!(sample.contacts.is_empty());
    assert!(sample.events.triggers.iter().any(|event| event.kind == crate::PhysicsEventKind::Enter));
}

#[test]
fn relative_joint_defensive_normalization_reports_once() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let settings = RelativeJoint2D { linear_offset: [f32::NAN, -0.0], angular_offset_deg: 180.0, max_force: -1.0,
        max_torque: f32::INFINITY, correction_factor: f32::NAN, ..Default::default() };
    let normalized = settings.normalized();
    assert_eq!(normalized.linear_offset.map(f32::to_bits), [0; 2]);
    assert_eq!((normalized.angular_offset_deg, normalized.max_force, normalized.max_torque, normalized.correction_factor), (-180.0, 0.0, 0.0, 0.3));
    app.world.entity_mut(a).insert(settings);
    for _ in 0..2 {
        app.tick_fixed_once();
        let r = report(&app, a);
        assert_eq!(r.diagnostics, [RelativeJointDiagnostic2D::NormalizedInput]);
        assert_eq!(r.diagnostic_count, 1);
        impulse(r, Vec2::ZERO, 0.0);
    }
    assert!(app.world.get::<RelativeJoint2D>(a).unwrap().linear_offset[0].is_nan());
}

#[test]
fn relative_joint_nonfinite_linear_goal_still_applies_angular_drive() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    let b = app.world.spawn((SceneRecordId(B_ID), transform(Vec2::X * f32::MAX, 0.0),
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() })).id();
    app.world.entity_mut(a).insert(joint(binding(b), [f32::MAX, 0.0], 90.0));
    app.tick_fixed_once();
    let r = report(&app, a);
    assert_eq!(r.diagnostics, [RelativeJointDiagnostic2D::InvalidLinearDrive]);
    motion(r.owner_body.unwrap(), Vec2::ZERO, PI / 4.0, Vec2::ZERO, 16.0 * PI);
    impulse(r, Vec2::ZERO, 16.0 * PI);
}

#[test]
fn relative_joint_zero_impulse_keeps_sleep_and_zero_step_preserves_report() {
    let mut app = app(H);
    let a = body(&mut app, A_ID, Vec2::ZERO, 0.0, BodyKind::Dynamic);
    app.world.get_mut::<RigidBody2D>(a).unwrap().can_sleep = true;
    app.world.entity_mut(a).insert(joint(RelativeBodyBinding2D::World, [0.0; 2], 0.0));
    sync_bodies_and_colliders_2d(&mut app.world);
    app.tick_fixed_once();
    assert!(app.world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(a, Vec2::ZERO, 0.0, true));
    app.tick_fixed_once();
    let handle = physics(&app).body_handle(a).unwrap();
    assert!(physics(&app).rigid_body_set[handle].is_sleeping());
    impulse(report(&app, a), Vec2::ZERO, 0.0);
    app.world.get_mut::<RelativeJoint2D>(a).unwrap().linear_offset = [1.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(report(&app, a).settings.linear_offset, [0.0; 2]);
    assert_eq!(report(&app, a).fixed_step, 2);
    app.tick_fixed_once();
    assert!(!physics(&app).rigid_body_set[handle].is_sleeping());
    impulse(report(&app, a), Vec2::X * 48.0, 0.0);
}
