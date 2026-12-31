use crate::{PhysicsWorld3D, events2d::order_key, world3d::ColliderOwner3D};
use me_base::Vec3;
use me_ecs::Entity;
use rapier3d::prelude::{Collider, QueryFilter, Ray};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter3D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

impl Default for QueryFilter3D {
    fn default() -> Self {
        Self { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None }
    }
}

impl QueryFilter3D {
    pub(crate) fn accepts(self, owner: ColliderOwner3D) -> bool {
        owner.groups.memberships.bits() & self.layer_mask != 0
            && self.exclude_entity != Some(owner.entity)
            && if owner.is_sensor { self.include_sensors } else { self.include_solids }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsRayHit3D {
    /// Every hit is bound to an entity. The optional type preserves the original API.
    pub entity: Option<Entity>,
    pub toi: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub is_sensor: bool,
}

impl PhysicsWorld3D {
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_toi: f32) -> Option<PhysicsRayHit3D> {
        self.raycast_filtered(origin, dir, max_toi, true, QueryFilter3D::default())
    }

    pub fn raycast_filtered(&self, origin: Vec3, dir: Vec3, max_toi: f32, solid: bool, filter: QueryFilter3D) -> Option<PhysicsRayHit3D> {
        self.raycast_all(origin, dir, max_toi, solid, filter).into_iter().next()
    }

    /// Test for any accepted hit without collecting or sorting all intersections.
    pub fn intersects_ray_filtered(&self, origin: Vec3, dir: Vec3, max_toi: f32, solid: bool, filter: QueryFilter3D, accepts: impl Fn(Entity) -> bool) -> bool {
        let Some(ray) = checked_ray(origin, dir, max_toi) else { return false; };
        let predicate = |handle, _: &Collider| self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner) && accepts(owner.entity));
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        queries.intersect_ray(ray, max_toi, solid).any(|(_, _, hit)| (0.0..=max_toi).contains(&hit.time_of_impact))
    }

    pub fn raycast_all(&self, origin: Vec3, dir: Vec3, max_toi: f32, solid: bool, filter: QueryFilter3D) -> Vec<PhysicsRayHit3D> {
        let Some(ray) = checked_ray(origin, dir, max_toi) else { return Vec::new(); };
        let dir = ray.dir;
        let predicate = |handle, _: &Collider| self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner));
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let mut hits: Vec<_> = queries.intersect_ray(ray, max_toi, solid).filter_map(|(handle, collider, intersection)| {
            let toi = intersection.time_of_impact;
            let point = ray.point_at(toi);
            if !(0.0..=max_toi).contains(&toi) || !point.is_finite() { return None; }
            let owner = self.collider_to_entity[&handle];
            let normal = if solid && toi == 0.0 {
                -dir
            } else if !solid && toi > 0.0 && intersection.normal.dot(dir) < 0.0 && collider.shape().contains_point(collider.position(), origin) {
                -intersection.normal
            } else {
                intersection.normal
            };
            Some((owner.entity, PhysicsRayHit3D { entity: Some(owner.entity), toi, point, normal, is_sensor: owner.is_sensor }))
        }).collect();
        me_base::sort::sort_unstable_by(&mut hits, |(_, a), (_, b)| a.toi.total_cmp(&b.toi));
        let mut remaining = hits.as_mut_slice();
        while let Some((_, first)) = remaining.first() {
            let end = remaining.partition_point(|(_, hit)| hit.toi - first.toi <= 1e-6);
            let (group, rest) = remaining.split_at_mut(end);
            me_base::sort::sort_unstable_by_key(group, |&(entity, _)| order_key(&self.orders, entity));
            remaining = rest;
        }
        hits.into_iter().map(|(_, hit)| hit).collect()
    }

    pub fn intersect_point(&self, point: Vec3, filter: QueryFilter3D) -> Vec<Entity> {
        if !point.is_finite() { return Vec::new(); }
        let predicate = |handle, _: &Collider| self.collider_to_entity.get(&handle).is_some_and(|owner| filter.accepts(*owner));
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let mut hits: Vec<_> = queries.intersect_point(point).map(|(handle, _)| self.collider_to_entity[&handle].entity).collect();
        me_base::sort::sort_unstable_by_key(&mut hits, |&entity| order_key(&self.orders, entity));
        hits
    }
}

fn checked_ray(origin: Vec3, direction: Vec3, max_toi: f32) -> Option<Ray> {
    if !origin.is_finite() || !direction.is_finite() || direction == Vec3::ZERO || !max_toi.is_finite() || max_toi < 0.0 { return None; }
    Some(Ray::new(origin, (direction / direction.abs().max_element()).normalize()))
}
