use super::*;
use crate::{Collider2D, ColliderShape2D, PhysicsPlugin, SceneLayer, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::Vec3;
use me_ecs::{HierarchyOrder, LocalTransform, SceneActive};
use rapier2d::prelude::{ColliderBuilder, IntegrationParameters, SharedShape};

const SIZE: Vec2 = Vec2::new(4.0, 2.0);
const BALL: ColliderShape2D = ColliderShape2D::Ball { radius: 0.5 };
const WALL: ColliderShape2D = ColliderShape2D::Cuboid { half_extents: [1.0, 2.0] };

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn target(app: &mut App, x: f32, y: f32, order: u32, layer: u8, collider: Collider2D) -> Entity {
    app.world.spawn((LocalTransform::from_translation(Vec3::new(x, y, 0.0)), HierarchyOrder(order), SceneLayer(layer), collider)).id()
}

fn collider(shape: ColliderShape2D) -> Collider2D { Collider2D { shape, ..Default::default() } }

fn circle(x: f32, y: f32) -> (App, Entity) {
    let mut app = app();
    let entity = target(&mut app, x, y, 0, 0, collider(BALL));
    sync_bodies_and_colliders_2d(&mut app.world);
    (app, entity)
}

fn cast(physics: &PhysicsWorld2D, limit: f32, filter: QueryFilter2D) -> Option<PhysicsCapsuleCastHit2D> {
    physics.capsule_cast(Vec2::ZERO, SIZE, CapsuleAxis2D::Horizontal, 0.0, Vec2::X * 2.0, limit, filter)
}

fn assert_hit(hit: Option<PhysicsCapsuleCastHit2D>, entity: Entity, distance: f32, normal: Vec2, sensor: bool) -> PhysicsCapsuleCastHit2D {
    let hit = hit.expect("capsule hit");
    assert_eq!((hit.entity, hit.is_sensor), (entity, sensor));
    assert!((hit.distance - distance).abs() <= 1e-5, "{hit:?}");
    assert!((hit.center - Vec2::X * distance).abs().max_element() <= 1e-5, "{hit:?}");
    assert!((hit.normal - normal).abs().max_element() <= 1e-5 && (hit.normal.length() - 1.0).abs() <= 1e-5, "{hit:?}");
    hit
}

#[test]
fn cc01_axis_and_direction_scale() {
    use CapsuleAxis2D::*;
    let (app, entity) = circle(6.0, 0.0);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let run = |size, axis, direction| physics.capsule_cast(Vec2::ZERO, size, axis, 0.0, direction, 10.0, QueryFilter2D::default());
    let baseline = assert_hit(run(SIZE, Horizontal, Vec2::X * 2.0), entity, 3.5, Vec2::NEG_X, false);
    for scale in [1.0, 1e30] { assert_eq!(run(SIZE, Horizontal, Vec2::X * scale), Some(baseline)); }
    assert_hit(run(Vec2::new(2.0, 4.0), Vertical, Vec2::X * 2.0), entity, 4.5, Vec2::NEG_X, false);
}

#[test]
fn cc02_fixed_rotation() {
    let (app, entity) = circle(6.0, 0.0);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let run = |angle| physics.capsule_cast(Vec2::ZERO, SIZE, CapsuleAxis2D::Horizontal, angle, Vec2::X * 2.0, 10.0, QueryFilter2D::default());
    assert_hit(run(90.0), entity, 4.5, Vec2::NEG_X, false);
    let distance = 6.0 - 1.0 / 2.0_f32.sqrt() - 7.0_f32.sqrt() / 2.0;
    let normal = Vec2::new(-7.0_f32.sqrt(), 2.0_f32.sqrt()) / 3.0;
    let hit = assert_hit(run(45.0), entity, distance, normal, false);
    assert_eq!(run(405.0), Some(hit));
}

#[test]
fn cc03_initial_overlap_and_touch_while_moving_away() {
    for (x, expected) in [(2.0, true), (2.5, true), (2.5001, false)] {
        let (app, entity) = circle(x, 0.0);
        let physics = app.world.resource::<PhysicsWorld2D>();
        for limit in [0.0, 10.0] {
            let hit = physics.capsule_cast(Vec2::ZERO, SIZE, CapsuleAxis2D::Horizontal, 0.0, Vec2::NEG_X * 2.0, limit, QueryFilter2D::default());
            assert_eq!(hit, expected.then_some(PhysicsCapsuleCastHit2D { entity, distance: 0.0, center: Vec2::ZERO, normal: Vec2::X, is_sensor: false }));
        }
    }
}

#[test]
fn cc04_grazing_at_exact_end_and_nearby_hits_and_misses() {
    let (app, entity) = circle(6.0, 1.5);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let filter = QueryFilter2D::default();
    assert_hit(cast(physics, 5.0, filter), entity, 5.0, Vec2::NEG_Y, false);
    assert!(cast(physics, 4.9999, filter).is_none());
    assert!(cast(physics, 5.0_f32.next_down(), filter).is_none());
    let (app, _) = circle(6.0, 1.5001);
    assert!(cast(app.world.resource(), 10.0, filter).is_none());
    let g = 1.4999_f32;
    let (app, entity) = circle(6.0, g);
    let reach = (2.25 - f64::from(g).powi(2)).sqrt();
    assert_hit(cast(app.world.resource(), 5.0, filter), entity, (5.0 - reach) as f32, Vec2::new(-reach as f32, -g) / 1.5, false);
}

#[test]
fn cc05_circle_matches_particle_sweep_and_invalid_inputs_miss() {
    use CapsuleAxis2D::*;
    let (app, entity) = circle(6.0, 0.0);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let filter = QueryFilter2D::default();
    let run = |origin, size, axis, angle, direction, limit| physics.capsule_cast(origin, size, axis, angle, direction, limit, filter);
    let circle = physics.sweep_particle_2d(Vec2::ZERO, Vec2::X * 10.0, 1.0, filter).unwrap();
    for axis in [Horizontal, Vertical] {
        for angle in [0.0, 45.0, f32::MAX] {
            let hit = assert_hit(run(Vec2::ZERO, Vec2::splat(2.0), axis, angle, Vec2::X * 2.0, 10.0), entity, 4.5, Vec2::NEG_X, false);
            assert_eq!(hit.entity, circle.entity);
            assert!((hit.distance - circle.toi).abs() <= 1e-5 && (hit.normal - circle.normal).length() <= 1e-5);
        }
    }
    for size in [Vec2::new(0.0, 2.0), Vec2::new(4.0, 0.0), Vec2::new(-4.0, 2.0), Vec2::new(4.0, -2.0), Vec2::new(2.0, 4.0), Vec2::new(4.0, f32::from_bits(1))] {
        assert!(run(Vec2::ZERO, size, Horizontal, 0.0, Vec2::X, 10.0).is_none());
    }
    assert!(run(Vec2::ZERO, SIZE, Vertical, 0.0, Vec2::X, 10.0).is_none());
    for direction in [Vec2::ZERO, Vec2::X * 1e-7] { assert!(run(Vec2::ZERO, SIZE, Horizontal, 0.0, direction, 10.0).is_none()); }
    assert!(run(Vec2::ZERO, SIZE, Horizontal, 0.0, Vec2::X, -1.0).is_none());
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for v in [Vec2::new(bad, 2.0), Vec2::new(4.0, bad)] {
            assert!(run(v, SIZE, Horizontal, 0.0, Vec2::X, 10.0).is_none());
            assert!(run(Vec2::ZERO, v, Horizontal, 0.0, Vec2::X, 10.0).is_none());
            assert!(run(Vec2::ZERO, SIZE, Horizontal, 0.0, v, 10.0).is_none());
        }
        assert!(run(Vec2::ZERO, SIZE, Horizontal, bad, Vec2::X, 10.0).is_none());
        assert!(run(Vec2::ZERO, SIZE, Horizontal, 0.0, Vec2::X, bad).is_none());
    }
}

