use super::{PhysicsStepEvents2D, PhysicsWorld2D, polygon::{PolygonGeometry, filter_boundary_contacts}};
use crate::{BodyKind, Collider2D, PhysicsEvents2D, PhysicsSettings2D, RigidBody2D, TileColliderProvider2D, TilemapCollider2D,
    composite2d_geometry::CompositeGeometry2D, events2d::{ColliderPair, EventCollector, SolidEntityPair, pair_key, solid_entity_pair}, one_way2d::OneWayHooks, transforms2d::{TransformFrame, hierarchy_transform}};
use me_app::Time;
use me_ecs::{Entity, HierarchyOrder, LocalTransform, Or, With, World};
use rapier2d::prelude::{ColliderHandle, ContactModificationContext, PairFilterContext, PhysicsHooks, SolverFlags};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) fn body_enabled(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody2D>(entity).is_none_or(|body| body.enabled)
}

#[derive(PartialEq)]
struct SnapshotSource {
    entity: Entity,
    order: u32,
    matrix: [u32; 16],
    local_scale: [u32; 3],
    collider: Option<Collider2D>,
    dynamic_edge: bool,
    tilemap: Option<TilemapCollider2D>,
    chunks: Vec<([i32; 2], u64)>,
    layer: u8,
}

/// Immutable query geometry captured independently of the running 2D simulation.
pub struct ParticleQuerySnapshot2D {
    physics: PhysicsWorld2D,
    sources: Vec<SnapshotSource>,
    disabled: usize,
    scratch_hierarchy: HashMap<Entity, crate::transforms2d::HierarchyTransform>,
    scratch_entities: Vec<(Entity, LocalTransform, u32)>,
    scratch_sources: Vec<SnapshotSource>,
}

impl ParticleQuerySnapshot2D {
    /// Capture live author transforms and already computed tile chunks without running a provider or a solver.
    pub fn capture(world: &mut World) -> Self {
        let mut hierarchy = HashMap::new();
        let mut entities = Vec::new();
        let mut sources = Vec::new();
        let disabled = Self::sources_into(world, &mut hierarchy, &mut entities, &mut sources);
        let mut snapshot = Self::build(world, sources, disabled);
        snapshot.scratch_hierarchy = hierarchy;
        snapshot.scratch_entities = entities;
        snapshot
    }

    /// Reuse the previous query world while the effective geometry stays unchanged.
    pub fn refresh(snapshot: &mut Option<Self>, world: &mut World) -> bool {
        if let Some(current) = snapshot.as_mut() {
            let disabled = Self::sources_into(
                world,
                &mut current.scratch_hierarchy,
                &mut current.scratch_entities,
                &mut current.scratch_sources,
            );
            if current.sources == current.scratch_sources {
                current.disabled = disabled;
                return false;
            }
            let hierarchy = std::mem::take(&mut current.scratch_hierarchy);
            let entities = std::mem::take(&mut current.scratch_entities);
            let sources = std::mem::take(&mut current.scratch_sources);
            let mut next = Self::build(world, sources, disabled);
            next.scratch_hierarchy = hierarchy;
            next.scratch_entities = entities;
            next.scratch_sources = std::mem::take(&mut current.sources);
            *snapshot = Some(next);
            true
        } else {
            *snapshot = Some(Self::capture(world));
            true
        }
    }

    fn sources_into(
        world: &mut World,
        hierarchy: &mut HashMap<Entity, crate::transforms2d::HierarchyTransform>,
        entities: &mut Vec<(Entity, LocalTransform, u32)>,
        sources: &mut Vec<SnapshotSource>,
    ) -> usize {
        hierarchy.clear();
        entities.clear();
        sources.clear();
        let mut query = world.query_filtered::<(Entity, &LocalTransform, Option<&HierarchyOrder>), Or<(With<Collider2D>, With<TilemapCollider2D>)>>();
        entities.extend(query.iter(world).map(|(entity, local, order)| (entity, *local, order.map_or(u32::MAX, |order| order.0))));
        sources.reserve(entities.len());
        let mut disabled = 0;
        for &(entity, local, order) in entities.iter() {
            let node = hierarchy_transform(world, entity, hierarchy);
            let frame = TransformFrame::new(node.matrix, &local);
            if !node.active { continue; }
            let row = world.entity(entity);
            let collider = row.get::<Collider2D>();
            let tilemap = row.get::<TilemapCollider2D>().copied();
            let body_enabled = body_enabled(world, entity);
            disabled += usize::from(collider.is_some_and(|c| !c.enabled || !body_enabled));
            disabled += usize::from(tilemap.is_some_and(|c| !c.enabled || !body_enabled));
            if !frame.valid_pose() || !frame.valid_scale() || !body_enabled { continue; }
            let chunks = row.get::<crate::ComputedTileColliderChunks2D>().map_or_else(Vec::new, |geometry|
                geometry.chunks.iter().map(|(key, chunk)| (*key, chunk.revision)).collect());
            let layer = row.get::<crate::SceneLayer>().map_or(0, |layer| layer.0);
            let dynamic_edge = collider.is_some_and(|collider| matches!(collider.shape, super::ColliderShape2D::Edge { .. }))
                && row.get::<RigidBody2D>().is_some_and(|body| body.kind == BodyKind::Dynamic);
            sources.push(SnapshotSource { entity, order, matrix: node.matrix.to_cols_array().map(f32::to_bits),
                local_scale: local.scale.map(f32::to_bits), collider: collider.cloned(), dynamic_edge, tilemap, chunks, layer });
        }
        me_base::sort::sort_unstable_by_key(sources, |source| (source.order, source.entity.to_bits()));
        disabled
    }

