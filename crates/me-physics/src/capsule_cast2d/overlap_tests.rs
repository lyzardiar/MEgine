use super::*;
use crate::{Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsEvents2D, SceneLayer, TileChunkCollisionShape2D,
    TileColliderChunk2D, TileColliderGeometryMode, TilemapCollider2D, reset_physics_2d, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_base::Vec3;
use me_ecs::{HierarchyOrder, LocalTransform, World};

const H: CapsuleAxis2D = CapsuleAxis2D::Horizontal;
const V: CapsuleAxis2D = CapsuleAxis2D::Vertical;
const SIZE: Vec2 = Vec2::new(4.0, 2.0);

fn local(x: f32, y: f32) -> LocalTransform { LocalTransform::from_translation(Vec3::new(x, y, 0.0)) }

fn circle(world: &mut World, x: f32, y: f32, order: u32, layer: u8, is_sensor: bool) -> Entity {
    world.spawn((local(x, y), HierarchyOrder(order), SceneLayer(layer), Collider2D {
        shape: ColliderShape2D::Ball { radius: 0.25 }, collision_mask: 0, is_sensor, ..Default::default()
    })).id()
}

fn single(entity: Entity, is_sensor: bool) -> PhysicsCapsuleOverlapHit2D {
    PhysicsCapsuleOverlapHit2D { entity, slot: ColliderSlot::Single, is_sensor }
}

fn fixture_a() -> (World, [PhysicsCapsuleOverlapHit2D; 6]) {
    let mut world = World::new();
    reset_physics_2d(&mut world, Default::default());
    let u = single(circle(&mut world, 0.0, 9.0 / 4.0, 12, 0, false), false);
    // Register out of hierarchy order.
    let m = single(circle(&mut world, 0.0, 0.0, 30, 0, false), false);
    let s = single(circle(&mut world, -1.0, 0.0, 15, 0, true), true);
    let d = single(circle(&mut world, 15.0 / 8.0, 1.0, 8, 0, false), false);
    circle(&mut world, 2.0, 1.0, 5, 0, false);
    let t = single(circle(&mut world, 0.0, 5.0 / 4.0, 20, 0, false), false);
    let r = single(circle(&mut world, 9.0 / 4.0, 0.0, 10, 31, false), false);
    circle(&mut world, 37.0 / 16.0, 0.0, 40, 31, false);
    sync_bodies_and_colliders_2d(&mut world);
    (world, [d, r, u, s, t, m])
}

fn query(world: &World, filter: QueryFilter2D) -> Vec<PhysicsCapsuleOverlapHit2D> {
    world.resource::<PhysicsWorld2D>().overlap_capsule(Vec2::ZERO, SIZE, H, 0.0, filter)
}

#[test]
fn ocp_01_to_04_capsule_overlap_geometry_order_and_filter() {
    let (world, [d, r, u, s, t, m]) = fixture_a();
    let physics = world.resource::<PhysicsWorld2D>();
    let states = || physics.collider_set.iter().map(|(handle, collider)| (handle, *collider.position())).collect::<Vec<_>>();
    let events = world.resource::<PhysicsEvents2D>();
    let fixed_step = || sample_physics_2d(&world, &[], &[], &[]).fixed_step;
    let before = (fixed_step(), physics.collider_count(), states(), format!("{events:?}"));
    let default = QueryFilter2D::default();
    let all = QueryFilter2D { include_sensors: true, ..default };
    assert_eq!(query(&world, default), [r, t, m], "OCP-01 default");
    assert_eq!(query(&world, default), [r, t, m], "OCP-01 repeat");
    assert_eq!((fixed_step(), physics.collider_count(), states(), format!("{events:?}")), before, "OCP-01 snapshot");

    for (label, filter, expected) in [
        ("all", all, vec![r, s, t, m]),
        ("bit31", QueryFilter2D { layer_mask: 1 << 31, ..all }, vec![r]),
        ("bit0", QueryFilter2D { layer_mask: 1, ..default }, vec![t, m]),
        ("sensors", QueryFilter2D { layer_mask: 1, include_solids: false, ..all }, vec![s]),
        ("exclude-m", QueryFilter2D { exclude_entity: Some(m.entity), ..all }, vec![r, s, t]),
        ("zero", QueryFilter2D { layer_mask: 0, ..all }, vec![]),
        ("neither", QueryFilter2D { include_solids: false, ..default }, vec![]),
    ] { assert_eq!(query(&world, filter), expected, "OCP-02 {label}"); }

    for (axis, size, angle, expected) in [
        (H, SIZE, 90.0, vec![u, t, m]), (H, SIZE, 450.0, vec![u, t, m]), (H, SIZE, -270.0, vec![u, t, m]),
        (V, Vec2::new(2.0, 4.0), 0.0, vec![u, t, m]), (H, SIZE, 45.0, vec![d, t, m]), (H, SIZE, -45.0, vec![t, m]),
    ] { assert_eq!(physics.overlap_capsule(Vec2::ZERO, size, axis, angle, default), expected, "OCP-03 {axis:?} {angle}"); }
    for axis in [H, V] {
        for angle in [0.0, 33.0] {
            assert_eq!(physics.overlap_capsule(Vec2::ZERO, Vec2::splat(2.0), axis, angle, all), [s, t, m], "OCP-04 {axis:?} {angle}");
        }
    }
}

#[test]
fn ocp_05_capsule_overlap_preserves_distinct_slots() {
    for reverse in [false, true] {
        let mut world = World::new();
        reset_physics_2d(&mut world, Default::default());
        let a = circle(&mut world, 0.0, 0.0, 10, 0, false);
        let z = circle(&mut world, 0.0, 0.0, 10, 0, false);
        let (b, e) = if a.to_bits() < z.to_bits() { (a, z) } else { (z, a) };
        world.entity_mut(e).insert(local(1.0, 0.0));
        let (b, e) = (single(b, false), single(e, false));
        let rects = |rects| TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(rects) };
        let mut chunks = [
            ([-1, 0], rects(vec![([-0.75, 0.0], [0.25, 0.25]), ([-0.125, 0.0], [0.125, 0.25])])),
            ([0, -1], rects(vec![([0.625, 0.0], [0.125, 0.25])])),
        ];
        // Sync in two passes to reverse actual handle registration.
        if reverse { chunks.reverse(); }
        let [first, second] = chunks;
        world.entity_mut(b.entity).insert((TilemapCollider2D { is_sensor: true, geometry_mode: TileColliderGeometryMode::MergedRects,
            ..Default::default() }, ComputedTileColliderChunks2D { chunks: [first].into() }));
        sync_bodies_and_colliders_2d(&mut world);
        world.get_mut::<ComputedTileColliderChunks2D>(b.entity).unwrap().chunks.insert(second.0, second.1);
        sync_bodies_and_colliders_2d(&mut world);
        let chunk = |xy| PhysicsCapsuleOverlapHit2D { slot: ColliderSlot::Chunk(xy), is_sensor: true, ..b };
        let all = QueryFilter2D { include_sensors: true, ..Default::default() };
        assert_eq!(query(&world, all), [b, chunk([-1, 0]), chunk([0, -1]), e], "OCP-05 reverse={reverse}");
        assert_eq!(query(&world, QueryFilter2D::default()), [b, e], "OCP-05 solids");
        assert_eq!(query(&world, QueryFilter2D { exclude_entity: Some(b.entity), ..all }), [e], "OCP-05 exclude B");
    }
}

