use super::*;
use crate::PhysicsPlugin;
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::SceneActive;

fn setup() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 64.0;
    app
}

fn spawn(world: &mut World, body: RigidBody2D) -> Entity {
    world.spawn((RigidBody2D { gravity_scale: 0.0, angular_damping: 0.0, ..body },
        Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 / 32.0 }, ..Default::default() })).id()
}

fn physics(world: &World) -> &PhysicsWorld2D { world.resource::<PhysicsWorld2D>() }

fn expect(world: &World, entity: Entity, expected: Option<Vec2>) {
    for local in [false, true] {
        assert_eq!(physics(world).body_point_velocity(entity, Vec2::new(2.0, 5.0), local), expected, "entity={entity:?}, local={local}");
    }
}

#[test]
fn point_velocity_matches_numeric_fixtures_in_fresh_worlds() {
    let cases = [
        ("PV2-01", [10.0, -3.0], 0.0, [0.0; 2], [3.0, -4.0], 0.0, &[([12.0, 2.0], [2.0, 5.0], [3.0, -4.0])][..]),
        ("PV2-02", [1.0, 2.0], 0.0, [0.0; 2], [0.0; 2], 2.0, &[([4.0, 1.0], [3.0, -1.0], [2.0, 6.0])]),
        ("PV2-03", [1.0, 2.0], 0.0, [0.0; 2], [-1.0, 4.0], -3.0, &[([-1.0, 5.0], [-2.0, 3.0], [8.0, 10.0])]),
        ("PV2-04", [10.0, 20.0], 0.0, [2.0, -1.0], [1.0, -3.0], 2.0, &[
            ([10.0, 20.0], [0.0, 0.0], [-1.0, -7.0]),
            ([12.0, 19.0], [2.0, -1.0], [1.0, -3.0]),
            ([15.0, 23.0], [5.0, 3.0], [-7.0, 3.0]),
        ]),
        ("PV2-05", [4.0, -2.0], std::f32::consts::FRAC_PI_2, [1.0, 0.0], [2.0, 5.0], -2.0, &[([1.0, 0.0], [2.0, 3.0], [4.0, 11.0])]),
    ];
    for (case, origin, angle, center, linear_velocity, angular_velocity, points) in cases {
        let mut app = setup();
        let entity = spawn(&mut app.world, RigidBody2D { linear_velocity, angular_velocity, can_sleep: false, ..Default::default() });
        *app.world.get_mut::<LocalTransform>(entity).unwrap() =
            LocalTransform::from_trs(Vec2::from_array(origin).extend(0.0), Quat::from_rotation_z(angle), Vec3::ONE);
        let mut collider = app.world.get_mut::<Collider2D>(entity).unwrap();
        collider.offset = center;
        collider.density = 1.0;
        sync_bodies_and_colliders_2d(&mut app.world);
        for &(world, local, expected) in points {
            for (point, local) in [(world, false), (local, true)] {
                let actual = physics(&app.world).body_point_velocity(entity, Vec2::from_array(point), local).unwrap();
                let error = (actual - Vec2::from_array(expected)).abs().max_element();
                assert!(error <= 1e-4, "{case} startup: {point:?}, local={local}, expected {expected:?}, actual {actual:?}, error {error}");
            }
        }
    }
}

#[test]
fn point_velocity_binding_follows_publication() {
    let mut app = setup();
    let world = &mut app.world;
    let parent = world.spawn(SceneActive(true)).id();
    let body = RigidBody2D { linear_velocity: [3.0, -4.0], ..Default::default() };
    let entity = spawn(world, body);
    world.entity_mut(entity).insert(ParentEntity(parent));
    expect(world, entity, None);
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, Some(Vec2::new(3.0, -4.0)));
    world.get_mut::<RigidBody2D>(entity).unwrap().enabled = false;
    expect(world, entity, Some(Vec2::new(3.0, -4.0)));
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, None);
    world.entity_mut(entity).insert(body);
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, Some(Vec2::new(3.0, -4.0)));
    world.entity_mut(entity).remove::<RigidBody2D>();
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, None);
    world.entity_mut(entity).insert(body);
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, Some(Vec2::new(3.0, -4.0)));
    world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, None);
    world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, Some(Vec2::new(3.0, -4.0)));
    let replacement = world.despawn_no_free(entity).unwrap();
    world.spawn_at(replacement, RigidBody2D { linear_velocity: [9.0, 1.0], ..body }).unwrap();
    assert_eq!(replacement.index(), entity.index());
    assert_ne!(replacement, entity);
    expect(world, replacement, None);
    sync_bodies_and_colliders_2d(world);
    expect(world, entity, None);
    expect(world, replacement, Some(Vec2::new(9.0, 1.0)));
    reset_physics_2d(world, PhysicsSettings2D::default());
    expect(world, replacement, None);
    sync_bodies_and_colliders_2d(world);
    expect(world, replacement, Some(Vec2::new(9.0, 1.0)));
}

