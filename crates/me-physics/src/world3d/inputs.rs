use crate::{CharacterController3D, Collider3D, ColliderGeometry3D, ColliderMaterial3D, PhysicsCombine3D, PhysicsMaterial3D, RigidBody3D, SceneLayer};
use me_ecs::{DetectChanges, Entity, HierarchyOrder, Or, QueryState, Ref, With, World, bevy_ecs::change_detection::Tick};
use std::collections::HashMap;

pub(super) type PhysicsEntities = Or<(With<RigidBody3D>, With<Collider3D>)>;
pub(super) type PhysicsQuery3D = QueryState<(
    Entity, Option<&'static HierarchyOrder>, Option<&'static RigidBody3D>, Option<&'static Collider3D>,
    Option<&'static SceneLayer>, Option<&'static ColliderMaterial3D>, Option<&'static PhysicsCombine3D>, Option<Ref<'static, ColliderGeometry3D>>, Option<&'static CharacterController3D>,
), PhysicsEntities>;

pub(super) struct PhysicsInput3D {
    pub(super) entity: Entity,
    order: u32,
    pub(super) body: Option<RigidBody3D>,
    pub(super) collider: Option<Collider3D>,
    pub(super) layer: u8,
    pub(super) material: Option<PhysicsMaterial3D>,
    pub(super) combine: PhysicsCombine3D,
    pub(super) geometry_changed: Option<Tick>,
    pub(super) controller: Option<CharacterController3D>,
}

#[derive(Default)]
pub(super) struct PhysicsInputs3D {
    rows: Vec<PhysicsInput3D>,
    sorted: Vec<usize>,
    pub(super) has_controllers: bool,
}

impl PhysicsInputs3D {
    pub(super) fn read(&mut self, world: &World, query: &mut PhysicsQuery3D, orders: &mut HashMap<Entity, u32>) {
        let mut count = 0;
        let mut reorder = false;
        self.has_controllers = false;
        for (entity, order, body, collider, layer, material, combine, geometry, controller) in query.iter(world) {
            let order = order.map_or(u32::MAX, |order| order.0);
            orders.insert(entity, order);
            let row = PhysicsInput3D { entity, order, body: body.copied(), collider: collider.copied(),
                layer: layer.map_or(0, |layer| layer.0), material: material.and_then(ColliderMaterial3D::effective),
                combine: combine.copied().unwrap_or_default(), geometry_changed: geometry.as_ref().map(DetectChanges::last_changed), controller: controller.copied() };
            self.has_controllers |= controller.is_some_and(|config| config.enabled);
            if let Some(previous) = self.rows.get_mut(count) {
                reorder |= (previous.entity, previous.order) != (entity, order);
                *previous = row;
            } else {
                self.rows.push(row);
                reorder = true;
            }
            count += 1;
        }
        reorder |= count != self.rows.len();
        self.rows.truncate(count);
        // Reuse the traversal order only while every query row keeps its identity and key.
        if reorder {
            self.sorted.clear();
            self.sorted.extend(0..count);
            me_base::sort::sort_unstable_by_key(&mut self.sorted, |&index| (self.rows[index].order, self.rows[index].entity.to_bits()));
        }
    }

    pub(super) fn len(&self) -> usize { self.rows.len() }

    pub(super) fn ordered(&self) -> impl Iterator<Item = &PhysicsInput3D> {
        self.sorted.iter().map(|&index| &self.rows[index])
    }
}
