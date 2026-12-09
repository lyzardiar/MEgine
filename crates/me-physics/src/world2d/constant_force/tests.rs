use super::*;
use crate::{AreaDirectionalForce2D, BodyKind, Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, RigidBody2D,
    set_physics_settings_2d, sync_bodies_and_colliders_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity};

const H: f32 = 1.0 / 64.0;
const FORCE: ConstantForce2D = ConstantForce2D { enabled: true, world_force: [384.0, 0.0], local_force: [0.0; 2], torque: 256.0 };

fn setup(body: RigidBody2D, force: ConstantForce2D, density: f32, offset: [f32; 2]) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.world.resource_mut::<Time>().fixed_dt = H;
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let entity = app.world.spawn((force, RigidBody2D { angular_damping: 0.0, ..body }, Collider2D {
        shape: ColliderShape2D::Cuboid { half_extents: [1.0; 2] }, density, offset, ..Default::default()
    })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    (app, entity)
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource::<PhysicsWorld2D>() }

fn body(app: &App, entity: Entity) -> &RigidBody {
    let physics = physics(app);
    &physics.rigid_body_set[physics.body_handle(entity).unwrap()]
}

fn near(actual: f32, expected: f64) {
    assert!((f64::from(actual) - expected).abs() <= 2e-5, "actual {actual}, expected {expected}");
}

#[test]
fn constant_force_cf2_02_adds_world_and_parent_rotated_local_force() {
    let force = ConstantForce2D { world_force: [384.0, 0.0], local_force: [-192.0, 384.0], ..Default::default() };
    let (mut app, entity) = setup(RigidBody2D::default(), force, 1.5, [0.0; 2]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE)).id();
    app.world.entity_mut(entity).insert(ParentEntity(parent));
    for step in 1..=4 {
        app.tick_fixed_once();
        let body = body(&app, entity);
        near(body.rotation().angle(), std::f64::consts::FRAC_PI_2);
        near(body.linvel().x, 0.0);
        near(body.linvel().y, -0.5 * f64::from(step));
        near(body.translation().y, -f64::from(H) * 0.25 * f64::from(step * (step + 1)));
    }
}

#[test]
fn constant_force_cf2_03_samples_local_axis_at_each_fixed_step() {
    let force = ConstantForce2D { local_force: [384.0, 0.0], torque: -256.0, ..Default::default() };
    let (mut app, entity) = setup(RigidBody2D::default(), force, 1.5, [0.0; 2]);
    app.tick(0.0);
    assert_eq!(physics(&app).fixed_steps, 0);
    let mut angle: f64 = 0.0;
    let (mut x, mut y, mut vx, mut vy) = (0.0, 0.0, 0.0, 0.0);
    for step in 1..=4 {
        vx += angle.cos();
        vy += angle.sin();
        x += f64::from(H) * vx;
        y += f64::from(H) * vy;
        angle -= f64::from(H) * f64::from(step);
        app.tick_fixed_once();
        let body = body(&app, entity);
        near(body.translation().x, x);
        near(body.translation().y, y);
        near(body.linvel().x, vx);
        near(body.linvel().y, vy);
        near(body.rotation().angle(), angle);
        near(body.angvel(), -f64::from(step));
    }
    let (mut batched, batched_entity) = setup(RigidBody2D::default(), force, 1.5, [0.0; 2]);
    for delta in [0.0, 2.0 * H, 0.0, 2.0 * H] { batched.tick(delta); }
    assert_eq!(physics(&batched).fixed_steps, 4);
    assert_eq!(body(&batched, batched_entity).position(), body(&app, entity).position());
}

#[test]
fn constant_force_cf2_03_center_of_mass_and_positive_torque() {
    let torque = ConstantForce2D { torque: 256.0, ..Default::default() };
    let (mut app, entity) = setup(RigidBody2D::default(), torque, 1.5, [0.5, 0.25]);
    let center = body(&app, entity).mass_properties().world_com;
    app.tick_fixed_once();
    let sample = body(&app, entity);
    near(sample.rotation().angle(), f64::from(H));
    near(sample.angvel(), 1.0);
    assert!((sample.mass_properties().world_com - center).length() <= 2e-5);
    app.world.entity_mut(entity).insert(ConstantForce2D { torque: 0.0, ..FORCE });
    app.world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(entity, Vec2::ZERO, 0.0, false);
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 1.0);
    near(body(&app, entity).angvel(), 0.0);
}

