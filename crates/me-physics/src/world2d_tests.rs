use crate::*;
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use std::collections::BTreeMap;

#[path = "world2d/display_tests.rs"]
mod display;

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn position(app: &App, entity: Entity) -> Vec3 {
    app.world.get::<LocalTransform>(entity).unwrap().translation_vec()
}

fn tick(app: &mut App) {
    let dt = app.world.resource::<Time>().fixed_dt;
    app.tick(dt);
}

fn events(app: &App) -> &PhysicsEvents2D { app.world.resource() }

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }

fn shift(app: &mut App, entity: Entity, x: f32) {
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = x;
}

#[test]
fn gravity_and_fixed_steps_preserve_local_depth_and_scale_under_parent() {
    let mut app = app([0.0, -9.81]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(5.0, 4.0, 2.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2.0, 3.0, 1.0))).id();
    let child = app.world.spawn((LocalTransform::from_trs(Vec3::new(0.0, 0.0, -0.25), Quat::IDENTITY, Vec3::new(1.25, 0.75, 1.0)),
        ParentEntity(parent), RigidBody2D { lock_rotation: true, ..Default::default() }, Collider2D::default())).id();

    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(Vec2::new(5.0, 4.0), QueryFilter2D::default()), [child]);
    for _ in 0..10 {
        app.tick_edit_only();
    }
    assert_eq!(app.world.resource::<Time>().frame_count, 0);
    assert_eq!(position(&app, child), Vec3::new(0.0, 0.0, -0.25));
    for _ in 0..30 {
        tick(&mut app);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
    }
    let transform = app.world.get::<LocalTransform>(child).unwrap();
    assert!(transform.translation[0] < -0.6);
    assert!(transform.translation[1].abs() < 1e-5);
    assert_eq!(transform.translation[2], -0.25);
    assert_eq!(transform.scale, [1.25, 0.75, 1.0]);
    let p = app.world.get::<WorldTransform>(child).unwrap().translation();
    assert!((p.x - 5.0).abs() < 1e-5 && p.y < 2.8);
    assert_eq!(physics(&app).intersect_point(p.truncate(), QueryFilter2D::default()), [child]);
}

#[test]
fn nested_dynamic_bodies_use_parent_pose_from_the_same_step() {
    let mut app = app([0.0, -9.81]);
    let parent = app.world.spawn((LocalTransform::from_translation(Vec3::new(1.0, 5.0, 2.0)),
        RigidBody2D { lock_rotation: true, ..Default::default() }, Collider2D::default())).id();
    let child = app.world.spawn((LocalTransform::from_translation(Vec3::new(3.0, 0.0, -0.25)), ParentEntity(parent),
        RigidBody2D { lock_rotation: true, ..Default::default() }, Collider2D::default())).id();
    for _ in 0..30 {
        tick(&mut app);
    }
    assert!((position(&app, child) - Vec3::new(3.0, 0.0, -0.25)).length() < 1e-5);
    assert!(position(&app, parent).y < 3.8);
}

#[test]
fn kinematic_velocity_and_external_target_push_dynamic() {
    let mut app = app([0.0, 0.0]);
    let mover = app.world.spawn((RigidBody2D { kind: BodyKind::KinematicPosition, linear_velocity: [2.0, 0.0], lock_rotation: true, ..Default::default() },
        Collider2D { restitution: 0.0, ..Default::default() })).id();
    let target = app.world.spawn((LocalTransform::from_translation(Vec3::new(1.2, 0.0, 4.0)),
        RigidBody2D { lock_rotation: true, ..Default::default() }, Collider2D { restitution: 0.0, ..Default::default() })).id();
    for _ in 0..30 {
        tick(&mut app);
    }
    assert!((position(&app, mover).x - 1.0).abs() < 0.001);
    let initial_target_x = position(&app, target).x;
    assert!(initial_target_x > 1.8 && position(&app, target).z == 4.0);

    for _ in 0..15 {
        let next = position(&app, mover).x + 0.10;
        shift(&mut app, mover, next);
        tick(&mut app);
        assert!((position(&app, mover).x - next).abs() < 1e-5);
    }
    assert!((position(&app, mover).x - 2.5).abs() < 0.001);
    assert!(position(&app, target).x > initial_target_x + 1.0);
}

