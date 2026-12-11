use super::*;
use crate::{Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, ParticleQuerySnapshot2D, PhysicsEvents2D, RigidBody2D, SceneLayer,
    TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TilemapCollider2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_base::Vec3;
use me_ecs::{LocalTransform, World};
use rapier2d::prelude::{ColliderBuilder, IntegrationParameters, SharedShape};

fn local(x: f32, y: f32) -> LocalTransform { LocalTransform::from_translation(Vec3::new(x, y, 0.0)) }

fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() <= 1e-4, "expected {expected}, got {actual}");
}

fn register(physics: &mut PhysicsWorld2D, entity: Entity, slot: ParticleColliderSlot2D, pose: Pose, shape: SharedShape) -> ColliderHandle {
    let handle = physics.collider_set.insert(ColliderBuilder::new(shape).position(pose).build());
    physics.collider_to_entity.insert(handle, ColliderOwner { entity, group: 1, is_sensor: false, slot, particle_enabled: true, sensor_generation: 0 });
    physics.broad_phase.set_aabb(&IntegrationParameters::default(), handle, physics.collider_set[handle].compute_aabb());
    handle
}

#[test]
fn particle_sweep_hits_thin_wall_and_filters_sensor_layer_and_disabled_body() {
    let mut world = World::new();
    reset_physics_2d(&mut world, Default::default());
    let thin_wall = Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.02, 2.0] }, collision_mask: 0, ..Default::default() };
    let sensor = world.spawn((local(2.0, 0.0), SceneLayer(31), Collider2D { is_sensor: true, ..thin_wall.clone() })).id();
    let wrong_layer = world.spawn((local(3.0, 0.0), SceneLayer(1), thin_wall.clone())).id();
    let disabled = world.spawn((local(4.0, 0.0), SceneLayer(31), thin_wall.clone(), RigidBody2D { enabled: false, ..Default::default() })).id();
    let target = world.spawn((local(5.0, 0.0), SceneLayer(40), thin_wall)).id();
    sync_bodies_and_colliders_2d(&mut world);
    let physics = world.resource::<PhysicsWorld2D>();
    let filter = QueryFilter2D { layer_mask: 1 << 31, ..Default::default() };
    let layers = physics.particle_collision_layers_2d();
    assert_eq!(layers.solid_mask(), (1 << 31) | (1 << 1));
    assert_eq!((layers.solid_by_layer[31], layers.sensor_by_layer[31]), (1, 1));
    assert!(physics.has_solid_particle_colliders_2d());
    for radius in [0.0, EPS_RADIUS, 0.1] {
        let hit = physics.sweep_particle_2d(Vec2::ZERO, Vec2::new(1000.0, 0.0), radius, filter).unwrap();
        assert_eq!(hit.entity, target);
        assert_eq!(hit.normal, Vec2::NEG_X);
        close(hit.point.x, 4.98);
        close(hit.toi, 4.98 - if radius > EPS_RADIUS { radius } else { 0.0 });
    }
    assert_eq!(physics.raycast(Vec2::ZERO, Vec2::X, 1000.0, true, filter).unwrap().entity, disabled);
    assert!(physics.sweep_particle_2d(Vec2::ZERO, Vec2::X * 1000.0, 0.0, QueryFilter2D { layer_mask: 0, ..filter }).is_none());
    assert_eq!(physics.sweep_particle_2d(Vec2::ZERO, Vec2::X * 1000.0, 0.1,
        QueryFilter2D { layer_mask: 1 << 1, ..filter }).unwrap().entity, wrong_layer);
    assert!(world.despawn(target));
    sync_bodies_and_colliders_2d(&mut world);
    let physics = world.resource::<PhysicsWorld2D>();
    assert_eq!(physics.particle_collision_layers_2d().sensor_by_layer[31], 1);
    assert!(physics.sweep_particle_2d(Vec2::ZERO, Vec2::X * 1000.0, 0.1, filter).is_none());
    assert!(world.despawn(sensor));
    sync_bodies_and_colliders_2d(&mut world);
    assert_eq!(world.resource::<PhysicsWorld2D>().particle_collision_layers_2d().sensor_by_layer[31], 0);
}