    fn build(world: &World, sources: Vec<SnapshotSource>, disabled: usize) -> Self {
        let mut physics = PhysicsWorld2D::default();
        let mut events = PhysicsEvents2D::default();
        for source in &sources {
            let matrix = me_base::Mat4::from_cols_array(&source.matrix.map(f32::from_bits));
            let frame = TransformFrame::new(matrix, world.get::<LocalTransform>(source.entity).expect("captured collider transform"));
            physics.orders.insert(source.entity, source.order);
            let polygon = physics.sync_polygon(source.entity, matrix, source.collider.as_ref(), false)
                .map(|(polygon, offset)| (crate::colliders2d::Geometry::Polygon(polygon), offset));
            let edge = physics.sync_edge(source.entity, matrix, source.collider.as_ref(), source.dynamic_edge, false);
            physics.sync_colliders(world, source.entity, frame, matrix, None, polygon.or(edge), &mut events);
        }
        physics.queries_dirty = true;
        physics.queries_full_refresh = true;
        physics.refresh_queries();
        Self { physics, sources, disabled, scratch_hierarchy: HashMap::new(), scratch_entities: Vec::new(), scratch_sources: Vec::new() }
    }

    pub fn queries(&self) -> &PhysicsWorld2D { &self.physics }
    pub fn disabled_colliders(&self) -> usize { self.disabled }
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
    if let Some(mut registry) = world.get_resource_mut::<crate::PhysicsMaterial2DRegistry>() {
        registry.clear_play_overrides();
    }
    world.insert_resource(PhysicsWorld2D::default());
    world.insert_resource(PhysicsEvents2D::default());
    set_physics_settings_2d(world, settings);
    if let Some(mut time) = world.get_resource_mut::<Time>() {
        time.reset();
    }
}

/// Register or refresh live bodies, collider bounds, and joints without advancing time or the solver.
/// Call before startup scripts to publish initial mass properties and after startup writes to seed display poses. Runtime zero-step frames read
/// those committed poses without this synchronization. Explicit pose resets wait for a fixed step.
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
        let fast_synced = physics.synchronize(world, &mut events, false);
        physics.push_transforms(dt);
        if let Some(dt) = dt {
            physics.apply_area_forces(world, dt);
            physics.apply_constant_forces(world, dt);
            physics.apply_buoyancy_effectors(world, dt);
            let saved_iterations = physics.sync_relative_joints(world, Some(dt));
            physics.publish_joint_contacts(&mut events);
            physics.run_simulation(world, dt, &mut events);
            physics.finish_buoyancy_step_capture();
            for (handle, iterations) in saved_iterations {
                physics.rigid_body_set[handle].set_additional_solver_iterations(iterations);
            }
            physics.writeback(world);
            physics.fixed_steps += 1;
            physics.publish_contacts(world);
        } else {
            physics.refresh_queries();
            physics.sync_relative_joints(world, None);
            physics.publish_joint_contacts(&mut events);
        }
        physics.publish_point_velocities();
        if dt.is_some() || physics.fixed_steps == 0 { physics.finish_relative_joint_reports(); }
        physics.record_display_samples(world, dt.is_some());
        events.sort(&physics.orders);
        if dt.is_some() {
            let step = physics.fixed_steps;
            if let Some(capture) = &mut physics.step_event_capture {
                capture.push(PhysicsStepEvents2D { step, events: events.clone() });
            }
        }
        world.resource_mut::<PhysicsEvents2D>().append(events);
        if !fast_synced {
            physics.prune_stale_orders(world);
        }
        physics.publish_collider_distances();
        physics.publish_body_mass_properties();
    });
}

impl PhysicsWorld2D {
    fn prune_stale_orders(&mut self, world: &World) {
        for &entity in &self.scratch.pruned_orders {
            self.orders.remove(&entity);
        }
        self.scratch.pruned_orders.clear();
        self.orders.retain(|entity, _| world.get_entity(*entity).is_ok());
    }

    /// Refresh a separate editor preview world through the normal collider publication path.
    /// Edit preview uses private event storage and never steps, writes back or repairs author references.
    pub fn sync_composite_preview_2d(&mut self, world: &mut World) {
        self.synchronize(world, &mut PhysicsEvents2D::default(), true);
        self.push_transforms(None);
        self.refresh_queries();
        self.prune_stale_orders(world);
    }