#[test]
fn constant_force_cf2_04_and_06_body_qualification_and_lifecycle() {
    for kind in [BodyKind::Fixed, BodyKind::KinematicPosition] {
        let (mut app, entity) = setup(RigidBody2D { kind, linear_velocity: [2.0, 0.0], ..Default::default() }, FORCE, 1.5, [0.0; 2]);
        for _ in 0..2 { app.tick_fixed_once(); }
        near(body(&app, entity).translation().x, if kind == BodyKind::Fixed { 0.0 } else { f64::from(4.0 * H) });
        near(body(&app, entity).angvel(), 0.0);
    }
    let (mut app, entity) = setup(RigidBody2D::default(), FORCE, 1.5, [0.0; 2]);
    app.tick_fixed_once();
    app.world.get_mut::<ConstantForce2D>(entity).unwrap().enabled = false;
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 1.0);
    near(body(&app, entity).angvel(), 1.0);
    app.world.entity_mut(entity).remove::<ConstantForce2D>();
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 1.0);
    app.world.entity_mut(entity).insert(FORCE);
    app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(entity, true);
    assert!(physics(&app).body_is_frozen(entity));
    app.tick_fixed_once();
    assert_eq!(body(&app, entity).linvel(), Vec2::ZERO);
    app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(entity, false);
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 2.0);
    near(body(&app, entity).angvel(), 2.0);
    app.world.get_mut::<RigidBody2D>(entity).unwrap().enabled = false;
    app.tick_fixed_once();
    assert!(physics(&app).body_handle(entity).is_none());
    app.world.get_mut::<RigidBody2D>(entity).unwrap().enabled = true;
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 1.0);
    app.world.entity_mut(entity).remove::<RigidBody2D>();
    app.tick_fixed_once();
    assert!(physics(&app).body_handle(entity).is_none());
    assert_eq!(app.world.get::<ConstantForce2D>(entity), Some(&FORCE));
}

#[test]
fn constant_force_cf2_05_only_effective_impulses_wake() {
    let cancellation = ConstantForce2D { world_force: [384.0, 0.0], local_force: [-384.0, 0.0], torque: 256.0, ..Default::default() };
    let (mut app, entity) = setup(RigidBody2D { lock_rotation: true, ..Default::default() }, cancellation, 1.5, [0.0; 2]);
    assert!(app.world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(entity, Vec2::ZERO, 0.0, true));
    app.tick_fixed_once();
    assert_eq!(physics(&app).body_is_sleeping(entity), Some(true));
    app.world.entity_mut(entity).insert(FORCE);
    app.tick_fixed_once();
    assert_eq!(physics(&app).body_is_sleeping(entity), Some(false));
    near(body(&app, entity).linvel().x, 1.0);
    near(body(&app, entity).angvel(), 0.0);
}

#[test]
fn constant_force_cf2_07_rejects_overflow_one_channel_at_a_time() {
    let force = ConstantForce2D { world_force: [f32::MAX, 0.0], local_force: [f32::MAX, 0.0], torque: 0.125, ..Default::default() };
    let (mut app, entity) = setup(RigidBody2D::default(), force, 1.0 / 2048.0, [0.0; 2]);
    app.tick_fixed_once();
    assert_eq!(body(&app, entity).linvel(), Vec2::ZERO);
    near(body(&app, entity).angvel(), 1.5);
    near(body(&app, entity).rotation().angle(), 3.0 / 128.0);
    let diagnostic = (entity, Diagnostic::ConstantForceLinearOverflow);
    assert!(physics(&app).diagnostics.contains(&diagnostic));
    app.tick_fixed_once();
    assert_eq!(physics(&app).diagnostics.len(), 1);
    let invalid = ConstantForce2D { world_force: [f32::NAN, -0.0], local_force: [0.0, f32::INFINITY], torque: f32::NEG_INFINITY, ..Default::default() };
    app.world.entity_mut(entity).insert(invalid);
    app.tick_fixed_once();
    assert!(!physics(&app).diagnostics.contains(&diagnostic));
    assert!(!app.world.get::<ConstantForce2D>(entity).unwrap().is_normalized());
    assert_eq!(invalid.normalized(), ConstantForce2D::default());
}

#[test]
fn constant_force_cf2_08_adds_to_region_and_script_velocity() {
    let (mut app, entity) = setup(RigidBody2D::default(), ConstantForce2D { torque: 0.0, ..FORCE }, 1.5, [0.0; 2]);
    app.world.spawn((Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [3.0; 2] }, is_sensor: true, ..Default::default() },
        AreaDirectionalForce2D { force_newtons: 192.0, ..Default::default() }));
    app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(entity, Vec2::new(2.0, 0.0));
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 3.5);
    app.tick_fixed_once();
    near(body(&app, entity).linvel().x, 5.0);
    near(body(&app, entity).translation().x, 8.5 * f64::from(H));
}
