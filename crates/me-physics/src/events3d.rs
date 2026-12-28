
use crate::PhysicsEventKind;
#[cfg(feature = "physics-3d")]
use crate::{events2d::order_key, world3d::{ColliderOwner3D, PhysicsWorld3D}};
use me_base::Vec3;
use me_ecs::{Entity, Resource, bevy_ecs};
#[cfg(feature = "physics-3d")]
use me_ecs::World;
#[cfg(feature = "physics-3d")]
use rapier3d::prelude::{ColliderHandle, ColliderSet, CollisionEvent, CollisionEventFlags, ContactPair, EventHandler, RigidBodySet, SoftBodySet, SoftBodyTearEvent};
#[cfg(feature = "physics-3d")]
use std::collections::{HashMap, HashSet};
#[cfg(feature = "physics-3d")]
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionEvent3D {
    pub kind: PhysicsEventKind,
    pub entity_a: Entity,
    pub entity_b: Entity,
    pub point: Vec3,
    pub normal_a_to_b: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEvent3D {
    pub kind: PhysicsEventKind,
    pub sensor: Entity,
    pub other: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PhysicsEvent3D {
    Collision(CollisionEvent3D),
    Trigger(TriggerEvent3D),
}

#[derive(Resource, Default, Debug)]
pub struct PhysicsEvents3D {
    pub collisions: Vec<CollisionEvent3D>,
    pub triggers: Vec<TriggerEvent3D>,
    /// Frame-local stream in fixed-substep order, including cross-type reclassification.
    pub ordered: Vec<PhysicsEvent3D>,
}

impl PhysicsEvents3D {
    pub fn clear(&mut self) {
        self.collisions.clear();
        self.triggers.clear();
        self.ordered.clear();
    }
}

#[cfg(feature = "physics-3d")]
pub(crate) use self::runtime::*;

#[cfg(feature = "physics-3d")]
mod runtime {
    use super::*;

impl PhysicsEvents3D {
    fn project(transition: Transition, orders: &HashMap<Entity, u32>) -> PhysicsEvent3D {
        let Transition { pair, kind, contact } = transition;
        let (a, b) = pair.ordered_entities(orders);
        if pair.sensor.is_some() {
            PhysicsEvent3D::Trigger(TriggerEvent3D { kind, sensor: a, other: b })
        } else {
            let normal = if pair.a == a { contact.normal } else { -contact.normal };
            PhysicsEvent3D::Collision(CollisionEvent3D { kind, entity_a: a, entity_b: b, point: contact.point, normal_a_to_b: normal })
        }
    }

    pub(crate) fn append_step(&mut self, transitions: &mut [Transition], orders: &HashMap<Entity, u32>) {
        if transitions.is_empty() { return; }
        me_base::sort::sort_unstable_by_key(transitions, |event| {
            let (a, b) = event.pair.ordered_entities(orders);
            (event.kind, order_key(orders, a), order_key(orders, b), event.pair.sensor.is_some())
        });
        let projected: Vec<_> = transitions.iter().map(|&transition| Self::project(transition, orders)).collect();
        for &event in &projected {
            match event {
                PhysicsEvent3D::Collision(event) => self.collisions.push(event),
                PhysicsEvent3D::Trigger(event) => self.triggers.push(event),
            }
        }
        let mut exits: HashMap<_, _> = transitions.iter().enumerate().filter(|(_, event)| event.kind == PhysicsEventKind::Exit)
            .map(|(i, event)| (event.pair, i)).collect();
        let mut reclassified = HashSet::new();
        for (index, &event) in transitions.iter().enumerate() {
            if event.kind == PhysicsEventKind::Enter {
                let pair = event.pair;
                // The old classification leaves before the new one enters. An ordinary
                // start/stop of the same class keeps Enter before Exit.
                for sensor in [None, Some(pair.a), Some(pair.b)] {
                    if sensor == pair.sensor { continue; }
                    if let Some(index) = exits.remove(&EntityPair { sensor, ..pair }) {
                        self.ordered.push(projected[index]);
                        reclassified.insert(index);
                    }
                }
                self.ordered.push(projected[index]);
            }
        }
        for (index, event) in transitions.into_iter().enumerate() {
            if event.kind == PhysicsEventKind::Exit && !reclassified.contains(&index) {
                self.ordered.push(projected[index]);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Contact {
    point: Vec3,
    normal: Vec3,
}

#[derive(Clone, Copy)]
struct RawEvent {
    event: CollisionEvent,
    contact: Contact,
}

#[derive(Default)]
pub(crate) struct EventCollector3D(Mutex<Vec<RawEvent>>);

impl EventHandler for EventCollector3D {
    fn handle_collision_event(&self, bodies: &RigidBodySet, _: &ColliderSet, event: CollisionEvent, pair: Option<&ContactPair>) {
        let contact = pair.filter(|_| event.started()).map_or_else(Contact::default, |pair| contact_data(pair, event.collider1(), bodies));
        self.0.lock().unwrap().push(RawEvent { event, contact });
    }

    fn handle_contact_force_event(&self, _: f32, _: &RigidBodySet, _: &ColliderSet, _: &ContactPair, _: f32) {}

    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

fn contact_data(pair: &ContactPair, first: ColliderHandle, bodies: &RigidBodySet) -> Contact {
    pair.manifolds().iter().find_map(|manifold| {
        let normal = manifold.data.normal.try_normalize()?;
        let normal = if pair.collider1 == first { normal } else { -normal };
        manifold.data.solver_contacts.iter().find_map(|contact| {
            let (a, b) = manifold.data.solver_contact_world_points(contact, bodies);
            let point = a * 0.5 + b * 0.5;
            point.is_finite().then_some(Contact { point, normal })
        })
    }).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct EntityPair {
    a: Entity,
    b: Entity,
    sensor: Option<Entity>,
}

pub(crate) type SolidEntityPair3D = (Entity, Entity);

pub(crate) fn solid_pair_3d(a: Entity, b: Entity) -> SolidEntityPair3D {
    if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) }
}

impl EntityPair {
    fn new(a: ColliderOwner3D, b: ColliderOwner3D, orders: &HashMap<Entity, u32>) -> Option<Self> {
        if a.entity == b.entity || !a.groups.test(b.groups) { return None; }
        let sensor = match (a.is_sensor, b.is_sensor) {
            (false, false) => None,
            (true, false) => Some(a.entity),
            (false, true) => Some(b.entity),
            (true, true) => Some(if order_key(orders, a.entity) < order_key(orders, b.entity) { a.entity } else { b.entity }),
        };
        let (a, b) = solid_pair_3d(a.entity, b.entity);
        Some(Self { a, b, sensor })
    }

    fn ordered_entities(self, orders: &HashMap<Entity, u32>) -> (Entity, Entity) {
        match self.sensor {
            Some(sensor) if sensor == self.b => (self.b, self.a),
            Some(_) => (self.a, self.b),
            None if order_key(orders, self.b) < order_key(orders, self.a) => (self.b, self.a),
            None => (self.a, self.b),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Transition {
    pair: EntityPair,
    kind: PhysicsEventKind,
    contact: Contact,
}

impl Transition {
    fn exit(pair: EntityPair) -> Self { Self { pair, kind: PhysicsEventKind::Exit, contact: Contact::default() } }
}

type ColliderPair = ((u32, u32), (u32, u32));

fn handle_pair(a: ColliderHandle, b: ColliderHandle) -> ColliderPair {
    let (a, b) = (a.into_raw_parts(), b.into_raw_parts());
    (a.min(b), a.max(b))
}

struct Overlap {
    count: u32,
    source: ColliderPair,
    contact: Contact,
}

#[derive(Default)]
pub(crate) struct Overlaps3D {
    active: HashMap<EntityPair, Overlap>,
    next: HashMap<EntityPair, Overlap>,
}

impl Overlaps3D {
    pub(crate) fn remove_entities(&mut self, removed: &HashSet<Entity>) {
        let keep = |pair: &EntityPair, _: &mut Overlap| !removed.contains(&pair.a) && !removed.contains(&pair.b);
        self.active.retain(keep);
        self.next.retain(keep);
    }

    pub(crate) fn suppress_solids(&mut self, blocked: &HashSet<SolidEntityPair3D>, events: &mut Vec<Transition>) {
        for &(a, b) in blocked {
            let pair = EntityPair { a, b, sensor: None };
            if self.active.remove(&pair).is_some() { events.push(Transition::exit(pair)); }
        }
    }

    pub(crate) fn neighbors_to_wake(&self, changed: &HashSet<Entity>) -> Vec<Entity> {
        if changed.is_empty() { return Vec::new(); }
        self.active.keys().flat_map(|pair| {
            [changed.contains(&pair.a).then_some(pair.b), changed.contains(&pair.b).then_some(pair.a)].into_iter().flatten()
        }).collect()
    }

    pub(crate) fn close_invalid(&mut self, world: &World, orders: &HashMap<Entity, u32>, owners: impl Fn(Entity) -> Option<ColliderOwner3D>, events: &mut Vec<Transition>) {
        self.active.retain(|&pair, _| {
            let valid = owners(pair.a).zip(owners(pair.b)).and_then(|(a, b)| EntityPair::new(a, b, orders)) == Some(pair);
            if !valid && (world.get_entity(pair.a).is_ok() || world.get_entity(pair.b).is_ok()) {
                events.push(Transition::exit(pair));
            }
            valid
        });
    }

    fn record(&mut self, pair: EntityPair, source: ColliderPair, contact: Contact) {
        let overlap = self.next.entry(pair).or_insert(Overlap { count: 0, source, contact });
        overlap.count += 1;
        if source < overlap.source {
            overlap.source = source;
            overlap.contact = contact;
        }
    }
}

impl PhysicsWorld3D {
    fn event_pair(&self, a: ColliderHandle, b: ColliderHandle) -> Option<(EntityPair, Entity)> {
        let first = *self.collider_to_entity.get(&a)?;
        let second = *self.collider_to_entity.get(&b)?;
        let pair = EntityPair::new(first, second, &self.orders)?;
        (pair.sensor.is_some() || !self.blocks_solid_contact_3d(pair.a, pair.b)).then_some((pair, first.entity))
    }

    pub(crate) fn collect_events(&mut self, collector: EventCollector3D, events: &mut Vec<Transition>) {
        // Count confirmed handle pairs at substep boundaries. Changes of shape or
        // parent can churn Rapier's pairs while the entity relationship stays live.
        for pair in self.narrow_phase.contact_pairs().filter(|pair| pair.has_any_active_contact()) {
            let Some((entities, first)) = self.event_pair(pair.collider1, pair.collider2).filter(|(pair, _)| pair.sensor.is_none()) else { continue; };
            let mut contact = contact_data(pair, pair.collider1, &self.rigid_body_set);
            if first != entities.a { contact.normal = -contact.normal; }
            self.overlaps.record(entities, handle_pair(pair.collider1, pair.collider2), contact);
        }
        for (a, b, _) in self.narrow_phase.intersection_pairs().filter(|(_, _, intersecting)| *intersecting) {
            let Some((pair, _)) = self.event_pair(a, b).filter(|(pair, _)| pair.sensor.is_some()) else { continue; };
            self.overlaps.record(pair, handle_pair(a, b), Contact::default());
        }
        for (&pair, overlap) in &self.overlaps.next {
            if overlap.count > 0 && !self.overlaps.active.contains_key(&pair) {
                events.push(Transition { pair, kind: PhysicsEventKind::Enter, contact: overlap.contact });
            }
        }
        for &pair in self.overlaps.active.keys() {
            if !self.overlaps.next.contains_key(&pair) {
                events.push(Transition::exit(pair));
            }
        }

        // A fast pair can both start and stop during a single solve. Keep that
        // transition even though neither boundary contains the overlap.
        let mut starts = HashMap::new();
        let mut transient = HashSet::new();
        for raw in collector.0.into_inner().unwrap() {
            let (a, b) = (raw.event.collider1(), raw.event.collider2());
            let Some((pair, first)) = self.event_pair(a, b) else { continue; };
            if self.overlaps.active.contains_key(&pair) || self.overlaps.next.contains_key(&pair) { continue; }
            let source = handle_pair(a, b);
            match raw.event {
                CollisionEvent::Started(_, _, flags) if flags.contains(CollisionEventFlags::SENSOR) == pair.sensor.is_some() => {
                    let mut contact = raw.contact;
                    if first != pair.a { contact.normal = -contact.normal; }
                    starts.entry(source).or_insert(contact);
                }
                CollisionEvent::Stopped(_, _, flags) if flags.contains(CollisionEventFlags::SENSOR) == pair.sensor.is_some() => {
                    if let Some(contact) = starts.remove(&source).filter(|_| transient.insert(pair)) {
                        events.push(Transition { pair, kind: PhysicsEventKind::Enter, contact });
                        events.push(Transition::exit(pair));
                    }
                }
                _ => {}
            }
        }
        std::mem::swap(&mut self.overlaps.active, &mut self.overlaps.next);
        self.overlaps.next.clear();
    }
}
}
