use super::{ColliderOwner, ColliderSlot, PhysicsWorld2D};
use crate::{SurfaceEffector2D, colliders2d::Geometry, effective_surface_effector_direction_2d};
use me_base::{Mat4, Vec2};
use me_ecs::{Entity, World, WorldTransform};
use rapier2d::prelude::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq)]
struct ResolvedEffector {
    velocity: Vec2,
    layers: u32,
}

#[derive(Default)]
pub(super) struct SurfaceEffectors {
    active: HashMap<ColliderHandle, ResolvedEffector>,
    // Keep the last solver configuration across synchronization calls that don't step.
    previous: HashMap<ColliderHandle, Option<ResolvedEffector>>,
}

impl SurfaceEffectors {
    pub(super) fn has_state(&self) -> bool { !self.active.is_empty() || !self.previous.is_empty() }

    pub(super) fn remove(&mut self, handle: ColliderHandle) {
        self.active.remove(&handle);
        self.previous.remove(&handle);
    }

    pub(super) fn modify_solver_contacts(&self, owners: &HashMap<ColliderHandle, ColliderOwner>, context: &mut ContactModificationContext) {
        let (effector, actor, body, sign) = if let Some(effector) = self.active.get(&context.collider1) {
            (effector, context.collider2, context.rigid_body2, 1.0)
        } else if let Some(effector) = self.active.get(&context.collider2) {
            (effector, context.collider1, context.rigid_body1, -1.0)
        } else {
            return;
        };
        let Some(actor) = owners.get(&actor).filter(|actor| !actor.is_sensor) else { return; };
        if effector.layers & actor.group == 0 || !body.and_then(|body| context.bodies.get(body)).is_some_and(RigidBody::is_dynamic) { return; }
        let Some(manifold) = context.rigid_mut() else { return; };
        // Rapier solves v1 - v2 + tangent_velocity = 0 along the tangent.
        let velocity = projected_velocity(effector.velocity, *manifold.normal) * sign;
        for contact in manifold.solver_contacts.iter_mut() { contact.tangent_velocity = velocity; }
    }
}

fn projected_velocity(velocity: Vec2, normal: Vec2) -> Vec2 {
    let tangent = normal.perp();
    tangent * velocity.dot(tangent)
}

impl PhysicsWorld2D {
    pub(super) fn sync_surface_effector(&mut self, world: &World, entity: Entity, matrix: Mat4, body: Option<RigidBodyHandle>, has_effectors: bool) {
        if !has_effectors && self.surface_effectors.active.is_empty() && self.surface_effectors.previous.is_empty() { return; }
        let Some(binding) = self.entity_to_colliders.get(&entity).and_then(|bindings| bindings.get(&ColliderSlot::Single)) else { return; };
        let handle = binding.handle;
        let resolved = world.get::<SurfaceEffector2D>(entity).map(|config| config.normalized())
            .filter(|config| config.enabled && config.speed != 0.0 && config.affect_layers != 0)
            .filter(|_| !binding.spec.surface.sensor && matches!(binding.spec.geometry, Geometry::Single(_))
                && body.is_none_or(|body| self.rigid_body_set[body].is_fixed()))
            .and_then(|config| {
                let direction = effective_surface_effector_direction_2d(&WorldTransform { matrix: matrix.to_cols_array() })?;
                Some(ResolvedEffector { velocity: direction * config.speed, layers: config.affect_layers })
            });
        let previous = self.surface_effectors.active.get(&handle).copied();
        if previous == resolved { return; }
        self.surface_effectors.previous.entry(handle).or_insert(previous);
        if let Some(resolved) = resolved { self.surface_effectors.active.insert(handle, resolved); }
        else { self.surface_effectors.active.remove(&handle); }
        self.sync_contact_hooks(handle);
    }

    pub(super) fn sync_contact_hooks(&mut self, handle: ColliderHandle) -> ActiveHooks {
        let current = self.collider_set[handle].active_hooks();
        let mut hooks = current - (ActiveHooks::MODIFY_SOLVER_CONTACTS | ActiveHooks::FILTER_CONTACT_PAIRS | ActiveHooks::FILTER_INTERSECTION_PAIR);
        if self.ignored_collisions.endpoints.contains(&handle) {
            hooks |= ActiveHooks::FILTER_CONTACT_PAIRS | ActiveHooks::FILTER_INTERSECTION_PAIR;
        }
        if !self.collider_to_entity[&handle].body_enabled { hooks |= ActiveHooks::FILTER_INTERSECTION_PAIR; }
        if self.one_way.colliders.contains_key(&handle) {
            hooks |= ActiveHooks::MODIFY_SOLVER_CONTACTS | ActiveHooks::FILTER_CONTACT_PAIRS;
        }
        if !self.collider_set[handle].is_sensor() && self.relative_joints.contact_owners.contains(&self.collider_to_entity[&handle].entity) {
            hooks |= ActiveHooks::FILTER_CONTACT_PAIRS;
        }
        if self.edge_colliders.contains_key(&handle) || self.composite_colliders.get(&handle).is_some_and(|geometry| geometry.needs_contact_filter())
            || self.polygon_colliders.get(&handle).is_some_and(|polygon| polygon.needs_contact_filter())
            || self.surface_effectors.active.contains_key(&handle) || self.surface_effectors.previous.contains_key(&handle)
        {
            hooks |= ActiveHooks::MODIFY_SOLVER_CONTACTS;
        }
        if hooks != current { self.collider_set[handle].set_active_hooks(hooks); }
        hooks
    }

    pub(super) fn wake_surface_effector_pairs(&mut self) {
        let mut wake = HashSet::new();
        for (&platform, &previous) in &self.surface_effectors.previous {
            let current = self.surface_effectors.active.get(&platform).copied();
            for pair in self.narrow_phase.contact_pairs_with(platform) {
                if !pair.rigid().is_some_and(|pair| pair.manifolds.iter().any(|manifold| !manifold.data.solver_contacts.is_empty())) { continue; }
                let actor = if pair.collider1 == platform { pair.collider2 } else { pair.collider1 };
                let Some(owner) = self.collider_to_entity.get(&actor).filter(|owner| !owner.is_sensor) else { continue; };
                let velocity = |effector: Option<ResolvedEffector>| {
                    effector.filter(|effector| effector.layers & owner.group != 0).map_or(Vec2::ZERO, |effector| effector.velocity)
                };
                if velocity(previous) != velocity(current) && let Some(body) = self.collider_set[actor].parent()
                    && self.rigid_body_set[body].is_dynamic()
                {
                    wake.insert(body);
                }
            }
        }
        let mut wake: Vec<_> = wake.into_iter().collect();
        me_base::sort::sort_unstable_by_key(&mut wake, |body| body.into_raw_parts());
        for body in wake { self.island_manager.wake_up(&mut self.rigid_body_set, body, true); }
    }

    pub(super) fn finish_surface_effector_step(&mut self) {
        // Retain MODIFY through the step that clears the old target so Rapier
        // cannot recycle a stale conveyor contact when the last hook is removed.
        for (handle, _) in std::mem::take(&mut self.surface_effectors.previous) {
            if !self.surface_effectors.active.contains_key(&handle) { self.sync_contact_hooks(handle); }
        }
    }
}

#[cfg(test)]
mod tests;