#[test]
fn cc06_query_filters_at_sync_and_after_fixed_step() {
    let mut app = app();
    let sensor = target(&mut app, 6.0, 0.0, 0, 2, Collider2D { is_sensor: true, ..collider(BALL) });
    let solid = target(&mut app, 8.0, 0.0, 0, 1, collider(BALL));
    target(&mut app, 2.0, 0.0, 0, 1, Collider2D { enabled: false, ..collider(BALL) });
    let inactive = target(&mut app, 3.0, 0.0, 0, 1, collider(BALL));
    app.world.entity_mut(inactive).insert(SceneActive(false));
    sync_bodies_and_colliders_2d(&mut app.world);
    let base = QueryFilter2D::default();
    let both = QueryFilter2D { include_sensors: true, ..base };
    let sensors = QueryFilter2D { include_solids: false, ..both };
    for _ in 0..2 {
        let physics = app.world.resource::<PhysicsWorld2D>();
        for filter in [base, QueryFilter2D { layer_mask: !(1 << 2), ..both }, QueryFilter2D { exclude_entity: Some(sensor), ..both }] {
            assert_hit(cast(physics, 10.0, filter), solid, 5.5, Vec2::NEG_X, false);
        }
        for filter in [both, sensors, QueryFilter2D { exclude_entity: Some(solid), ..both }] {
            assert_hit(cast(physics, 10.0, filter), sensor, 3.5, Vec2::NEG_X, true);
        }
        for filter in [QueryFilter2D { layer_mask: 0, ..both }, QueryFilter2D { include_solids: false, ..base }, QueryFilter2D { exclude_entity: Some(sensor), ..sensors }] {
            assert!(cast(physics, 10.0, filter).is_none());
        }
        app.tick_fixed_once();
    }
}

