//! O(changed) steady-state synchronization fast path for `PhysicsWorld2D`.

use super::{
    BodyBinding, ColliderSlot, Diagnostic, PhysicsEntities, PhysicsWorld2D, has_any_joint_2d,
    order_key,
};
use crate::{
    BodyKind, Collider2D, ColliderShape2D, CompositeCollider2D, CompositeMember2D,
    ComputedTileColliderChunks2D, OneWayPlatform2D, PhysicsEvents2D, PhysicsLayerMatrix,
    PhysicsMaterial2DRegistry, RigidBody2D, SceneLayer, SurfaceEffector2D, TilemapCollider2D,
    sync_tick::{
        ResourceStamp, SyncEpoch, ancestor_changed_or_dirty, archetype_component_dirty,
        collect_dirty_entities_in_archetype, collect_matching_archetypes,
        matching_archetypes_unchanged,
    },
    transforms2d::{TransformFrame, hierarchy_transform_with_path},
};
use me_base::Mat4;
use me_ecs::{
    Entity, HierarchyOrder, LocalTransform, ParentEntity, QueryState, SceneActive, World,
    bevy_ecs::archetype::ArchetypeId,
};
use std::collections::{HashMap, HashSet};

struct PreparedFast2D {
    entity: Entity,
    matrix: Mat4,
    frame: TransformFrame,
    warn_gravity: bool,
    warn_invalid_shape: bool,
}

#[derive(Default)]
pub(super) struct SyncCache2D {
    pub(super) epoch: SyncEpoch,
    layer_matrix: ResourceStamp,
    material_registry: ResourceStamp,
    arch_counts: Vec<(ArchetypeId, usize)>,
    physics_parents: HashMap<Entity, ArchetypeId>,
    external_ancestors: Vec<(Entity, ArchetypeId)>,
    always_push: Vec<Entity>,
    has_composites: bool,
    has_joints: bool,
    has_effectors: bool,
    dirty: Vec<Entity>,
    prepared: Vec<PreparedFast2D>,
    pub(super) pending_resets: Vec<Entity>,
    pub(super) query: Option<
        QueryState<(Entity, &'static LocalTransform, Option<&'static HierarchyOrder>), PhysicsEntities>,
    >,
    pub(super) display_epoch: SyncEpoch,
}

impl SyncCache2D {
    pub(super) fn invalidate(&mut self) {
        self.epoch.initialized = false;
    }

    pub(super) fn record_pending_reset(&mut self, entity: Entity) {
        if !self.pending_resets.contains(&entity) {
            self.pending_resets.push(entity);
        }
    }

    pub(super) fn parents_or_ancestors_dirty(
        &self,
        world: &World,
        compare_tick: me_ecs::bevy_ecs::change_detection::Tick,
        this_tick: me_ecs::bevy_ecs::change_detection::Tick,
    ) -> bool {
        if !self.epoch.initialized
            || self.epoch.world_id != Some(world.id())
            || self.epoch.archetype_gen != Some(world.archetypes().generation())
            || !matching_archetypes_unchanged(world, &self.arch_counts)
        {
            return true;
        }
        let topology_ids = [
            world.component_id::<ParentEntity>(),
            world.component_id::<SceneActive>(),
        ];
        if self.arch_counts.iter().any(|&(arch_id, _)| {
            topology_ids.iter().copied().flatten().any(|id| {
                archetype_component_dirty(world, arch_id, id, compare_tick, this_tick)
            })
        }) {
            return true;
        }
        let ancestor_ids = [
            world.component_id::<LocalTransform>(),
            world.component_id::<SceneActive>(),
            world.component_id::<ParentEntity>(),
        ];
        self.external_ancestors
            .iter()
            .any(|&(anc, arch_id)| {
                ancestor_changed_or_dirty(world, anc, arch_id, &ancestor_ids, compare_tick, this_tick)
            })
            || self
                .physics_parents
                .iter()
                .any(|(&anc, &arch_id)| {
                    ancestor_changed_or_dirty(world, anc, arch_id, &ancestor_ids, compare_tick, this_tick)
                })
    }