#[test]
fn point_velocity_uses_published_motion_and_reads_without_side_effects() {
    let mut app = setup();
    let moving = RigidBody2D { linear_velocity: [3.0, -4.0], angular_velocity: 2.0, ..Default::default() };
    let fixed = spawn(&mut app.world, RigidBody2D { kind: BodyKind::Fixed, ..moving });
    let frozen = spawn(&mut app.world, moving);
    let sleeping = spawn(&mut app.world, moving);
    let locked = spawn(&mut app.world, RigidBody2D { lock_rotation: true, ..moving });
    let kinematic = spawn(&mut app.world, RigidBody2D { kind: BodyKind::KinematicPosition, linear_velocity: [16.0, -8.0], angular_velocity: 0.0, ..moving });
    for (index, entity) in [fixed, frozen, sleeping, locked, kinematic].into_iter().enumerate() {
        app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = index as f32 * 10.0;
    }
    sync_bodies_and_colliders_2d(&mut app.world);
    {
        let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
        physics.set_body_frozen(frozen, true);
        let handle = physics.body_handle(sleeping).unwrap();
        physics.rigid_body_set[handle].sleep();
    }
    sync_bodies_and_colliders_2d(&mut app.world);
    for entity in [fixed, frozen, sleeping, kinematic] { expect(&app.world, entity, Some(Vec2::ZERO)); }
    app.world.resource_mut::<PhysicsEvents2D>().triggers.push(crate::TriggerEvent2D { kind: crate::PhysicsEventKind::Enter, sensor: fixed, other: sleeping });
    let before = physics(&app.world);
    let steps = before.fixed_steps;
    let pose = *before.rigid_body_set[before.body_handle(sleeping).unwrap()].position();
    let events = app.world.resource::<PhysicsEvents2D>();
    let event_counts = (events.collisions.len(), events.triggers.len());
    let triggers = events.triggers.clone();
    for _ in 0..3 { expect(&app.world, sleeping, Some(Vec2::ZERO)); }
    let after = physics(&app.world);
    assert_eq!(after.fixed_steps, steps);
    assert_eq!(*after.rigid_body_set[after.body_handle(sleeping).unwrap()].position(), pose);
    assert_eq!(after.body_is_sleeping(sleeping), Some(true));
    let events = app.world.resource::<PhysicsEvents2D>();
    assert_eq!((events.collisions.len(), events.triggers.len()), event_counts);
    assert_eq!(events.triggers, triggers);
    expect(&app.world, locked, Some(Vec2::new(3.0, -4.0)));
    app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(locked, Vec2::new(7.0, 2.0));
    expect(&app.world, locked, Some(Vec2::new(3.0, -4.0)));
    app.tick_fixed_once();
    expect(&app.world, locked, Some(Vec2::new(7.0, 2.0)));
    expect(&app.world, kinematic, Some(Vec2::new(16.0, -8.0)));
    sync_bodies_and_colliders_2d(&mut app.world);
    expect(&app.world, kinematic, Some(Vec2::new(16.0, -8.0)));
}

#[test]
fn point_velocity_ignores_interpolated_display_pose() {
    let mut app = setup();
    let entity = spawn(&mut app.world, RigidBody2D { linear_velocity: [2.0, 5.0], angular_velocity: -2.0, can_sleep: false, ..Default::default() });
    app.world.get_mut::<Collider2D>(entity).unwrap().offset = [1.0, 0.0];
    *app.world.get_mut::<LocalTransform>(entity).unwrap() =
        LocalTransform::from_trs(Vec3::new(4.0, -2.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = &mut *app.world.resource_mut::<PhysicsWorld2D>();
    let previous = RigidBodyBuilder::dynamic().pose(Pose::new(Vec2::new(-8.0, 9.0), 0.0)).build();
    let binding = physics.entity_to_body.get_mut(&entity).unwrap();
    binding.display = BodyDisplayHistory::default();
    binding.display.record(&previous, false, &mut physics.display_revision);
    binding.display.record(&physics.rigid_body_set[binding.handle], true, &mut physics.display_revision);
    let display = physics.display_sample(entity).unwrap();
    for alpha in [0.25, 0.75] {
        assert_ne!(display.previous.interpolate(display.current, alpha), display.current);
        for (point, local) in [(Vec2::new(1.0, 0.0), false), (Vec2::new(2.0, 3.0), true)] {
            let actual = physics.body_point_velocity(entity, point, local).unwrap();
            assert!((actual - Vec2::new(4.0, 11.0)).abs().max_element() <= 1e-4, "{actual:?}");
        }
    }
    assert_eq!(physics.body_point_velocity(entity, Vec2::splat(f32::MAX), false), None);
}
