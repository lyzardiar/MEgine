#[cfg(feature = "physics-2d")]
use crate::world2d::ColliderOwner;
use me_base::Vec2;
use me_ecs::{Entity, Resource, bevy_ecs};
#[cfg(feature = "physics-2d")]
use me_ecs::World;
#[cfg(feature = "physics-2d")]
use rapier2d::prelude::{ColliderHandle, ColliderSet, CollisionEvent, CollisionEventFlags, ContactPair, EventHandler, NarrowPhase, RigidBodySet, SoftBodySet, SoftBodyTearEvent};
use std::collections::HashMap;
#[cfg(feature = "physics-2d")]
use std::collections::HashSet;
#[cfg(feature = "physics-2d")]
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PhysicsEventKind {
    Enter,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionEvent2D {
    pub kind: PhysicsEventKind,
    pub entity_a: Entity,
    pub entity_b: Entity,
    pub point: Vec2,
    pub normal_a_to_b: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEvent2D {
    pub kind: PhysicsEventKind,
    pub sensor: Entity,
    pub other: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PhysicsEvent2D {
    Collision(CollisionEvent2D),
    Trigger(TriggerEvent2D),
}

#[derive(Clone, Copy, Debug, Default)]
struct EventBatch {
    collisions: usize,
    triggers: usize,
    reclassified_collisions: usize,
    reclassified_triggers: usize,
}

#[derive(Resource, Clone, Default, Debug)]
pub struct PhysicsEvents2D {
    pub collisions: Vec<CollisionEvent2D>,
    pub triggers: Vec<TriggerEvent2D>,
    batches: Vec<EventBatch>,
    #[cfg(feature = "physics-2d")]
    reclassified_collisions: std::ops::Range<usize>,
    #[cfg(feature = "physics-2d")]
    reclassified_triggers: std::ops::Range<usize>,
}

impl PhysicsEvents2D {
    pub fn clear(&mut self) {
        self.collisions.clear();
        self.triggers.clear();
        self.batches.clear();
    }

    /// Read fixed-substep batches in publication order, with old classifications closed first.
    pub fn ordered_since(&self, collisions: usize, triggers: usize) -> impl Iterator<Item = PhysicsEvent2D> + '_ {
        fn unread<T>(events: &[T], start: usize, end: usize, cursor: usize) -> &[T] {
            let end = end.min(events.len());
            &events[start.max(cursor).min(end)..end]
        }
        let end = EventBatch { collisions: self.collisions.len(), triggers: self.triggers.len(), ..Default::default() };
        let first = self.batches.partition_point(|batch| batch.collisions <= collisions && batch.triggers <= triggers);
        let previous = first.checked_sub(1).map(|i| self.batches[i]).unwrap_or_default();
        self.batches[first..].iter().copied().chain(std::iter::once(end)).scan(previous, move |start, end| {
            let collision_exits = start.collisions + end.reclassified_collisions;
            let trigger_exits = start.triggers + end.reclassified_triggers;
            let collision_events = |start, end| unread(&self.collisions, start, end, collisions).iter().copied().map(PhysicsEvent2D::Collision);
            let trigger_events = |start, end| unread(&self.triggers, start, end, triggers).iter().copied().map(PhysicsEvent2D::Trigger);
            let batch = trigger_events(start.triggers, trigger_exits).chain(collision_events(start.collisions, collision_exits))
                .chain(trigger_events(trigger_exits, end.triggers)).chain(collision_events(collision_exits, end.collisions));
            *start = end;
            Some(batch)
        }).flatten()
    }

    #[cfg(feature = "physics-2d")]
    pub(crate) fn sort(&mut self, orders: &HashMap<Entity, u32>) {
        fn sort_events<T, K: Ord>(events: &mut [T], reclassified: &std::ops::Range<usize>, key: impl Fn(&T) -> K) {
            let count = reclassified.len();
            if count != 0 { events[..reclassified.end].rotate_right(count); }
            let (exits, other) = events.split_at_mut(count);
            me_base::sort::sort_by_key(exits, &key);
            me_base::sort::sort_by_key(other, key);
        }
        sort_events(&mut self.collisions, &self.reclassified_collisions, |e| (e.kind, order_key(orders, e.entity_a), order_key(orders, e.entity_b)));
        sort_events(&mut self.triggers, &self.reclassified_triggers, |e| (e.kind, order_key(orders, e.sensor), order_key(orders, e.other)));
        if !self.collisions.is_empty() || !self.triggers.is_empty() {
            self.batches.push(EventBatch { collisions: self.collisions.len(), triggers: self.triggers.len(),
                reclassified_collisions: self.reclassified_collisions.len(), reclassified_triggers: self.reclassified_triggers.len() });
        }
    }

    #[cfg(feature = "physics-2d")]
    pub(crate) fn append(&mut self, mut events: Self) {
        if events.batches.is_empty() { return; }
        let last = self.batches.last().copied().unwrap_or_default();
        let (collisions, triggers) = (self.collisions.len(), self.triggers.len());
        if collisions != last.collisions || triggers != last.triggers {
            self.batches.push(EventBatch { collisions, triggers, ..Default::default() });
        }
        self.batches.extend(events.batches.into_iter().map(|batch| EventBatch {
            collisions: collisions + batch.collisions, triggers: triggers + batch.triggers, ..batch
        }));
        self.collisions.append(&mut events.collisions);
        self.triggers.append(&mut events.triggers);
    }
}

#[allow(dead_code)]
pub(crate) fn order_key(orders: &HashMap<Entity, u32>, entity: Entity) -> (u32, u64) {
    (orders.get(&entity).copied().unwrap_or(u32::MAX), entity.to_bits())
}

#[cfg(feature = "physics-2d")]
pub(crate) use self::runtime::*;

#[cfg(feature = "physics-2d")]
mod runtime {
    use super::*;

#[derive(Clone, Copy, Default)]
struct Contact {
    point: Vec2,
    normal: Vec2,
}

#[derive(Clone, Copy)]
struct RawEvent {
    event: CollisionEvent,
    contact: Contact,
}

#[derive(Default)]
pub(crate) struct EventCollector(Mutex<Vec<RawEvent>>);

impl EventHandler for EventCollector {
    fn handle_collision_event(&self, bodies: &RigidBodySet, _: &ColliderSet, event: CollisionEvent, pair: Option<&ContactPair>) {
        let contact = pair.filter(|_| event.started()).map_or_else(Contact::default, |pair| contact_data(pair, event.collider1(), bodies));
        self.0.lock().unwrap().push(RawEvent { event, contact });
    }

    fn handle_contact_force_event(&self, _: f32, _: &RigidBodySet, _: &ColliderSet, _: &ContactPair, _: f32) {}

    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

fn contact_data(pair: &ContactPair, first: ColliderHandle, bodies: &RigidBodySet) -> Contact {
    pair.solver_manifolds().iter().find_map(|manifold| {
        let normal = manifold.data.normal.try_normalize()?;
        let normal = if pair.collider1 == first { normal } else { -normal };
        manifold.data.solver_contacts.iter().find_map(|contact| {
            let (a, b) = manifold.data.solver_contact_world_points(contact, bodies);
            let point = a * 0.5 + b * 0.5;
            point.is_finite().then_some(Contact { point, normal })
        })
    }).unwrap_or_default()
}

pub(crate) type SolidEntityPair = (Entity, Entity);

pub(crate) fn solid_entity_pair(a: Entity, b: Entity) -> SolidEntityPair {
    if a.to_bits() > b.to_bits() { (b, a) } else { (a, b) }
}

pub(crate) type ColliderPair = (ColliderHandle, ColliderHandle);

pub(crate) fn pair_key(a: ColliderHandle, b: ColliderHandle) -> ColliderPair {
    if a.into_raw_parts() < b.into_raw_parts() { (a, b) } else { (b, a) }
}

impl EventCollector {
    pub(crate) fn discard_pairs(&self, pairs: &HashSet<ColliderPair>) {
        if !pairs.is_empty() {
            self.0.lock().unwrap().retain(|raw| !pairs.contains(&pair_key(raw.event.collider1(), raw.event.collider2())));
        }
    }

    pub fn reconcile_boundary_contacts(&self, narrow: &NarrowPhase, bodies: &RigidBodySet,
        handles: impl Iterator<Item = ColliderHandle>, is_boundary: impl Fn(ColliderHandle) -> bool, overlaps: &Overlaps,
    ) {
        let mut handles = handles.peekable();
        if handles.peek().is_none() { return; }
        let boundary = |a, b| is_boundary(a) || is_boundary(b);
        let mut incoming = self.0.lock().unwrap();
        incoming.retain(|raw| raw.event.sensor() || !boundary(raw.event.collider1(), raw.event.collider2()));
        let mut active = HashSet::new();
        for handle in handles {
            for pair in narrow.contact_pairs_with(handle).filter(|pair| pair.has_any_active_contact()) {
                let (a, b) = pair_key(pair.collider1, pair.collider2);
                if active.insert((a, b)) && !overlaps.pairs.contains_key(&(a, b)) {
                    incoming.push(RawEvent { event: CollisionEvent::Started(a, b, CollisionEventFlags::empty()), contact: contact_data(pair, a, bodies) });
                }
            }
        }
        for (&(a, b), pair) in &overlaps.pairs {
            if pair.kind == PairKind::Solid && boundary(a, b) && !active.contains(&(a, b)) {
                incoming.push(RawEvent { event: CollisionEvent::Stopped(a, b, CollisionEventFlags::empty()), contact: Contact::default() });
            }
        }
    }

    pub fn restore_contacts(&self, narrow_phase: &NarrowPhase, bodies: &RigidBodySet, pairs: impl Iterator<Item = ColliderPair>) {
        // F0 can close and reopen contact between solves. Rapier then retains the same
        // active manifold and emits no start, though our overlap was already closed.
        let mut events = self.0.lock().unwrap();
        for (a, b) in pairs {
            if let Some(pair) = narrow_phase.contact_pair(a, b).filter(|pair| pair.has_any_active_contact()) {
                let event = CollisionEvent::Started(a, b, CollisionEventFlags::empty());
                events.push(RawEvent { event, contact: contact_data(pair, a, bodies) });
            }
        }
    }

    pub fn restore_intersections(&self, narrow_phase: &NarrowPhase, pairs: Vec<ColliderPair>) {
        let mut events = self.0.lock().unwrap();
        for (a, b) in pairs {
            if narrow_phase.intersection_pair(a, b) == Some(true) {
                events.push(RawEvent { event: CollisionEvent::Started(a, b, CollisionEventFlags::SENSOR), contact: Contact::default() });
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PairKind {
    Solid,
    Trigger,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct EntityPair {
    first: Entity,
    second: Entity,
    kind: PairKind,
}

impl EntityPair {
    fn new(a: ColliderOwner, b: ColliderOwner, orders: &HashMap<Entity, u32>) -> Self {
        let (kind, swap) = match (a.is_sensor, b.is_sensor) {
            (true, false) => (PairKind::Trigger, false),
            (false, true) => (PairKind::Trigger, true),
            (true, true) => (PairKind::Trigger, order_key(orders, a.entity) > order_key(orders, b.entity)),
            (false, false) => (PairKind::Solid, a.entity.to_bits() > b.entity.to_bits()),
        };
        let (first, second) = if swap { (b.entity, a.entity) } else { (a.entity, b.entity) };
        Self { first, second, kind }
    }

    fn emit(self, events: &mut PhysicsEvents2D, orders: &HashMap<Entity, u32>, kind: PhysicsEventKind, contact: Contact, normal_from: Entity) {
        let (mut a, mut b) = (self.first, self.second);
        if self.kind == PairKind::Solid && order_key(orders, b) < order_key(orders, a) {
            (a, b) = (b, a);
        }
        if self.kind == PairKind::Solid {
            let normal = if normal_from == a { contact.normal } else { -contact.normal };
            events.collisions.push(CollisionEvent2D { kind, entity_a: a, entity_b: b, point: contact.point, normal_a_to_b: normal });
        } else {
            events.triggers.push(TriggerEvent2D { kind, sensor: a, other: b });
        }
    }
}

#[derive(Default)]
pub(crate) struct Overlaps {
    pairs: HashMap<ColliderPair, EntityPair>,
    neighbors: HashMap<ColliderHandle, HashSet<ColliderHandle>>,
    counts: HashMap<EntityPair, u32>,
}

impl Overlaps {
    pub(crate) fn close_pair(&mut self, handles: ColliderPair, orders: &HashMap<Entity, u32>, events: &mut PhysicsEvents2D) {
        if let Some(pair) = self.remove_pair(handles) {
            pair.emit(events, orders, PhysicsEventKind::Exit, Contact::default(), pair.first);
        }
    }

    pub(crate) fn has_solid_pair(&self, a: Entity, b: Entity) -> bool {
        let (first, second) = solid_entity_pair(a, b);
        self.counts.contains_key(&EntityPair { first, second, kind: PairKind::Solid })
    }

    pub fn suppress_solids(
        &mut self, blocked: &HashSet<SolidEntityPair>, orders: &HashMap<Entity, u32>, events: &mut PhysicsEvents2D,
        suppressed: &mut Vec<ColliderPair>,
    ) {
        let start = suppressed.len();
        suppressed.extend(self.pairs.iter().filter_map(|(&handles, pair)| {
            (pair.kind == PairKind::Solid && blocked.contains(&(pair.first, pair.second))).then_some(handles)
        }));
        for &handles in &suppressed[start..] {
            if let Some(pair) = self.remove_pair(handles) {
                pair.emit(events, orders, PhysicsEventKind::Exit, Contact::default(), pair.first);
            }
        }
    }

    pub fn has_collider(&self, handle: ColliderHandle) -> bool {
        self.neighbors.contains_key(&handle)
    }

    pub fn has_neighbor(&self, handle: ColliderHandle, matches: impl FnMut(ColliderHandle) -> bool) -> bool {
        self.neighbors.get(&handle).into_iter().flatten().copied().any(matches)
    }

    pub fn reclassify_sensors(
        &mut self, changed: &HashSet<ColliderHandle>, owners: &HashMap<ColliderHandle, ColliderOwner>,
        orders: &HashMap<Entity, u32>, events: &mut PhysicsEvents2D,
    ) -> Vec<ColliderPair> {
        let (collision_start, trigger_start) = (events.collisions.len(), events.triggers.len());
        let candidates: HashSet<_> = changed.iter().flat_map(|&handle| {
            self.neighbors.get(&handle).into_iter().flatten().map(move |&other| pair_key(handle, other))
        }).collect();
        let mut intersections = Vec::new();
        for handles in candidates {
            let (Some(&a), Some(&b)) = (owners.get(&handles.0), owners.get(&handles.1)) else { continue };
            let next = EntityPair::new(a, b, orders);
            let previous = self.pairs[&handles];
            if previous != next {
                if let Some(pair) = self.remove_pair(handles) {
                    pair.emit(events, orders, PhysicsEventKind::Exit, Contact::default(), pair.first);
                }
                // Rapier keeps the same intersection edge if it was already a trigger.
                // Recheck those pairs after stepping so a changed sensor owner can enter.
                if previous.kind == PairKind::Trigger && next.kind == PairKind::Trigger {
                    intersections.push(handles);
                }
            }
        }
        events.reclassified_collisions = collision_start..events.collisions.len();
        events.reclassified_triggers = trigger_start..events.triggers.len();
        intersections
    }

    pub fn collect(&mut self, incoming: EventCollector, owners: &HashMap<ColliderHandle, ColliderOwner>, final_state: impl Fn(ColliderHandle, bool) -> bool,
        final_pose_triggers: HashSet<ColliderPair>,
        orders: &HashMap<Entity, u32>, events: &mut PhysicsEvents2D,
    ) {
        let mut incoming = incoming.0.into_inner().unwrap();
        let final_state_pair = |(a, b), sensor| final_state(a, sensor) || final_state(b, sensor);
        // Rapier updates its broad phase after integration, but can leave the narrow phase
        // at the starting pose. Keep complete primitive CCD crossings between two clear poses.
        let mut transient_starts = HashSet::new();
        let mut transient_stops = HashSet::new();
        for raw in incoming.iter().filter(|raw| raw.event.sensor()) {
            let pair = pair_key(raw.event.collider1(), raw.event.collider2());
            if !final_state_pair(pair, true) && !self.pairs.contains_key(&pair) && !final_pose_triggers.contains(&pair) {
                if raw.event.started() { transient_starts.insert(pair); } else { transient_stops.insert(pair); }
            }
        }
        transient_starts.retain(|pair| transient_stops.contains(pair));
        incoming.retain(|raw| !raw.event.sensor() || transient_starts.contains(&pair_key(raw.event.collider1(), raw.event.collider2())));
        let flags = CollisionEventFlags::SENSOR;
        incoming.extend(final_pose_triggers.iter().filter(|pair| !self.pairs.contains_key(pair)).map(|&(a, b)| {
            RawEvent { event: CollisionEvent::Started(a, b, flags), contact: Contact::default() }
        }));
        incoming.extend(self.pairs.iter().filter_map(|(&(a, b), pair)| {
            (pair.kind == PairKind::Trigger && !final_pose_triggers.contains(&(a, b))).then_some(
                RawEvent { event: CollisionEvent::Stopped(a, b, flags), contact: Contact::default() })
        }));
        me_base::sort::sort_by_key(&mut incoming, |raw| {
            let (a, b) = pair_key(raw.event.collider1(), raw.event.collider2());
            (a.into_raw_parts(), b.into_raw_parts())
        });
        let mut stopped = Vec::new();
        for group in incoming.chunk_by(|a, b| {
            pair_key(a.event.collider1(), a.event.collider2()) == pair_key(b.event.collider1(), b.event.collider2())
        }) {
            let last = group.last().unwrap().event;
            let handles = pair_key(last.collider1(), last.collider2());
            let final_state = final_state_pair(handles, last.sensor());
            if !self.pairs.contains_key(&handles)
                && (!final_state || last.started())
                && let Some(raw) = if final_state { group.last() } else { group.iter().find(|raw| raw.event.started()) }
                && let (Some(&a), Some(&b)) = (owners.get(&raw.event.collider1()), owners.get(&raw.event.collider2()))
                && a.entity != b.entity
            {
                let pair = EntityPair::new(a, b, orders);
                self.pairs.insert(handles, pair);
                self.neighbors.entry(handles.0).or_default().insert(handles.1);
                self.neighbors.entry(handles.1).or_default().insert(handles.0);
                let count = self.counts.entry(pair).or_default();
                if *count == 0 {
                    pair.emit(events, orders, PhysicsEventKind::Enter, raw.contact, a.entity);
                }
                *count += 1;
            }
            if last.stopped() && owners.contains_key(&handles.0) && owners.contains_key(&handles.1) {
                stopped.push(handles);
            }
        }
        // Count starts before stops across distinct handles to keep one entity-level
        // overlap when Rapier switches chunk contacts during the same substep.
        for pair in stopped {
            if let Some(pair) = self.remove_pair(pair) {
                pair.emit(events, orders, PhysicsEventKind::Exit, Contact::default(), pair.first);
            }
        }
    }

    pub fn remove_collider(&mut self, handle: ColliderHandle, world: &World, orders: &HashMap<Entity, u32>, events: &mut PhysicsEvents2D) {
        for other in self.neighbors.remove(&handle).unwrap_or_default() {
            if let Some(pair) = self.remove_pair(pair_key(handle, other))
                && (world.get_entity(pair.first).is_ok() || world.get_entity(pair.second).is_ok())
            {
                pair.emit(events, orders, PhysicsEventKind::Exit, Contact::default(), pair.first);
            }
        }
    }

    fn remove_pair(&mut self, (a, b): ColliderPair) -> Option<EntityPair> {
        let pair = self.pairs.remove(&(a, b))?;
        for (handle, other) in [(a, b), (b, a)] {
            if let Some(neighbors) = self.neighbors.get_mut(&handle) {
                neighbors.remove(&other);
                if neighbors.is_empty() {
                    self.neighbors.remove(&handle);
                }
            }
        }
        let count = self.counts.get_mut(&pair).unwrap();
        *count -= 1;
        if *count != 0 {
            return None;
        }
        self.counts.remove(&pair);
        Some(pair)
    }
}
}