#[test]
fn particle_sweep_overlap_projects_inside_and_outside_and_skips_static_motion() {
    let mut physics = PhysicsWorld2D::default();
    let entity = Entity::from_raw_u32(1).unwrap();
    register(&mut physics, entity, ParticleColliderSlot2D::Single, Pose::IDENTITY, SharedShape::cuboid(1.0, 2.0));
    for (x, radius, inside) in [(0.9, 0.0, true), (0.9, 0.1, true), (1.05, 0.1, false)] {
        let center = Vec2::new(x, 0.0);
        let hit = physics.sweep_particle_2d(center, Vec2::NEG_X, radius, QueryFilter2D::default()).unwrap();
        assert_eq!((hit.entity, hit.toi, hit.point), (entity, 0.0, center));
        let surface = physics.project_particle_overlap_2d(&hit, center).unwrap();
        assert_eq!(surface.is_inside, inside);
        assert!((surface.point - Vec2::X).length() <= 1e-6);
    }
    for displacement in [Vec2::ZERO, Vec2::X * EPS_DISPLACEMENT, Vec2::splat(f32::NAN)] {
        assert!(physics.sweep_particle_2d(Vec2::ZERO, displacement, 0.1, QueryFilter2D::default()).is_none());
    }
    let huge = physics.sweep_particle_2d(Vec2::new(-2.0, 0.0), Vec2::X * 1e20, 0.0, QueryFilter2D::default()).unwrap();
    close(huge.toi, 1.0);
    assert!(physics.project_particle_overlap_2d(&huge, huge.point).is_none());
}

#[test]
fn particle_sweep_window_is_anchored_to_all_finite_distances_before_ordering() {
    let mut physics = PhysicsWorld2D::default();
    let mut candidates: Vec<_> = [0.0, 0.5e-6, 0.75e-6, 1.5e-6, f32::NAN, f32::INFINITY, -1.0, 2.0]
        .into_iter().enumerate().map(|(index, offset)| {
            let entity = Entity::from_raw_u32(index as u32).unwrap();
            let handle = register(&mut physics, entity, ParticleColliderSlot2D::Single, Pose::IDENTITY, SharedShape::ball(1.0));
            let order = [9, 5, 7, 1, 0, 0, 0, 0][index];
            physics.orders.insert(entity, order);
            Candidate { handle, part: 0, toi: 0.2 + offset, normal: if index == 1 { Vec2::NEG_Y } else { Vec2::NEG_X } }
        }).collect();
    let expected = candidates[1];
    for _ in 0..candidates.len() {
        for _ in 0..2 {
            let winner = select_hit(&candidates, 1.0, &physics.collider_to_entity, &physics.orders).unwrap();
            assert_eq!((winner.handle, winner.toi, winner.normal), (expected.handle, expected.toi, expected.normal));
            candidates.reverse();
        }
        candidates.rotate_left(1);
    }
}

#[test]
fn particle_sweep_world_ties_keep_the_winning_entity_and_sub_shape_under_reverse_registration() {
    let a = Entity::from_raw_u32(1).unwrap();
    let b = Entity::from_raw_u32(2).unwrap();
    let wall = SharedShape::cuboid(0.05, 2.0);
    let compound = SharedShape::compound(vec![
        (Pose::translation(0.2, 0.0), wall.clone()),
        (Pose::translation(0.2, 0.0), wall.clone()),
    ]);
    for reverse in [false, true] {
        let mut physics = PhysicsWorld2D::default();
        let mut entries = [(a, compound.clone()), (b, compound.clone())];
        if reverse { entries.reverse(); }
        for (entity, shape) in entries {
            register(&mut physics, entity, ParticleColliderSlot2D::Chunk([0, 0]), Pose::IDENTITY, shape);
        }
        physics.orders.extend([(a, 2), (b, 1)]);
        for radius in [0.0, 0.1] {
            let hit = physics.sweep_particle_2d(Vec2::ZERO, Vec2::X, radius, QueryFilter2D::default()).unwrap();
            assert_eq!((hit.entity, hit.sub_shape_index, hit.normal), (b, 0, Vec2::NEG_X));
            close(hit.toi, 0.15 - radius);
        }

        let mut chunks = [ParticleColliderSlot2D::Chunk([-1, 0]), ParticleColliderSlot2D::Chunk([1, -1])];
        if reverse { chunks.reverse(); }
        for slot in chunks {
            register(&mut physics, b, slot, Pose::IDENTITY, compound.clone());
        }
        let hit = physics.sweep_particle_2d(Vec2::ZERO, Vec2::X, 0.1, QueryFilter2D::default()).unwrap();
        assert_eq!((hit.slot, hit.sub_shape_index), (ParticleColliderSlot2D::Chunk([1, -1]), 0));
    }
}

