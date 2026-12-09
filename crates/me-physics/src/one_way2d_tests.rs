use crate::*;
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, WorldTransform};
use rapier2d::prelude::ActiveHooks;
use std::collections::BTreeMap;

const DT: f32 = 1.0 / 60.0;

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn local(point: Vec2) -> LocalTransform { LocalTransform::from_translation(point.extend(0.0)) }
fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }
fn position(app: &App, entity: Entity) -> Vec2 { app.world.get::<LocalTransform>(entity).unwrap().translation_vec().truncate() }
fn velocity(app: &App, entity: Entity) -> Vec2 { physics(app).body_velocity(entity).unwrap() }
fn event_kinds(app: &App) -> Vec<PhysicsEventKind> { app.world.resource::<PhysicsEvents2D>().collisions.iter().map(|event| event.kind).collect() }

fn box_collider(half_extents: [f32; 2]) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Cuboid { half_extents }, friction: 0.0, restitution: 0.0, ..Default::default() }
}

fn deck(app: &mut App, center: Vec2) -> Entity {
    app.world.spawn((HierarchyOrder(0), local(center), box_collider([2.0, 0.2]), OneWayPlatform2D::default())).id()
}

fn actor(app: &mut App, center: Vec2, speed: Vec2) -> Entity {
    app.world.spawn((HierarchyOrder(1), local(center), box_collider([0.25, 0.4]),
        RigidBody2D { linear_velocity: speed.to_array(), lock_rotation: true, ..Default::default() })).id()
}

fn run(app: &mut App, steps: usize) -> Vec<PhysicsEventKind> {
    let mut events = Vec::new();
    for _ in 0..steps {
        app.tick(DT);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        events.extend(event_kinds(app));
    }
    events
}

fn request(app: &mut App, actor: Entity, platform: Option<Entity>, duration: f32) -> bool {
    app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| physics.allow_one_way_pass_through(world, actor, platform, duration))
}

#[test]
fn one_way_supports_from_above_and_keeps_geometry_queries_bidirectional() {
    let mut app = app([0.0, -9.81]);
    let platform = deck(&mut app, Vec2::new(0.0, 2.0));
    let actor = actor(&mut app, Vec2::new(0.0, 2.95), Vec2::ZERO);
    sync_bodies_and_colliders_2d(&mut app.world);
    let hit = physics(&app).raycast(Vec2::ZERO, Vec2::Y, 3.0, true, QueryFilter2D::default()).unwrap();
    assert_eq!(hit.entity, platform);
    assert!(hit.normal.dot(Vec2::NEG_Y) > 0.999);
    let mut enters = 0;
    for _ in 0..100 {
        app.tick(DT);
        for event in &app.world.resource::<PhysicsEvents2D>().collisions {
            assert_eq!((event.entity_a, event.entity_b, event.kind), (platform, actor, PhysicsEventKind::Enter));
            assert!(event.normal_a_to_b.dot(Vec2::Y) > 0.999);
            enters += 1;
        }
    }
    assert_eq!(enters, 1);
    assert!((position(&app, actor).y - 2.6).abs() < 0.005);
    assert!(velocity(&app, actor).y.abs() < 1e-3);
}

#[test]
fn one_way_reverse_crossing_matches_free_flight_then_lands() {
    let mut app = app([0.0, -9.81]);
    deck(&mut app, Vec2::new(0.0, 2.0));
    let speed = Vec2::new(0.0, 8.4);
    let reference = actor(&mut app, Vec2::new(10.0, 1.1), speed);
    let actor = actor(&mut app, Vec2::new(0.0, 1.1), speed);
    for step in 1..=60 {
        assert!(run(&mut app, 1).is_empty());
        let position_error = (position(&app, actor).y - position(&app, reference).y).abs();
        let velocity_error = (velocity(&app, actor) - velocity(&app, reference)).length();
        assert!(position_error < 1e-5 && velocity_error < 1e-5,
            "step {step}, actor {:?}/{:?}, reference {:?}/{:?}, collision {:?}",
            position(&app, actor), velocity(&app, actor), position(&app, reference), velocity(&app, reference),
            physics(&app).narrow_phase.contact_pairs().map(|pair| pair.has_any_active_contact()).collect::<Vec<_>>());
    }
    assert!(position(&app, actor).y > 4.0);
    assert_eq!(run(&mut app, 70), [PhysicsEventKind::Enter]);
    assert!((position(&app, actor).y - 2.6).abs() < 0.005);
}