#[test]
fn first_frame_rays_resolve_filters_inside_hits_ties_and_teleports() {
    let mut app = app([0.0, 0.0]);
    let first = app.world.spawn((HierarchyOrder(10), SceneLayer(31), Collider2D::default(), RigidBody2D::default())).id();
    let closer = app.world.spawn((HierarchyOrder(20), Collider2D::default(), LocalTransform::from_translation(Vec3::new(0.0, 5e-7, 0.0)))).id();
    let sensor = app.world.spawn((Collider2D { is_sensor: true, ..Default::default() }, LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0)))).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let default = QueryFilter2D::default();
    let origin = Vec2::new(0.0, 4.0);
    let ray = |f| physics(&app).raycast(origin, Vec2::new(0.0, -100.0), 10.0, true, f).unwrap();
    assert_eq!(app.world.resource::<Time>().frame_count, 0);
    assert_eq!(ray(default).entity, first);
    assert_eq!(physics(&app).raycast_all(origin, Vec2::NEG_Y, 10.0, true, default).iter().map(|hit| hit.entity).collect::<Vec<_>>(), [closer, first]);
    assert_eq!(ray(QueryFilter2D { layer_mask: 1 << 31, ..default }).entity, first);
    assert_eq!(ray(QueryFilter2D { exclude_entity: Some(first), ..default }).entity, closer);
    assert_eq!(ray(QueryFilter2D { include_sensors: true, include_solids: false, ..default }).entity, sensor);
    let filter = QueryFilter2D { exclude_entity: Some(closer), ..default };
    let inside = physics(&app).raycast(Vec2::ZERO, Vec2::NEG_Y, 1.0, true, filter).unwrap();
    assert_eq!((inside.toi, inside.point, inside.normal), (0.0, Vec2::ZERO, Vec2::Y));
    assert!((physics(&app).raycast(Vec2::ZERO, Vec2::NEG_Y, 1.0, false, filter).unwrap().toi - 0.5).abs() < 1e-5);
    assert!(physics(&app).raycast(origin, Vec2::ZERO, 1.0, true, filter).is_none());
    assert!(physics(&app).raycast(origin, Vec2::NEG_Y, f32::INFINITY, true, filter).is_none());
    assert!(physics(&app).intersect_point(Vec2::new(f32::NAN, 0.0), default).is_empty());

    shift(&mut app, first, 3.0);
    app.world.get_mut::<Collider2D>(first).unwrap().offset = [1.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(Vec2::ZERO, default), [closer]);
    assert_eq!(physics(&app).intersect_point(Vec2::new(4.0, 0.0), default), [first]);
    app.world.get_mut::<Collider2D>(first).unwrap().offset = [2.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(physics(&app).intersect_point(Vec2::new(4.0, 0.0), default).is_empty());
    assert_eq!(physics(&app).intersect_point(Vec2::new(5.0, 0.0), default), [first]);
}

#[test]
fn frame_accumulates_start_and_stop_and_respects_both_layer_masks() {
    let mut app = app([0.0, 0.0]);
    let sensor = app.world.spawn((SceneLayer(31), Collider2D { is_sensor: true, collision_mask: 1 << 7, ..Default::default() })).id();
    let mover = app.world.spawn((SceneLayer(7), LocalTransform::from_translation(Vec3::new(-1.8, 0.0, 0.0)),
        RigidBody2D { kind: BodyKind::KinematicPosition, linear_velocity: [60.0, 0.0], ..Default::default() },
        Collider2D { collision_mask: 1 << 31, ..Default::default() })).id();
    let mut run = |sensor_mask, mover_mask| {
        app.world.get_mut::<Collider2D>(sensor).unwrap().collision_mask = sensor_mask;
        app.world.get_mut::<Collider2D>(mover).unwrap().collision_mask = mover_mask;
        shift(&mut app, mover, -1.8);
        reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
        sync_bodies_and_colliders_2d(&mut app.world);
        app.tick(0.09);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 5);
        assert!(events(&app).collisions.is_empty());
        events(&app).triggers.clone()
    };
    assert_eq!(run(1 << 7, 1 << 31), [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: mover }, TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor, other: mover }]);
    assert!(run(0, 1 << 31).is_empty());
    assert!(run(1 << 7, 0).is_empty());
    app.tick(0.0);
    assert!(events(&app).triggers.is_empty());
}

