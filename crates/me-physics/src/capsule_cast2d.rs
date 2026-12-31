use crate::{ColliderSlot, PhysicsWorld2D, QueryFilter2D, events2d::order_key};
use me_base::Vec2;
use me_ecs::Entity;
use rapier2d::glamx::glam::DVec2;
use rapier2d::{parry::{bounding_volume::Aabb, shape::Shape}, prelude::{Collider, ColliderHandle, Pose, QueryFilter}};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapsuleAxis2D {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsCapsuleCastHit2D {
    pub entity: Entity,
    pub distance: f32,
    pub center: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

impl PhysicsWorld2D {
    /// Whether this tilemap chunk currently publishes a fixed solid collider.
    pub fn has_static_tilemap_chunk(&self, entity: Entity, chunk: [i32; 2], filter: QueryFilter2D) -> bool {
        self.chunk_collider_handle(entity, chunk).is_some_and(|handle| {
            self.accepts_query(handle, filter) && self.collider_set.get(handle).is_some_and(|collider| self.is_static_solid(collider))
        })
    }

    fn is_static_solid(&self, collider: &Collider) -> bool {
        collider.is_enabled() && !collider.is_sensor() && collider.parent().is_none_or(|parent| self.rigid_body_set.get(parent).is_some_and(|body| body.is_fixed()))
    }

    /// Check a closed segment swept by a disk against enabled, fixed, non-sensor colliders.
    /// Returns None if the input is invalid or the caller's remaining work budget runs out.
    pub fn static_segment_blocked(&self, start: Vec2, end: Vec2, radius: f32, filter: QueryFilter2D, budget: &mut usize, accepts: impl Fn(Entity) -> bool) -> Option<bool> {
        if !start.is_finite() || !end.is_finite() || !radius.is_finite() || radius < 0.0 { return None; }
        let origin = start.as_dvec2();
        let delta = end.as_dvec2() - origin;
        let direction = if delta == DVec2::ZERO { DVec2::X } else { delta.normalize() };
        let to_sweep = |v: DVec2| DVec2::new(direction.dot(v), direction.perp_dot(v));
        let sweep = Sweep { offset: DVec2::ZERO, radius: f64::from(radius), limit: delta.length() };
        let min = start.min(end).as_dvec2() - DVec2::splat(sweep.radius);
        let max = start.max(end).as_dvec2() + DVec2::splat(sweep.radius);
        let (min, max) = (min.as_vec2(), max.as_vec2());
        let bounds = Aabb::new(Vec2::new(min.x.next_down(), min.y.next_down()).max(Vec2::splat(f32::MIN)), Vec2::new(max.x.next_up(), max.y.next_up()).min(Vec2::splat(f32::MAX)));
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set, &self.collider_set, QueryFilter::default());
        for (handle, collider) in queries.intersect_aabb_conservative(bounds) {
            spend(budget, 1)?;
            if !self.is_static_solid(collider) || !self.accepts_query(handle, filter) || !accepts(self.collider_to_entity[&handle].entity) { continue; }
            let pose = collider.position();
            let target = Frame { origin: to_sweep(pose.translation.as_dvec2() - origin), x: to_sweep((pose.rotation * Vec2::X).as_dvec2()) };
            if let Some(edge) = self.edge_colliders.get(&handle) {
                for (a, b) in edge.local_segments() {
                    spend(budget, 1)?;
                    if sweep.cast_core([target.point(a), target.point(b)], 0.0).is_some() { return Some(true); }
                }
            } else if sweep.blocks_shape(target, collider.shape(), budget)? { return Some(true); }
        }
        Some(false)
    }

    /// Sweep a capsule of full width and height at a fixed counterclockwise angle.
    /// The inclusive limit and the returned distance are in world units.
    pub fn capsule_cast(&self, origin: Vec2, size: Vec2, axis: CapsuleAxis2D, angle_degrees: f32, direction: Vec2, max_distance: f32, filter: QueryFilter2D) -> Option<PhysicsCapsuleCastHit2D> {
        let capsule = Capsule::new(origin, size, axis, angle_degrees)?;
        if !direction.is_finite() || !max_distance.is_finite() || max_distance < 0.0 { return None; }
        let direction = direction.as_dvec2();
        // Squaring any finite f32 direction is safe after promotion to f64.
        if direction.length_squared() < 1e-12 { return None; }
        let direction = direction.normalize();
        let origin = capsule.center;
        let mut hits = HashMap::new();
        self.visit_capsule_contacts(capsule, direction, f64::from(max_distance), filter, |handle, contact| {
            let owner = self.collider_to_entity[&handle];
            let key = handle.into_raw_parts();
            let candidate = (contact, key, owner.is_sensor);
            let best = hits.entry(owner.entity).or_insert(candidate);
            if (contact.distance, key) < (best.0.distance, best.1) { *best = candidate; }
        });
        let earliest = hits.values().map(|(hit, _, _)| hit.distance).reduce(f64::min)?;
        let (entity, (hit, _, is_sensor)) = hits.into_iter().filter(|(_, (hit, _, _))| hit.distance - earliest <= 1e-6)
            .min_by_key(|(entity, _)| order_key(&self.orders, *entity))?;
        let center = (origin + direction * hit.distance).as_vec2();
        center.is_finite().then_some(PhysicsCapsuleCastHit2D {
            entity, distance: hit.distance as f32, center, normal: direction.rotate(hit.normal).as_vec2(), is_sensor,
        })
    }

    /// Return one hit per overlapping collider slot, ordered by hierarchy, entity and slot.
    pub fn overlap_capsule(&self, center: Vec2, size: Vec2, axis: CapsuleAxis2D, angle_degrees: f32, filter: QueryFilter2D) -> Vec<PhysicsCapsuleOverlapHit2D> {
        let Some(capsule) = Capsule::new(center, size, axis, angle_degrees) else { return Vec::new(); };
        let mut hits = Vec::new();
        self.visit_capsule_contacts(capsule, DVec2::X, 0.0, filter, |handle, _| {
            let owner = self.collider_to_entity[&handle];
            hits.push(PhysicsCapsuleOverlapHit2D { entity: owner.entity, slot: owner.slot, is_sensor: owner.is_sensor });
        });
        me_base::sort::sort_unstable_by_key(&mut hits, |hit| (order_key(&self.orders, hit.entity), hit.slot));
        hits.dedup_by_key(|hit| (hit.entity, hit.slot));
        hits
    }

    fn visit_capsule_contacts(&self, capsule: Capsule, direction: DVec2, limit: f64, filter: QueryFilter2D, mut visit: impl FnMut(ColliderHandle, Contact)) {
        let origin = capsule.center;
        let to_sweep = |v: DVec2| DVec2::new(direction.dot(v), direction.perp_dot(v));
        let sweep = Sweep { offset: to_sweep(capsule.offset), radius: capsule.radius, limit };
        let extent = capsule.offset.abs() + DVec2::splat(sweep.radius);
        let travel = direction * sweep.limit;
        let min = (origin + travel.min(DVec2::ZERO) - extent).as_vec2();
        let max = (origin + travel.max(DVec2::ZERO) + extent).as_vec2();
        let bounds = Aabb::new(Vec2::new(min.x.next_down(), min.y.next_down()).max(Vec2::splat(f32::MIN)),
            Vec2::new(max.x.next_up(), max.y.next_up()).min(Vec2::splat(f32::MAX)));
        let predicate = |handle, collider: &Collider| collider.is_enabled() && self.accepts_query(handle, filter);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        for (handle, collider) in queries.intersect_aabb_conservative(bounds) {
            let pose = collider.position();
            let target = Frame { origin: to_sweep(pose.translation.as_dvec2() - origin), x: to_sweep((pose.rotation * Vec2::X).as_dvec2()) };
            let contact = if let Some(edge) = self.edge_colliders.get(&handle) {
                edge.local_segments().filter_map(|(a, b)| sweep.cast_core([target.point(a), target.point(b)], 0.0))
                    .min_by(|a, b| a.distance.total_cmp(&b.distance))
            } else {
                sweep.cast_shape(target, collider.shape())
            };
            if let Some(contact) = contact { visit(handle, contact); }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsCapsuleOverlapHit2D {
    pub entity: Entity,
    pub slot: ColliderSlot,
    pub is_sensor: bool,
}

struct Capsule {
    center: DVec2,
    offset: DVec2,
    radius: f64,
}

impl Capsule {
    fn new(center: Vec2, size: Vec2, axis: CapsuleAxis2D, angle_degrees: f32) -> Option<Self> {
        let (length, diameter) = match axis { CapsuleAxis2D::Horizontal => (size.x, size.y), CapsuleAxis2D::Vertical => (size.y, size.x) };
        if !center.is_finite() || !size.is_finite() || length < diameter || diameter * 0.5 <= 0.0 || !angle_degrees.is_finite() { return None; }
        let axis = match axis { CapsuleAxis2D::Horizontal => DVec2::X, CapsuleAxis2D::Vertical => DVec2::Y };
        let rotation = match angle_degrees % 360.0 {
            0.0 => DVec2::X,
            90.0 | -270.0 => DVec2::Y,
            180.0 | -180.0 => DVec2::NEG_X,
            270.0 | -90.0 => DVec2::NEG_Y,
            angle => DVec2::from_angle(f64::from(angle).to_radians()),
        };
        let offset = rotation.rotate(axis) * ((f64::from(length) - f64::from(diameter)) * 0.5);
        Some(Self { center: center.as_dvec2(), offset, radius: f64::from(diameter) * 0.5 })
    }
}

#[derive(Clone, Copy)]
struct Frame {
    origin: DVec2,
    x: DVec2,
}

impl Frame {
    fn point(self, local: Vec2) -> DVec2 { self.origin + self.x.rotate(local.as_dvec2()) }

    fn child(self, pose: &Pose) -> Self {
        Self { origin: self.point(pose.translation), x: self.x.rotate((pose.rotation * Vec2::X).as_dvec2()) }
    }
}

#[derive(Clone, Copy)]
struct Contact {
    distance: f64,
    normal: DVec2,
}

struct Sweep {
    offset: DVec2,
    radius: f64,
    limit: f64,
}

impl Sweep {
    fn blocks_shape(&self, frame: Frame, shape: &dyn Shape, budget: &mut usize) -> Option<bool> {
        spend(budget, 1)?;
        if let Some(polyline) = shape.as_polyline() {
            for segment in polyline.segments() {
                spend(budget, 1)?;
                if self.cast_core([frame.point(segment.a), frame.point(segment.b)], 0.0).is_some() { return Some(true); }
            }
            return Some(false);
        }
        if let Some(compound) = shape.as_compound() {
            for (pose, part) in compound.shapes() {
                if self.blocks_shape(frame.child(pose), part.as_ref(), budget)? { return Some(true); }
            }
            return Some(false);
        }
        if let Some(polygon) = shape.as_convex_polygon() { spend(budget, polygon.points().len())?; }
        Some(self.cast_shape(frame, shape).is_some())
    }

    fn cast_shape(&self, frame: Frame, shape: &dyn Shape) -> Option<Contact> {
        if let Some(ball) = shape.as_ball() {
            self.cast_core([frame.origin], f64::from(ball.radius))
        } else if let Some(capsule) = shape.as_capsule() {
            self.cast_core([frame.point(capsule.segment.a), frame.point(capsule.segment.b)], f64::from(capsule.radius))
        } else if let Some(cuboid) = shape.as_cuboid() {
            let Vec2 { x, y } = cuboid.half_extents;
            self.cast_core([Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y)].map(|v| frame.point(v)), 0.0)
        } else if let Some(polygon) = shape.as_convex_polygon() {
            self.cast_core(polygon.points().iter().map(|&v| frame.point(v)), 0.0)
        } else if let Some(segment) = shape.as_segment() {
            self.cast_core([frame.point(segment.a), frame.point(segment.b)], 0.0)
        } else if let Some(polyline) = shape.as_polyline() {
            polyline.segments().filter_map(|segment| self.cast_core([frame.point(segment.a), frame.point(segment.b)], 0.0))
                .min_by(|a, b| a.distance.total_cmp(&b.distance))
        } else if let Some(compound) = shape.as_compound() {
            compound.shapes().iter().filter_map(|(pose, part)| self.cast_shape(frame.child(pose), part.as_ref()))
                .min_by(|a, b| a.distance.total_cmp(&b.distance))
        } else { None }
    }

    // Minkowski addition with the reflected capsule turns the query into a point
    // moving along +X against the convex core extruded by a closed disk.
    fn cast_core(&self, core: impl IntoIterator<Item = DVec2>, target_radius: f64) -> Option<Contact> {
        let hull = convex_hull(core.into_iter().flat_map(|point| [point - self.offset, point + self.offset]).collect());
        let radius = self.radius + target_radius;
        let edges = hull.iter().copied().zip(hull.iter().copied().cycle().skip(1)).take(hull.len());
        let mut inside = hull.len() > 2;
        let mut best = None;
        let overlap = Some(Contact { distance: 0.0, normal: DVec2::NEG_X });
        let mut consider = |distance, normal| {
            if (0.0..=self.limit).contains(&distance) && best.is_none_or(|hit: Contact| distance < hit.distance) {
                best = Some(Contact { distance, normal });
            }
        };
        for (a, b) in edges.filter(|(a, b)| a != b) {
            let edge = b - a;
            let tangent = edge.normalize();
            let normal = -tangent.perp();
            let side = normal.dot(-a);
            inside &= side <= 0.0;
            let along = tangent.dot(-a);
            if side.abs() <= radius && (0.0..=edge.length()).contains(&along) { return overlap; }
            // Intersect the sweep line with the outward offset of this finite edge.
            if normal.x < 0.0 {
                let start = a + normal * radius;
                let end = b + normal * radius;
                if start.y >= 0.0 && end.y <= 0.0 {
                    consider(start.x + edge.x * (start.y / -edge.y), normal);
                }
            }
        }
        if inside { return overlap; }
        for vertex in hull {
            let y = vertex.y.abs();
            if y > radius { continue; }
            let reach = ((radius - y) * (radius + y)).sqrt();
            if vertex.x.abs() <= reach { return overlap; }
            let normal = if radius == 0.0 { DVec2::NEG_X } else { DVec2::new(-reach, -vertex.y) / radius };
            consider(vertex.x - reach, normal);
        }
        best
    }
}

fn spend(budget: &mut usize, cost: usize) -> Option<()> {
    *budget = budget.checked_sub(cost)?;
    Some(())
}

fn convex_hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    me_base::sort::sort_by(&mut points, |a, b| a.x.partial_cmp(&b.x).unwrap().then_with(|| a.y.partial_cmp(&b.y).unwrap()));
    points.dedup();
    if points.len() <= 2 { return points; }
    let mut hull = Vec::with_capacity(points.len());
    append_hull_chain(&mut hull, points.iter().copied());
    hull.pop();
    append_hull_chain(&mut hull, points.into_iter().rev());
    hull.pop();
    hull
}

fn append_hull_chain(hull: &mut Vec<DVec2>, points: impl Iterator<Item = DVec2>) {
    let start = hull.len();
    for point in points {
        while hull.len() >= start + 2 {
            let a = hull[hull.len() - 2];
            let b = hull[hull.len() - 1];
            if (b - a).perp_dot(point - b) > 0.0 { break; }
            hull.pop();
        }
        hull.push(point);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod overlap_tests;
