use super::{BodyBinding, PhysicsWorld2D};
use crate::{BodyKind, PhysicsEvents2D, RigidBody2D, events2d::order_key, transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform_with_path}};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, On, ParentEntity, Remove, ResMut, World};
use rapier2d::prelude::{Pose, RigidBody};
use std::f32::consts::{PI, TAU};

/// Rapier's committed world XY position and rotation around +Z, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyDisplayPose2D {
    pub position: Vec2,
    pub angle: f32,
}

impl BodyDisplayPose2D {
    /// Interpolate along the shortest arc, taking the negative arc for an exact half turn.
    pub fn interpolate(self, current: Self, alpha: f32) -> Self {
        let alpha = alpha.clamp(0.0, 1.0);
        let delta = wrap_angle(current.angle - self.angle);
        Self { position: self.position.lerp(current.position, alpha), angle: wrap_angle(self.angle + alpha * delta) }
    }
}

fn wrap_angle(angle: f32) -> f32 { (angle + PI).rem_euclid(TAU) - PI }

/// Adjacent committed poses. Revisions are opaque and comparable within a physics session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyDisplaySample2D {
    pub previous: BodyDisplayPose2D,
    pub current: BodyDisplayPose2D,
    pub revision: u64,
}

/// One completed fixed step and its events in their normal publication order.
#[derive(Clone, Debug)]
pub struct PhysicsStepEvents2D {
    pub step: u64,
    pub events: PhysicsEvents2D,
}

#[derive(Default)]
pub(super) struct BodyDisplayHistory {
    sample: Option<BodyDisplaySample2D>,
    parents: Vec<Entity>,
    sleeping: bool,
    pub(super) break_on_commit: bool,
    pub(super) pending_reset: Option<Pose>,
    pub(super) writeback_reset: bool,
}

impl BodyDisplayHistory {
    fn collapse(&mut self, current: BodyDisplayPose2D, revision: &mut u64) {
        *revision += 1;
        self.sample = Some(BodyDisplaySample2D { previous: current, current, revision: *revision });
    }

    pub(super) fn record(&mut self, body: &RigidBody, advance: bool, revision: &mut u64) {
        let pose = body.position();
        let current = BodyDisplayPose2D { position: pose.translation, angle: pose.rotation.angle() };
        if !body.is_enabled() || !current.position.is_finite() || !current.angle.is_finite() {
            self.sample = None;
            return;
        }
        let sleeping = body.is_dynamic() && body.is_sleeping();
        if self.break_on_commit || self.sample.is_none() || (sleeping && !self.sleeping) {
            self.collapse(current, revision);
        } else if advance && let Some(sample) = &mut self.sample {
            sample.previous = if sleeping { current } else { sample.current };
            sample.current = current;
        }
        self.sleeping = sleeping;
        self.break_on_commit = false;
    }
}

// Overlay Rapier's solver fields while retaining the authored presentation settings.
pub(super) fn with_solver_config(mut display: RigidBody2D, solver: RigidBody2D) -> RigidBody2D {
    display.enabled = solver.enabled;
    display.kind = solver.kind;
    display.gravity_scale = solver.gravity_scale;
    display.linear_damping = solver.linear_damping;
    display.angular_damping = solver.angular_damping;
    display.linear_velocity = solver.linear_velocity;
    display.angular_velocity = solver.angular_velocity;
    display.lock_rotation = solver.lock_rotation;
    display.ccd_enabled = solver.ccd_enabled;
    display.can_sleep = solver.can_sleep;
    display
}

impl BodyBinding {
    pub(super) fn track_display_config(&mut self, config: RigidBody2D) -> bool {
        let config = with_solver_config(config, self.config);
        if config == self.config { return false; }
        self.config = config;
        self.display.break_on_commit = true;
        true
    }

    fn track_display_parents(&mut self, world: &World, entity: Entity, node: HierarchyTransform) -> Option<bool> {
        if !node.active || !node.complete || !node.matrix.is_finite() {
            self.display = BodyDisplayHistory::default();
            return None;
        }
        let ancestors = || std::iter::successors(world.get::<ParentEntity>(entity).map(|parent| parent.0),
            |&ancestor| world.get::<ParentEntity>(ancestor).map(|parent| parent.0));
        if ancestors().eq(self.display.parents.iter().copied()) { return Some(false); }
        self.display.parents.clear();
        self.display.parents.extend(ancestors());
        self.display.break_on_commit = true;
        Some(true)
    }
}

impl PhysicsWorld2D {
    /// Set the previous presentation sample without republishing physics for a replay.
    #[doc(hidden)]
    pub fn set_probe_previous_display_pose(&mut self, entity: Entity, pose: BodyDisplayPose2D) -> bool {
        let Some(sample) = self.entity_to_body.get_mut(&entity).and_then(|binding| binding.display.sample.as_mut()) else { return false; };
        sample.previous = pose;
        true
    }

    /// Latest committed display pair for a live body. Reading never advances the solver.
    pub fn display_sample(&self, entity: Entity) -> Option<BodyDisplaySample2D> {
        self.entity_to_body.get(&entity)?.display.sample
    }

    /// Turn the current world basis from its committed angle, or from a pending author's angle.
    pub fn display_basis_angle(&self, entity: Entity, live_angle: f32) -> Option<f32> {
        let binding = self.entity_to_body.get(&entity)?;
        let observed = binding.observed_pose;
        let live = Pose::new(observed.translation, live_angle);
        let changed = super::pose_changed(observed, live);
        Some(if changed { live_angle } else { binding.display.sample?.current.angle })
    }