    pub(super) fn ensure_query<'a>(
        &'a mut self,
        world: &mut World,
    ) -> &'a mut QueryState<
        (Entity, &'static LocalTransform, Option<&'static HierarchyOrder>),
        PhysicsEntities,
    > {
        if self.epoch.world_id.is_some() && self.epoch.world_id != Some(world.id()) {
            self.query = None;
        }
        self.query
            .get_or_insert_with(|| world.query_filtered::<_, PhysicsEntities>())
    }
}

impl PhysicsWorld2D {
    pub(super) fn record_sync_cache_2d(&mut self, world: &World, has_effectors: bool) {
        let this_tick = world.read_change_tick();
        let cache = &mut self.sync_cache;
        cache.epoch.record(world, this_tick);
        cache.layer_matrix = ResourceStamp::capture::<PhysicsLayerMatrix>(world);
        cache.material_registry = ResourceStamp::capture::<PhysicsMaterial2DRegistry>(world);
        let marker_ids = [
            world.component_id::<RigidBody2D>(),
            world.component_id::<Collider2D>(),
            world.component_id::<TilemapCollider2D>(),
        ];
        collect_matching_archetypes(world, &marker_ids, &mut cache.arch_counts);

        cache.physics_parents.clear();
        cache.external_ancestors.clear();
        let mut ext_seen = HashSet::new();
        for &(entity, _, _) in &self.scratch.entities {
            let mut next = world.get::<ParentEntity>(entity).map(|p| p.0);
            let mut steps = 0usize;
            while let Some(parent) = next {
                steps += 1;
                if steps > 1024 {
                    break;
                }
                if self.scratch.active.contains(&parent) {
                    if cache.physics_parents.contains_key(&parent) {
                        break;
                    }
                    if let Ok(er) = world.get_entity(parent) {
                        cache.physics_parents.insert(parent, er.archetype().id());
                    } else {
                        cache.epoch.initialized = false;
                        break;
                    }
                } else if ext_seen.insert(parent) {
                    if let Ok(er) = world.get_entity(parent) {
                        cache.external_ancestors.push((parent, er.archetype().id()));
                    } else {
                        cache.epoch.initialized = false;
                        break;
                    }
                } else {
                    break;
                }
                next = world.get::<ParentEntity>(parent).map(|p| p.0);
            }
        }

        cache.always_push.clear();
        for &(entity, _) in &self.scratch.frames {
            if let Some(binding) = self.entity_to_body.get(&entity)
                && (binding.config.kind == BodyKind::KinematicPosition
                    || binding.display.pending_reset.is_some())
            {
                cache.always_push.push(entity);
            }
        }

        cache.has_composites = !self.composites.is_empty()
            || crate::has_live_component::<CompositeCollider2D>(world)
            || crate::has_live_component::<CompositeMember2D>(world);
        cache.has_joints = self.joints.has_active_joints() || has_any_joint_2d(world);
        cache.has_effectors = has_effectors || self.surface_effectors.has_state();
        cache.pending_resets.clear();
    }

