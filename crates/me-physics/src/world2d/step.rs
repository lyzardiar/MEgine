use super::PhysicsWorld2D;
use crate::{Collider2D, PhysicsEvents2D, PhysicsSettings2D, RigidBody2D, TileColliderProvider2D, TilemapCollider2D,
    events2d::EventCollector, one_way2d::OneWayHooks, transforms2d::{TransformFrame, hierarchy_transform}};
use me_app::Time;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, Or, With, World};
use std::collections::HashMap;

pub(super) fn particle_body_enabled(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody2D>(entity).is_none_or(|body| body.enabled)
}

/// Immutable query geometry captured independently of the running 2D simulation.
pub struct ParticleQuerySnapshot2D(PhysicsWorld2D);

impl ParticleQuerySnapshot2D {
    /// Capture live author transforms and already computed tile chunks without running a provider or a solver.
    pub fn capture(world: &mut World) -> Self {
        let mut physics = PhysicsWorld2D::default();
        let mut hierarchy = HashMap::new();
        let mut events = PhysicsEvents2D::default();
        let mut query = world.query_filtered::<(Entity, &LocalTransform, Option<&HierarchyOrder>), Or<(With<Collider2D>, With<TilemapCollider2D>)>>();
        let mut entities: Vec<_> = query.iter(world).map(|(entity, local, order)| (entity, *local, order.map_or(u32::MAX, |order| order.0))).collect();
        entities.sort_unstable_by_key(|(entity, _, order)| (*order, entity.to_bits()));
        for (entity, local, order) in entities {
            let node = hierarchy_transform(world, entity, &mut hierarchy);
            let frame = TransformFrame::new(node.matrix, &local);
            if !node.active || !frame.valid_pose() || !frame.valid_scale() || !particle_body_enabled(world, entity) { continue; }
            physics.orders.insert(entity, order);
            physics.sync_colliders(world, entity, frame, node.matrix, None, &mut events);
        }
        physics.refresh_queries();
        Self(physics)
    }

    pub fn queries(&self) -> &PhysicsWorld2D { &self.0 }
}

/// Apply scene gravity immediately and retain the author settings for subsequent steps.
pub fn set_physics_settings_2d(world: &mut World, settings: PhysicsSettings2D) {
    world.insert_resource(settings);
    if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() {
        physics.apply_settings(settings);
    }
}

/// Start or stop a simulation session. The caller may synchronize the restored scene afterward.
pub fn reset_physics_2d(world: &mut World, settings: PhysicsSettings2D) {
    world.insert_resource(PhysicsWorld2D::default());
    world.insert_resource(PhysicsEvents2D::default());
    set_physics_settings_2d(world, settings);
    if let Some(mut time) = world.get_resource_mut::<Time>() {
        time.reset();
    }
}

/// Register or refresh live bodies, collider bounds, and joints without advancing time or the solver.
pub fn sync_bodies_and_colliders_2d(world: &mut World) {
    synchronize_physics(world, None);
}

pub(crate) fn step_physics_2d_system(world: &mut World) {
    let dt = world.resource::<Time>().fixed_dt.max(1e-4);
    synchronize_physics(world, Some(dt));
}

fn synchronize_physics(world: &mut World, dt: Option<f32>) {
    if let Some(provider) = world.get_resource::<TileColliderProvider2D>().map(|provider| provider.0) {
        provider(world);
    }
    world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
        let mut events = PhysicsEvents2D::default();
        let frames = physics.synchronize(world, &mut events);
        physics.push_transforms(frames, dt);
        if let Some(dt) = dt {
            physics.run_simulation(world, dt, &mut events);
            physics.writeback(world);
        } else {
            physics.refresh_queries();
        }
        world.resource_mut::<PhysicsEvents2D>().append_sorted(events, &physics.orders);
        physics.orders.retain(|entity, _| world.get_entity(*entity).is_ok());
    });
}

impl PhysicsWorld2D {
    fn run_simulation(&mut self, world: &World, dt: f32, events: &mut PhysicsEvents2D) {
        self.wake_one_way_pairs();
        if !self.rigid_body_set.is_empty() || !self.collider_set.is_empty() {
            self.integration_parameters.dt = dt;
            let intersections = self.overlaps.reclassify_sensors(&self.changed_sensors, &self.collider_to_entity, &self.orders, events);
            self.changed_sensors.clear();
            let collector = EventCollector::default();
            let hooks = OneWayHooks { state: &self.one_way, owners: &self.collider_to_entity, dt };
            self.physics_pipeline.step(self.gravity, &self.integration_parameters, &mut self.island_manager, &mut self.broad_phase,
                &mut self.narrow_phase, &mut self.rigid_body_set, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, &mut self.ccd_solver, &hooks, &collector);
            self.advance_pass_through(dt);
            collector.restore_intersections(&self.narrow_phase, intersections);
            if !self.joints.suppressed_overlaps.is_empty() {
                collector.restore_contacts(&self.narrow_phase, &self.rigid_body_set, self.joints.suppressed_overlaps.drain(..));
            }
            self.overlaps.collect(collector, &self.collider_to_entity, &self.orders, events);
        }
        self.one_way.dirty_colliders.clear();
        for replacement in self.replaced_colliders.drain(..) {
            self.overlaps.remove_collider(replacement.handle, world, &self.orders, events);
        }
    }
}
