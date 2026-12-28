//! Author configuration and world-space collision response for fixed-step 2D particles.

use me_base::Vec2;
use me_ecs::Entity;
#[cfg(feature = "physics-2d")]
use me_physics::{ParticleOverlapProjection2D, ParticleQuerySnapshot2D, ParticleSweepHit2D, PhysicsWorld2D, QueryFilter2D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[cfg(not(feature = "physics-2d"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter2D {
    pub layer_mask: u32,
    pub include_sensors: bool,
    pub include_solids: bool,
    pub exclude_entity: Option<Entity>,
}

#[cfg(not(feature = "physics-2d"))]
impl Default for QueryFilter2D {
    fn default() -> Self {
        Self { layer_mask: u32::MAX, include_sensors: false, include_solids: true, exclude_entity: None }
    }
}

#[cfg(not(feature = "physics-2d"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSweepHit2D {
    pub entity: Entity,
    pub sub_shape_index: u32,
    pub toi: f32,
    pub point: Vec2,
    pub normal: Vec2,
    pub is_sensor: bool,
}

#[cfg(not(feature = "physics-2d"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleOverlapProjection2D {
    pub point: Vec2,
    pub is_inside: bool,
}

pub const DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D: u32 = 4096;
const EPS_DISPLACEMENT: f32 = 1e-6;
const EPS_RADIUS: f32 = 1e-5;
const EPS_SKIN: f32 = 1e-4;
const EPS_REM_TIME: f32 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleCollision2D {
    pub enabled: bool,
    pub collides_with: u32,
    pub radius_scale: f32,
    pub restitution: f32,
    pub dampen: f32,
    pub lifetime_loss: f32,
    pub max_bounces_per_step: u8,
    pub max_queries_per_step: u32,
}

impl Default for ParticleCollision2D {
    fn default() -> Self {
        Self { enabled: false, collides_with: u32::MAX, radius_scale: 1.0, restitution: 0.5, dampen: 0.0,
            lifetime_loss: 0.0, max_bounces_per_step: 2, max_queries_per_step: 512 }
    }
}

impl ParticleCollision2D {
    pub fn is_default(&self) -> bool { *self == Self::default() }
}

/// The runtime and preview use the same solver with independent read-only query worlds.
pub trait ParticleCollisionQuery2D {
    fn has_active_colliders(&self) -> bool;
    fn sweep_particle_2d(&self, origin: Vec2, displacement: Vec2, radius: f32, filter: QueryFilter2D) -> Option<ParticleSweepHit2D>;
    fn project_particle_overlap_2d(&self, hit: &ParticleSweepHit2D, center: Vec2) -> Option<ParticleOverlapProjection2D>;
}

pub struct NoopParticleCollisionQuery2D;

impl ParticleCollisionQuery2D for NoopParticleCollisionQuery2D {
    fn has_active_colliders(&self) -> bool { false }
    fn sweep_particle_2d(&self, _: Vec2, _: Vec2, _: f32, _: QueryFilter2D) -> Option<ParticleSweepHit2D> { None }
    fn project_particle_overlap_2d(&self, _: &ParticleSweepHit2D, _: Vec2) -> Option<ParticleOverlapProjection2D> { None }
}

#[cfg(feature = "physics-2d")]
impl ParticleCollisionQuery2D for PhysicsWorld2D {
    fn has_active_colliders(&self) -> bool { self.has_solid_particle_colliders_2d() }
    fn sweep_particle_2d(&self, origin: Vec2, displacement: Vec2, radius: f32, filter: QueryFilter2D) -> Option<ParticleSweepHit2D> {
        PhysicsWorld2D::sweep_particle_2d(self, origin, displacement, radius, filter)
    }
    fn project_particle_overlap_2d(&self, hit: &ParticleSweepHit2D, center: Vec2) -> Option<ParticleOverlapProjection2D> {
        PhysicsWorld2D::project_particle_overlap_2d(self, hit, center)
    }
}

#[cfg(feature = "physics-2d")]
impl ParticleCollisionQuery2D for ParticleQuerySnapshot2D {
    fn has_active_colliders(&self) -> bool { self.queries().has_active_colliders() }
    fn sweep_particle_2d(&self, origin: Vec2, displacement: Vec2, radius: f32, filter: QueryFilter2D) -> Option<ParticleSweepHit2D> {
        self.queries().sweep_particle_2d(origin, displacement, radius, filter)
    }
    fn project_particle_overlap_2d(&self, hit: &ParticleSweepHit2D, center: Vec2) -> Option<ParticleOverlapProjection2D> {
        self.queries().project_particle_overlap_2d(hit, center)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleCollisionHit2D {
    pub particle_ordinal: u64,
    pub hit_entity: Entity,
    pub hit_point: [f32; 2],
    pub hit_normal: [f32; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleCollisionStats2D {
    pub queries_used: u64,
    pub collided_hits: u64,
    pub killed_collision: u64,
    pub budget_skipped_particles: u64,
    pub budget_clamped_substeps: u64,
    pub step_queries_used: u32,
    pub step_collided_hits: u32,
    pub step_killed_collision: u32,
    pub step_budget_skipped_particles: u32,
    pub step_budget_clamped_substeps: u32,
    pub last_hit: Option<ParticleCollisionHit2D>,
}

impl ParticleCollisionStats2D {
    pub(crate) fn begin_step(&mut self) {
        self.step_queries_used = 0;
        self.step_collided_hits = 0;
        self.step_killed_collision = 0;
        self.step_budget_skipped_particles = 0;
        self.step_budget_clamped_substeps = 0;
        self.last_hit = None;
    }

    pub fn exhausted(&self) -> bool { self.step_budget_skipped_particles > 0 || self.step_budget_clamped_substeps > 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleCollisionTraceKind2D { Contact, Killed, BudgetSkipped, BudgetClamped }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleCollisionTrace2D {
    pub ordinal: u64,
    pub kind: ParticleCollisionTraceKind2D,
    pub from: Vec2,
    pub center: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub contact: Option<ParticleCollisionHit2D>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleMotionSample2D {
    pub ordinal: u64,
    pub age_ticks: u64,
    pub life_ticks: u64,
    pub center: me_base::Vec3,
    pub velocity: me_base::Vec3,
    pub radius: f32,
}

pub(crate) struct Motion {
    pub ordinal: u64,
    pub age: u64,
    pub life: u64,
    pub center: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub first_hit: Option<Vec2>,
}

pub(crate) struct QueryBudget {
    pub used: u32,
    pub limit: u32,
}

pub(crate) struct CollisionStep<'a> {
    pub stats: &'a mut ParticleCollisionStats2D,
    pub budget: &'a mut QueryBudget,
    pub trace: Option<&'a mut Vec<ParticleCollisionTrace2D>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MotionResult { Unchanged, Free, Adjusted, Killed, Invalid }

impl CollisionStep<'_> {
    pub(crate) fn advance(&mut self, motion: &mut Motion, config: ParticleCollision2D, query: &dyn ParticleCollisionQuery2D, dt: f32) -> MotionResult {
        if !motion.center.is_finite() || !motion.velocity.is_finite() || !motion.radius.is_finite() { return MotionResult::Invalid; }
        let radius = if motion.radius <= EPS_RADIUS { 0.0 } else { motion.radius };
        let filter = QueryFilter2D { layer_mask: config.collides_with, ..Default::default() };
        let mut remaining = dt;
        for bounce in 0..config.max_bounces_per_step {
            if remaining <= EPS_REM_TIME { break; }
            let displacement = motion.velocity * remaining;
            let (direction, length) = unit_and_length(displacement);
            if !length.is_finite() { return MotionResult::Invalid; }
            if length <= EPS_DISPLACEMENT {
                return if bounce == 0 { MotionResult::Unchanged } else { MotionResult::Adjusted };
            }
            let from = motion.center;
            if self.stats.step_queries_used >= config.max_queries_per_step || self.budget.used >= self.budget.limit {
                if bounce == 0 {
                    motion.center += displacement;
                    self.stats.budget_skipped_particles += 1;
                    self.stats.step_budget_skipped_particles += 1;
                    self.record(motion, from, ParticleCollisionTraceKind2D::BudgetSkipped, None);
                    return MotionResult::Free;
                }
                self.stats.budget_clamped_substeps += 1;
                self.stats.step_budget_clamped_substeps += 1;
                self.record(motion, from, ParticleCollisionTraceKind2D::BudgetClamped, None);
                break;
            }
            self.stats.step_queries_used += 1;
            self.stats.queries_used += 1;
            self.budget.used += 1;
            let Some(hit) = query.sweep_particle_2d(from, displacement, radius, filter) else {
                motion.center += displacement;
                return if bounce == 0 { MotionResult::Free } else { MotionResult::Adjusted };
            };
            if !hit.toi.is_finite() || !hit.normal.is_finite() || !hit.point.is_finite() { return MotionResult::Invalid; }
            let zero = hit.toi == 0.0;
            if !zero { motion.center += direction * hit.toi + hit.normal * EPS_SKIN; }
            self.stats.collided_hits += 1;
            self.stats.step_collided_hits += 1;
            if config.lifetime_loss > 0.0 {
                let penalty = (f64::from(config.lifetime_loss) * motion.life as f64).ceil() as u64;
                motion.age = motion.age.saturating_add(penalty.max(1));
            }
            if motion.age >= motion.life {
                self.hit(motion, from, hit.entity, if zero { from } else { hit.point }, hit.normal, ParticleCollisionTraceKind2D::Killed);
                self.stats.killed_collision += 1;
                self.stats.step_killed_collision += 1;
                return MotionResult::Killed;
            }
            if zero {
                let (point, normal) = resolve_overlap(motion, radius, direction, &hit, query);
                reflect(motion, normal, config);
                self.hit(motion, from, hit.entity, point, normal, ParticleCollisionTraceKind2D::Contact);
                break;
            }
            reflect(motion, hit.normal, config);
            self.hit(motion, from, hit.entity, hit.point, hit.normal, ParticleCollisionTraceKind2D::Contact);
            remaining *= 1.0 - (hit.toi / length).clamp(0.0, 1.0);
        }
        MotionResult::Adjusted
    }

    fn hit(&mut self, motion: &mut Motion, from: Vec2, entity: Entity, point: Vec2, normal: Vec2, kind: ParticleCollisionTraceKind2D) {
        motion.first_hit.get_or_insert(point);
        let hit = ParticleCollisionHit2D { particle_ordinal: motion.ordinal, hit_entity: entity, hit_point: point.to_array(), hit_normal: normal.to_array() };
        self.stats.last_hit = Some(hit);
        self.record(motion, from, kind, Some(hit));
    }

    fn record(&mut self, motion: &Motion, from: Vec2, kind: ParticleCollisionTraceKind2D, contact: Option<ParticleCollisionHit2D>) {
        if let Some(trace) = self.trace.as_mut() {
            trace.push(ParticleCollisionTrace2D { ordinal: motion.ordinal, kind, from, center: motion.center, velocity: motion.velocity, radius: motion.radius, contact });
        }
    }
}

fn unit_and_length(delta: Vec2) -> (Vec2, f32) {
    if !delta.is_finite() { return (Vec2::ZERO, f32::INFINITY); }
    let maximum = delta.abs().max_element();
    if maximum == 0.0 { return (Vec2::ZERO, 0.0); }
    let scaled = delta / maximum;
    let length = scaled.length();
    (scaled / length, maximum * length)
}

fn resolve_overlap(motion: &mut Motion, radius: f32, direction: Vec2, hit: &ParticleSweepHit2D, query: &dyn ParticleCollisionQuery2D) -> (Vec2, Vec2) {
    let Some(projection) = query.project_particle_overlap_2d(hit, motion.center) else { return (motion.center, -direction); };
    let separation = if projection.is_inside { projection.point - motion.center } else { motion.center - projection.point };
    let (normal, length) = unit_and_length(separation);
    let normal = if length > EPS_DISPLACEMENT { normal } else { -direction };
    let depth = if projection.is_inside { radius + length } else { (radius - length).max(0.0) };
    if depth <= (2.0 * radius).max(0.25) { motion.center = projection.point + normal * (radius + EPS_SKIN); }
    (projection.point, normal)
}

fn reflect(motion: &mut Motion, normal: Vec2, config: ParticleCollision2D) {
    let speed = motion.velocity.dot(normal);
    if speed < 0.0 {
        let tangent = motion.velocity - normal * speed;
        motion.velocity = tangent * (1.0 - config.dampen) - normal * (config.restitution * speed);
    }
}

#[cfg(test)]
mod tests;