#[test]
fn fixed_trigger_overlaps_respect_layers_and_track_motion() {
    for fixed_body in [false, true] {
        let mut app = app([0.0; 2]);
        let sensor = app.world.spawn((SceneLayer(31), Collider2D { is_sensor: true, collision_mask: 1 << 7, ..Default::default() })).id();
        let other = app.world.spawn((SceneLayer(7), Collider2D { collision_mask: 1 << 31, ..Default::default() })).id();
        if fixed_body { app.world.entity_mut(other).insert(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }); }
        let enter = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other };
        let exit = TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter };
        tick(&mut app);
        let sensor_handle = physics(&app).collider_handles(sensor).next().unwrap();
        let other_handle = physics(&app).collider_handles(other).next().unwrap();
        assert_eq!(physics(&app).narrow_phase.intersection_pair(sensor_handle, other_handle), Some(true));
        assert_eq!(events(&app).triggers, [enter]);
        assert!(events(&app).collisions.is_empty());

        tick(&mut app);
        assert!(events(&app).triggers.is_empty());
        for (entity, mask) in [(sensor, 1 << 7), (other, 1 << 31)] {
            app.world.get_mut::<Collider2D>(entity).unwrap().collision_mask = 0;
            tick(&mut app);
            assert_eq!(physics(&app).narrow_phase.intersection_pair(sensor_handle, other_handle), Some(false));
            assert_eq!(events(&app).triggers, [exit]);
            app.world.get_mut::<Collider2D>(entity).unwrap().collision_mask = mask;
            tick(&mut app);
            assert_eq!(events(&app).triggers, [enter]);
        }
        shift(&mut app, other, 4.0);
        tick(&mut app);
        assert_eq!(events(&app).triggers, [exit]);
        tick(&mut app);
        assert!(events(&app).triggers.is_empty() && events(&app).collisions.is_empty());
    }
}

#[test]
fn fixed_collider_hot_toggle_updates_sensor_pairs_without_replacing_handles() {
    let mut app = app([0.0; 2]);
    let sensor = app.world.spawn(Collider2D::default()).id();
    let other = app.world.spawn(Collider2D::default()).id();
    tick(&mut app);
    let sensor_handle = physics(&app).collider_handles(sensor).next().unwrap();
    let other_handle = physics(&app).collider_handles(other).next().unwrap();
    assert!(events(&app).triggers.is_empty() && events(&app).collisions.is_empty());
    for (enabled, kind) in [(true, PhysicsEventKind::Enter), (false, PhysicsEventKind::Exit), (true, PhysicsEventKind::Enter)] {
        app.world.get_mut::<Collider2D>(sensor).unwrap().is_sensor = enabled;
        tick(&mut app);
        assert_eq!(physics(&app).collider_handles(sensor).next(), Some(sensor_handle));
        assert_eq!(physics(&app).collider_handles(other).next(), Some(other_handle));
        assert_eq!(physics(&app).narrow_phase.intersection_pair(sensor_handle, other_handle), enabled.then_some(true));
        assert_eq!(events(&app).triggers, [TriggerEvent2D { kind, sensor, other }]);
        assert!(events(&app).collisions.is_empty());
    }
}

