use crate::{PhysicsWorld2D, QueryFilter2D, events2d::order_key};
use me_base::Vec2;
use me_ecs::Entity;
use rapier2d::glamx::glam::DVec2;
use rapier2d::{parry::{bounding_volume::Aabb, query::{ShapeCastOptions, cast_shapes}, shape::{Cuboid, Shape}}, prelude::{Collider, Pose, QueryFilter}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsBoxCastHit2D {
    pub entity: Entity,
    pub distance: f32,
    pub center: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

impl PhysicsWorld2D {
    /// Sweep a box of full width and height at a fixed world-space counterclockwise angle.
    /// The inclusive limit and the returned distance are in world units.
    pub fn box_cast(&self, origin: Vec2, size: Vec2, angle_degrees: f32, direction: Vec2, max_distance: f32, filter: QueryFilter2D) -> Option<PhysicsBoxCastHit2D> {
        if !origin.is_finite() || !size.is_finite() || size.min_element() <= 0.0 || !angle_degrees.is_finite() || !direction.is_finite()
            || direction.length_squared() < 1e-12 || !max_distance.is_finite() || max_distance < 0.0 { return None; }

        let direction = (direction / direction.abs().max_element()).normalize();
        let pose = Pose::new(origin, (angle_degrees % 360.0).to_radians());
        let shape = Cuboid::new(size * 0.5);
        let start = shape.compute_aabb(&pose);
        let delta = direction * max_distance;
        let min = start.mins + delta.min(Vec2::ZERO);
        let max = start.maxs + delta.max(Vec2::ZERO);
        let bounds = Aabb::new(min.max(Vec2::splat(f32::MIN)), max.min(Vec2::splat(f32::MAX)));
        let predicate = |handle, collider: &Collider| collider.is_enabled() && self.accepts_query(handle, filter);
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let options = ShapeCastOptions::with_max_time_of_impact(max_distance);
        let hits: Vec<_> = queries.intersect_aabb_conservative(bounds).filter_map(|(handle, collider)| {
            let target = collider.position();
            let (distance, normal) = if let Some(edge) = self.edge_colliders.get(&handle) {
                let segment_hits: Vec<_> = edge.world_segments(*target).filter_map(|(a, b)| {
                    sweep_segment(a, b, &pose, shape.half_extents, direction, max_distance)
                }).collect();
                let earliest = segment_hits.iter().map(|(distance, _)| *distance).reduce(f32::min)?;
                segment_hits.into_iter().find(|(distance, _)| distance - earliest <= 1e-6)?
            } else if let Some(cuboid) = collider.shape().as_cuboid() {
                sweep_cuboids(target, cuboid, &pose, &shape, direction)?
            } else {
                let hit = cast_shapes(target, Vec2::ZERO, collider.shape(), &pose, direction, &shape, options).ok()??;
                let mut normal = target.rotation * hit.normal1;
                if hit.time_of_impact > 0.0 && collider.shape().as_ball().is_some() {
                    // A circle's outward normal points from its center to the nearest point on the box.
                    let relative = pose.rotation.inverse() * (target.translation - (origin + direction * hit.time_of_impact));
                    let closest = relative.clamp(-shape.half_extents, shape.half_extents);
                    if let Some(unit) = (closest - relative).try_normalize() { normal = pose.rotation * unit; }
                }
                (hit.time_of_impact, normal)
            };
            let center = origin + direction * distance;
            if !(0.0..=max_distance).contains(&distance) || !center.is_finite() { return None; }
            let normal = if distance == 0.0 { -direction } else { normal.try_normalize()? };
            let owner = self.collider_to_entity[&handle];
            Some((handle, PhysicsBoxCastHit2D { entity: owner.entity, distance, center, normal, is_sensor: owner.is_sensor }))
        }).collect();
        let earliest = hits.iter().map(|(_, hit)| hit.distance).reduce(f32::min)?;
        hits.into_iter().filter(|(_, hit)| hit.distance - earliest <= 1e-6).min_by(|(a_handle, a), (b_handle, b)| {
            order_key(&self.orders, a.entity).cmp(&order_key(&self.orders, b.entity))
                .then_with(|| a.distance.total_cmp(&b.distance)).then_with(|| a_handle.into_raw_parts().cmp(&b_handle.into_raw_parts()))
        }).map(|(_, hit)| hit)
    }
}

fn sweep_segment(a: DVec2, b: DVec2, moving: &Pose, half: Vec2, direction: Vec2, max_distance: f32) -> Option<(f32, Vec2)> {
    let x = (moving.rotation * Vec2::X).as_dvec2();
    let y = (moving.rotation * Vec2::Y).as_dvec2();
    let offset = moving.translation.as_dvec2() - a;
    let segment = b - a;
    let mut enter = 0.0;
    let mut exit = f64::from(max_distance);
    let mut normal = -direction;
    // The segment normal and the two box normals span all separating axes.
    for axis in [segment.perp().try_normalize()?, x, y] {
        let extent = axis.dot(x).abs() * f64::from(half.x) + axis.dot(y).abs() * f64::from(half.y);
        let projection = axis.dot(segment);
        let low = projection.min(0.0) - extent;
        let high = projection.max(0.0) + extent;
        let center = offset.dot(axis);
        let speed = direction.as_dvec2().dot(axis);
        if speed == 0.0 {
            if center < low || center > high { return None; }
            continue;
        }
        let first = (low - center) / speed;
        let second = (high - center) / speed;
        let near = first.min(second);
        exit = exit.min(first.max(second));
        if near > enter {
            enter = near;
            normal = (axis * -speed.signum()).as_vec2();
        }
        if enter > exit { return None; }
    }
    Some((enter as f32, normal))
}

// Intersect the time intervals of the four separating axes. Double precision keeps
// coplanar faces and the inclusive endpoint stable within the query's tie window.
fn sweep_cuboids(target: &Pose, target_box: &Cuboid, moving: &Pose, moving_box: &Cuboid, direction: Vec2) -> Option<(f32, Vec2)> {
    let target_axes = [target.rotation * Vec2::X, target.rotation * Vec2::Y];
    let moving_axes = [moving.rotation * Vec2::X, moving.rotation * Vec2::Y];
    let offset = moving.translation.as_dvec2() - target.translation.as_dvec2();
    let project = |axis: Vec2, axes: [Vec2; 2], half: Vec2| {
        axis.as_dvec2().dot(axes[0].as_dvec2()).abs() * f64::from(half.x) + axis.as_dvec2().dot(axes[1].as_dvec2()).abs() * f64::from(half.y)
    };
    let mut enter = 0.0;
    let mut exit = f64::INFINITY;
    let mut normal = -direction;
    for axis in target_axes.into_iter().chain(moving_axes) {
        let radius = project(axis, target_axes, target_box.half_extents) + project(axis, moving_axes, moving_box.half_extents);
        let center = axis.as_dvec2().dot(offset);
        let speed = axis.as_dvec2().dot(direction.as_dvec2());
        if speed == 0.0 {
            if center.abs() > radius { return None; }
            continue;
        }
        let sign = speed.signum();
        let near = (-sign * radius - center) / speed;
        exit = exit.min((sign * radius - center) / speed);
        if near > enter { enter = near; normal = axis * -(sign as f32); }
        if enter > exit { return None; }
    }
    Some((enter as f32, normal))
}

#[cfg(test)]
mod tests;
