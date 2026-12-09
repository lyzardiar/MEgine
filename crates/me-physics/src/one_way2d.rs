use crate::{components2d::finite_or, transforms2d::TransformFrame, world2d::ColliderOwner};
use me_base::Vec2;
use me_ecs::{Component, Entity, LocalTransform, WorldTransform, bevy_ecs};
use rapier2d::{geometry::SolverContacts, parry::query::{ShapeCastOptions, cast_shapes}, prelude::*};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MIN_NORMAL_LENGTH: f32 = 1e-5;
const MAX_DURATION: f32 = 10.0;
const APPROACH_EPS: f32 = 0.02;
pub(crate) const OVERLAP_HOLD_EPS: f32 = 0.005;
const UNKNOWN: u32 = 0;
const ALLOWED: u32 = 1;
const FORBIDDEN: u32 = 2;

/// Entity-local support direction and contact limits for solid 2D colliders.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct OneWayPlatform2D {
    pub enabled: bool,
    pub local_up: [f32; 2],
    pub surface_arc_deg: f32,
    pub max_penetration: f32,
}

impl Default for OneWayPlatform2D {
    fn default() -> Self {
        Self { enabled: true, local_up: [0.0, 1.0], surface_arc_deg: 120.0, max_penetration: 0.08 }
    }
}

impl OneWayPlatform2D {
    pub fn sanitized(self) -> Self {
        let defaults = Self::default();
        let up = Vec2::from_array(self.local_up).as_dvec2();
        Self {
            local_up: if self.has_valid_local_up() { up.normalize().as_vec2().to_array() } else { defaults.local_up },
            surface_arc_deg: finite_or(self.surface_arc_deg, defaults.surface_arc_deg).clamp(1.0, 180.0),
            max_penetration: finite_or(self.max_penetration, defaults.max_penetration).clamp(0.0, 4.0),
            ..self
        }
    }

    pub fn has_valid_local_up(self) -> bool {
        let up = Vec2::from_array(self.local_up).as_dvec2();
        up.is_finite() && up.length() >= f64::from(MIN_NORMAL_LENGTH)
    }
}