#[test]
fn one_way_bullet_ccd_blocks_only_the_supporting_side() {
    for side in [-1.0, 1.0] {
        let mut app = app([0.0, 0.0]);
        deck(&mut app, Vec2::ZERO);
        let actor = actor(&mut app, Vec2::new(0.0, side * 1.2), Vec2::new(0.0, -side * 75.0));
        app.world.get_mut::<RigidBody2D>(actor).unwrap().ccd_enabled = true;
        let kinds = run(&mut app, 5);
        if side > 0.0 {
            assert_eq!(kinds, [PhysicsEventKind::Enter]);
            assert!((position(&app, actor).y - 0.6).abs() < 0.01);
        } else {
            assert!(kinds.is_empty());
            assert!((position(&app, actor).y - 5.05).abs() < 1e-5);
            assert!((velocity(&app, actor).y - 75.0).abs() < 1e-5);
        }
    }
}

#[test]
fn one_way_side_graze_and_short_jump_have_no_impulse_or_event() {
    let mut app = app([0.0, -9.81]);
    deck(&mut app, Vec2::new(0.0, 2.0));
    let short = actor(&mut app, Vec2::new(0.0, 1.1), Vec2::new(0.0, 4.6));
    let short_free = actor(&mut app, Vec2::new(10.0, 1.1), Vec2::new(0.0, 4.6));
    let graze = actor(&mut app, Vec2::new(2.24, 1.1), Vec2::new(0.0, 7.5));
    let graze_free = actor(&mut app, Vec2::new(20.0, 1.1), Vec2::new(0.0, 7.5));
    for _ in 0..54 {
        assert!(run(&mut app, 1).is_empty());
        assert!((position(&app, graze).x - 2.24).abs() < 1e-5);
        for (body, reference) in [(short, short_free), (graze, graze_free)] {
            assert!((position(&app, body).y - position(&app, reference).y).abs() < 1e-5);
            assert!((velocity(&app, body) - velocity(&app, reference)).length() < 1e-5);
        }
    }
}

#[test]
fn one_way_rotation_and_parent_mirrors_match_solver_and_gizmo() {
    let slope = std::f32::consts::FRAC_PI_6;
    for (angle, scale, config, expected) in [
        (slope, Vec3::ONE, OneWayPlatform2D::default(), Vec2::new(-0.5, 0.8660254)),
        (0.0, Vec3::new(1.0, -1.0, 1.0), OneWayPlatform2D::default(), Vec2::NEG_Y),
        (0.0, Vec3::new(-1.0, 1.0, 1.0), OneWayPlatform2D::default(), Vec2::Y),
    ] {
        for side in [-1.0, 1.0] {
            let mut app = app([0.0, 0.0]);
            let parent_local = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(angle), scale);
            let parent = app.world.spawn(parent_local).id();
            let platform = deck(&mut app, Vec2::ZERO);
            app.world.entity_mut(platform).insert((ParentEntity(parent), config, RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }));
            let world_transform = WorldTransform::from_affine(parent_local.to_affine());
            assert!((effective_one_way_normal_2d(&config, &LocalTransform::IDENTITY, &world_transform) - expected).length() < 1e-5);
            let actor = actor(&mut app, expected * side, -expected * side * 3.0);
            app.world.get_mut::<Collider2D>(actor).unwrap().shape = ColliderShape2D::Ball { radius: 0.2 };
            let mut kinds = Vec::new();
            for _ in 0..45 {
                app.tick(DT);
                for event in &app.world.resource::<PhysicsEvents2D>().collisions {
                    assert!(event.normal_a_to_b.dot(expected) > 0.999);
                    kinds.push(event.kind);
                }
            }
            if side > 0.0 {
                assert_eq!(kinds, [PhysicsEventKind::Enter]);
                assert!((position(&app, actor).dot(expected) - 0.4).abs() < 0.01);
            } else {
                assert!(kinds.is_empty());
                assert!(position(&app, actor).dot(expected) > 1.0);
                assert!((velocity(&app, actor) - expected * 3.0).length() < 1e-5);
            }
        }
    }
    let config = OneWayPlatform2D { local_up: [1.0, 1.0], ..Default::default() };
    let transform = WorldTransform::from_affine(LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-2.0, 4.0, 1.0)).to_affine());
    assert!((effective_one_way_normal_2d(&config, &LocalTransform::IDENTITY, &transform) - Vec2::new(-2.0, 1.0).normalize()).length() < 1e-5);
}

