use super::{ColliderSlot, PhysicsWorld2D};
use crate::{Collider2D, PhysicsEvents2D, events2d::{ColliderPair, order_key, pair_key}, transforms2d::hierarchy_transform};
use me_ecs::{Entity, World, bevy_ecs::{lifecycle::HookContext, world::{DeferredWorld, WorldId}}};
use rapier2d::prelude::ColliderHandle;
use std::{collections::{HashMap, HashSet}, sync::{Mutex, atomic::{AtomicU64, Ordering}}};

#[cfg(test)]
mod tests;

static NEXT_PUBLICATION: AtomicU64 = AtomicU64::new(1);

/// Identity of one published ordinary collider. Publication numbers are unique across physics worlds.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ColliderRef2D(Entity, u64);

impl ColliderRef2D {
    /// Transport used by the script host. The SDK keeps the token private.
    pub fn to_token(self) -> String { format!("{}:{}", self.0.to_bits(), self.1) }

    pub fn from_token(token: &str) -> Option<Self> {
        let (entity, publication) = token.split_once(':')?;
        Some(Self(Entity::try_from_bits(entity.parse().ok()?)?, publication.parse().ok()?))
    }
}

type RefPair = (ColliderRef2D, ColliderRef2D);

#[derive(Default)]
pub(super) struct IgnoredCollisions {
    world: Option<WorldId>,
    publications: HashMap<Entity, ColliderRef2D>,
    pending: Mutex<HashMap<RefPair, bool>>,
    active: HashSet<RefPair>,
    removed_components: HashSet<Entity>,
    pub(super) handles: HashSet<ColliderPair>,
    pub(super) endpoints: HashSet<ColliderHandle>,
}

impl IgnoredCollisions {
    pub(super) fn pending_count(&self) -> usize { self.pending.lock().unwrap().len() }

    pub(super) fn publish(&mut self, world: WorldId, entity: Entity) {
        self.world = Some(world);
        self.publications.entry(entity).or_insert_with(|| {
            let publication = NEXT_PUBLICATION.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .expect("2D collider publication IDs exhausted");
            ColliderRef2D(entity, publication)
        });
    }

    pub(super) fn revoke(&mut self, entity: Entity) {
        let Some(reference) = self.publications.remove(&entity) else { return; };
        self.pending.get_mut().unwrap().retain(|&(a, b), _| a != reference && b != reference);
        self.active.retain(|&(a, b)| a != reference && b != reference);
    }
}

pub(crate) fn remove_collider_publication(mut world: DeferredWorld<'_>, context: HookContext) {
    if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() {
        let state = &mut physics.ignored_collisions;
        if state.publications.contains_key(&context.entity) {
            state.revoke(context.entity);
            state.removed_components.insert(context.entity);
        }
    }
}

impl PhysicsWorld2D {
    pub(super) fn unpublish_removed_colliders(&mut self, world: &World, events: &mut PhysicsEvents2D) -> bool {
        let mut removed: Vec<_> = self.ignored_collisions.removed_components.drain().collect();
        if removed.is_empty() {
            return false;
        }
        me_base::sort::sort_by_key(&mut removed, |&entity| order_key(&self.orders, entity));
        for entity in removed {
            if let Some(binding) = self.entity_to_colliders.get_mut(&entity).and_then(|bindings| bindings.remove(&ColliderSlot::Single)) {
                self.remove_collider(world, binding.handle, None, events);
            }
        }
        true
    }

    pub fn get_collider_ref_2d(&self, world: &World, entity: Entity) -> Option<ColliderRef2D> {
        if self.ignored_collisions.world != Some(world.id()) { return None; }
        let reference = *self.ignored_collisions.publications.get(&entity)?;
        (world.get::<Collider2D>(entity).is_some_and(|collider| collider.enabled)
            && hierarchy_transform(world, entity, &mut HashMap::new()).active).then_some(reference)
    }

    /// Queue a pair change for the next physics substep. Script callbacks have shared world access.
    pub fn ignore_collision_2d(&self, world: &World, a: ColliderRef2D, b: ColliderRef2D, ignore: bool) -> bool {
        if a == b || self.get_collider_ref_2d(world, a.0) != Some(a) || self.get_collider_ref_2d(world, b.0) != Some(b) { return false; }
        let pair = if a < b { (a, b) } else { (b, a) };
        self.ignored_collisions.pending.lock().unwrap().insert(pair, ignore);
        true
    }

    pub(super) fn commit_ignored_collisions(&mut self, events: &mut PhysicsEvents2D) {
        let state = &mut self.ignored_collisions;
        for (pair, ignore) in state.pending.get_mut().unwrap().drain() {
            // Synchronization revokes requests from unpublished endpoints before this drain.
            if ignore { state.active.insert(pair); } else { state.active.remove(&pair); }
        }
        let handle = |reference: ColliderRef2D| {
            self.entity_to_colliders.get(&reference.0)?.get(&ColliderSlot::Single).map(|binding| binding.handle)
        };
        let next: HashSet<_> = state.active.iter().filter_map(|&(a, b)| {
            Some(pair_key(handle(a)?, handle(b)?))
        }).collect();
        if next == state.handles { return; }
        for &pair in next.difference(&state.handles) {
            self.overlaps.close_pair(pair, &self.orders, events);
        }
        let dirty: HashSet<_> = state.handles.symmetric_difference(&next).flat_map(|&(a, b)| [a, b]).collect();
        state.endpoints = next.iter().flat_map(|&(a, b)| [a, b]).collect();
        state.handles = next;
        let mut dirty: Vec<_> = dirty.into_iter().collect();
        me_base::sort::sort_unstable_by_key(&mut dirty, |handle| handle.into_raw_parts());
        for handle in dirty {
            if let Some(collider) = self.collider_set.get_mut(handle) {
                // Refresh resting pairs without replacing geometry or invalidating nearby manifolds.
                collider.set_position(*collider.position());
                if let Some(parent) = collider.parent() { self.island_manager.wake_up(&mut self.rigid_body_set, parent, true); }
                self.sync_contact_hooks(handle);
            }
        }
    }
}