    /// Continue from an explicitly displayed single-step pose without touching Rapier.
    pub fn settle_display_samples(&mut self) {
        for binding in self.entity_to_body.values_mut() {
            if let Some(sample) = &mut binding.display.sample { sample.previous = sample.current; }
        }
    }

    /// Queue an explicit discontinuous world-space pose for the next fixed step of this binding.
    /// The last request wins. Velocity follows the body's existing solver state and configuration.
    pub fn queue_body_pose_reset(&mut self, entity: Entity, pose: BodyDisplayPose2D) -> bool {
        if !pose.position.is_finite() || !pose.angle.is_finite() { return false; }
        let Some(binding) = self.entity_to_body.get_mut(&entity) else { return false; };
        if !self.rigid_body_set[binding.handle].is_enabled() { return false; }
        binding.display.pending_reset = Some(Pose::new(pose.position, pose.angle));
        self.sync_cache.record_pending_reset(entity);
        true
    }

    /// Begin a new capture in this session, or disable capture and discard buffered evidence.
    pub fn set_step_event_capture(&mut self, enabled: bool) {
        self.step_event_capture = enabled.then(Vec::new);
    }

    /// Drain all captured substeps since the previous drain, including steps with no events.
    pub fn take_step_events(&mut self) -> Vec<PhysicsStepEvents2D> {
        self.step_event_capture.as_mut().map_or_else(Vec::new, std::mem::take)
    }

    pub(super) fn record_display_samples(&mut self, world: &World, advance: bool) {
        let mut hierarchy = std::mem::take(&mut self.scratch.hierarchy);
        let mut path = std::mem::take(&mut self.scratch.hierarchy_path);
        let mut entities = std::mem::take(&mut self.scratch.display_entities);
        hierarchy.clear();
        entities.clear();
        entities.extend(self.entity_to_body.keys().copied());
        me_base::sort::sort_unstable_by_key(&mut entities, |&entity| order_key(&self.orders, entity));
        for &entity in &entities {
            if let Some(binding) = self.entity_to_body.get_mut(&entity) {
                let node = hierarchy_transform_with_path(world, entity, &mut hierarchy, &mut path);
                if binding.track_display_parents(world, entity, node).is_some() {
                    binding.display.record(&self.rigid_body_set[binding.handle], advance, &mut self.display_revision);
                }
                binding.display.writeback_reset = false;
            }
        }
        self.scratch.hierarchy = hierarchy;
        self.scratch.hierarchy_path = path;
        self.scratch.display_entities = entities;
    }
}

// Frame scripts can invalidate a binding even on a render frame without a fixed step.
pub fn refresh_display_bindings(world: &mut World) {
    world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
        let physics = &mut *physics;
        if physics.entity_to_body.is_empty() {
            return;
        }
        let mut hierarchy = std::mem::take(&mut physics.scratch.hierarchy);
        let mut path = std::mem::take(&mut physics.scratch.hierarchy_path);
        let mut entities = std::mem::take(&mut physics.scratch.display_entities);
        hierarchy.clear();
        entities.clear();
        entities.extend(physics.entity_to_body.keys().copied());
        me_base::sort::sort_unstable_by_key(&mut entities, |&entity| order_key(&physics.orders, entity));

        let tick_window = physics.sync_cache.display_epoch.check(world);
        let (parents_clean, rb_id, local_id) = if let Some((cmp, this)) = tick_window {
            let local_id = world.component_id::<LocalTransform>();
            let clean = physics.sync_cache.epoch.initialized
                && !physics.sync_cache.parents_or_ancestors_dirty(world, cmp, this);
            (clean, world.component_id::<RigidBody2D>(), local_id)
        } else {
            (false, None, None)
        };

        for &entity in &entities {
            let Some(binding) = physics.entity_to_body.get_mut(&entity) else { continue; };
            if parents_clean
                && binding.config.kind == BodyKind::Fixed
                && binding.display.sample.is_some()
                && let Some((cmp, this)) = tick_window
                && let Ok(er) = world.get_entity(entity)
                && rb_id.is_some_and(|id| er.get_change_ticks_by_id(id).is_some_and(|t| !t.is_changed(cmp, this)))
                && local_id.is_some_and(|id| er.get_change_ticks_by_id(id).is_some_and(|t| !t.is_changed(cmp, this)))
            {
                continue;
            }
            let Some(config) = world.get::<RigidBody2D>(entity).filter(|config| config.enabled && config.kind == binding.config.kind) else {
                binding.display = BodyDisplayHistory::default();
                continue;
            };
            let node = hierarchy_transform_with_path(world, entity, &mut hierarchy, &mut path);
            if !world.get::<LocalTransform>(entity).is_some_and(|local| TransformFrame::new(node.matrix, local).valid_scale()) {
                binding.display = BodyDisplayHistory::default();
                continue;
            }
            let Some(parents_changed) = binding.track_display_parents(world, entity, node) else { continue; };
            let config_changed = binding.track_display_config(*config);
            if (parents_changed || config_changed) && let Some(sample) = binding.display.sample
            {
                // Collapse the zero-step display now and carry the break into the next solver commit.
                binding.display.collapse(sample.current, &mut physics.display_revision);
            }
        }
        physics.sync_cache.display_epoch.record(world, world.read_change_tick());
        physics.scratch.hierarchy = hierarchy;
        physics.scratch.hierarchy_path = path;
        physics.scratch.display_entities = entities;
    });
}

pub(crate) fn remove_display_binding(event: On<Remove<RigidBody2D>>, physics: Option<ResMut<PhysicsWorld2D>>) {
    if let Some(mut physics) = physics
        && let Some(binding) = physics.entity_to_body.get_mut(&event.entity)
    {
        binding.display = BodyDisplayHistory::default();
    }
}
