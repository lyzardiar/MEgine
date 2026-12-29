use me_base::Vec3;
use me_ecs::Entity;

/// The first contact between a swept shape and one collider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsShapeCastHit3D {
    pub entity: Entity,
    /// Travel from the start of the cast, in world units.
    pub distance: f32,
    /// Center of the moving shape at impact.
    pub center: Vec3,
    /// Point and outward normal on the hit collider, in world space.
    pub point: Vec3,
    pub normal: Vec3,
    pub is_sensor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsOverlapHit3D {
    pub entity: Entity,
    pub is_sensor: bool,
}

#[cfg(feature = "physics-3d")]
mod runtime {
    use super::*;
    use crate::{ColliderShape3D, PhysicsWorld3D, QueryFilter3D, events2d::order_key, transforms3d::normalized_rotation};
    use me_base::Quat;
    use rapier3d::{
        parry::{bounding_volume::Aabb, query::ShapeCastOptions},
        prelude::{Collider, Pose, QueryFilter, SharedShape},
    };

    impl PhysicsWorld3D {
        /// Sweep a primitive at a constant orientation and return the nearest hit.
        /// A collider intersecting the starting shape is returned at distance zero.
        pub fn shape_cast(
            &self,
            shape: ColliderShape3D,
            origin: Vec3,
            rotation: Quat,
            direction: Vec3,
            max_distance: f32,
            filter: QueryFilter3D,
        ) -> Option<PhysicsShapeCastHit3D> {
            self.shape_cast_all(shape, origin, rotation, direction, max_distance, filter).into_iter().next()
        }

        /// Return one hit per collider, ordered by distance and then by scene order for ties.
        pub fn shape_cast_all(
            &self,
            shape: ColliderShape3D,
            origin: Vec3,
            rotation: Quat,
            direction: Vec3,
            max_distance: f32,
            filter: QueryFilter3D,
        ) -> Vec<PhysicsShapeCastHit3D> {
            if !direction.is_finite() || direction == Vec3::ZERO || !max_distance.is_finite() || max_distance < 0.0 {
                return Vec::new();
            }
            let Some((shape, pose, start)) = query_shape(shape, origin, rotation) else {
                return Vec::new();
            };
            let direction = (direction / direction.abs().max_element()).normalize();
            let travel = direction * max_distance;
            let mins = start.mins + travel.min(Vec3::ZERO);
            let maxs = start.maxs + travel.max(Vec3::ZERO);
            if !mins.is_finite() || !maxs.is_finite() {
                return Vec::new();
            }
            let predicate =
                |handle, collider: &Collider| collider.is_enabled() && self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner));
            let queries = self.broad_phase.as_query_pipeline(
                self.narrow_phase.query_dispatcher(),
                &self.rigid_body_set,
                &self.collider_set,
                QueryFilter { predicate: Some(&predicate), ..Default::default() },
            );
            let options = ShapeCastOptions::with_max_time_of_impact(max_distance);
            let mut hits: Vec<_> = queries
                .intersect_aabb_conservative(Aabb::new(mins, maxs))
                .filter_map(|(handle, collider)| {
                    let target = collider.position();
                    let relative = target.inv_mul(&pose);
                    let velocity = target.rotation.inverse() * direction;
                    let hit = queries.dispatcher.cast_shapes(&relative, velocity, collider.shape(), shape.as_ref(), options).ok()??;
                    let distance = hit.time_of_impact;
                    let center = origin + direction * distance;
                    let point = *target * hit.witness1;
                    if !(0.0..=max_distance).contains(&distance) || !center.is_finite() || !point.is_finite() {
                        return None;
                    }
                    let normal = (target.rotation * hit.normal1).try_normalize().or_else(|| (distance == 0.0).then_some(-direction))?;
                    let owner = self.collider_to_entity[&handle];
                    Some(PhysicsShapeCastHit3D { entity: owner.entity, distance, center, point, normal, is_sensor: owner.is_sensor })
                })
                .collect();
            me_base::sort::sort_unstable_by(&mut hits, |a, b| a.distance.total_cmp(&b.distance));
            let mut remaining = hits.as_mut_slice();
            while let Some(first) = remaining.first() {
                let end = remaining.partition_point(|hit| hit.distance - first.distance <= 1e-6);
                let (group, rest) = remaining.split_at_mut(end);
                me_base::sort::sort_unstable_by_key(group, |hit| order_key(&self.orders, hit.entity));
                remaining = rest;
            }
            hits
        }

        /// Return colliders intersecting the posed primitive, in stable scene order.
        pub fn overlap_shape(&self, shape: ColliderShape3D, origin: Vec3, rotation: Quat, filter: QueryFilter3D) -> Vec<PhysicsOverlapHit3D> {
            let Some((shape, pose, _)) = query_shape(shape, origin, rotation) else {
                return Vec::new();
            };
            let predicate =
                |handle, collider: &Collider| collider.is_enabled() && self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner));
            let queries = self.broad_phase.as_query_pipeline(
                self.narrow_phase.query_dispatcher(),
                &self.rigid_body_set,
                &self.collider_set,
                QueryFilter { predicate: Some(&predicate), ..Default::default() },
            );
            let mut hits: Vec<_> = queries
                .intersect_shape(pose, shape.as_ref())
                .map(|(handle, _)| {
                    let owner = self.collider_to_entity[&handle];
                    PhysicsOverlapHit3D { entity: owner.entity, is_sensor: owner.is_sensor }
                })
                .collect();
            me_base::sort::sort_unstable_by_key(&mut hits, |hit| order_key(&self.orders, hit.entity));
            hits
        }
    }

    fn query_shape(shape: ColliderShape3D, origin: Vec3, rotation: Quat) -> Option<(SharedShape, Pose, Aabb)> {
        if !origin.is_finite() || !shape.is_valid() {
            return None;
        }
        let pose = Pose::from_parts(origin, normalized_rotation(rotation)?);
        let shape = shape.rapier_shape();
        let bounds = shape.compute_aabb(&pose);
        (bounds.mins.is_finite() && bounds.maxs.is_finite()).then_some((shape, pose, bounds))
    }
}
