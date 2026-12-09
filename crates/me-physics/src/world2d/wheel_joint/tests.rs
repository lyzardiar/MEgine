use super::*;
use crate::{BodyKind, Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, RigidBody2D,
    capture_wheel_joint_anchor_2d, reset_physics_2d, sync_bodies_and_colliders_2d, wheel_joint_frame_2d, wrap_relative_joint_angle_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

const H: f32 = 1.0 / 64.0;
const B_ID: u64 = 42;

fn app(dt: f32, gravity: Vec2) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: gravity.to_array() });
    app.world.resource_mut::<Time>().fixed_dt = dt;
    app
}

fn rigid(kind: BodyKind) -> RigidBody2D {
    RigidBody2D { kind, can_sleep: false, angular_damping: 0.0, ..Default::default() }
}

fn body(app: &mut App, id: u64, position: Vec2, angle: f32, kind: BodyKind) -> Entity {
    let transform = LocalTransform::from_trs(position.extend(0.0), Quat::from_rotation_z(angle), Vec3::ONE);
    app.world.spawn((SceneRecordId(id), transform, rigid(kind), Collider2D {
        shape: ColliderShape2D::Cuboid { half_extents: [3.0f32.sqrt() / 2.0; 2] }, density: 2.0 / 3.0, collision_mask: 0, ..Default::default()
    })).id()
}

fn bind(entity: Entity) -> RuntimeBodyBinding { RuntimeBodyBinding::Entity { entity, stable_id: B_ID } }

fn joint(entity: Entity) -> WheelJoint2D {
    WheelJoint2D { connected_body: bind(entity), auto_configure_connected_anchor: false, frequency_hz: 0.0, ..Default::default() }
}

fn fixture(dt: f32, gravity: Vec2, position: Vec2, kind: BodyKind) -> (App, Entity, Entity) {
    let mut app = app(dt, gravity);
    let a = body(&mut app, 10, position, 0.0, BodyKind::Dynamic);
    let b = body(&mut app, B_ID, Vec2::ZERO, 0.0, kind);
    (app, a, b)
}

fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!((actual - expected).abs() <= tolerance, "actual {actual}, expected {expected}, tolerance {tolerance}");
}

fn motion(actual: RelativeJointBodySample2D, position: Vec2, velocity: Vec2, angle: f32, angular: f32) {
    near(actual.pose.position.distance(position), 0.0, 2e-4);
    near(actual.linear_velocity.distance(velocity), 0.0, 2e-3);
    near(wrap_relative_joint_angle_2d(actual.pose.angle_rad - angle), 0.0, 2e-4);
    near(actual.angular_velocity, angular, 2e-3);
}

fn report(app: &App, a: Entity, step: u64, dt: f32, impulses: [f32; 3]) -> &WheelJointReport2D {
    let report = app.world.resource::<PhysicsWorld2D>().wheel_joint_report(a).unwrap();
    assert_eq!(report.fixed_step, step);
    near(report.fixed_dt, dt, 1e-8);
    let a_body = report.owner_body.unwrap();
    near(a_body.mass, 2.0, 1e-5);
    near(a_body.inertia, 1.0, 1e-5);
    for (actual, expected) in report.impulses.into_iter().zip(impulses) { near(actual, expected, 2e-3); }
    report
}