#[test]
fn cc07_equal_distance_and_initial_ties_use_order_then_entity_bits() {
    let mut app = app();
    let a = target(&mut app, 5.0, 0.0, 4, 0, Collider2D { enabled: false, ..collider(WALL) });
    let b = target(&mut app, 5.0, 0.0, 3, 0, Collider2D { enabled: false, ..collider(WALL) });
    let bits_winner = if a.to_bits() < b.to_bits() { a } else { b };
    let filter = QueryFilter2D::default();
    for (first, second) in [(a, b), (b, a)] {
        for entity in [a, b] {
            app.world.get_mut::<Collider2D>(entity).unwrap().enabled = false;
            app.world.get_mut::<HierarchyOrder>(entity).unwrap().0 = if entity == b { 3 } else { 4 };
            app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 5.0;
        }
        sync_bodies_and_colliders_2d(&mut app.world);
        app.world.get_mut::<Collider2D>(first).unwrap().enabled = true;
        sync_bodies_and_colliders_2d(&mut app.world);
        let physics = app.world.resource::<PhysicsWorld2D>();
        assert!(physics.collider_handles(first).next().is_some());
        assert!(physics.collider_handles(second).next().is_none());
        app.world.get_mut::<Collider2D>(second).unwrap().enabled = true;
        sync_bodies_and_colliders_2d(&mut app.world);
        let physics = app.world.resource::<PhysicsWorld2D>();
        assert_hit(cast(physics, 10.0, filter), b, 2.0, Vec2::NEG_X, false);
        app.world.get_mut::<HierarchyOrder>(a).unwrap().0 = 3;
        sync_bodies_and_colliders_2d(&mut app.world);
        assert_hit(cast(app.world.resource(), 10.0, filter), bits_winner, 2.0, Vec2::NEG_X, false);
        for entity in [a, b] { app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 3.0; }
        sync_bodies_and_colliders_2d(&mut app.world);
        assert_eq!(cast(app.world.resource(), 0.0, filter), Some(PhysicsCapsuleCastHit2D {
            entity: bits_winner, distance: 0.0, center: Vec2::ZERO, normal: Vec2::NEG_X, is_sensor: false,
        }));
    }
}