#[test]
fn ocp_06_to_07_capsule_overlap_sync_and_invalid_inputs() {
    let (mut world, [_, r, _, _, t, m]) = fixture_a();
    let filter = QueryFilter2D::default();
    assert_eq!(query(&world, filter), [r, t, m], "OCP-06 initial");
    assert!(world.despawn(r.entity));
    sync_bodies_and_colliders_2d(&mut world);
    assert_eq!(query(&world, filter), [t, m], "OCP-06 despawn");
    let r2 = single(circle(&mut world, 9.0 / 4.0, 0.0, 10, 31, false), false);
    assert_ne!(r2.entity, r.entity);
    sync_bodies_and_colliders_2d(&mut world);
    assert_eq!(query(&world, filter), [r2, t, m], "OCP-06 replacement");
    let physics = world.resource::<PhysicsWorld2D>();
    assert_eq!(sample_physics_2d(&world, &[], &[], &[]).fixed_step, 0);

    for (center, size, axis, angle) in [
        (Vec2::new(f32::NAN, 0.0), SIZE, H, 0.0), (Vec2::new(0.0, f32::INFINITY), SIZE, H, 0.0),
        (Vec2::ZERO, Vec2::new(f32::INFINITY, 2.0), H, 0.0), (Vec2::ZERO, Vec2::new(4.0, f32::NAN), H, 0.0),
        (Vec2::ZERO, Vec2::new(0.0, 2.0), H, 0.0), (Vec2::ZERO, Vec2::new(4.0, -1.0), H, 0.0),
        (Vec2::ZERO, Vec2::new(2.0, 4.0), H, 0.0), (Vec2::ZERO, SIZE, V, 0.0),
        (Vec2::ZERO, Vec2::new(4.0, f32::from_bits(1)), H, 0.0),
        (Vec2::ZERO, SIZE, H, f32::NAN), (Vec2::ZERO, SIZE, H, f32::NEG_INFINITY),
    ] { assert!(physics.overlap_capsule(center, size, axis, angle, filter).is_empty(), "OCP-07 {center}, {size}, {axis:?}, {angle}"); }
    assert_eq!(query(&world, filter), [r2, t, m], "OCP-07 recovery");
}
