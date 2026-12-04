use super::*;
use crate::{Collider2D, ColliderShape2D, PhysicsPlugin, SceneLayer, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{HierarchyOrder, LocalTransform};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn wall(app: &mut App, x: f32, order: u32, layer: u8, is_sensor: bool, enabled: bool) -> Entity {
    app.world.spawn((LocalTransform::from_translation(Vec3::new(x, 0.0, 0.0)), HierarchyOrder(order), SceneLayer(layer),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.5, 2.0] }, is_sensor, enabled, ..Default::default() })).id()
}

#[test]
fn bc01_rotated_extent_nearest_and_inclusive_limit() {
    let mut app = app();
    wall(&mut app, 9.0, 0, 0, false, true);
    let near = wall(&mut app, 5.0, 1, 0, false, true);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    for (angle, expected) in [(90.0, 4.0), (0.0, 3.5)] {
        let cast = |limit| physics.box_cast(Vec2::ZERO, Vec2::new(2.0, 1.0), angle, Vec2::new(2.0, 0.0), limit, QueryFilter2D::default());
        for limit in [expected, 10.0] {
            let hit = cast(limit).unwrap();
            assert_eq!(hit.entity, near);
            assert!((hit.distance - expected).abs() <= 1e-5 && (hit.center - Vec2::new(expected, 0.0)).length() <= 1e-5);
            assert!((hit.normal - Vec2::NEG_X).length() <= 1e-5);
        }
        assert!(cast(expected - 1e-5).is_none());
    }
    assert_eq!(sample_physics_2d(&app.world, &[], &[], &[]).fixed_step, 0);
}

#[test]
fn bc02_overlap_at_zero_distance_and_non_cuboid_world_normal() {
    let mut app = app();
    let round = app.world.spawn((LocalTransform::from_trs(Vec3::new(5.0, 0.0, 0.0), Quat::from_rotation_z(0.8), Vec3::ONE),
        Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let cast = |origin, dir, max| physics.box_cast(origin, Vec2::ONE, 0.0, dir, max, QueryFilter2D::default()).unwrap();
    let origin = Vec2::new(5.0, 0.0);
    let dir = Vec2::new(3.0, 4.0);
    for max in [0.0, 10.0] {
        let hit = cast(origin, dir, max);
        assert_eq!((hit.entity, hit.distance, hit.center), (round, 0.0, origin));
        assert!((hit.normal + dir.normalize()).length() < 1e-6);
    }
    let hit = cast(Vec2::ZERO, Vec2::X, 10.0);
    assert_eq!(hit.entity, round);
    assert!((hit.distance - 3.5).abs() < 1e-5 && (hit.normal - Vec2::NEG_X).length() < 1e-5, "{hit:?}");
}

#[test]
fn bc03_global_minimum_and_entity_bits_with_reverse_registration() {
    let mut app = app();
    let outside = wall(&mut app, 2.0 + 1.5e-6, 0, 0, false, false);
    let a = wall(&mut app, 2.0 + 0.75e-6, 1, 0, false, false);
    let b = wall(&mut app, 2.0 + 0.75e-6, 1, 0, false, false);
    let earliest = wall(&mut app, 2.0, 10, 0, false, false);
    let (first, second) = if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) };
    for entity in [earliest, second, first, outside] {
        app.world.get_mut::<Collider2D>(entity).unwrap().enabled = true;
        sync_bodies_and_colliders_2d(&mut app.world);
    }
    let physics = app.world.resource::<PhysicsWorld2D>();
    let index = |entity| physics.collider_handles(entity).next().unwrap().into_raw_parts().0;
    assert!(index(earliest) < index(second) && index(second) < index(first) && index(first) < index(outside));
    let cast = |exclude_entity| physics.box_cast(Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X, 3.0, QueryFilter2D { exclude_entity, ..Default::default() }).unwrap();
    let winner = cast(None);
    assert_eq!(winner.entity, first);
    assert!(winner.distance > 1.0 && winner.distance - 1.0 <= 1e-6);
    assert_eq!(cast(Some(first)).entity, second);
    assert_eq!(cast(Some(earliest)).entity, outside);
}

#[test]
fn bc04_query_filters_include_layer_31_and_skip_disabled_colliders() {
    let mut app = app();
    let own = wall(&mut app, 0.0, 0, 31, false, true);
    wall(&mut app, 1.5, 1, 31, false, false);
    let sensor = wall(&mut app, 3.0, 2, 31, true, true);
    let solid = wall(&mut app, 5.0, 3, 31, false, true);
    let other = wall(&mut app, 7.0, 4, 2, false, true);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let base = QueryFilter2D::default();
    let excluded = QueryFilter2D { exclude_entity: Some(own), ..base };
    let cast = |filter| physics.box_cast(Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X, 10.0, filter).unwrap();
    assert_eq!(cast(base).entity, own);
    assert_eq!(cast(excluded).entity, solid);
    assert_eq!(cast(QueryFilter2D { layer_mask: 1 << 2, ..base }).entity, other);
    for filter in [QueryFilter2D { layer_mask: 1 << 31, include_sensors: true, ..excluded }, QueryFilter2D { include_sensors: true, include_solids: false, ..base }] {
        let hit = cast(filter);
        assert_eq!(hit.entity, sensor);
        assert!(hit.is_sensor);
    }
}

#[test]
fn bc05_invalid_parameters_and_valid_misses() {
    let mut app = app();
    wall(&mut app, 5.0, 0, 0, false, true);
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let cast = |origin, size, angle, dir, max| physics.box_cast(origin, size, angle, dir, max, QueryFilter2D::default());
    for (origin, size, angle, dir, max) in [
        (Vec2::NAN, Vec2::ONE, 0.0, Vec2::X, 10.0), (Vec2::ZERO, Vec2::NAN, 0.0, Vec2::X, 10.0),
        (Vec2::ZERO, Vec2::ONE, f32::INFINITY, Vec2::X, 10.0), (Vec2::ZERO, Vec2::ONE, 0.0, Vec2::NAN, 10.0),
        (Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X, f32::INFINITY), (Vec2::ZERO, Vec2::X, 0.0, Vec2::X, 10.0),
        (Vec2::ZERO, Vec2::NEG_X, 0.0, Vec2::X, 10.0), (Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X * 1e-8, 10.0),
        (Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X, -1.0), (Vec2::ZERO, Vec2::ONE, 0.0, Vec2::NEG_X, 10.0),
    ] { assert!(cast(origin, size, angle, dir, max).is_none()); }
    assert_eq!(cast(Vec2::ZERO, Vec2::ONE, 0.0, Vec2::X * f32::MAX, 10.0).unwrap().distance, 4.0);
}