#[test]
fn fixed_trigger_keeps_disabled_body_collider_queryable() {
    let mut app = app([0.0; 2]);
    let sensor = app.world.spawn(Collider2D { is_sensor: true, ..Default::default() }).id();
    let other = app.world.spawn((Collider2D::default(), RigidBody2D { enabled: false, ..Default::default() })).id();
    tick(&mut app);
    let sensor_handle = physics(&app).collider_handles(sensor).next().unwrap();
    let other_handle = physics(&app).collider_handles(other).next().unwrap();
    assert!(events(&app).triggers.is_empty());
    for (enabled, kind) in [(true, PhysicsEventKind::Enter), (false, PhysicsEventKind::Exit)] {
        if enabled { app.world.entity_mut(other).remove::<RigidBody2D>(); }
        else { app.world.entity_mut(other).insert(RigidBody2D { enabled: false, ..Default::default() }); }
        tick(&mut app);
        assert_eq!(physics(&app).collider_handles(other).next(), Some(other_handle));
        assert_eq!(physics(&app).intersect_point(Vec2::ZERO, QueryFilter2D::default()), [other]);
        assert_eq!(physics(&app).narrow_phase.intersection_pair(sensor_handle, other_handle) == Some(true), enabled);
        assert_eq!(events(&app).triggers, [TriggerEvent2D { kind, sensor, other }]);
        assert!(events(&app).collisions.is_empty());
    }
}

#[test]
fn overlap_exit_is_emitted_on_ancestor_disable_component_disable_and_despawn() {
    let mut app = app([0.0, 0.0]);
    let sensor = app.world.spawn(Collider2D { is_sensor: true, ..Default::default() }).id();
    let parent = app.world.spawn((LocalTransform::IDENTITY, SceneActive(true))).id();
    let mover = app.world.spawn((ParentEntity(parent), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider2D::default())).id();
    let enter = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other: mover };
    let exit = TriggerEvent2D { kind: PhysicsEventKind::Exit, ..enter };
    tick(&mut app);
    assert_eq!(events(&app).triggers, [enter]);

    app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [exit]);
    assert!(physics(&app).body_handle(mover).is_none());
    assert_eq!(physics(&app).collider_handles(mover).count(), 0);

    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [enter]);
    app.world.get_mut::<RigidBody2D>(mover).unwrap().enabled = false;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [exit]);
    assert!(physics(&app).body_handle(mover).is_none());
    assert_eq!(physics(&app).collider_handles(mover).count(), 1);
    assert_eq!(physics(&app).intersect_point(Vec2::ZERO, QueryFilter2D::default()), [mover]);

    app.world.get_mut::<RigidBody2D>(mover).unwrap().enabled = true;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [enter]);
    app.world.get_mut::<Collider2D>(mover).unwrap().enabled = false;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [exit]);

    app.world.get_mut::<Collider2D>(mover).unwrap().enabled = true;
    tick(&mut app);
    assert_eq!(events(&app).triggers, [enter]);
    app.world.despawn(mover);
    tick(&mut app);
    assert_eq!(events(&app).triggers, [exit]);
    tick(&mut app);
    assert!(events(&app).triggers.is_empty());
}

#[test]
fn collision_contact_and_sensor_reclassification_use_stable_entity_order() {
    let mut app = app([0.0, 0.0]);
    let moving = app.world.spawn((LocalTransform::from_translation(Vec3::new(0.8, 0.0, 0.0)), HierarchyOrder(1),
        RigidBody2D { lock_rotation: true, ..Default::default() }, Collider2D::default())).id();
    let ground = app.world.spawn((HierarchyOrder(0), Collider2D::default())).id();
    tick(&mut app);
    let [contact] = events(&app).collisions.as_slice() else { panic!("expected 1 contact") };
    assert_eq!((contact.kind, contact.entity_a, contact.entity_b), (PhysicsEventKind::Enter, ground, moving));
    assert!(contact.point.x > 0.25 && contact.normal_a_to_b.x > 0.95);
    let handle = physics(&app).collider_handles(ground).next();
    app.world.get_mut::<Collider2D>(ground).unwrap().is_sensor = true;
    tick(&mut app);
    assert_eq!(physics(&app).collider_handles(ground).next(), handle);
    let [exit] = events(&app).collisions.as_slice() else { panic!("expected 1 exit") };
    assert_eq!((exit.kind, exit.point, exit.normal_a_to_b), (PhysicsEventKind::Exit, Vec2::ZERO, Vec2::ZERO));
    assert_eq!(events(&app).triggers, [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: ground, other: moving }]);
}

