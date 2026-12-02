//! Read-only particle sweeps over the registered 2D collider geometry.

use crate::{ParticleColliderSlot2D, PhysicsWorld2D, QueryFilter2D, events2d::order_key, world2d::ColliderOwner};
use me_base::Vec2;
use me_ecs::Entity;
use rapier2d::{
    parry::{bounding_volume::Aabb, query::{ShapeCastOptions, cast_shapes}, shape::{Ball, Shape}},
    prelude::{Collider, ColliderHandle, Pose, QueryFilter, Ray},
};
use std::collections::{HashMap, HashSet};

const EPS_DISPLACEMENT: f32 = 1e-6;
const EPS_RADIUS: f32 = 1e-5;
const EPS_TIE: f32 = 1e-6;

/// A hit in world coordinates. TOI measures distance along the normalized displacement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSweepHit2D {
    pub entity: Entity,
    pub slot: ParticleColliderSlot2D,
    pub sub_shape_index: u32,
    pub toi: f32,
    pub point: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
    handle: ColliderHandle,
}

/// Closest surface point on the winning collider for a zero-TOI hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleOverlapProjection2D {
    pub point: Vec2,
    pub is_inside: bool,
}

/// Counts of registered components. A Tilemap counts once across all of its chunks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleCollisionLayers2D {
    pub solid_by_layer: [usize; 32],
    pub sensor_by_layer: [usize; 32],
    pub solid_tilemaps_by_layer: [usize; 32],
}

impl ParticleCollisionLayers2D {
    pub fn solid_mask(&self) -> u32 {
        self.solid_by_layer.iter().enumerate().fold(0, |mask, (layer, &count)| mask | (u32::from(count > 0) << layer))
    }
}

impl PhysicsWorld2D {
    /// Check for any registered solid independently of the emission mask.
    pub fn has_solid_particle_colliders_2d(&self) -> bool {
        self.collider_to_entity.values().any(|owner| owner.particle_enabled && !owner.is_sensor)
    }

    pub fn particle_collision_layers_2d(&self) -> ParticleCollisionLayers2D {
        let mut layers = ParticleCollisionLayers2D::default();
        let mut seen_tilemaps = HashSet::new();
        for owner in self.collider_to_entity.values().filter(|owner| owner.particle_enabled) {
            let tilemap = matches!(owner.slot, ParticleColliderSlot2D::Chunk(_));
            if tilemap && !seen_tilemaps.insert(owner.entity) { continue; }
            let layer = owner.group.trailing_zeros() as usize;
            if owner.is_sensor { layers.sensor_by_layer[layer] += 1; }
            else {
                layers.solid_by_layer[layer] += 1;
                layers.solid_tilemaps_by_layer[layer] += usize::from(tilemap);
            }
        }
        layers
    }

    /// Sweep a point or disc by a world displacement with the supplied layer and sensor filter.
    /// A zero-TOI hit leaves the contact point at the origin for immediate-kill callers.
    pub fn sweep_particle_2d(&self, origin: Vec2, displacement: Vec2, radius: f32, filter: QueryFilter2D) -> Option<ParticleSweepHit2D> {
        if filter.layer_mask == 0 { return None; }
        let sweep = Sweep::new(origin, displacement, radius)?;
        let predicate = |handle, _: &Collider| self.accepts_query(handle, filter) && self.collider_to_entity[&handle].particle_enabled;
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set,
            &self.collider_set, QueryFilter { predicate: Some(&predicate), ..Default::default() });
        let mut candidates = Vec::new();
        if sweep.radius == 0.0 {
            for (handle, collider, _) in queries.intersect_ray(Ray::new(origin, sweep.direction), sweep.distance, true) {
                sweep.collect_hits(handle, collider, sweep.distance, &mut candidates);
            }
        } else {
            let seed = queries.cast_shape(&Pose::translation(origin.x, origin.y), sweep.direction, &Ball::new(sweep.radius), sweep.cast_options())
                .and_then(|(handle, _)| self.collider_set.get(handle).map(|collider| (handle, collider)));
            if let Some((handle, collider)) = seed {
                sweep.collect_hits(handle, collider, sweep.distance, &mut candidates);
            }
            // The pruning bound comes from a raw hit. The pipeline's first-hit traversal
            // can round a compound transform differently from the leaf query.
            let limit = earliest_toi(&candidates, sweep.distance).map_or(sweep.distance, |toi| (toi + EPS_TIE).min(sweep.distance));
            for (handle, collider) in queries.intersect_aabb_conservative(sweep.bounds(origin, sweep.direction, limit)) {
                if seed.is_none_or(|(seed, _)| handle != seed) {
                    sweep.collect_hits(handle, collider, limit, &mut candidates);
                }
            }
        }
        let hit = select_hit(&candidates, sweep.distance, &self.collider_to_entity, &self.orders)?;
        let owner = self.collider_to_entity[&hit.handle];
        let point = if hit.toi == 0.0 { origin } else { origin + sweep.direction * hit.toi - hit.normal * sweep.radius };
        point.is_finite().then_some(ParticleSweepHit2D { entity: owner.entity, slot: owner.slot, sub_shape_index: hit.part,
            toi: hit.toi, point, normal: hit.normal, is_sensor: owner.is_sensor, handle: hit.handle })
    }

    /// Project against the whole winning collider, using a hit from this same query source.
    pub fn project_particle_overlap_2d(&self, hit: &ParticleSweepHit2D, center: Vec2) -> Option<ParticleOverlapProjection2D> {
        if hit.toi != 0.0 || !center.is_finite() { return None; }
        let owner = self.collider_to_entity.get(&hit.handle)?;
        if owner.entity != hit.entity || owner.slot != hit.slot { return None; }
        let collider = self.collider_set.get(hit.handle)?;
        let projection = collider.shape().project_point(collider.position(), center, false);
        projection.point.is_finite().then_some(ParticleOverlapProjection2D { point: projection.point, is_inside: projection.is_inside })
    }
}

