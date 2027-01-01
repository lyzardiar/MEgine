//! Automatic synchronization of `Collider2D` geometry from `SpriteShape2D`.

use bevy_ecs::prelude::*;
use me_physics::{Collider2D, ColliderShape2D};
use me_render::{SpriteShape2D, SpriteShapeColliderSync};

const MAX_COLLIDER_VERTICES: usize = 64;

/// Build a 2D collider shape from a `SpriteShape2D` according to its `collider_sync` mode.
pub fn build_sprite_shape_collider_shape(shape: &SpriteShape2D) -> Option<ColliderShape2D> {
    match shape.collider_sync {
        SpriteShapeColliderSync::None => None,
        SpriteShapeColliderSync::Edge => {
            let vertices = shape.sample_collider_vertices(MAX_COLLIDER_VERTICES)?;
            me_physics::edge2d::validate_edge(&vertices).ok()?;
            Some(ColliderShape2D::Edge { vertices })
        }
        SpriteShapeColliderSync::Polygon => {
            if !shape.is_closed {
                return None;
            }
            let vertices = shape.sample_collider_vertices(MAX_COLLIDER_VERTICES)?;
            me_physics::polygon2d::validate_polygon(&vertices).ok()?;
            Some(ColliderShape2D::Polygon { vertices })
        }
    }
}

/// Update or insert `Collider2D` on `entity` when `SpriteShape2D.collider_sync != None`
/// and the derived collider shape differs from the current collider shape.
/// Returns `true` if `Collider2D` was inserted or modified.
pub fn sync_sprite_shape_collider_entity(world: &mut World, entity: Entity) -> bool {
    let Some(shape) = world.get::<SpriteShape2D>(entity) else {
        return false;
    };
    if shape.collider_sync == SpriteShapeColliderSync::None {
        return false;
    }
    let Some(next_shape) = build_sprite_shape_collider_shape(shape) else {
        return false;
    };
    if let Some(mut collider) = world.get_mut::<Collider2D>(entity) {
        if collider.shape == next_shape {
            return false;
        }
        collider.shape = next_shape;
        true
    } else {
        world.entity_mut(entity).insert(Collider2D {
            shape: next_shape,
            ..Default::default()
        });
        true
    }
}

/// Synchronize `Collider2D` shapes for all entities with `SpriteShape2D` whose
/// `collider_sync` mode is enabled.
pub fn sync_sprite_shape_colliders_system(world: &mut World) {
    let targets: Vec<Entity> = world
        .query::<(Entity, &SpriteShape2D)>()
        .iter(world)
        .filter(|(_, shape)| shape.collider_sync != SpriteShapeColliderSync::None)
        .map(|(entity, _)| entity)
        .collect();
    for entity in targets {
        let _ = sync_sprite_shape_collider_entity(world, entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::spline_shape_2d::{SplineControlPoint2D, SplineTangentMode};

    fn linear_pt(position: [f32; 2]) -> SplineControlPoint2D {
        SplineControlPoint2D {
            position,
            mode: SplineTangentMode::Linear,
            left_tangent: [0.0, 0.0],
            right_tangent: [0.0, 0.0],
            edge_scale: 1.0,
        }
    }

    #[test]
    fn build_and_sync_sprite_shape_colliders() {
        let none = SpriteShape2D {
            collider_sync: SpriteShapeColliderSync::None,
            ..Default::default()
        };
        assert!(build_sprite_shape_collider_shape(&none).is_none());

        let open_edge = SpriteShape2D {
            is_closed: false,
            control_points: vec![linear_pt([0.0, 0.0]), linear_pt([2.0, 0.5]), linear_pt([4.0, 0.0])],
            collider_sync: SpriteShapeColliderSync::Edge,
            ..Default::default()
        };
        let open_shape = build_sprite_shape_collider_shape(&open_edge).expect("expected open Edge collider");
        assert!(open_shape.is_valid());
        let ColliderShape2D::Edge { vertices: open_verts } = open_shape else {
            panic!("expected open Edge collider");
        };
        assert!(open_verts.len() >= 2);
        assert_ne!(open_verts.first(), open_verts.last());
        assert!(me_physics::edge2d::validate_edge(&open_verts).is_ok());

        let closed_edge = SpriteShape2D {
            is_closed: true,
            collider_sync: SpriteShapeColliderSync::Edge,
            ..Default::default()
        };
        let closed_shape = build_sprite_shape_collider_shape(&closed_edge).expect("expected closed Edge collider");
        assert!(closed_shape.is_valid());
        let ColliderShape2D::Edge { vertices: closed_verts } = closed_shape else {
            panic!("expected closed Edge collider");
        };
        assert!(closed_verts.len() >= 3);
        assert_ne!(closed_verts.first(), closed_verts.last());
        assert!(me_physics::edge2d::validate_edge(&closed_verts).is_ok());

        let closed_poly = SpriteShape2D {
            is_closed: true,
            collider_sync: SpriteShapeColliderSync::Polygon,
            ..Default::default()
        };
        let poly_shape = build_sprite_shape_collider_shape(&closed_poly).expect("expected closed Polygon collider");
        assert!(poly_shape.is_valid());
        let ColliderShape2D::Polygon { vertices: poly_verts } = poly_shape else {
            panic!("expected closed Polygon collider");
        };
        assert!(me_physics::polygon2d::validate_polygon(&poly_verts).is_ok());

        let open_poly = SpriteShape2D {
            is_closed: false,
            control_points: vec![linear_pt([0.0, 0.0]), linear_pt([2.0, 0.0])],
            collider_sync: SpriteShapeColliderSync::Polygon,
            ..Default::default()
        };
        assert!(build_sprite_shape_collider_shape(&open_poly).is_none());

        let mut world = World::new();
        let entity = world.spawn(closed_poly.clone()).id();
        assert!(sync_sprite_shape_collider_entity(&mut world, entity));
        assert!(matches!(
            world.get::<Collider2D>(entity).map(|c| &c.shape),
            Some(ColliderShape2D::Polygon { .. })
        ));
        assert!(!sync_sprite_shape_collider_entity(&mut world, entity));

        *world.get_mut::<SpriteShape2D>(entity).unwrap() = closed_edge;
        sync_sprite_shape_colliders_system(&mut world);
        let synced_closed_edge = &world.get::<Collider2D>(entity).unwrap().shape;
        assert!(matches!(synced_closed_edge, ColliderShape2D::Edge { .. }));
        assert!(synced_closed_edge.is_valid());

        *world.get_mut::<SpriteShape2D>(entity).unwrap() = open_edge;
        sync_sprite_shape_colliders_system(&mut world);
        let synced_open_edge = &world.get::<Collider2D>(entity).unwrap().shape;
        assert!(matches!(synced_open_edge, ColliderShape2D::Edge { .. }));
        assert!(synced_open_edge.is_valid());
    }
}