#[test]
fn one_way_zero_pulse_wakes_sleeping_actor_on_first_step_and_allows_reentry() {
    let mut app = app([0.0, -9.81]);
    let platform = deck(&mut app, Vec2::new(0.0, 2.0));
    let actor = actor(&mut app, Vec2::new(0.0, 2.95), Vec2::ZERO);
    assert_eq!(run(&mut app, 180), [PhysicsEventKind::Enter]);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    assert!(request(&mut app, actor, Some(platform), 0.0));
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Exit]);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(false));
    assert!((velocity(&app, actor).y + 9.81 * DT).abs() < 1e-5);
    assert!(physics(&app).is_one_way_pass_through_active(platform, actor));
    assert!(run(&mut app, 40).is_empty());
    assert!(position(&app, actor).y + 0.4 < 1.795);
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
    *app.world.get_mut::<LocalTransform>(actor).unwrap() = local(Vec2::new(0.0, 2.95));
    app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(actor, Vec2::ZERO);
    assert_eq!(run(&mut app, 65), [PhysicsEventKind::Enter]);
    assert!((position(&app, actor).y - 2.6).abs() < 0.005);
}

#[test]
fn one_way_wildcard_expires_to_specific_overlaps_and_zero_step_keeps_time() {
    let mut app = app([0.0, -9.81]);
    let first = deck(&mut app, Vec2::ZERO);
    let second = deck(&mut app, Vec2::new(8.0, 0.0));
    let actor = actor(&mut app, Vec2::new(0.0, 0.9), Vec2::ZERO);
    assert_eq!(run(&mut app, 80), [PhysicsEventKind::Enter]);
    assert!(request(&mut app, actor, None, DT * 2.5));
    assert!(request(&mut app, actor, None, 0.0));
    assert!(request(&mut app, actor, Some(first), 0.0));
    for _ in 0..5 { sync_bodies_and_colliders_2d(&mut app.world); }
    assert_eq!(physics(&app).one_way_pass_through_actor_count(first), 1);
    assert_eq!(run(&mut app, 2), [PhysicsEventKind::Exit]);
    assert!(physics(&app).is_one_way_pass_through_active(second, actor));
    assert!(run(&mut app, 1).is_empty());
    assert!(physics(&app).is_one_way_pass_through_active(first, actor));
    assert!(!physics(&app).is_one_way_pass_through_active(second, actor));
    assert_eq!(physics(&app).one_way_pass_through_count(), 1);
    assert!(app.world.resource_mut::<PhysicsWorld2D>().clear_one_way_pass_through(actor));
    assert!(!app.world.resource_mut::<PhysicsWorld2D>().clear_one_way_pass_through(actor));
    assert!(request(&mut app, actor, Some(second), 0.0));
    run(&mut app, 1);
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
    assert!(request(&mut app, actor, Some(second), 10.0));
    reset_physics_2d(&mut app.world, PhysicsSettings2D::default());
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
}