    pub(super) fn try_sync_fast_2d(&mut self, world: &mut World, events: &mut PhysicsEvents2D) -> bool {
        let Some((compare_tick, this_tick)) = self.sync_cache.epoch.check(world) else {
            return false;
        };
        if !self.sync_cache.layer_matrix.is_clean::<PhysicsLayerMatrix>(world, compare_tick, this_tick)
            || !self.sync_cache.material_registry.is_clean::<PhysicsMaterial2DRegistry>(world, compare_tick, this_tick)
            || !matching_archetypes_unchanged(world, &self.sync_cache.arch_counts)
            || self.sync_cache.has_composites
            || self.sync_cache.has_joints
            || crate::has_live_component::<CompositeCollider2D>(world)
            || crate::has_live_component::<CompositeMember2D>(world)
            || has_any_joint_2d(world)
        {
            return false;
        }

        let topology_ids = [
            world.component_id::<ParentEntity>(),
            world.component_id::<SceneActive>(),
            world.component_id::<HierarchyOrder>(),
        ];
        for &(arch_id, _) in &self.sync_cache.arch_counts {
            if topology_ids.iter().copied().flatten().any(|id| {
                archetype_component_dirty(world, arch_id, id, compare_tick, this_tick)
            }) {
                return false;
            }
        }
        let ancestor_watch_ids = [
            world.component_id::<LocalTransform>(),
            world.component_id::<SceneActive>(),
            world.component_id::<ParentEntity>(),
        ];
        if self
            .sync_cache
            .external_ancestors
            .iter()
            .any(|&(anc, arch_id)| {
                ancestor_changed_or_dirty(world, anc, arch_id, &ancestor_watch_ids, compare_tick, this_tick)
            })
        {
            return false;
        }

        let computed_chunks_id = world.component_id::<ComputedTileColliderChunks2D>();
        let scene_layer_id = world.component_id::<SceneLayer>();
        let one_way_id = world.component_id::<OneWayPlatform2D>();
        let surface_effector_id = world.component_id::<SurfaceEffector2D>();
        let added_guard_ids = [
            world.component_id::<RigidBody2D>(),
            world.component_id::<Collider2D>(),
            world.component_id::<TilemapCollider2D>(),
            computed_chunks_id,
            scene_layer_id,
            one_way_id,
            surface_effector_id,
        ];
        let watch_ids = [
            world.component_id::<LocalTransform>(),
            added_guard_ids[0],
            added_guard_ids[1],
            added_guard_ids[2],
            computed_chunks_id,
            scene_layer_id,
            one_way_id,
            surface_effector_id,
        ];
        let mut dirty = std::mem::take(&mut self.sync_cache.dirty);
        dirty.clear();
        for &(arch_id, _) in &self.sync_cache.arch_counts {
            if !collect_dirty_entities_in_archetype(
                world,
                arch_id,
                &watch_ids,
                &added_guard_ids,
                compare_tick,
                this_tick,
                &mut dirty,
            ) {
                self.sync_cache.dirty = dirty;
                return false;
            }
        }

        // Validate that no dirty entity requires full-sync topology/cleanup handling.
        for &entity in &dirty {
            if self.sync_cache.physics_parents.contains_key(&entity)
                || !self.scratch.active.contains(&entity)
            {
                self.sync_cache.dirty = dirty;
                return false;
            }
            let body = world.get::<RigidBody2D>(entity).filter(|b| b.enabled);
            let existing = self.entity_to_body.get(&entity).map(|b: &BodyBinding| b.config.kind);
            if body.map(|b| b.kind) != existing {
                self.sync_cache.dirty = dirty;
                return false;
            }
        }

        me_base::sort::sort_unstable_by_key(&mut dirty, |&e| order_key(&self.orders, e));
        let mut hierarchy = std::mem::take(&mut self.scratch.hierarchy);
        let mut path = std::mem::take(&mut self.scratch.hierarchy_path);
        let mut frames = std::mem::take(&mut self.scratch.frames);
        let mut prepared = std::mem::take(&mut self.sync_cache.prepared);
        hierarchy.clear();
        frames.clear();
        prepared.clear();
        let has_effectors = self.sync_cache.has_effectors;

        // Phase 1: read-only validation. If any entity requires fallback, no Rapier or binding state is mutated.
        let mut fallback = false;
        for &entity in &dirty {
            let Some(local) = world.get::<LocalTransform>(entity).copied() else {
                fallback = true;
                break;
            };
            let node = hierarchy_transform_with_path(world, entity, &mut hierarchy, &mut path);
            if !node.active {
                fallback = true;
                break;
            }
            let frame = TransformFrame::new(node.matrix, &local);
            if !frame.valid_pose() || !frame.valid_scale() {
                fallback = true;
                break;
            }
            let warn_gravity = world
                .get::<RigidBody2D>(entity)
                .filter(|b| b.enabled)
                .is_some_and(|b| !b.gravity_scale.is_finite());
            let collider = world.get::<Collider2D>(entity).filter(|c| c.enabled);
            let primitive = collider.filter(|c| {
                !matches!(
                    c.shape,
                    ColliderShape2D::Polygon { .. }
                        | ColliderShape2D::MultiPolygon { .. }
                        | ColliderShape2D::Edge { .. }
                )
            });
            let warn_invalid_shape = primitive.is_some_and(|c| !c.shape.is_valid());
            prepared.push(PreparedFast2D {
                entity,
                matrix: node.matrix,
                frame,
                warn_gravity,
                warn_invalid_shape,
            });
        }
        if fallback {
            self.scratch.hierarchy = hierarchy;
            self.scratch.hierarchy_path = path;
            self.scratch.frames = frames;
            self.sync_cache.dirty = dirty;
            self.sync_cache.prepared = prepared;
            return false;
        }

        // Phase 2: commit mutations only after all dirty entities passed validation.
        for item in prepared.drain(..) {
            if item.warn_gravity {
                self.warn_once(item.entity, Diagnostic::InvalidGravityScale, "InvalidGravityScale2D: using 1.0");
            }
            if item.warn_invalid_shape {
                self.warn_once(item.entity, Diagnostic::InvalidColliderShape, "InvalidColliderShape2D");
            }
            let handle = self.sync_body(world, item.entity, world.get::<RigidBody2D>(item.entity).copied(), item.frame, events);
            let collider = world.get::<Collider2D>(item.entity);
            let polygon = self
                .sync_polygon(item.entity, item.matrix, collider, true)
                .map(|(polygon, offset)| (crate::colliders2d::Geometry::Polygon(polygon), offset));
            let edge = self.sync_edge(
                item.entity,
                item.matrix,
                collider,
                handle.is_some_and(|h| self.rigid_body_set[h].is_dynamic()),
                true,
            );
            self.sync_colliders(world, item.entity, item.frame, item.matrix, handle, polygon.or(edge), events);
            if self.entity_to_colliders.get(&item.entity).is_some_and(|b| b.contains_key(&ColliderSlot::Single)) {
                self.ignored_collisions.publish(world.id(), item.entity);
            } else {
                self.ignored_collisions.revoke(item.entity);
            }
            self.sync_one_way_colliders(world, item.entity, item.frame, item.matrix);
            self.sync_surface_effector(world, item.entity, item.matrix, handle, has_effectors);
            frames.push((item.entity, item.frame));
            self.mark_entity_colliders_dirty(item.entity);
        }
        if !self.one_way.pass_through.durations.is_empty() {
            self.cleanup_pass_through();
        }

        // Ensure kinematic bodies and queued pose resets still go through `push_transforms`.
        for &entity in self
            .sync_cache
            .always_push
            .iter()
            .chain(self.sync_cache.pending_resets.iter())
        {
            if frames.iter().any(|&(e, _)| e == entity) {
                continue;
            }
            if let Some(local) = world.get::<LocalTransform>(entity).copied() {
                let node = hierarchy_transform_with_path(world, entity, &mut hierarchy, &mut path);
                if node.active {
                    let frame = TransformFrame::new(node.matrix, &local);
                    if frame.valid_pose() && frame.valid_scale() {
                        frames.push((entity, frame));
                    }
                }
            }
        }
        let entity_to_body = &self.entity_to_body;
        self.sync_cache
            .pending_resets
            .retain(|entity| entity_to_body.get(entity).is_some_and(|b| b.display.pending_reset.is_some()));

        if !self.replaced_colliders.is_empty() {
            self.replaced_colliders.retain(|replacement| {
                let bindings = self.entity_to_colliders.get(&replacement.owner.entity);
                let live = bindings.and_then(|bindings| match replacement.slot {
                    ColliderSlot::Single => bindings.get(&ColliderSlot::Single),
                    ColliderSlot::Chunk(_) => bindings.range(ColliderSlot::Chunk([i32::MIN; 2])..).next().map(|(_, binding)| binding),
                });
                let retain = live.is_some_and(|binding| binding.spec.surface.sensor == replacement.owner.is_sensor);
                if !retain {
                    self.overlaps.remove_collider(replacement.handle, world, &self.orders, events);
                }
                retain
            });
        }

        self.scratch.hierarchy = hierarchy;
        self.scratch.hierarchy_path = path;
        self.scratch.frames = frames;
        self.sync_cache.dirty = dirty;
        self.sync_cache.prepared = prepared;
        self.sync_cache.epoch.record(world, this_tick);
        true
    }
}