#[test]
fn trigger_owner_change_publishes_exit_before_enter() {
    let mut app = app([0.0; 2]);
    let zone = app.world.spawn((Collider2D { is_sensor: true, ..Default::default() }, LocalTransform::from_translation(Vec3::X * 0.2))).id();
    let mover = app.world.spawn((Collider2D::default(), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() })).id();
    tick(&mut app);
    let original = TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: zone, other: mover };
    assert_eq!(events(&app).triggers, [original]);

    app.world.get_mut::<Collider2D>(zone).unwrap().is_sensor = false;
    app.world.get_mut::<Collider2D>(mover).unwrap().is_sensor = true;
    tick(&mut app);
    assert_eq!(events(&app).ordered_since(0, 0).collect::<Vec<_>>(), [
        PhysicsEvent2D::Trigger(TriggerEvent2D { kind: PhysicsEventKind::Exit, ..original }),
        PhysicsEvent2D::Trigger(TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: mover, other: zone }),
    ]);
}

#[test]
fn tilemap_chunks_keep_one_collision_and_only_replace_revised_handle() {
    let mut app = app([0.0, -9.81]);
    let chunk = |x| TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, -0.5], [2.0, 0.5])]) };
    let platform = app.world.spawn((HierarchyOrder(0), TilemapCollider2D { friction: 0.0, ..Default::default() }, ComputedTileColliderChunks2D {
        chunks: BTreeMap::from([([0, 0], chunk(-2.0)), ([1, 0], chunk(2.0))]),
    })).id();
    let slider = app.world.spawn((HierarchyOrder(1), LocalTransform::from_translation(Vec3::new(-2.0, 0.5, 0.0)),
        RigidBody2D { linear_velocity: [2.0, 0.0], lock_rotation: true, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.5 }, friction: 0.0, restitution: 0.0, ..Default::default() })).id();

    sync_bodies_and_colliders_2d(&mut app.world);
    let left = physics(&app).chunk_collider_handle(platform, [0, 0]).unwrap();
    let right = physics(&app).chunk_collider_handle(platform, [1, 0]).unwrap();
    let query = QueryFilter2D { exclude_entity: Some(slider), ..Default::default() };
    for x in [-2.0, 2.0, 0.0] {
        let hits = physics(&app).raycast_all(Vec2::new(x, 3.0), Vec2::NEG_Y, 10.0, true, query);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entity, platform);
    }
    let mut enters = 0;
    let mut exits = 0;
    for step in 0..110 {
        if step == 5 {
            app.world.get_mut::<ComputedTileColliderChunks2D>(platform).unwrap().chunks.get_mut(&[0, 0]).unwrap().revision += 1;
        }
        tick(&mut app);
        for event in &events(&app).collisions {
            assert_eq!((event.entity_a, event.entity_b), (platform, slider));
            match event.kind {
                PhysicsEventKind::Enter => enters += 1,
                PhysicsEventKind::Exit => exits += 1,
            }
        }
    }
    assert!(position(&app, slider).x > 1.5, "slider did not cross seam: {}", position(&app, slider));
    assert!((position(&app, slider).y - 0.5).abs() < 0.05);
    assert_eq!((enters, exits), (1, 0));
    let updated = physics(&app).chunk_collider_handle(platform, [0, 0]).unwrap();
    assert_ne!(updated, left);
    assert_eq!(physics(&app).chunk_collider_handle(platform, [1, 0]), Some(right));
    assert_eq!(physics(&app).collider_entity(updated), Some(platform));
    assert_eq!(physics(&app).collider_entity(left), None);
    app.world.despawn(platform);
    tick(&mut app);
    assert_eq!(events(&app).collisions.len(), 1);
    assert_eq!(events(&app).collisions[0].kind, PhysicsEventKind::Exit);
    assert_eq!(physics(&app).collider_handles(platform).count(), 0);
}

