use super::{geometry::ImmersionGeometry, *};
use crate::{BodyKind, Collider2D, ColliderShape2D, PhysicsEvents2D, PhysicsPlugin, PhysicsSettings2D, RigidBody2D, SceneLayer,
    buoyancy_surface_2d, set_physics_settings_2d, sync_bodies_and_colliders_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};

const DT: f32 = 0.1;
const LIQUID: BuoyancyEffector2D = BuoyancyEffector2D { enabled: true, surface_offset: 0.0, density: 2.0, linear_drag: 4.0, angular_drag: 8.0, affected_layers: u32::MAX };
const BOX: ColliderShape2D = ColliderShape2D::Cuboid { half_extents: [1.0; 2] };
const BALL: ColliderShape2D = ColliderShape2D::Ball { radius: 1.0 };

fn app(gravity: f32) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.world.resource_mut::<Time>().fixed_dt = DT;
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0, gravity] });
    app.world.resource_mut::<PhysicsWorld2D>().set_buoyancy_step_capture(true);
    app
}

fn actor_config() -> RigidBody2D {
    RigidBody2D { linear_velocity: [3.0, -2.0], angular_velocity: 2.0, angular_damping: 0.0, ..Default::default() }
}

fn local(y: f32, angle: f32) -> LocalTransform {
    LocalTransform::from_trs(Vec3::new(0.0, y, 0.0), Quat::from_rotation_z(angle), Vec3::ONE)
}

fn fixture(shape: ColliderShape2D, y: f32, angle: f32) -> (App, Entity, Entity) {
    let mut app = app(-10.0);
    let liquid = app.world.spawn((LIQUID, SceneRecordId(41))).id();
    let actor = app.world.spawn((local(y, angle), actor_config(), Collider2D { shape, ..Default::default() }, SceneRecordId(42))).id();
    (app, liquid, actor)
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource::<PhysicsWorld2D>() }
fn report(app: &App) -> &BuoyancyStepReport2D { physics(app).buoyancy_step_report().unwrap() }

#[track_caller]
fn near(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "actual {actual}, expected {expected}, tolerance {tolerance}");
}

#[track_caller]
fn velocity(sample: &BuoyancyBodySample2D, x: f64, y: f64, angular: f64) {
    near(f64::from(sample.linear_after[0]), x, 1e-4);
    near(f64::from(sample.linear_after[1]), y, 1e-4);
    near(f64::from(sample.angular_after), angular, 1e-4);
}

#[test]
fn buoyancy_effector_be2_01_02_06_analytic_fixed_step() {
    let pi = std::f64::consts::PI;
    let cases = [
        (BALL, 0.0, 0.0, pi, pi / 2.0, -4.0 / (3.0 * pi), 0.5, 10.0 * pi, [2.5, -5.0 / 3.0, 10.0 / 7.0]),
        (BOX, -1.0, 0.0, 4.0, 4.0, -1.0, 1.0, 80.0, [15.0 / 7.0, -3.0 / 7.0, 10.0 / 9.0]),
        (BOX, 0.0, std::f32::consts::FRAC_PI_4, 4.0, 2.0, -2.0_f64.sqrt() / 3.0, 0.5, 40.0, [2.5, -5.0 / 3.0, 10.0 / 7.0]),
    ];
    for (shape, y, angle, total, area, centroid_y, fraction, force, expected) in cases {
        let (mut app, liquid, actor) = fixture(shape, y, angle);
        app.tick_fixed_once();
        let report = report(&app);
        assert_eq!(report.step, 1);
        let [sample] = report.immersions.as_slice() else { panic!("expected one immersion") };
        assert_eq!((sample.liquid, sample.body, sample.liquid_id, sample.body_id, sample.shape_count), (liquid, actor, Some(41), Some(42), 1));
        near(sample.total_area, total, 1e-5);
        near(sample.submerged_area, area, 1e-5);
        let [x, y] = sample.centroid.unwrap();
        near(x, 0.0, 1e-5);
        near(y, centroid_y, 1e-5);
        near(sample.fraction, fraction, 1e-5);
        near(sample.force_y, force, 2e-4);
        near(sample.torque, 0.0, 2e-4);
        velocity(&report.bodies[0], expected[0], expected[1], expected[2]);
    }

    for (scale, gravity, force, expected_y) in [(0.0, -10.0, 10.0 * pi, -2.0 / 3.0), (1.0, 0.0, 0.0, -5.0 / 3.0), (1.0, 10.0, 0.0, -2.0 / 3.0)] {
        let (mut app, _, actor) = fixture(BALL, 0.0, 0.0);
        app.world.get_mut::<RigidBody2D>(actor).unwrap().gravity_scale = scale;
        set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0, gravity] });
        app.tick_fixed_once();
        near(report(&app).immersions[0].force_y, force, 2e-4);
        velocity(&report(&app).bodies[0], 2.5, expected_y, 10.0 / 7.0);
    }
}