    fn run_simulation(&mut self, world: &World, dt: f32, events: &mut PhysicsEvents2D) {
        self.commit_ignored_collisions(events);
        self.wake_one_way_pairs();
        self.wake_surface_effector_pairs();
        if !self.rigid_body_set.is_empty() || !self.collider_set.is_empty() {
            self.integration_parameters.dt = dt;
            let intersections = self.overlaps.reclassify_sensors(&self.changed_sensors, &self.collider_to_entity, &self.orders, events);
            self.changed_sensors.clear();
            let collector = EventCollector::default();
            let script_forces = self.begin_script_forces(dt);
            let hooks = SolverHooks { one_way: OneWayHooks { state: &self.one_way, owners: &self.collider_to_entity, dt },
                polygons: &self.polygon_colliders, composites: &self.composite_colliders, edges: &self.edge_colliders,
                surface_effectors: &self.surface_effectors, relative_blocked: &self.relative_joints.blocked_contacts,
                ignored: &self.ignored_collisions.handles };
            self.physics_pipeline.step(self.gravity, &self.integration_parameters, &mut self.island_manager, &mut self.broad_phase,
                &mut self.narrow_phase, &mut self.rigid_body_set, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, &mut self.ccd_solver, &hooks, &collector);
            self.end_script_forces(script_forces);
            self.advance_pass_through(dt);
            collector.restore_intersections(&self.narrow_phase, intersections);
            if !self.joints.suppressed_overlaps.is_empty() {
                collector.restore_contacts(&self.narrow_phase, &self.rigid_body_set, self.joints.suppressed_overlaps.drain(..));
            }
            collector.reconcile_boundary_contacts(&self.narrow_phase, &self.rigid_body_set,
                self.composite_colliders.keys().chain(self.edge_colliders.keys()).copied(),
                |handle| self.composite_colliders.contains_key(&handle) || self.edge_colliders.contains_key(&handle), &self.overlaps);
            let tilemap_handles = self.composite_member_tilemap_handles();
            let triggers = if self.sensor_count == 0 {
                HashSet::new()
            } else {
                self.final_pose_trigger_pairs()
            };
            collector.discard_pairs(&self.ignored_collisions.handles);
            let final_state = |handle, sensor| self.polygon_colliders.contains_key(&handle) || self.composite_colliders.contains_key(&handle) || self.edge_colliders.contains_key(&handle)
                || (sensor && tilemap_handles.contains(&handle));
            self.overlaps.collect(collector, &self.collider_to_entity, final_state, triggers, &self.orders, events);
        }
        self.one_way.dirty_colliders.clear();
        self.finish_surface_effector_step();
        self.dirty_aabb_handles.clear();
        self.queries_dirty = false;
        self.queries_full_refresh = false;
        for replacement in self.replaced_colliders.drain(..) {
            self.overlaps.remove_collider(replacement.handle, world, &self.orders, events);
        }
        for handle in self.composites.retired.drain() {
            self.overlaps.remove_collider(handle, world, &self.orders, events);
        }
    }
}

struct SolverHooks<'a> {
    one_way: OneWayHooks<'a>,
    polygons: &'a HashMap<ColliderHandle, Arc<PolygonGeometry>>,
    composites: &'a HashMap<ColliderHandle, CompositeGeometry2D>,
    edges: &'a HashMap<ColliderHandle, Arc<super::edge::EdgeGeometry>>,
    surface_effectors: &'a super::surface_effector::SurfaceEffectors,
    relative_blocked: &'a HashSet<SolidEntityPair>,
    ignored: &'a HashSet<ColliderPair>,
}

impl PhysicsHooks for SolverHooks<'_> {
    fn filter_contact_pair(&self, context: &PairFilterContext) -> Option<SolverFlags> {
        // CCD also calls this hook for sensor sweeps.
        if !self.ignored.is_empty() && self.ignored.contains(&pair_key(context.collider1, context.collider2)) { return None; }
        let [a, b] = [context.collider1, context.collider2].map(|handle| self.one_way.owners.get(&handle));
        if let (Some(a), Some(b)) = (a, b)
            && !a.is_sensor && !b.is_sensor && self.relative_blocked.contains(&solid_entity_pair(a.entity, b.entity))
        {
            return None;
        }
        self.one_way.filter_contact_pair(context)
    }

    fn filter_intersection_pair(&self, context: &PairFilterContext) -> bool {
        if !self.ignored.is_empty() && self.ignored.contains(&pair_key(context.collider1, context.collider2)) { return false; }
        let fixed_pair = [context.rigid_body1, context.rigid_body2].into_iter().all(|body| body.is_none_or(|handle| context.bodies[handle].is_fixed()));
        !fixed_pair || [context.collider1, context.collider2].into_iter().all(|handle| self.one_way.owners.get(&handle).is_none_or(|owner| owner.body_enabled))
    }

    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        filter_boundary_contacts(self.polygons, self.composites, context);
        super::edge::filter_edge_contacts(self.edges, context);
        self.one_way.modify_solver_contacts(context);
        self.surface_effectors.modify_solver_contacts(self.one_way.owners, context);
    }
}