#[test]
fn one_way_rejects_invalid_requests_and_drops_stale_entities() {
    let mut app = app([0.0, -9.81]);
    let actor = actor(&mut app, Vec2::new(0.0, 0.9), Vec2::ZERO);
    let platform = deck(&mut app, Vec2::ZERO);
    let disabled = deck(&mut app, Vec2::new(8.0, 0.0));
    app.world.entity_mut(disabled).insert(SceneActive(false));
    let sensor = deck(&mut app, Vec2::new(16.0, 0.0));
    app.world.get_mut::<Collider2D>(sensor).unwrap().is_sensor = true;
    let empty = app.world.spawn(OneWayPlatform2D::default()).id();
    assert_eq!(run(&mut app, 180), [PhysicsEventKind::Enter]);
    for target in [actor, disabled, sensor, empty, Entity::PLACEHOLDER] {
        assert!(!request(&mut app, actor, Some(target), 1.0));
    }
    for invalid in [-1.0, f32::NAN, f32::INFINITY] { assert!(!request(&mut app, actor, Some(platform), invalid)); }
    assert!(!request(&mut app, sensor, None, 1.0));
    assert!(!request(&mut app, Entity::PLACEHOLDER, None, 1.0));
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
    assert!(run(&mut app, 1).is_empty());
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    assert!(request(&mut app, actor, Some(platform), 2.0));
    assert!(app.world.despawn(platform));
    assert!(!request(&mut app, actor, Some(platform), 1.0));
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Exit]);
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
    let replacement = deck(&mut app, Vec2::new(4.0, 0.0));
    assert!(!physics(&app).is_one_way_pass_through_active(replacement, actor));
    assert!(request(&mut app, actor, Some(replacement), 2.0));
    assert!(app.world.despawn(actor));
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(physics(&app).one_way_pass_through_count(), 0);
}

#[test]
fn one_way_sensors_keep_bidirectional_overlap_events() {
    for side in [-1.0, 1.0] {
        let mut app = app([0.0, 0.0]);
        let sensor = deck(&mut app, Vec2::ZERO);
        app.world.get_mut::<Collider2D>(sensor).unwrap().is_sensor = true;
        let actor = actor(&mut app, Vec2::new(0.0, side), Vec2::new(0.0, -side * 3.0));
        let mut triggers = Vec::new();
        for _ in 0..45 {
            assert!(run(&mut app, 1).is_empty());
            triggers.extend_from_slice(&app.world.resource::<PhysicsEvents2D>().triggers);
        }
        assert_eq!(triggers, [PhysicsEventKind::Enter, PhysicsEventKind::Exit].map(|kind| TriggerEvent2D { kind, sensor, other: actor }));
        assert!(!physics(&app).one_way_platform_has_active_hooks(sensor));
        assert!((velocity(&app, actor).y + side * 3.0).abs() < 1e-5);
    }
}

#[test]
fn one_way_two_platforms_require_both_contact_sides_to_agree() {
    for mutually_supporting in [false, true] {
        let mut app = app([0.0, 0.0]);
        let platform = deck(&mut app, Vec2::ZERO);
        let mover = actor(&mut app, Vec2::new(0.0, 1.1), Vec2::new(0.0, -2.0));
        let config = OneWayPlatform2D { local_up: if mutually_supporting { [0.0, -1.0] } else { [0.0, 1.0] }, ..Default::default() };
        app.world.entity_mut(mover).insert(config);
        let kinds = run(&mut app, 60);
        if mutually_supporting {
            assert_eq!(kinds, [PhysicsEventKind::Enter]);
            assert!(physics(&app).has_active_collision_pair(platform, mover));
        } else {
            assert!(kinds.is_empty());
            assert!((position(&app, mover).y + 0.9).abs() < 1e-5);
        }
    }
}