#[test]
fn buoyancy_effector_be2_03_tangency_dry_and_sleep() {
    for (shape, y) in [(BALL, 2.0), (BALL, 1.0), (BOX, 1.0)] {
        let (mut app, _, actor) = fixture(shape, y, 0.0);
        app.tick_fixed_once();
        let sample = &report(&app).immersions[0];
        assert_eq!((sample.submerged_area, sample.centroid, sample.fraction), (0.0, None, 0.0));
        let body = &report(&app).bodies[0];
        assert_eq!((body.linear_impulse, body.angular_impulse), ([0.0; 2], 0.0));
        velocity(body, 3.0, -3.0, 2.0);

        *app.world.get_mut::<LocalTransform>(actor).unwrap() = local(y, 0.0);
        app.world.get_mut::<RigidBody2D>(actor).unwrap().gravity_scale = 0.0;
        sync_bodies_and_colliders_2d(&mut app.world);
        app.world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(actor, Vec2::ZERO, 0.0, true);
        app.tick_fixed_once();
        assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    }

    let circle = ImmersionShape { center: DVec2::ZERO, geometry: ImmersionGeometry::Circle(1.0) };
    assert_eq!(circle.sample(-1.0 + 1e-9).centroid, None);
    let angle = std::f64::consts::FRAC_PI_4;
    let rotated = ImmersionShape { center: DVec2::ZERO, geometry: ImmersionGeometry::Box { half_axes: DVec2::ONE, angle } };
    let (sin, cos) = angle.sin_cos();
    assert_eq!(rotated.sample(-sin - cos).centroid, None);
}

fn dual_fixture(offsets: [[f32; 2]; 2], reverse: bool, locked: bool) -> App {
    let mut app = app(-10.0);
    app.world.spawn(LIQUID);
    let body = app.world.spawn(RigidBody2D { lock_rotation: locked, angular_velocity: if locked { 0.0 } else { 2.0 }, ..actor_config() }).id();
    let owners = [app.world.spawn(HierarchyOrder(0)).id(), app.world.spawn(HierarchyOrder(1)).id()];
    sync_bodies_and_colliders_2d(&mut app.world);
    app.world.resource_scope(|_, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
        let physics = &mut *physics;
        let parent = physics.body_handle(body).unwrap();
        for index in if reverse { [1, 0] } else { [0, 1] } {
            let collider = ColliderBuilder::cuboid(1.0, 1.0).translation(Vec2::from_array(offsets[index])).build();
            let handle = physics.collider_set.insert_with_parent(collider, parent, &mut physics.rigid_body_set);
            physics.collider_to_entity.insert(handle, super::super::ColliderOwner { entity: owners[index], group: 1, is_sensor: false, slot: ColliderSlot::Single, particle_enabled: true, sensor_generation: 0 });
        }
    });
    app
}

#[test]
fn buoyancy_effector_be2_04_multishape_torque_and_stacked_sources() {
    for (offsets, depth, center, fraction, torque, expected) in [
        ([[-2.0, 0.0], [2.0, -2.0]], 6.0, [2.0 / 3.0, -1.5], 0.75, 80.0, [30.0 / 13.0, -27.0 / 26.0, 97.0 / 68.0]),
        ([[-2.0, 0.0], [2.0, 2.0]], 2.0, [-2.0, -0.5], 0.25, -80.0, [30.0 / 11.0, -51.0 / 22.0, 76.0 / 51.0]),
        ([[0.0, -2.0], [0.0, -2.0]], 8.0, [0.0, -2.0], 1.0, 0.0, [15.0 / 7.0, -3.0 / 7.0, 10.0 / 9.0]),
    ] {
        for reverse in [false, true] {
            let mut app = dual_fixture(offsets, reverse, false);
            app.tick_fixed_once();
            let [sample] = report(&app).immersions.as_slice() else { panic!("expected one immersion") };
            assert_eq!(sample.shape_count, 2);
            near(sample.total_area, 8.0, 1e-5);
            near(sample.submerged_area, depth, 1e-5);
            near(sample.fraction, fraction, 1e-5);
            near(sample.torque, torque, 2e-4);
            let centroid = sample.centroid.unwrap();
            near(centroid[0], center[0], 1e-5);
            near(centroid[1], center[1], 1e-5);
            let body = &report(&app).bodies[0];
            near(body.mass, 8.0, 2e-5);
            if depth == 6.0 {
                near(body.inertia, 136.0 / 3.0, 2e-5);
                assert_eq!(body.center, [0.0, -1.0]);
            }
            velocity(body, expected[0], expected[1], expected[2]);
        }
    }

    let mut app = dual_fixture([[-2.0, 0.0], [2.0, -2.0]], false, true);
    app.tick_fixed_once();
    let body = &report(&app).bodies[0];
    assert_eq!(body.angular_impulse, 0.0);
    velocity(body, 30.0 / 13.0, -27.0 / 26.0, 0.0);

    let (mut app, _, _) = fixture(BALL, 0.0, 0.0);
    app.world.spawn(LIQUID);
    app.tick_fixed_once();
    assert_eq!(report(&app).immersions.len(), 2);
    velocity(&report(&app).bodies[0], 15.0 / 7.0, -3.0 / 7.0, 10.0 / 9.0);
}