/// Resolve the support normal with the same signed scale and rotation as the solver.
pub fn effective_one_way_normal_2d(platform: &OneWayPlatform2D, local: &LocalTransform, world: &WorldTransform) -> Vec2 {
    let matrix = world.to_mat4();
    let frame = TransformFrame::new(matrix, local).tilemap_frame(matrix);
    frame.pose.rotation * ResolvedOneWayCollider::new(*platform, frame.signed_scale).collider_up
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassThroughTarget2D {
    Platform(Entity),
    AnyOneWayPlatform,
}

#[derive(Default)]
pub(crate) struct PassThroughTable2D {
    pub durations: HashMap<(Entity, PassThroughTarget2D), f32>,
    pub dirty_wake: HashSet<Entity>,
}

impl PassThroughTable2D {
    pub fn allow(&mut self, actor: Entity, target: PassThroughTarget2D, duration: f32) {
        let remaining = self.durations.entry((actor, target)).or_default();
        *remaining = remaining.max(duration.min(MAX_DURATION));
        self.dirty_wake.insert(actor);
        if let PassThroughTarget2D::Platform(platform) = target { self.dirty_wake.insert(platform); }
    }

    pub fn clear(&mut self, actor: Entity) -> bool {
        let before = self.durations.len();
        self.durations.retain(|&(entry_actor, target), _| {
            if entry_actor != actor { return true; }
            if let PassThroughTarget2D::Platform(platform) = target { self.dirty_wake.insert(platform); }
            false
        });
        let removed = self.durations.len() != before;
        if removed { self.dirty_wake.insert(actor); }
        removed
    }

    pub fn is_exempt(&self, platform: Entity, actor: Entity) -> bool {
        platform != actor && (self.durations.contains_key(&(actor, PassThroughTarget2D::Platform(platform)))
            || self.durations.contains_key(&(actor, PassThroughTarget2D::AnyOneWayPlatform)))
    }

    pub fn advance(&mut self, dt: f32, mut overlapping: impl FnMut(Entity) -> HashSet<Entity>) {
        let mut overlaps = HashMap::new();
        let mut held = Vec::new();
        self.durations.retain(|&(actor, target), remaining| {
            *remaining = (*remaining - dt).max(0.0);
            if *remaining > 0.0 { return true; }
            let platforms = overlaps.entry(actor).or_insert_with(|| overlapping(actor));
            match target {
                PassThroughTarget2D::Platform(platform) => platforms.contains(&platform),
                PassThroughTarget2D::AnyOneWayPlatform => {
                    held.extend(platforms.iter().map(|&platform| (actor, PassThroughTarget2D::Platform(platform))));
                    false
                }
            }
        });
        for key in held { self.durations.entry(key).or_default(); }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ResolvedOneWayCollider {
    pub(crate) collider_up: Vec2,
    arc_cosine: f32,
    max_penetration: f32,
}

impl ResolvedOneWayCollider {
    pub fn new(config: OneWayPlatform2D, signed_scale: Vec2) -> Self {
        let config = config.sanitized();
        let divisor = signed_scale.abs().max(Vec2::splat(1e-4)) * signed_scale.signum();
        let up = Vec2::from_array(config.local_up) / divisor;
        let collider_up = if up.is_finite() && up.length_squared() >= 1e-12 { up.normalize() } else { Vec2::Y };
        Self {
            collider_up,
            arc_cosine: (config.surface_arc_deg.to_radians() * 0.5).cos().max(0.0),
            max_penetration: config.max_penetration,
        }
    }

    fn contact_state(self, state: u32, alignment: f32, contacts: &SolverContacts, normal_speed: impl Fn(&SolverContact) -> f32, dt: f32) -> (bool, u32) {
        if alignment < self.arc_cosine {
            let forbidden = state != UNKNOWN || alignment < -0.05 || contacts.iter().any(|c| -c.dist > self.max_penetration);
            return (false, if forbidden { FORBIDDEN } else { UNKNOWN });
        }
        if state == ALLOWED { return (true, ALLOWED); }
        if contacts.is_empty() { return (false, state); }
        let depth_limit = if state == FORBIDDEN { OVERLAP_HOLD_EPS } else { self.max_penetration };
        if contacts.iter().all(|c| {
            let speed = normal_speed(c);
            speed <= APPROACH_EPS && -c.dist - (-speed).max(0.0) * dt <= depth_limit
        }) {
            (true, ALLOWED)
        } else {
            (false, FORBIDDEN)
        }
    }
}

pub(crate) struct OneWayPreviewFrame {
    pub config: OneWayPlatform2D,
    pub signed_scale: Vec2,
    pub z: f32,
    pub has_trigger: bool,
}

#[derive(Default)]
pub(crate) struct OneWayState {
    pub colliders: HashMap<ColliderHandle, ResolvedOneWayCollider>,
    pub dirty_colliders: HashSet<ColliderHandle>,
    pub preview: HashMap<Entity, OneWayPreviewFrame>,
    pub pass_through: PassThroughTable2D,
}

pub(crate) struct OneWayHooks<'a> {
    pub state: &'a OneWayState,
    pub owners: &'a HashMap<ColliderHandle, ColliderOwner>,
    pub dt: f32,
}

impl PhysicsHooks for OneWayHooks<'_> {
    fn filter_contact_pair(&self, context: &PairFilterContext) -> Option<SolverFlags> {
        let handles = [context.collider1, context.collider2];
        let colliders = handles.map(|handle| &context.colliders[handle]);
        if colliders.iter().any(|collider| collider.is_sensor()) { return Some(SolverFlags::default()); }
        let configs = handles.map(|handle| self.state.colliders.get(&handle));
        if configs.iter().all(Option::is_none) { return Some(SolverFlags::default()); }
        for (side, config) in configs.iter().enumerate() {
            if config.is_some() && self.state.pass_through.is_exempt(self.owners[&handles[side]].entity, self.owners[&handles[1 - side]].entity) {
                return None;
            }
        }
        // Rapier's automatic CCD sweeps fixed targets even for non-bullet bodies.
        // The sweep only consults this pair filter, before it can see solver contacts.
        let velocities = [context.rigid_body1, context.rigid_body2].map(|handle| {
            handle.and_then(|handle| context.bodies.get(handle)).map_or(Vec2::ZERO, |body| body.linvel())
        });
        let relative = velocities[1] - velocities[0];
        if relative.length_squared() > APPROACH_EPS * APPROACH_EPS {
            let options = ShapeCastOptions { target_distance: OVERLAP_HOLD_EPS, ..ShapeCastOptions::with_max_time_of_impact(self.dt) };
            if let Ok(Some(hit)) = cast_shapes(colliders[0].position(), velocities[0], colliders[0].shape(),
                colliders[1].position(), velocities[1], colliders[1].shape(), options)
            {
                let normals = [hit.normal1, hit.normal2];
                for (side, config) in configs.iter().enumerate() {
                    let closing = relative.dot(colliders[side].rotation() * normals[side]) * if side == 0 { -1.0 } else { 1.0 };
                    if let Some(config) = config
                        && normals[side].dot(config.collider_up) < config.arc_cosine
                        && closing > APPROACH_EPS
                    {
                        return None;
                    }
                }
            }
        }
        Some(SolverFlags::default())
    }

    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        let handles = [context.collider1, context.collider2];
        let bodies = [context.rigid_body1.and_then(|handle| context.bodies.get(handle)),
            context.rigid_body2.and_then(|handle| context.bodies.get(handle))];
        let rotations = [context.colliders[handles[0]].rotation(), context.colliders[handles[1]].rotation()];
        let Some(manifold) = context.rigid_mut() else { return; };
        let mut allow_pair = true;
        for (side, (&handle, rotation)) in handles.iter().zip(rotations).enumerate() {
            let other = handles[1 - side];
            let shift = side * 2;
            let mut state = (*manifold.user_data >> shift) & 3;
            if self.state.dirty_colliders.contains(&handle) { state = UNKNOWN; }
            let (allowed, next) = if let Some(config) = self.state.colliders.get(&handle) {
                let platform = self.owners[&handle].entity;
                let actor = self.owners[&other].entity;
                let up = rotation * config.collider_up;
                let alignment = if side == 0 { *manifold.normal } else { -*manifold.normal }.dot(up);
                let relative_speed = |c: &SolverContact| {
                    let v1 = bodies[0].map_or(Vec2::ZERO, |body| body.velocity_at_point(c.anchor1));
                    let v2 = bodies[1].map_or(Vec2::ZERO, |body| body.velocity_at_point(c.anchor2));
                    (if side == 0 { v2 - v1 } else { v1 - v2 }).dot(up)
                };
                if self.state.pass_through.is_exempt(platform, actor) { (false, FORBIDDEN) }
                else { config.contact_state(state, alignment, manifold.solver_contacts, relative_speed, self.dt) }
            } else {
                (true, UNKNOWN)
            };
            *manifold.user_data = (*manifold.user_data & !(3 << shift)) | (next << shift);
            allow_pair &= allowed;
        }
        if !allow_pair { manifold.solver_contacts.clear(); }
    }
}

#[cfg(test)]
#[test]
fn one_way_keeps_solver_contact_at_exact_arc_boundary() {
    let config = ResolvedOneWayCollider::new(OneWayPlatform2D::default(), Vec2::ONE);
    let normal = Vec2::new((1.0 - config.arc_cosine.powi(2)).sqrt(), config.arc_cosine);
    let mut contacts = SolverContacts::new();
    contacts.push(SolverContact { anchor1: Vec2::ZERO, anchor2: Vec2::ZERO, dist: 0.0, tangent_velocity: Vec2::ZERO, contact_id: [0] });
    assert_eq!(config.contact_state(UNKNOWN, normal.dot(config.collider_up), &contacts, |_| 0.0, 1.0 / 60.0), (true, ALLOWED));
}