#[test]
fn wheel_joint_wj2_01_free_axis_and_rotating_carrier() {
    for rotating in [false, true] {
        let mut app = app(H, if rotating { Vec2::ZERO } else { Vec2::X * 10.0 });
        let a = body(&mut app, 10, Vec2::new(2.0, 4.0), 0.0, BodyKind::Dynamic);
        let b = body(&mut app, B_ID, Vec2::new(2.0, 3.0), FRAC_PI_2, if rotating { BodyKind::KinematicPosition } else { BodyKind::Fixed });
        if rotating { app.world.get_mut::<RigidBody2D>(b).unwrap().angular_velocity = 1.0; }
        else {
            let mut wheel = app.world.get_mut::<RigidBody2D>(a).unwrap();
            wheel.linear_velocity = [0.0, 2.0];
            wheel.angular_velocity = 3.0;
        }
        app.world.entity_mut(a).insert(WheelJoint2D { suspension_axis_deg: 0.0, ..joint(b) });
        sync_bodies_and_colliders_2d(&mut app.world);
        assert_eq!(report(&app, a, 0, 0.0, [0.0; 3]).status, WheelJointStatus2D::Active { entity: b, stable_id: B_ID });
        for step in 1..=if rotating { 1 } else { 16 } {
            app.tick_fixed_once();
            let r = report(&app, a, step, H, [if rotating { 2.0 } else { 20.0 * H }, 0.0, 0.0]);
            let t = step as f32 * H;
            let geometry = r.geometry.unwrap();
            if rotating {
                motion(r.owner_body.unwrap(), Vec2::new(2.0 - H, 4.0), -Vec2::X, 0.0, 0.0);
                near(r.connected_body.unwrap().pose.angle_rad, FRAC_PI_2 + H, 2e-4);
                near(geometry.axis.perp().dot(geometry.anchor_a - geometry.anchor_b), H * H.cos() - H.sin(), 2e-4);
            } else {
                motion(r.owner_body.unwrap(), Vec2::new(2.0, 4.0 + 2.0 * t), Vec2::Y * 2.0, 3.0 * t, 3.0);
                near(geometry.axis.distance(Vec2::Y), 0.0, 2e-4);
                near(geometry.axis.perp().dot(geometry.anchor_a - geometry.anchor_b), 0.0, 2e-4);
            }
        }
    }
}

#[test]
fn wheel_joint_wj2_02_static_sag() {
    let (mut app, a, b) = fixture(H, -Vec2::Y * 10.0, Vec2::ZERO, BodyKind::Fixed);
    app.world.entity_mut(a).insert(WheelJoint2D { frequency_hz: 8.0 / TAU, damping_ratio: 1.0, ..joint(b) });
    for step in 1..=320 {
        app.tick_fixed_once();
        if step >= 256 {
            let r = report(&app, a, step, H, [0.0, 0.3125, 0.0]);
            motion(r.owner_body.unwrap(), -Vec2::Y * 0.15625, Vec2::ZERO, 0.0, 0.0);
        }
    }
}

#[test]
fn wheel_joint_wj2_03_damping_tracks_implicit_euler() {
    let mut energy = [0.0; 2];
    for (i, damping) in [0.0, 1.0].into_iter().enumerate() {
        let (mut app, a, b) = fixture(H, Vec2::ZERO, Vec2::Y * 0.5, BodyKind::Fixed);
        app.world.entity_mut(a).insert(WheelJoint2D { frequency_hz: 8.0 / TAU, damping_ratio: damping, ..joint(b) });
        let mut previous = 0.0;
        for step in 1..=64 {
            app.tick_fixed_once();
            let j = step as f32;
            let (x, velocity) = if damping == 1.0 {
                let q = 8.0f32 / 9.0;
                (0.5 * q.powf(j) * (1.0 + j / 9.0), -32.0 * j * H * q.powf(j + 1.0))
            } else {
                let rho = (1.0 + (8.0 * H).powi(2)).sqrt().recip();
                let phi = (8.0 * H).atan();
                (0.5 * rho.powf(j) * (j * phi).cos(), -4.0 * rho.powf(j) * (j * phi).sin())
            };
            let sample = report(&app, a, step, H, [0.0, 2.0 * (velocity - previous), 0.0]).owner_body.unwrap();
            motion(sample, Vec2::Y * x, Vec2::Y * velocity, 0.0, 0.0);
            if step == 32 { energy[i] = sample.linear_velocity.y.powi(2) + 64.0 * sample.pose.position.y.powi(2); }
            previous = velocity;
        }
    }
    assert!(energy[1] < 0.05 * energy[0]);
}

#[test]
fn wheel_joint_wj2_04_motor_direction_reaction_and_brake() {
    for (speed, initial, kind) in [(90.0f32, 0.0, BodyKind::Fixed), (-90.0, 0.0, BodyKind::Fixed),
        (90.0, 0.0, BodyKind::Dynamic), (0.0, 2.0, BodyKind::Fixed)] {
        let (mut app, a, b) = fixture(H, Vec2::ZERO, Vec2::ZERO, kind);
        app.world.get_mut::<RigidBody2D>(a).unwrap().angular_velocity = initial;
        app.world.entity_mut(a).insert(WheelJoint2D { motor_enabled: true, target_speed_deg_per_sec: speed, max_motor_torque: 256.0, ..joint(b) });
        let wa = speed.to_radians() / if kind == BodyKind::Dynamic { 2.0 } else { 1.0 };
        let wb = if kind == BodyKind::Dynamic { -wa } else { 0.0 };
        for step in 1..=8 {
            app.tick_fixed_once();
            let r = report(&app, a, step, H, [0.0, 0.0, if step == 1 { wa - initial } else { 0.0 }]);
            motion(r.owner_body.unwrap(), Vec2::ZERO, Vec2::ZERO, wa * H * step as f32, wa);
            motion(r.connected_body.unwrap(), Vec2::ZERO, Vec2::ZERO, wb * H * step as f32, wb);
        }
    }
}