#[test]
fn buoyancy_effector_be2_05_exclusion_recovery_and_rapier_events() {
    for variant in 0..7 {
        let (mut app, liquid, actor) = fixture(BALL, 0.0, 0.0);
        match variant {
            0 => app.world.get_mut::<BuoyancyEffector2D>(liquid).unwrap().enabled = false,
            1 => { app.world.entity_mut(liquid).remove::<BuoyancyEffector2D>(); }
            2 => {
                let parent = app.world.spawn(SceneActive(false)).id();
                app.world.entity_mut(liquid).insert(ParentEntity(parent));
            }
            3 => app.world.get_mut::<BuoyancyEffector2D>(liquid).unwrap().affected_layers = 1 << 2,
            4 => app.world.get_mut::<Collider2D>(actor).unwrap().is_sensor = true,
            5 => app.world.get_mut::<Collider2D>(actor).unwrap().enabled = false,
            6 => app.world.get_mut::<RigidBody2D>(actor).unwrap().enabled = false,
            _ => unreachable!(),
        }
        app.tick_fixed_once();
        assert!(report(&app).immersions.is_empty(), "exclusion {variant}");
        if variant < 4 { velocity(&report(&app).bodies[0], 3.0, -3.0, 2.0); }
        assert!(report(&app).bodies.iter().all(|sample| sample.linear_impulse == [0.0; 2] && sample.angular_impulse == 0.0));

        app.world.entity_mut(liquid).remove::<ParentEntity>().insert(LIQUID);
        app.world.entity_mut(actor).insert((local(0.0, 0.0), actor_config(), Collider2D { shape: BALL, ..Default::default() }));
        sync_bodies_and_colliders_2d(&mut app.world);
        assert!(app.world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(actor, Vec2::new(3.0, -2.0), 2.0, false));
        app.tick_fixed_once();
        assert_eq!(report(&app).immersions.len(), 1);
        velocity(&report(&app).bodies[0], 2.5, -5.0 / 3.0, 10.0 / 7.0);
    }

    for (enabled, sensor, mask, liquid_layer, ignored, triggers, collisions) in [
        (true, true, u32::MAX, 0, false, 1, 0),
        (false, true, u32::MAX, 0, false, 1, 0),
        (true, true, 0, 0, false, 0, 0),
        (true, true, u32::MAX, 31, false, 1, 0),
        (true, true, u32::MAX, 0, true, 0, 0),
        (true, false, u32::MAX, 0, false, 0, 1),
        (false, false, u32::MAX, 0, false, 0, 1),
    ] {
        let (mut app, liquid, actor) = fixture(BALL, 0.0, 0.0);
        app.world.entity_mut(liquid).insert((BuoyancyEffector2D { enabled, affected_layers: 1 << 2, ..LIQUID }, SceneLayer(liquid_layer),
            Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [10.0, 0.2] }, offset: [0.0, -1.0], is_sensor: sensor, ..Default::default() }));
        app.world.entity_mut(actor).insert(SceneLayer(2));
        app.world.get_mut::<Collider2D>(actor).unwrap().collision_mask = mask;
        sync_bodies_and_colliders_2d(&mut app.world);
        if ignored {
            let physics = physics(&app);
            let a = physics.get_collider_ref_2d(&app.world, liquid).unwrap();
            let b = physics.get_collider_ref_2d(&app.world, actor).unwrap();
            assert!(physics.ignore_collision_2d(&app.world, a, b, true));
        }
        app.tick_fixed_once();
        let events = app.world.resource::<PhysicsEvents2D>();
        assert_eq!((events.triggers.len(), events.collisions.len()), (triggers, collisions));
        if let [trigger] = events.triggers.as_slice() { assert_eq!((trigger.sensor, trigger.other, trigger.kind), (liquid, actor, crate::PhysicsEventKind::Enter)); }
        if let [collision] = events.collisions.as_slice() { assert_eq!(collision.kind, crate::PhysicsEventKind::Enter); }
        if enabled && sensor { velocity(&report(&app).bodies[0], 2.5, -5.0 / 3.0, 10.0 / 7.0); }
    }
}