#[test]
fn cc07_global_distance_window_does_not_follow_the_tolerance_chain() {
    let mut app = app();
    let step = 2.0_f32.powi(-20);
    target(&mut app, 5.0, 0.0, 30, 0, collider(WALL));
    let expected = target(&mut app, 5.0 + step, 0.0, 20, 0, collider(WALL));
    target(&mut app, 5.0 + 2.0 * step, 0.0, 10, 0, collider(WALL));
    sync_bodies_and_colliders_2d(&mut app.world);
    let hit = assert_hit(cast(app.world.resource(), 10.0, QueryFilter2D::default()), expected, 2.0 + step, Vec2::NEG_X, false);
    assert!((hit.distance - (2.0 + step)).abs() <= 2.0_f32.powi(-22));
}

#[test]
fn cc07_compound_uses_earliest_actual_part_and_keeps_gaps() {
    let mut app = app();
    let entity = target(&mut app, 0.0, 0.0, 0, 0, collider(WALL));
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    let handle = physics.collider_handles(entity).next().unwrap();
    let box_shape = SharedShape::cuboid(1.0, 2.0);
    physics.collider_set[handle].set_shape(SharedShape::compound(vec![
        (Pose::translation(6.0, 0.0), box_shape.clone()),
        (Pose::translation(5.0_f32.next_up(), 0.0), box_shape.clone()), (Pose::translation(5.0, 0.0), box_shape.clone()),
        (Pose::translation(1.0, 5.0), box_shape),
    ]));
    let bounds = physics.collider_set[handle].compute_aabb();
    physics.broad_phase.set_aabb(&IntegrationParameters::default(), handle, bounds);
    assert_eq!(assert_hit(cast(&physics, 10.0, QueryFilter2D::default()), entity, 2.0, Vec2::NEG_X, false).distance, 2.0);
    assert!(cast(&physics, 1.99, QueryFilter2D::default()).is_none());
    assert!(cast(&physics, 10.0, QueryFilter2D { exclude_entity: Some(entity), ..Default::default() }).is_none());
}

#[test]
fn cc07_same_entity_handles_keep_the_earliest_distance_before_ordering_entities() {
    let mut app = app();
    let entity = target(&mut app, 5.0_f32.next_up(), 0.0, 0, 0, collider(WALL));
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    let farther = physics.collider_handles(entity).next().unwrap();
    let owner = physics.collider_to_entity[&farther];
    let nearer = physics.collider_set.insert(ColliderBuilder::cuboid(1.0, 2.0).translation(Vec2::new(5.0, 0.0)).build());
    assert!(farther.into_raw_parts() < nearer.into_raw_parts());
    physics.collider_to_entity.insert(nearer, owner);
    let bounds = physics.collider_set[nearer].compute_aabb();
    physics.broad_phase.set_aabb(&IntegrationParameters::default(), nearer, bounds);
    let hit = assert_hit(cast(&physics, 10.0, QueryFilter2D::default()), entity, 2.0, Vec2::NEG_X, false);
    assert_eq!(hit.distance, 2.0);

    physics.collider_set[farther].set_position(Pose::translation(5.0, 0.0));
    let bounds = physics.collider_set[farther].compute_aabb();
    physics.broad_phase.set_aabb(&IntegrationParameters::default(), farther, bounds);
    physics.collider_to_entity.get_mut(&nearer).unwrap().is_sensor = true;
    let both = QueryFilter2D { include_sensors: true, ..Default::default() };
    assert_hit(cast(&physics, 10.0, both), entity, 2.0, Vec2::NEG_X, false);
}

#[test]
fn cc07_open_edge_hits_segments_without_filling_the_outline() {
    let mut app = app();
    let edge = target(&mut app, 0.0, 0.0, 0, 0, collider(ColliderShape2D::Edge { vertices: vec![[6.0, -2.0], [6.0, 2.0], [10.0, 2.0]] }));
    sync_bodies_and_colliders_2d(&mut app.world);
    let filter = QueryFilter2D::default();
    assert_hit(cast(app.world.resource(), 4.0, filter), edge, 4.0, Vec2::NEG_X, false);
    assert!(cast(app.world.resource(), 4.0_f32.next_down(), filter).is_none());
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert!(physics.capsule_cast(Vec2::new(10.0, -4.0), SIZE, CapsuleAxis2D::Horizontal, 0.0, Vec2::Y, 4.0, filter).is_none());
}