#[test]
fn effective_mirrored_collider_matches_runtime_query_and_recovers_from_degeneracy() {
    let mut app = app([0.0; 2]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(2.0, 1.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::ONE)).id();
    let child = app.world.spawn((LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-2.0, 3.0, 1.0)), ParentEntity(parent),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.75, 0.25] }, offset: [0.25, -0.5], ..Default::default() })).id();

    app.tick_edit_only();
    let collider = app.world.get::<Collider2D>(child).unwrap();
    let local = app.world.get::<LocalTransform>(child).unwrap();
    let world = app.world.get::<WorldTransform>(child).unwrap();
    let effective = effective_collider_2d(collider, local, world).unwrap();
    assert!((effective.center - Vec2::new(3.5, 0.5)).length() < 1e-5);
    let ColliderShape2D::Cuboid { half_extents: extents } = effective.shape else { panic!("expected a box") };
    assert!((Vec2::from_array(extents) - Vec2::new(1.5, 0.75)).length() < 1e-5);

    sync_bodies_and_colliders_2d(&mut app.world);
    let query = QueryFilter2D::default();
    assert_eq!(physics(&app).intersect_point(effective.center, query), [child]);
    app.world.get_mut::<LocalTransform>(child).unwrap().scale[0] = 0.0;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(physics(&app).intersect_point(effective.center, query).is_empty());
    app.world.get_mut::<LocalTransform>(child).unwrap().scale[0] = -2.0;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(effective.center, query), [child]);
}

#[test]
fn rotation_rounding_does_not_replace_unchanged_colliders() {
    let mut app = app([0.0; 2]);
    let body = app.world.spawn((RigidBody2D { kind: BodyKind::KinematicPosition, angular_velocity: 2.0, ..Default::default() }, Collider2D::default())).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let handle = physics(&app).collider_handles(body).next().unwrap();
    for _ in 0..30 {
        tick(&mut app);
        assert_eq!(physics(&app).collider_handles(body).next(), Some(handle));
    }
    let angle = app.world.get::<LocalTransform>(body).unwrap().rotation_quat().to_scaled_axis().z;
    assert!((angle - 1.0).abs() < 1e-4);
}

#[test]
fn trigger_role_changes_on_existing_intersection_without_recreating_handle() {
    let mut app = app([0.0; 2]);
    let first = app.world.spawn((HierarchyOrder(1), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider2D::default())).id();
    let second = app.world.spawn((HierarchyOrder(2), Collider2D { is_sensor: true, ..Default::default() })).id();
    tick(&mut app);
    assert_eq!(events(&app).triggers, [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: second, other: first }]);
    let handle = physics(&app).collider_handles(first).next();
    app.world.get_mut::<Collider2D>(first).unwrap().is_sensor = true;
    tick(&mut app);
    assert_eq!(physics(&app).collider_handles(first).next(), handle);
    assert_eq!(events(&app).triggers, [
        TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor: second, other: first },
        TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: first, other: second },
    ]);
}