struct Sweep {
    origin: Vec2,
    direction: Vec2,
    distance: f32,
    radius: f32,
}

impl Sweep {
    fn new(origin: Vec2, displacement: Vec2, radius: f32) -> Option<Self> {
        if !origin.is_finite() || !displacement.is_finite() || !(origin + displacement).is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let scale = displacement.abs().max_element();
        if scale == 0.0 { return None; }
        let scaled = displacement / scale;
        let length = scaled.length();
        let distance = scale * length;
        if !distance.is_finite() || distance <= EPS_DISPLACEMENT { return None; }
        Some(Self { origin, direction: scaled / length, distance, radius: if radius <= EPS_RADIUS { 0.0 } else { radius } })
    }

    fn bounds(&self, origin: Vec2, direction: Vec2, limit: f32) -> Aabb {
        let end = origin + direction * limit;
        let margin = Vec2::splat(self.radius + EPS_TIE);
        Aabb::new((origin.min(end) - margin).max(Vec2::splat(f32::MIN)),
            (origin.max(end) + margin).min(Vec2::splat(f32::MAX)))
    }

    fn cast_options(&self) -> ShapeCastOptions {
        ShapeCastOptions {
            max_time_of_impact: self.distance, target_distance: 0.0,
            stop_at_penetration: true, compute_impact_geometry_on_penetration: true,
        }
    }

    fn cast_disc(&self, pose: &Pose, shape: &dyn Shape) -> Option<(f32, Vec2)> {
        if let Some(cuboid) = shape.as_cuboid() {
            // Use the exact offset planes on flat faces, including their endpoints.
            // GJK's corner approximation can otherwise put coplanar tile chunks outside the tie window.
            let inv = pose.inverse();
            let center = inv * self.origin;
            let dir = inv.rotation * self.direction;
            let half = cuboid.half_extents;
            let gap = (center.abs() - half).max(Vec2::ZERO).as_dvec2();
            if gap.length_squared() <= f64::from(self.radius).powi(2) {
                return Some((0.0, -self.direction));
            }
            for (axis, outward) in [(0, Vec2::X), (1, Vec2::Y)] {
                if dir[axis] == 0.0 { continue; }
                let sign = -dir[axis].signum();
                let toi = (sign * (half[axis] + self.radius) - center[axis]) / dir[axis];
                let tangent = 1 - axis;
                if valid_toi(toi, self.distance) && (center[tangent] + dir[tangent] * toi).abs() <= half[tangent] {
                    return Some((toi, pose.rotation * (outward * sign)));
                }
            }
        }
        cast_shapes(pose, Vec2::ZERO, shape, &Pose::translation(self.origin.x, self.origin.y), self.direction,
            &Ball::new(self.radius), self.cast_options()).ok().flatten().map(|hit| (hit.time_of_impact, pose.rotation * hit.normal1))
    }

    fn collect_hits(&self, handle: ColliderHandle, collider: &Collider, limit: f32, hits: &mut Vec<Candidate>) {
        let pose = collider.position();
        let mut test = |part, pose: &Pose, shape: &dyn Shape| {
            let contact = if self.radius == 0.0 {
                shape.cast_ray_and_get_normal(pose, &Ray::new(self.origin, self.direction), self.distance, true)
                    .map(|hit| (hit.time_of_impact, hit.normal))
            } else {
                self.cast_disc(pose, shape)
            };
            if let Some((toi, normal)) = contact && valid_toi(toi, self.distance) {
                let mut normal = normal.try_normalize().unwrap_or(-self.direction);
                if shape.as_segment().is_some() && normal.dot(self.direction) > 0.0 { normal = -normal; }
                hits.push(Candidate { handle, part, toi, normal });
            }
        };
        if let Some(composite) = collider.shape().as_composite_shape() {
            let inverse = pose.inverse();
            let bounds = self.bounds(inverse * self.origin, inverse.rotation * self.direction, limit);
            for part in composite.bvh().intersect_aabb(&bounds) {
                composite.map_part_at(part, &mut |part_pose, shape, _| test(part, &part_pose.map_or(*pose, |part_pose| *pose * *part_pose), shape));
            }
        } else {
            test(0, pose, collider.shape());
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    handle: ColliderHandle,
    part: u32,
    toi: f32,
    normal: Vec2,
}

fn valid_toi(toi: f32, distance: f32) -> bool {
    toi.is_finite() && (0.0..=distance).contains(&toi)
}

fn earliest_toi(candidates: &[Candidate], distance: f32) -> Option<f32> {
    candidates.iter().map(|hit| hit.toi).filter(|&toi| valid_toi(toi, distance)).min_by(f32::total_cmp)
}

fn select_hit<'a>(candidates: &'a [Candidate], distance: f32, owners: &HashMap<ColliderHandle, ColliderOwner>, orders: &HashMap<Entity, u32>) -> Option<&'a Candidate> {
    let earliest = earliest_toi(candidates, distance)?;
    candidates.iter().filter(|hit| valid_toi(hit.toi, distance) && hit.toi - earliest <= EPS_TIE).min_by_key(|hit| {
        let owner = owners[&hit.handle];
        let sub_key = match owner.slot {
            ParticleColliderSlot2D::Single => (0u8, 0, 0, hit.part),
            ParticleColliderSlot2D::Chunk([x, y]) => (1, y, x, hit.part),
        };
        (order_key(orders, owner.entity), sub_key, hit.handle.into_raw_parts())
    })
}

#[cfg(test)]
mod tests;