#[test]
fn buoyancy_effector_be2_05_fixed_substeps_and_authoritative_surface() {
    let (mut batched, _, actor) = fixture(BALL, 0.0, 0.0);
    sync_bodies_and_colliders_2d(&mut batched.world);
    assert!(physics(&batched).buoyancy_step_report().is_none());
    assert_eq!(physics(&batched).body_velocity(actor), Some(Vec2::new(3.0, -2.0)));
    batched.tick(2.0 * DT);
    let (mut split, liquid, _) = fixture(BALL, 0.0, 0.0);
    sync_bodies_and_colliders_2d(&mut split.world);
    split.tick_fixed_once();
    assert_eq!(report(&split).step, 1);
    split.tick_fixed_once();
    assert_eq!(report(&split), report(&batched));
    assert_eq!(report(&split).step, 2);
    let split_steps = split.world.resource_mut::<PhysicsWorld2D>().take_buoyancy_step_reports();
    let batched_steps = batched.world.resource_mut::<PhysicsWorld2D>().take_buoyancy_step_reports();
    assert_eq!(split_steps, batched_steps);
    assert_eq!(split_steps.len(), 2);
    split.world.get_mut::<BuoyancyEffector2D>(liquid).unwrap().enabled = false;
    split.tick_fixed_once();
    assert!(report(&split).immersions.is_empty());
    assert_eq!(report(&split).bodies[0].linear_impulse, [0.0; 2]);

    let (mut app, liquid, _) = fixture(BALL, 0.0, 0.0);
    let parent = app.world.spawn((
        LocalTransform::from_trs(Vec3::new(3.0, 4.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 1.0)),
        WorldTransform::IDENTITY,
    )).id();
    let config = BuoyancyEffector2D { surface_offset: -0.5, ..LIQUID };
    app.world.entity_mut(liquid).insert((ParentEntity(parent), LocalTransform::from_translation(Vec3::X), config));
    let surface = buoyancy_surface_2d(&app.world, liquid, config);
    assert_eq!(surface.status, BuoyancyStatus2D::Configured);
    near(f64::from(surface.height.unwrap()), 1.5, 1e-5);
    app.world.entity_mut(parent).insert(SceneActive(false));
    let disabled = BuoyancyEffector2D { enabled: false, ..config };
    let surface = buoyancy_surface_2d(&app.world, liquid, disabled);
    assert_eq!(surface.status, BuoyancyStatus2D::Inactive);
    near(f64::from(surface.height.unwrap()), 1.5, 1e-5);
    app.world.entity_mut(parent).despawn();
    assert_eq!(buoyancy_surface_2d(&app.world, liquid, disabled).status, BuoyancyStatus2D::MissingTransform);

    app.world.entity_mut(liquid).remove::<ParentEntity>().insert(RigidBody2D::default());
    assert_eq!(buoyancy_surface_2d(&app.world, liquid, config).status, BuoyancyStatus2D::InvalidBody);
    app.world.entity_mut(liquid).insert(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() });
    assert_eq!(buoyancy_surface_2d(&app.world, liquid, config).status, BuoyancyStatus2D::Configured);
    app.world.entity_mut(liquid).insert(local(f32::MAX, 0.0));
    let config = BuoyancyEffector2D { surface_offset: f32::MAX, ..config };
    assert_eq!(buoyancy_surface_2d(&app.world, liquid, config).status, BuoyancyStatus2D::InvalidHeight);
}

#[test]
fn buoyancy_effector_overflow_is_atomic_and_damping_does_not_reverse() {
    let loads = Loads { force_y: f64::from(f32::MAX) * 2.0, torque: 0.0, linear_rate: 1.0, angular_rate: 1.0 };
    assert!(loads.impulses(1.0, 1.0, Vec2::ONE, 1.0, Vec2::ONE, 1.0).is_none());
    let locked = loads.impulses(1.0, 1.0, Vec2::ONE, 1.0, Vec2::new(1.0, 0.0), 0.0).unwrap();
    assert_eq!(locked, (Vec2::new(-0.5, 0.0), 0.0));

    let large = Loads { force_y: 0.0, torque: 0.0, linear_rate: f64::from(f32::MAX), angular_rate: f64::from(f32::MAX) };
    let (linear, angular) = large.impulses(f64::from(f32::MAX), 1.0, Vec2::new(1.0, -1.0), 1.0, Vec2::ONE, 1.0).unwrap();
    assert_eq!((linear, angular), (Vec2::new(-1.0, 1.0), -1.0));
    let inverse = 100.00001;
    let (linear, angular) = large.impulses(1.0, 0.01, Vec2::new(1.0, -1.0), 1.0, Vec2::splat(inverse), inverse).unwrap();
    assert!((0.0..=1.0).contains(&(1.0 + linear.x * inverse)));
    assert!((-1.0..=0.0).contains(&(-1.0 + linear.y * inverse)));
    assert!((0.0..=1.0).contains(&(1.0 + angular * inverse)));
}