#[test]
fn tilemap_outline_is_queryable_and_runtime_reset_clears_state() {
    let mut app = app([0.0; 2]);
    let tilemap = app.world.spawn((
        TilemapCollider2D { geometry_mode: TileColliderGeometryMode::OutlinePolylines, ..Default::default() },
        ComputedTileColliderChunks2D { chunks: BTreeMap::from([([0, 0], TileColliderChunk2D {
            revision: 1,
            shape: TileChunkCollisionShape2D::Polylines(vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]]),
        })]) },
    )).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let normal_filter = QueryFilter2D::default();
    let hit = physics(&app).raycast(Vec2::new(-1.0, 0.5), Vec2::X, 3.0, true, normal_filter).unwrap();
    assert_eq!(hit.entity, tilemap);
    assert!((hit.toi - 1.0).abs() < 1e-5);

    tick(&mut app);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: [f32::NAN, 0.0] });
    assert_eq!(physics(&app).gravity, Vec2::ZERO);
    assert_eq!(physics(&app).collider_count(), 0);
    assert_eq!(app.world.resource::<Time>().frame_count, 0);
    assert!(events(&app).collisions.is_empty() && events(&app).triggers.is_empty());
    assert_eq!(app.world.resource::<PhysicsWorld3D>().gravity, Vec3::new(0.0, -9.81, 0.0));
}

#[test]
fn mirrored_y_ancestor_matches_matrix_offset_for_2d_primitive_collider() {
    let mut app = app([0.0; 2]);
    let parent = app.world.spawn(LocalTransform::from_trs(
        Vec3::new(1.0, 2.0, 0.0),
        Quat::from_rotation_z(0.25),
        Vec3::new(1.0, -2.0, 1.0),
    )).id();
    let collider = Collider2D {
        shape: ColliderShape2D::Cuboid { half_extents: [0.5, 0.25] },
        offset: [0.3, 0.7],
        ..Default::default()
    };
    let child = app.world.spawn((
        ParentEntity(parent),
        LocalTransform::from_trs(Vec3::new(0.5, -0.25, 0.0), Quat::IDENTITY, Vec3::ONE),
        collider.clone(),
    )).id();

    app.tick_edit_only();
    let local = app.world.get::<LocalTransform>(child).unwrap();
    let world_tf = app.world.get::<WorldTransform>(child).unwrap();
    let expected = world_tf.to_mat4().transform_point3(Vec3::new(0.3, 0.7, 0.0)).truncate();
    let effective = effective_collider_2d(&collider, local, world_tf).unwrap();
    assert!(effective.center.distance(expected) < 1e-4, "expected {expected:?}, got {:?}", effective.center);

    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(effective.center, QueryFilter2D::default()), [child]);
}