#[test]
fn particle_sweep_polyline_is_two_sided_and_sub_shape_order_is_stable() {
    let entity = Entity::from_raw_u32(1).unwrap();
    let mut physics = PhysicsWorld2D::default();
    let contour = SharedShape::polyline(vec![Vec2::NEG_X, Vec2::ZERO, Vec2::X], Some(vec![[0, 1], [1, 2]]));
    register(&mut physics, entity, ParticleColliderSlot2D::Chunk([3, 4]), Pose::IDENTITY, contour);
    for sign in [-1.0, 1.0] {
        for radius in [0.0, 0.1] {
            let normal = Vec2::Y * sign;
            let hit = physics.sweep_particle_2d(normal, -normal * 2.0, radius, QueryFilter2D::default()).unwrap();
            assert_eq!(hit.sub_shape_index, 0, "{hit:?}");
            assert!((hit.normal - normal).length() <= 1e-5, "{hit:?}");
            close(hit.toi, 1.0 - radius);
            close(hit.point.y, 0.0);
        }
    }
}

#[test]
fn particle_sweep_tile_seam_reflects_once_and_snapshot_uses_the_same_geometry() {
    let mut world = World::new();
    reset_physics_2d(&mut world, Default::default());
    let chunks = ComputedTileColliderChunks2D { chunks: [
        ([0, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([-0.5, 0.0], [0.5, 0.2])]) }),
        ([1, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([0.5, 0.0], [0.5, 0.2])]) }),
    ].into() };
    let tiles = world.spawn((local(0.0, 0.0), TilemapCollider2D { geometry_mode: TileColliderGeometryMode::MergedRects, ..Default::default() }, chunks)).id();
    sync_bodies_and_colliders_2d(&mut world);
    let snapshot = ParticleQuerySnapshot2D::capture(&mut world);
    let filter = QueryFilter2D::default();
    let start = Vec2::Y;
    let physics = world.resource::<PhysicsWorld2D>();
    for radius in [0.0, 0.1] {
        let hit = physics.sweep_particle_2d(start, Vec2::NEG_Y * 2.0, radius, filter).unwrap();
        assert_eq!((hit.entity, hit.slot, hit.sub_shape_index), (tiles, ParticleColliderSlot2D::Chunk([0, 0]), 0), "radius {radius}: {hit:?}");
        assert!((hit.normal - Vec2::Y).length() <= 1e-5, "{hit:?}");
        close(hit.point.y, 0.2);
        close(hit.toi, 0.8 - radius);
        let safe = hit.point + hit.normal * (radius + 1e-4);
        assert!(physics.sweep_particle_2d(safe, Vec2::Y, radius, filter).is_none());
        let preview_hit = snapshot.queries().sweep_particle_2d(start, Vec2::NEG_Y * 2.0, radius, filter).unwrap();
        assert_eq!((preview_hit.entity, preview_hit.slot, preview_hit.toi, preview_hit.point, preview_hit.normal),
            (hit.entity, hit.slot, hit.toi, hit.point, hit.normal));
    }
    assert_eq!(physics.particle_collision_layers_2d().solid_by_layer[0], 1);
    assert_eq!(physics.particle_collision_layers_2d().solid_tilemaps_by_layer[0], 1);
    assert!(world.resource::<PhysicsEvents2D>().collisions.is_empty());
    world.get_mut::<LocalTransform>(tiles).unwrap().translation[0] = 10.0;
    let moved = ParticleQuerySnapshot2D::capture(&mut world);
    assert!(moved.queries().sweep_particle_2d(start, Vec2::NEG_Y * 2.0, 0.1, filter).is_none());
    assert!(snapshot.queries().sweep_particle_2d(start, Vec2::NEG_Y * 2.0, 0.1, filter).is_some());
    assert!(world.resource::<PhysicsWorld2D>().sweep_particle_2d(start, Vec2::NEG_Y * 2.0, 0.1, filter).is_some());
}