#[test]
fn one_way_tilemap_seam_keeps_entity_contact_during_chunk_swap() {
    let mut app = app([0.0, -9.81]);
    let chunks = BTreeMap::from([([-1, 0], -2.0), ([0, 0], 2.0)].map(|(coord, x)| (coord, TileColliderChunk2D {
        revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, 0.0], [2.0, 0.2])]),
    })));
    let platform = app.world.spawn((HierarchyOrder(0), TilemapCollider2D { friction: 0.0, ..Default::default() },
        OneWayPlatform2D::default(), ComputedTileColliderChunks2D { chunks })).id();
    let actor = actor(&mut app, Vec2::new(-1.5, 0.9), Vec2::ZERO);
    assert_eq!(run(&mut app, 60), [PhysicsEventKind::Enter]);
    assert_eq!(physics(&app).collider_handles(platform).count(), 2);
    assert!(physics(&app).collider_handles(platform).all(|handle| physics(&app).collider_set[handle].active_hooks()
        == ActiveHooks::MODIFY_SOLVER_CONTACTS | ActiveHooks::FILTER_CONTACT_PAIRS));
    app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(actor, Vec2::new(4.0, 0.0));
    for frame in 0..45 {
        if frame == 21 {
            app.world.get_mut::<ComputedTileColliderChunks2D>(platform).unwrap().chunks.get_mut(&[0, 0]).unwrap().revision += 1;
        }
        assert!(run(&mut app, 1).is_empty());
        assert!(physics(&app).has_active_collision_pair(platform, actor));
        assert!((position(&app, actor).y - 0.6).abs() < 0.006);
    }
    assert!(position(&app, actor).x > 1.45);
}

#[test]
fn one_way_absent_or_disabled_keeps_legacy_two_way_contact() {
    for remove in [false, true] {
        let mut app = app([0.0, -9.81]);
        let platform = deck(&mut app, Vec2::ZERO);
        if remove { app.world.entity_mut(platform).remove::<OneWayPlatform2D>(); }
        else { app.world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = false; }
        let actor = actor(&mut app, Vec2::new(0.0, -1.0), Vec2::new(0.0, 7.5));
        assert_eq!(run(&mut app, 40), [PhysicsEventKind::Enter, PhysicsEventKind::Exit]);
        assert!(position(&app, actor).y < -0.6);
        let handle = physics(&app).collider_handles(platform).next().unwrap();
        assert!(physics(&app).collider_set[handle].active_hooks().is_empty());
    }
}

#[test]
fn one_way_hot_edit_wakes_sleeping_neighbor_and_reclassifies_latched_contact() {
    let mut app = app([0.0, -9.81]);
    let platform = deck(&mut app, Vec2::ZERO);
    let actor = actor(&mut app, Vec2::new(0.0, 0.9), Vec2::ZERO);
    assert_eq!(run(&mut app, 180), [PhysicsEventKind::Enter]);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(true));
    app.world.get_mut::<OneWayPlatform2D>(platform).unwrap().local_up = [0.0, -1.0];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Exit]);
    assert_eq!(physics(&app).body_is_sleeping(actor), Some(false));
    app.world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = false;
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Enter]);
    assert!(!physics(&app).one_way_platform_has_active_hooks(platform));
}

#[test]
fn one_way_preview_uses_published_chunk_bounds_and_disabled_config() {
    let mut app = app([0.0; 2]);
    let chunks = BTreeMap::from([([0, 0], -1.0), ([1, 0], 3.0)].map(|(coord, x)| (coord, TileColliderChunk2D {
        revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, 0.0], [1.0, 0.2])]),
    })));
    let config = OneWayPlatform2D { enabled: false, local_up: [1.0, 0.0], surface_arc_deg: 90.0, ..Default::default() };
    let platform = app.world.spawn((TilemapCollider2D { offset: [0.5, 0.25], ..Default::default() },
        config, ComputedTileColliderChunks2D { chunks })).id();
    assert!(run(&mut app, 1).is_empty());
    let expected = (Vec2::new(1.5, 0.25), 0.0, Vec2::X, config);
    assert_eq!(physics(&app).one_way_preview_2d(platform, None), Some(expected));
    app.world.get_mut::<OneWayPlatform2D>(platform).unwrap().enabled = true;
    app.world.get_mut::<TilemapCollider2D>(platform).unwrap().is_sensor = true;
    assert_eq!(physics(&app).one_way_preview_2d(platform, None), Some(expected));
    assert!(run(&mut app, 1).is_empty());
    assert!(physics(&app).one_way_preview_2d(platform, None).is_none());
}