#[cfg(test)]
mod bench_tests {
    use super::*;
    use crate::{PhysicsPlugin, sync_bodies_and_colliders_2d};
    use me_base::Vec3;
    use std::time::Instant;

    #[test]
    #[ignore = "Release microbenchmark"]
    fn bench_m3_physics_2d_sync_5k_static_50_dynamic() {
        let mut app = me_app::App::new();
        app.add_plugin(PhysicsPlugin);
        for i in 0..5_000 {
            app.world.spawn((
                LocalTransform::from_translation(Vec3::new((i % 100) as f32 * 3.0, (i / 100) as f32 * 3.0, 0.0)),
                Collider2D::default(),
            ));
        }
        let mut dynamic = Vec::with_capacity(50);
        for i in 0..50 {
            let e = app.world.spawn((
                LocalTransform::from_translation(Vec3::new(i as f32 * 3.0, -10.0, 0.0)),
                RigidBody2D::default(),
                Collider2D::default(),
            )).id();
            dynamic.push(e);
        }
        sync_bodies_and_colliders_2d(&mut app.world);

        let full_iters = 30u32;
        let mut full_ns = 0u128;
        for k in 0..full_iters {
            app.world.increment_change_tick();
            for &e in &dynamic {
                app.world.get_mut::<LocalTransform>(e).unwrap().translation[1] = -10.0 - k as f32 * 0.01;
            }
            app.world.resource_mut::<PhysicsWorld2D>().sync_cache.invalidate();
            let t = Instant::now();
            sync_bodies_and_colliders_2d(&mut app.world);
            full_ns += t.elapsed().as_nanos();
        }
        let full_us = full_ns as f64 / (full_iters as f64 * 1e3);

        // Verify fast path actually executes on subsequent frame tick.
        app.world.increment_change_tick();
        app.world.get_mut::<LocalTransform>(dynamic[0]).unwrap().translation[1] = -19.0;
        let hit_fast = app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
            physics.try_sync_fast_2d(world, &mut PhysicsEvents2D::default())
        });
        assert!(hit_fast, "2D steady-state sync must hit O(changed) fast path");

        let fast_iters = 200u32;
        let mut dyn_ns = 0u128;
        for k in 0..fast_iters {
            app.world.increment_change_tick();
            for &e in &dynamic {
                app.world.get_mut::<LocalTransform>(e).unwrap().translation[1] = -20.0 - k as f32 * 0.01;
            }
            let t = Instant::now();
            sync_bodies_and_colliders_2d(&mut app.world);
            dyn_ns += t.elapsed().as_nanos();
        }
        let dyn_us = dyn_ns as f64 / (fast_iters as f64 * 1e3);

        let mut idle_ns = 0u128;
        for _ in 0..fast_iters {
            app.world.increment_change_tick();
            let t = Instant::now();
            sync_bodies_and_colliders_2d(&mut app.world);
            idle_ns += t.elapsed().as_nanos();
        }
        let idle_us = idle_ns as f64 / (fast_iters as f64 * 1e3);
        println!(
            "[BENCH me-physics 2D sync 5050 entities] full={full_us:.1}us | 50-dyn={dyn_us:.1}us ({:.1}x) | 0-dyn={idle_us:.1}us ({:.1}x)",
            full_us / dyn_us.max(1e-6),
            full_us / idle_us.max(1e-6)
        );
    }
}
