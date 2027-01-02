use super::{ColliderSlot, PhysicsWorld2D};
use crate::colliders2d::Geometry;
use me_base::Vec2;
use me_ecs::Entity;
use rapier2d::{glamx::glam::DVec2, prelude::{ColliderHandle, Pose}};
use std::{num::NonZeroU64, sync::atomic::{AtomicU64, Ordering}};

mod geometry;
#[cfg(any(test, feature = "qa-harness"))]
pub mod replay;

use geometry::DistanceShape;

static LAST_SESSION: AtomicU64 = AtomicU64::new(0);

/// A published single collider in one runtime physics session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColliderDistanceRef2D {
    session: NonZeroU64,
    entity: Entity,
    handle: ColliderHandle,
}

/// World XY boundary witnesses and signed distance. Check `is_valid` before using the result.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColliderDistance2D {
    pub is_valid: bool,
    pub is_overlapped: bool,
    pub point_a: Vec2,
    pub point_b: Vec2,
    pub normal: Vec2,
    pub distance: f32,
}

impl PhysicsWorld2D {
    pub(super) fn publish_collider_distances(&mut self) {
        self.distance_session.get_or_insert_with(|| {
            let previous = LAST_SESSION.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .expect("2D physics session IDs exhausted");
            NonZeroU64::new(previous + 1).unwrap()
        });
    }

    /// Get a reference to the entity's supported collider in the latest runtime publication.
    pub fn collider_distance_ref(&self, entity: Entity) -> Option<ColliderDistanceRef2D> {
        let session = self.distance_session?;
        let handle = self.entity_to_colliders.get(&entity)?.get(&ColliderSlot::Single)?.handle;
        let reference = ColliderDistanceRef2D { session, entity, handle };
        self.distance_shape(reference)?;
        Some(reference)
    }

    /// Read both colliders from the same publication without advancing or changing the simulation.
    pub fn collider_distance(&self, a: ColliderDistanceRef2D, b: ColliderDistanceRef2D) -> ColliderDistance2D {
        if a.entity == b.entity { return ColliderDistance2D::default(); }
        let reversed = a.entity.to_bits() > b.entity.to_bits();
        let (first, second) = if reversed { (b, a) } else { (a, b) };
        let (Some(first), Some(second)) = (self.distance_shape(first), self.distance_shape(second)) else {
            return ColliderDistance2D::default();
        };
        let mut result = geometry::distance(&first, &second);
        if reversed && result.is_valid {
            std::mem::swap(&mut result.point_a, &mut result.point_b);
            result.normal = -result.normal;
        }
        result
    }

    fn distance_shape(&self, reference: ColliderDistanceRef2D) -> Option<DistanceShape> {
        if Some(reference.session) != self.distance_session { return None; }
        let binding = self.entity_to_colliders.get(&reference.entity)?.get(&ColliderSlot::Single)?;
        // The generational Rapier handle changes whenever the published slot is replaced.
        if binding.handle != reference.handle || !matches!(binding.spec.geometry, Geometry::Single(_) | Geometry::Polygon(_)) { return None; }
        let owner = self.collider_to_entity.get(&binding.handle)?;
        if owner.entity != reference.entity || owner.slot != ColliderSlot::Single { return None; }
        let collider = self.collider_set.get(binding.handle)?;
        if !collider.is_enabled() { return None; }
        let (origin, x) = if let Some(parent) = collider.parent() {
            let (origin, x) = distance_frame(self.rigid_body_set.get(parent)?.position())?;
            let (offset, local_x) = distance_frame(collider.position_wrt_parent()?)?;
            (origin + x.rotate(offset), x.rotate(local_x))
        } else {
            distance_frame(collider.position())?
        };
        let shape = collider.shape();
        let (mut points, radius) = if let Some(ball) = shape.as_ball() {
            (vec![DVec2::ZERO], f64::from(ball.radius))
        } else if let Some(capsule) = shape.as_capsule() {
            (vec![capsule.segment.a.as_dvec2(), capsule.segment.b.as_dvec2()], f64::from(capsule.radius))
        } else if let Some(cuboid) = shape.as_cuboid() {
            let DVec2 { x, y } = cuboid.half_extents.as_dvec2();
            (vec![DVec2::new(-x, -y), DVec2::new(x, -y), DVec2::new(x, y), DVec2::new(-x, y)], 0.0)
        } else if let Some(polygon) = shape.as_convex_polygon() {
            (polygon.points().iter().map(|point| point.as_dvec2()).collect(), 0.0)
        } else {
            return None;
        };
        points.iter_mut().for_each(|point| *point = x.rotate(*point));
        DistanceShape::new(origin, points, radius)
    }
}

fn distance_frame(pose: &Pose) -> Option<(DVec2, DVec2)> {
    let origin = pose.translation.as_dvec2();
    let x = (pose.rotation * Vec2::X).as_dvec2().try_normalize()?;
    origin.is_finite().then_some((origin, x))
}