#[test]
fn wheel_joint_wj2_05_motor_cap_per_fixed_step() {
    for (dt, sign, enabled, torque) in [(H, 1.0, true, 64.0), (H, -1.0, true, 64.0), (H * 0.5, 1.0, true, 64.0),
        (H * 0.5, -1.0, true, 64.0), (H, 1.0, true, 0.0), (H, 1.0, false, 64.0)] {
        let (mut app, a, b) = fixture(dt, Vec2::ZERO, Vec2::ZERO, BodyKind::Fixed);
        app.world.entity_mut(a).insert(WheelJoint2D { motor_enabled: enabled, target_speed_deg_per_sec: sign * 720.0, max_motor_torque: torque, ..joint(b) });
        for step in 1..=4 {
            app.tick_fixed_once();
            let j = step as f32;
            let cap = if enabled { torque } else { 0.0 } * dt;
            let r = report(&app, a, step, dt, [0.0, 0.0, sign * cap]);
            assert!(r.impulses[2].abs() <= cap + 2e-3);
            motion(r.owner_body.unwrap(), Vec2::ZERO, Vec2::ZERO, sign * cap * dt * j * (j + 1.0) / 2.0, sign * cap * j);
        }
    }
}

#[test]
fn wheel_joint_wj2_06_binding_loss_recovery_and_filter() {
    for destroyed in [false, true] {
        let (mut app, a, mut b) = fixture(H, Vec2::X * 10.0, Vec2::ZERO, BodyKind::Fixed);
        app.world.entity_mut(a).insert(WheelJoint2D { motor_enabled: true, target_speed_deg_per_sec: 360.0, max_motor_torque: 64.0, ..joint(b) });
        for step in 1..=2 {
            app.tick_fixed_once();
            let r = report(&app, a, step, H, [20.0 * H, 0.0, 1.0]);
            motion(r.owner_body.unwrap(), Vec2::ZERO, Vec2::ZERO, if step == 1 { H } else { 3.0 * H }, step as f32);
        }
        let expected = if destroyed {
            assert!(app.world.despawn(b));
            body(&mut app, 99, Vec2::ZERO, 0.0, BodyKind::Fixed);
            RuntimeBodyBinding::Missing(B_ID)
        } else {
            app.world.entity_mut(b).remove::<RigidBody2D>();
            bind(b)
        };
        let issue = if destroyed { RelativeJointBindingIssue2D::MissingTarget } else { RelativeJointBindingIssue2D::TargetNoRigidBody };
        for step in 3..=4 {
            app.tick_fixed_once();
            let r = report(&app, a, step, H, [0.0; 3]);
            assert_eq!(r.status, WheelJointStatus2D::Invalid(issue));
            assert_eq!(r.diagnostic_count, 1);
            assert_eq!(r.settings.connected_body, expected);
            assert_eq!(app.world.resource::<PhysicsWorld2D>().active_wheel_joint_count(), 0);
            motion(r.owner_body.unwrap(), Vec2::X * if step == 3 { 10.0 * H * H } else { 30.0 * H * H },
                Vec2::X * (10.0 * H * (step - 2) as f32), (2.0 * step as f32 - 1.0) * H, 2.0);
        }
        if destroyed { b = body(&mut app, B_ID, Vec2::ZERO, 0.0, BodyKind::Fixed); }
        else { app.world.entity_mut(b).insert(rigid(BodyKind::Fixed)); }
        let sample = report(&app, a, 4, H, [0.0; 3]).owner_body.unwrap();
        app.world.entity_mut(a).insert(LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(sample.pose.angle_rad), Vec3::ONE));
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        physics.set_body_velocity(a, Vec2::ZERO);
        app.tick_fixed_once();
        let r = report(&app, a, 5, H, [20.0 * H, 0.0, 1.0]);
        assert_eq!(r.status, WheelJointStatus2D::Active { entity: b, stable_id: B_ID });
        motion(r.owner_body.unwrap(), Vec2::ZERO, Vec2::ZERO, 10.0 * H, 3.0);
    }
    let (mut app, a, b) = fixture(H, Vec2::ZERO, Vec2::X, BodyKind::Fixed);
    for entity in [a, b] { app.world.get_mut::<Collider2D>(entity).unwrap().collision_mask = u32::MAX; }
    app.world.entity_mut(a).insert(WheelJoint2D { suspension_axis_deg: 0.0, ..joint(b) });
    for _ in 0..2 {
        app.tick_fixed_once();
        assert!(!app.world.resource::<PhysicsWorld2D>().has_active_collision_pair(a, b));
    }
    app.world.get_mut::<WheelJoint2D>(a).unwrap().enabled = false;
    app.tick_fixed_once();
    assert!(app.world.resource::<PhysicsWorld2D>().has_active_collision_pair(a, b));
}

