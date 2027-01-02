use super::{ColliderSlot, PhysicsWorld2D, order_key};
use crate::AreaDirectionalForce2D;
use me_base::Vec2;
use me_ecs::{Entity, World};
use rapier2d::{parry::{bounding_volume::Aabb, partitioning::Bvh}, prelude::*};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

impl PhysicsWorld2D {
    /// Number of eligible nonzero regions in the most recent fixed step, including forces that cancel.
    pub fn body_area_force_contributions(&self, entity: Entity) -> u32 {
        self.area_force_contributions.get(&entity).copied().unwrap_or_default()
    }

    pub(super) fn apply_area_forces(&mut self, world: &World, dt: f32) {
        self.area_force_contributions.clear();
        if !crate::has_live_component::<AreaDirectionalForce2D>(world) { return; }
        let mut regions: Vec<_> = self.collider_to_entity.iter().filter_map(|(&handle, owner)| {
            if !owner.is_sensor || owner.slot != ColliderSlot::Single { return None; }
            let config = world.get::<AreaDirectionalForce2D>(owner.entity)?.normalized();
            (config.enabled && config.force_newtons > 0.0 && config.affected_layers != 0).then_some((owner.entity, handle, config))
        }).collect();
        if regions.is_empty() { return; }
        me_base::sort::sort_by_key(&mut regions, |(entity, ..)| order_key(&self.orders, *entity));

        // The solver broad phase still describes the prior step. Build a query from current poses,
        // including replaced shapes and relative offsets changed on unmoved parents.
        let (targets, bounds): (Vec<_>, Vec<_>) = self.collider_to_entity.iter().filter_map(|(&handle, owner)| {
            if owner.is_sensor { return None; }
            let collider = self.collider_set.get(handle)?;
            let parent = collider.parent()?;
            let body = self.rigid_body_set.get(parent)?;
            if !body.is_dynamic() || !body.is_enabled() { return None; }
            let (pose, bounds) = self.area_shape(collider)?;
            Some(((collider, parent, owner.group, pose), bounds))
        }).unzip();
        if targets.is_empty() { return; }
        let tree = Bvh::from_leaves(Default::default(), &bounds);
        let dispatcher = self.narrow_phase.query_dispatcher();
        let mut accumulated = HashMap::new();
        let mut matched = HashSet::new();
        for (entity, handle, config) in regions {
            let Some(sensor) = self.collider_set.get(handle) else { continue; };
            let Some((pose, bounds)) = self.area_shape(sensor) else { continue; };
            let force = config.world_direction(pose.rotation.angle()).as_dvec2() * f64::from(config.force_newtons);
            matched.clear();
            for index in tree.intersect_aabb(&bounds) {
                let (target, parent, group, target_pose) = targets[index as usize];
                if sensor.parent() == Some(parent) || self.body_entity(parent) == Some(entity) || config.affected_layers & group == 0
                    || !sensor.collision_groups().test(target.collision_groups()) || matched.contains(&parent) { continue; }
                if dispatcher.intersection_test(&pose.inv_mul(&target_pose), sensor.shape(), target.shape()).is_ok_and(|hit| hit.intersecting) {
                    matched.insert(parent);
                    let (sum, count) = accumulated.entry(parent).or_insert((Vec2::ZERO.as_dvec2(), 0u32));
                    *sum += force;
                    *count += 1;
                }
            }
        }

        let mut accumulated: Vec<_> = accumulated.into_iter().filter_map(|(handle, data)| {
            Some((self.body_entity(handle)?, handle, data))
        }).collect();
        me_base::sort::sort_unstable_by_key(&mut accumulated, |&(entity, ..)| order_key(&self.orders, entity));
        for (entity, handle, (force, count)) in accumulated {
            self.ensure_mass_properties(entity);
            let body = &mut self.rigid_body_set[handle];
            let mass = body.mass();
            if !mass.is_finite() || mass <= 0.0 { continue; }
            self.area_force_contributions.insert(entity, count);
            let impulse = (force * f64::from(dt)).as_vec2();
            let velocity = body.linvel() + impulse * body.mass_properties().effective_inv_mass;
            if impulse != Vec2::ZERO && impulse.is_finite() && velocity.is_finite() {
                body.apply_impulse(impulse, true);
            }
        }
    }

    fn area_shape(&self, collider: &Collider) -> Option<(Pose, Aabb)> {
        if !collider.is_enabled() { return None; }
        let pose = match collider.parent().zip(collider.position_wrt_parent()) {
            Some((parent, offset)) => *self.rigid_body_set.get(parent)?.position() * *offset,
            None => *collider.position(),
        };
        let bounds = collider.shape().compute_aabb(&pose);
        (bounds.mins.is_finite() && bounds.maxs.is_finite()).then_some((pose, bounds))
    }
}
