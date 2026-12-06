use crate::{PhysicsWorld2D, events2d::order_key, world2d::ColliderOwner};
use me_base::Vec2;
use me_ecs::Entity;
use rapier2d::{parry::bounding_volume::Aabb, prelude::{Collider, ColliderHandle, QueryFilter, Ray}};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter2D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

impl Default for QueryFilter2D {
    fn default() -> Self {
        Self { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None }
    }
}

impl QueryFilter2D {
    fn accepts(self, owner: ColliderOwner) -> bool {
        owner.group & self.layer_mask != 0
            && self.exclude_entity != Some(owner.entity)
            && if owner.is_sensor { self.include_sensors } else { self.include_solids }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsRayHit2D {
    pub entity: Entity,
    pub toi: f32,
    pub point: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

impl PhysicsWorld2D {
    /// Probe the sole of each solid collider owned by the dynamic body.
    pub fn body_grounded(&self, entity: Entity) -> bool {
        if self.body_velocity(entity).is_none() { return false; }
        self.collider_handles(entity).any(|handle| {
            let collider = &self.collider_set[handle];
            if collider.is_sensor() { return false; }
            let bounds = collider.compute_aabb();
            let origin = Vec2::new(bounds.center().x, bounds.mins.y + 0.025);
            let filter = QueryFilter2D { exclude_entity: Some(entity), layer_mask: collider.collision_groups().filter.bits(), ..Default::default() };
            self.raycast(origin, Vec2::NEG_Y, 0.09, true, filter).is_some_and(|hit| hit.normal.y > 0.5)
        })
    }

    pub fn raycast(&self, origin: Vec2, dir: Vec2, max_toi: f32, solid: bool, filter: QueryFilter2D) -> Option<PhysicsRayHit2D> {
        let hits = self.raycast_all(origin, dir, max_toi, solid, filter);
        let earliest = hits.first()?.toi;
        hits.into_iter().take_while(|hit| hit.toi - earliest <= 1e-6).min_by_key(|hit| order_key(&self.orders, hit.entity))
    }

    pub fn raycast_all(&self, origin: Vec2, dir: Vec2, max_toi: f32, solid: bool, filter: QueryFilter2D) -> Vec<PhysicsRayHit2D> {
        if !origin.is_finite() || !dir.is_finite() || !max_toi.is_finite() || max_toi < 0.0 || dir.length_squared() < 1e-12 {
            return Vec::new();
        }
        // Rescale before normalization so finite directions near f32::MAX work too.
        let dir = (dir / dir.abs().max_element()).normalize();
        let ray = Ray::new(origin, dir);
        let predicate = |handle, _: &Collider| !self.has_boundary(handle) && self.accepts_query(handle, filter);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let mut hits: Vec<_> = queries.intersect_ray(ray, max_toi, solid).filter_map(|(handle, _, intersection)| {
            let toi = intersection.time_of_impact;
            let point = ray.point_at(toi);
            if !(0.0..=max_toi).contains(&toi) || !point.is_finite() {
                return None;
            }
            let owner = self.collider_to_entity[&handle];
            let normal = if solid && toi == 0.0 { -dir } else { intersection.normal };
            Some((handle, PhysicsRayHit2D { entity: owner.entity, toi, point, normal, is_sensor: owner.is_sensor }))
        }).collect();
        if !self.polygon_colliders.is_empty() || !self.composite_colliders.is_empty() || !self.edge_colliders.is_empty() {
            let end = ray.point_at(max_toi).clamp(Vec2::splat(-f32::MAX), Vec2::splat(f32::MAX));
            self.for_each_boundary_candidate(Aabb::new(origin.min(end), origin.max(end)), filter, |handle, collider| {
                let hit = if let Some(edge) = self.edge_colliders.get(&handle) { edge.cast_ray(*collider.position(), origin, dir, max_toi) }
                    else if let Some(composite) = self.composite_colliders.get(&handle) { composite.cast_ray(origin, dir, max_toi, solid) }
                    else { self.polygon_colliders[&handle].cast_ray(*collider.position(), origin, dir, max_toi, solid) };
                if let Some((toi, normal)) = hit {
                    let point = ray.point_at(toi);
                    let owner = self.collider_to_entity[&handle];
                    if point.is_finite() { hits.push((handle, PhysicsRayHit2D { entity: owner.entity, toi, point, normal, is_sensor: owner.is_sensor })); }
                }
            });
        }
        hits.sort_unstable_by(|(a_handle, a), (b_handle, b)| {
            a.toi.total_cmp(&b.toi).then_with(|| order_key(&self.orders, a.entity).cmp(&order_key(&self.orders, b.entity)))
                .then_with(|| a_handle.into_raw_parts().cmp(&b_handle.into_raw_parts()))
        });
        let mut seen = HashSet::new();
        hits.into_iter().filter_map(|(_, hit)| seen.insert(hit.entity).then_some(hit)).collect()
    }

    pub fn intersect_point(&self, point: Vec2, filter: QueryFilter2D) -> Vec<Entity> {
        if !point.is_finite() {
            return Vec::new();
        }
        let predicate = |handle, _: &Collider| !self.has_boundary(handle) && self.accepts_query(handle, filter);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let mut hits: Vec<_> = queries.intersect_point(point).map(|(handle, _)| self.collider_to_entity[&handle].entity).collect();
        if !self.polygon_colliders.is_empty() || !self.composite_colliders.is_empty() || !self.edge_colliders.is_empty() {
            let tolerance = crate::edge2d::POINT_TOLERANCE;
            let margin = if self.edge_colliders.is_empty() { Vec2::ZERO } else { Vec2::splat(tolerance) };
            self.for_each_boundary_candidate(Aabb::new(point - margin, point + margin), filter, |handle, collider| {
                let contains = if let Some(edge) = self.edge_colliders.get(&handle) { edge.contains_point(*collider.position(), point, f64::from(tolerance)) }
                    else if let Some(composite) = self.composite_colliders.get(&handle) { composite.contains_point(point) }
                    else { self.polygon_colliders[&handle].contains_point(*collider.position(), point) };
                if contains { hits.push(self.collider_to_entity[&handle].entity); }
            });
        }
        hits.sort_unstable_by_key(|&entity| order_key(&self.orders, entity));
        hits.dedup();
        hits
    }

    pub(crate) fn accepts_query(&self, handle: ColliderHandle, filter: QueryFilter2D) -> bool {
        self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner))
    }

    fn for_each_boundary_candidate(&self, aabb: Aabb, filter: QueryFilter2D, mut visit: impl FnMut(ColliderHandle, &Collider)) {
        let predicate = |handle, _: &Collider| self.has_boundary(handle) && self.accepts_query(handle, filter);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        for (handle, collider) in queries.intersect_aabb_conservative(aabb) { visit(handle, collider); }
    }
}
