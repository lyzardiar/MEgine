use super::PhysicsWorld2D;
use crate::{ColliderSlot, events2d::{order_key, solid_entity_pair}};
use me_base::Vec2;
use me_ecs::{Entity, World};
use rapier2d::prelude::{ColliderHandle, SolverFlags};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct ContactQuery2D {
    pub self_slot: Option<ColliderSlot>,
    pub other_entity: Option<Entity>,
    pub layer_mask: u32,
}

impl Default for ContactQuery2D {
    fn default() -> Self { Self { self_slot: None, other_entity: None, layer_mask: u32::MAX } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPoint2D {
    pub self_entity: Entity,
    pub self_slot: ColliderSlot,
    pub other_entity: Entity,
    pub other_slot: ColliderSlot,
    pub point: Vec2,
    pub normal: Vec2,
    pub separation: f32,
}

#[derive(Clone, Copy)]
struct Endpoint {
    handle: ColliderHandle,
    sensor_generation: u64,
    entity: Entity,
    slot: ColliderSlot,
    group: u32,
    order: (u32, u64),
}

struct Contact {
    ends: [Endpoint; 2],
    point: Vec2,
    normal: Vec2,
    separation: f32,
}

#[derive(Default)]
pub(super) struct ContactSnapshot {
    fixed_step: u64,
    points: Vec<Contact>,
    by_entity: HashMap<Entity, Vec<(usize, usize)>>,
    vec_pool: Vec<Vec<(usize, usize)>>,
}

fn positive_zero(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }

fn clean_vector(value: Vec2) -> Vec2 { Vec2::from_array(value.to_array().map(positive_zero)) }

impl PhysicsWorld2D {
    pub(super) fn publish_contacts(&mut self, world: &World) {
        let mut snapshot = std::mem::take(&mut self.contacts);
        snapshot.fixed_step = self.fixed_steps;
        snapshot.points.clear();
        for (_, mut indices) in snapshot.by_entity.drain() {
            indices.clear();
            if snapshot.vec_pool.len() < 4096 { snapshot.vec_pool.push(indices); }
        }
        let endpoint = |handle| {
            let owner = self.collider_to_entity.get(&handle)?;
            let collider = self.collider_set.get(handle)?;
            if owner.is_sensor || !collider.is_enabled() || world.get_entity(owner.entity).is_err() { return None; }
            Some((Endpoint { handle, sensor_generation: owner.sensor_generation, entity: owner.entity,
                slot: owner.slot, group: owner.group, order: order_key(&self.orders, owner.entity) }, collider.collision_groups()))
        };
        for pair in self.narrow_phase.contact_pairs() {
            let (Some((a, a_groups)), Some((b, b_groups))) = (endpoint(pair.collider1), endpoint(pair.collider2)) else { continue; };
            if !a_groups.test_and(b_groups) || self.joints.blocks_contacts(solid_entity_pair(a.entity, b.entity)) { continue; }
            for manifold in pair.solver_manifolds() {
                if !manifold.data.solver_flags.contains(SolverFlags::COMPUTE_RIGID_IMPULSES) { continue; }
                let Some(normal) = manifold.data.normal.try_normalize() else { continue; };
                for contact in &manifold.data.solver_contacts {
                    let (p_a, p_b) = manifold.data.solver_contact_world_points(contact, &self.rigid_body_set);
                    let separation = (p_b - p_a).dot(normal);
                    let point = p_a * 0.5 + p_b * 0.5;
                    if !point.is_finite() || !separation.is_finite() || separation > 0.0 { continue; }
                    let index = snapshot.points.len();
                    snapshot.points.push(Contact { ends: [a, b], point: clean_vector(point), normal: clean_vector(normal), separation: positive_zero(separation) });
                    let pool = &mut snapshot.vec_pool;
                    snapshot.by_entity.entry(a.entity).or_insert_with(|| pool.pop().unwrap_or_default()).push((index, 0));
                    snapshot.by_entity.entry(b.entity).or_insert_with(|| pool.pop().unwrap_or_default()).push((index, 1));
                }
            }
        }
        self.contacts = snapshot;
    }

    /// Fixed step that last published contact points. Geometry synchronization does not advance it.
    pub fn contact_fixed_step(&self) -> u64 { self.contacts.fixed_step }

    /// Whether a dynamic body has a supporting contact from the last completed fixed step.
    pub fn body_grounded(&self, entity: Entity) -> bool {
        if self.body_velocity(entity).is_none() { return false; }
        self.contacts.by_entity.get(&entity).is_some_and(|indices| indices.iter().any(|&(index, side)| {
            let contact = &self.contacts.points[index];
            let normal_y = if side == 0 { contact.normal.y } else { -contact.normal.y };
            normal_y < -0.5 && contact.ends.iter().all(|&end| self.contact_endpoint_current(end))
        }))
    }

    fn contact_endpoint_current(&self, end: Endpoint) -> bool {
        self.collider_to_entity.get(&end.handle).is_some_and(|owner| !owner.is_sensor && owner.sensor_generation == end.sensor_generation)
    }

    /// Read fixed-step contact points and discard endpoints that have since expired.
    pub fn get_contacts(&self, world: &World, entity: Entity, query: ContactQuery2D) -> Vec<ContactPoint2D> {
        if query.layer_mask == 0 || world.get_entity(entity).is_err() { return Vec::new(); }
        let Some(indices) = self.contacts.by_entity.get(&entity) else { return Vec::new(); };
        let mut points: Vec<_> = indices.iter().filter_map(|&(index, side)| {
            let contact = &self.contacts.points[index];
            let (own, other) = (contact.ends[side], contact.ends[1 - side]);
            if query.self_slot.is_some_and(|slot| slot != own.slot) || query.other_entity.is_some_and(|entity| entity != other.entity)
                || other.group & query.layer_mask == 0 || !self.contact_endpoint_current(own) || !self.contact_endpoint_current(other) || world.get_entity(other.entity).is_err() {
                return None;
            }
            let normal = if side == 0 { contact.normal } else { clean_vector(-contact.normal) };
            Some((other.order, ContactPoint2D { self_entity: entity, self_slot: own.slot, other_entity: other.entity, other_slot: other.slot,
                point: contact.point, normal, separation: contact.separation }))
        }).collect();
        me_base::sort::sort_unstable_by(&mut points, |(order_a, a), (order_b, b)| {
            (order_a, a.self_slot, a.other_slot).cmp(&(order_b, b.self_slot, b.other_slot))
                .then_with(|| a.point.x.total_cmp(&b.point.x)).then_with(|| a.point.y.total_cmp(&b.point.y))
                .then_with(|| a.normal.x.total_cmp(&b.normal.x)).then_with(|| a.normal.y.total_cmp(&b.normal.y))
                .then_with(|| a.separation.total_cmp(&b.separation))
        });
        points.into_iter().map(|(_, point)| point).collect()
    }
}

#[cfg(test)]
mod replay;