#[test]
fn incremental_sync_2d_handles_1000_static_20_dynamic_same_tick_despawn_and_parent_move() {
    let mut app = app([0.0, -9.81]);
    let mut statics = Vec::with_capacity(1000);
    for i in 0..1000 {
        statics.push(app.world.spawn((
            LocalTransform::from_translation(Vec3::new((i as f32) * 3.0, -10.0, 0.0)),
            Collider2D::default(),
        )).id());
    }
    let mut dynamics = Vec::with_capacity(20);
    for i in 0..20 {
        dynamics.push(app.world.spawn((
            LocalTransform::from_translation(Vec3::new((i as f32) * 3.0, 5.0, 0.0)),
            RigidBody2D::default(),
            Collider2D::default(),
        )).id());
    }
    let parent = app.world.spawn(LocalTransform::from_translation(Vec3::new(0.0, 50.0, 0.0))).id();
    let child = app.world.spawn((
        ParentEntity(parent),
        LocalTransform::IDENTITY,
        Collider2D::default(),
    )).id();

    // Initial full sync + steady-state incremental steps.
    tick(&mut app);
    let y_after_1 = position(&app, dynamics[0]).y;
    for _ in 0..5 {
        tick(&mut app);
    }
    assert!(position(&app, dynamics[0]).y < y_after_1, "dynamic body must keep falling under fast sync");
    assert_eq!(physics(&app).collider_count(), 1021);

    // Same-tick consecutive direct mutations via `sync_bodies_and_colliders_2d`.
    let moved_static = statics[500];
    app.world.get_mut::<LocalTransform>(moved_static).unwrap().translation = [1234.0, 123.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(Vec2::new(1234.0, 123.0), QueryFilter2D::default()), [moved_static]);

    app.world.get_mut::<LocalTransform>(moved_static).unwrap().translation = [1334.0, 123.0, 0.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(physics(&app).intersect_point(Vec2::new(1234.0, 123.0), QueryFilter2D::default()).is_empty());
    assert_eq!(physics(&app).intersect_point(Vec2::new(1334.0, 123.0), QueryFilter2D::default()), [moved_static]);

    // Non-physics parent move must propagate to child collider.
    app.world.get_mut::<LocalTransform>(parent).unwrap().translation = [-50.0, 80.0, 0.0];
    tick(&mut app);
    assert_eq!(physics(&app).intersect_point(Vec2::new(-50.0, 80.0), QueryFilter2D::default()), [child]);

    // Despawn must remove collider cleanly.
    app.world.despawn(statics[10]);
    tick(&mut app);
    assert_eq!(physics(&app).collider_count(), 1020);
}

#[test]
fn external_ancestor_component_removal_invalidates_fast_sync_2d() {
    let mut app = app([0.0, 0.0]);
    let grandparent = app.world.spawn(LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0))).id();
    let parent = app.world.spawn((
        LocalTransform::IDENTITY,
        ParentEntity(grandparent),
        SceneActive(true),
    )).id();
    let child = app.world.spawn((
        LocalTransform::IDENTITY,
        ParentEntity(parent),
        Collider2D::default(),
    )).id();
    // Pre-create target archetype without `ParentEntity` so removal does not bump archetype generation.
    let _dummy = app.world.spawn((LocalTransform::IDENTITY, SceneActive(true))).id();

    tick(&mut app);
    assert_eq!(physics(&app).intersect_point(Vec2::new(10.0, 0.0), QueryFilter2D::default()), [child]);

    app.world.entity_mut(parent).remove::<ParentEntity>();
    tick(&mut app);
    assert!(physics(&app).intersect_point(Vec2::new(10.0, 0.0), QueryFilter2D::default()).is_empty());
    assert_eq!(physics(&app).intersect_point(Vec2::ZERO, QueryFilter2D::default()), [child]);
}

#[test]
fn opposite_scene_layer_swap_triggers_full_sync_2d() {
    let mut app = app([0.0, 0.0]);
    let a = app.world.spawn((
        LocalTransform::from_translation(Vec3::ZERO),
        Collider2D::default(),
        SceneLayer(2),
    )).id();
    let b = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
        Collider2D::default(),
    )).id();

    tick(&mut app);
    let filter_layer2 = QueryFilter2D { layer_mask: 1 << 2, ..Default::default() };
    assert_eq!(physics(&app).intersect_point(Vec2::ZERO, filter_layer2), [a]);
    assert!(physics(&app).intersect_point(Vec2::new(10.0, 0.0), filter_layer2).is_empty());

    app.world.entity_mut(a).remove::<SceneLayer>();
    app.world.entity_mut(b).insert(SceneLayer(2));
    tick(&mut app);

    assert!(physics(&app).intersect_point(Vec2::ZERO, filter_layer2).is_empty());
    assert_eq!(physics(&app).intersect_point(Vec2::new(10.0, 0.0), filter_layer2), [b]);
}

#[test]
fn queue_body_pose_reset_survives_intervening_sync_without_dt() {
    let mut app = app([0.0, 0.0]);
    let actor = app.world.spawn((
        LocalTransform::IDENTITY,
        RigidBody2D { can_sleep: false, ..Default::default() },
        Collider2D::default(),
    )).id();

    tick(&mut app);
    let target = BodyDisplayPose2D { position: Vec2::new(7.5, -3.25), angle: 0.25 };
    assert!(app.world.resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(actor, target));

    // Intervening dt = None sync must NOT discard pending_reset.
    sync_bodies_and_colliders_2d(&mut app.world);
    tick(&mut app);

    let pos = position(&app, actor);
    assert!((pos.x - target.position.x).abs() < 1e-4 && (pos.y - target.position.y).abs() < 1e-4, "expected {:?}, got {pos:?}", target.position);
}