#[test]
fn wheel_joint_wj2_06_solve_failure_drops_only_its_filter() {
    let (mut app, a, b) = fixture(H, Vec2::ZERO, Vec2::X, BodyKind::Fixed);
    for entity in [a, b] { app.world.get_mut::<Collider2D>(entity).unwrap().collision_mask = u32::MAX; }
    let invalid = WheelJoint2D { local_anchor_a: [0.0, -f32::MAX], suspension_axis_deg: 0.0,
        motor_enabled: true, target_speed_deg_per_sec: 90.0, ..joint(b) };
    app.world.entity_mut(a).insert((invalid, crate::RelativeJoint2D {
        connected_body: RelativeBodyBinding2D::Entity { entity: b, stable_id: B_ID }, max_force: 0.0, max_torque: 0.0, ..Default::default()
    }));
    app.tick_fixed_once();
    let r = report(&app, a, 1, H, [0.0; 3]);
    assert_eq!(r.status, WheelJointStatus2D::SolveUnavailable);
    assert_eq!(r.diagnostic_count, 1);
    near(r.owner_body.unwrap().angular_velocity, 0.0, 2e-3);
    assert!(!app.world.resource::<PhysicsWorld2D>().has_active_collision_pair(a, b));
    app.world.entity_mut(a).remove::<crate::RelativeJoint2D>();
    app.tick_fixed_once();
    let r = report(&app, a, 2, H, [0.0; 3]);
    assert_eq!(r.status, WheelJointStatus2D::SolveUnavailable);
    assert_eq!(r.diagnostic_count, 1);
    assert!(app.world.resource::<PhysicsWorld2D>().has_active_collision_pair(a, b));
}

#[test]
fn wheel_joint_wj2_07_mirrored_anchor_capture() {
    let (mut app, a, b) = fixture(H, Vec2::ZERO, Vec2::ZERO, BodyKind::Fixed);
    app.world.entity_mut(a).insert(LocalTransform::from_trs(Vec3::new(4.0, 5.0, 0.0), Quat::from_rotation_z(std::f32::consts::PI), Vec3::new(-2.0, 3.0, 1.0)));
    app.world.entity_mut(b).insert(LocalTransform::from_trs(Vec3::new(1.0, 2.0, 0.0), Quat::from_rotation_z(FRAC_PI_2), Vec3::new(2.0, 4.0, 1.0)));
    let [fa, fb] = [a, b].map(|entity| wheel_joint_frame_2d(&app.world, entity).unwrap());
    let anchor = capture_wheel_joint_anchor_2d(fa, fb, [1.0; 2]).unwrap();
    near(Vec2::from_array(anchor).distance(Vec2::new(3.0, -0.25)), 0.0, 1e-5);
    let geometry = wheel_joint_geometry_2d(fa, fb, WheelJoint2D { local_anchor_a: [1.0; 2], local_anchor_b: anchor, ..joint(b) }).unwrap();
    near(geometry.anchor_a.distance(Vec2::new(2.0, 8.0)), 0.0, 1e-5);
    near(geometry.anchor_b.distance(geometry.anchor_a), 0.0, 1e-5);
    near(geometry.axis.distance(-Vec2::X), 0.0, 1e-5);
}
