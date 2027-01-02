//! O(changed) steady-state synchronization fast path for `PhysicsWorld3D`.

use super::{
    BodyKind, Collider3D, ColliderShapeSpec3D, ColliderSpec, Diagnostic, PhysicsQuery3D,
    PhysicsWorld3D, collision_groups,
};
use crate::{
    CharacterController3D, ColliderGeometry3D, ColliderMaterial3D, PhysicsCombine3D,
    PhysicsLayerMatrix, RigidBody3D, SceneLayer,
    events2d::order_key,
    events3d::Transition,
    sync_tick::{
        ResourceStamp, SyncEpoch, ancestor_changed_or_dirty, archetype_component_dirty,
        collect_dirty_entities_in_archetype, collect_matching_archetypes,
        matching_archetypes_unchanged,
    },
    transforms3d::{TransformFrame3D, hierarchy_transform_with_previous},
};
use me_ecs::{
    Entity, HierarchyOrder, ParentEntity, SceneActive, World,
    bevy_ecs::archetype::ArchetypeId,
};
use std::collections::HashSet;

struct PreparedFast3D {
    entity: Entity,
    frame: TransformFrame3D,
    body: Option<RigidBody3D>,
    spec: Option<ColliderSpec>,
    warn_gravity: bool,
    warn_layer: bool,
}

#[derive(Default)]
pub(super) struct SyncCache3D {
    pub(super) epoch: SyncEpoch,
    layer_matrix: ResourceStamp,
    arch_counts: Vec<(ArchetypeId, usize)>,
    physics_parents: HashSet<Entity>,
    external_ancestors: Vec<(Entity, ArchetypeId)>,
    always_push: Vec<Entity>,
    has_joints: bool,
    dirty: Vec<Entity>,
    prepared: Vec<PreparedFast3D>,
    pub(super) query: Option<PhysicsQuery3D>,
}

impl SyncCache3D {
    pub(super) fn invalidate(&mut self) {
        self.epoch.initialized = false;
    }
}

impl PhysicsWorld3D {
    pub(super) fn record_sync_cache_3d(&mut self, world: &World) {
        let this_tick = world.read_change_tick();
        let cache = &mut self.sync_cache;
        cache.epoch.record(world, this_tick);
        cache.layer_matrix = ResourceStamp::capture::<PhysicsLayerMatrix>(world);
        let marker_ids = [
            world.component_id::<RigidBody3D>(),
            world.component_id::<Collider3D>(),
        ];
        collect_matching_archetypes(world, &marker_ids, &mut cache.arch_counts);

        cache.physics_parents.clear();
        cache.external_ancestors.clear();
        let mut ext_seen = HashSet::new();
        for input in self.scratch.inputs.ordered() {
            let mut next = world.get::<ParentEntity>(input.entity).map(|p| p.0);
            let mut steps = 0usize;
            while let Some(parent) = next {
                steps += 1;
                if steps > 1024 {
                    break;
                }
                if self.scratch.states.contains_key(&parent) {
                    if !cache.physics_parents.insert(parent) {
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
        for (&entity, binding) in &self.entity_to_body {
            if binding.config.kind == BodyKind::KinematicPosition {
                cache.always_push.push(entity);
            }
        }
        me_base::sort::sort_unstable_by_key(&mut cache.always_push, |&e| order_key(&self.orders, e));
        cache.has_joints = !self.joints.is_empty() || crate::joints3d_sync::has_any_joint_3d(world);
    }

    pub(super) fn try_sync_fast_3d(
        &mut self,
        world: &World,
        dt: Option<f32>,
        transitions: &mut Vec<Transition>,
    ) -> bool {
        let Some((compare_tick, this_tick)) = self.sync_cache.epoch.check(world) else {
            return false;
        };
        if !self.sync_cache.layer_matrix.is_clean::<PhysicsLayerMatrix>(world, compare_tick, this_tick)
            || !matching_archetypes_unchanged(world, &self.sync_cache.arch_counts)
            || self.sync_cache.has_joints
            || crate::joints3d_sync::has_any_joint_3d(world)
        {
            return false;
        }

        let topology_ids = [
            world.component_id::<ParentEntity>(),
            world.component_id::<SceneActive>(),
            world.component_id::<HierarchyOrder>(),
            world.component_id::<CharacterController3D>(),
            world.component_id::<ColliderGeometry3D>(),
        ];
        for &(arch_id, _) in &self.sync_cache.arch_counts {
            if topology_ids.iter().copied().flatten().any(|id| {
                archetype_component_dirty(world, arch_id, id, compare_tick, this_tick)
            }) {
                return false;
            }
        }
        let ancestor_ids = [
            world.component_id::<me_ecs::LocalTransform>(),
            world.component_id::<SceneActive>(),
            world.component_id::<ParentEntity>(),
        ];
        if self
            .sync_cache
            .external_ancestors
            .iter()
            .any(|&(anc, arch_id)| {
                ancestor_changed_or_dirty(world, anc, arch_id, &ancestor_ids, compare_tick, this_tick)
            })
        {
            return false;
        }

        let scene_layer_id = world.component_id::<SceneLayer>();
        let material_id = world.component_id::<ColliderMaterial3D>();
        let combine_id = world.component_id::<PhysicsCombine3D>();
        let added_guard_ids = [
            world.component_id::<RigidBody3D>(),
            world.component_id::<Collider3D>(),
            scene_layer_id,
            material_id,
            combine_id,
        ];
        let watch_ids = [
            world.component_id::<me_ecs::LocalTransform>(),
            added_guard_ids[0],
            added_guard_ids[1],
            scene_layer_id,
            material_id,
            combine_id,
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

        // Reject dirty entities that need canonical full-sync cleanup/reparent/cooked-shape logic.
        for &entity in &dirty {
            if self.sync_cache.physics_parents.contains(&entity)
                || !self.scratch.states.contains_key(&entity)
                || world.get::<ColliderGeometry3D>(entity).is_some()
            {
                self.sync_cache.dirty = dirty;
                return false;
            }
            let body = world.get::<RigidBody3D>(entity).filter(|b| b.enabled);
            let existing_body = self.entity_to_body.get(&entity).map(|b| b.config.kind);
            if body.map(|b| b.kind) != existing_body {
                self.sync_cache.dirty = dirty;
                return false;
            }
            let has_active_collider = world.get::<Collider3D>(entity).is_some_and(|c| c.enabled);
            if has_active_collider != self.entity_to_collider.contains_key(&entity) {
                self.sync_cache.dirty = dirty;
                return false;
            }
        }

        me_base::sort::sort_unstable_by_key(&mut dirty, |&e| order_key(&self.orders, e));
        let mut frames = std::mem::take(&mut self.scratch.frames);
        let previous_frames = std::mem::take(&mut self.scratch.previous_frames);
        let mut path = std::mem::take(&mut self.scratch.path);
        let mut changed = std::mem::take(&mut self.scratch.changed);
        let mut moved = std::mem::take(&mut self.scratch.moved);
        let mut wake = std::mem::take(&mut self.scratch.wake);
        let mut prepared = std::mem::take(&mut self.sync_cache.prepared);
        changed.clear();
        moved.clear();
        wake.clear();
        prepared.clear();

        // Phase 1: read-only validation. If any entity requires fallback, no Rapier or binding state is mutated.
        let mut fallback = false;
        for &entity in &dirty {
            // Recompute from live locals; keep existing ancestor entries in `frames` intact.
            frames.remove(&entity);
            let frame = hierarchy_transform_with_previous(world, entity, &mut frames, &mut path, Some(&previous_frames));
            if !frame.active || !frame.valid_pose() || !frame.valid_scale() {
                fallback = true;
                break;
            }
            let body = world.get::<RigidBody3D>(entity).copied().filter(|b| b.enabled);
            let warn_gravity = body.is_some_and(|c| !c.gravity_scale.is_finite());
            let mut warn_layer = false;
            let spec = if let Some(raw_collider) = world.get::<Collider3D>(entity).copied().filter(|c| c.enabled) {
                let mut collider = raw_collider.sanitized();
                let material = world.get::<ColliderMaterial3D>(entity).and_then(ColliderMaterial3D::effective);
                if let Some(surface) = material {
                    collider.friction = surface.dynamic_friction;
                    collider.restitution = surface.bounciness;
                }
                let Some(offset) = frame.collider_offset(collider) else {
                    fallback = true;
                    break;
                };
                let Some(shape) = collider.shape.scaled(frame.scale()) else {
                    fallback = true;
                    break;
                };
                let layer = world.get::<SceneLayer>(entity).map_or(0, |l| l.0);
                warn_layer = layer > 31;
                let static_friction = material
                    .filter(|s| !collider.is_sensor && s.static_friction != collider.friction)
                    .map(|s| s.static_friction);
                let combine = world.get::<PhysicsCombine3D>(entity).copied().unwrap_or_default();
                let mask = collider.collision_mask & self.collision_layer_masks[usize::from(layer.min(31))];
                Some(ColliderSpec {
                    shape: ColliderShapeSpec3D::Primitive(shape),
                    offset,
                    groups: collision_groups(layer, mask),
                    friction: collider.friction,
                    static_friction,
                    restitution: collider.restitution,
                    combine,
                    density: collider.density,
                    is_sensor: collider.is_sensor,
                })
            } else {
                None
            };
            prepared.push(PreparedFast3D {
                entity,
                frame,
                body,
                spec,
                warn_gravity,
                warn_layer,
            });
        }

        if fallback {
            self.scratch.frames = frames;
            self.scratch.previous_frames = previous_frames;
            self.scratch.path = path;
            self.scratch.changed = changed;
            self.scratch.moved = moved;
            self.scratch.wake = wake;
            self.sync_cache.dirty = dirty;
            self.sync_cache.prepared = prepared;
            return false;
        }

        // Phase 2: commit mutations only after all dirty entities passed validation.
        for item in prepared.drain(..) {
            if item.warn_gravity {
                self.warn_once(item.entity, Diagnostic::GravityScale, "InvalidGravityScale3D: using 1.0");
            }
            if let Some(config) = item.body
                && self.sync_body(item.entity, config.sanitized(), item.frame.pose())
            {
                changed.insert(item.entity);
            }
            if let Some(spec) = &item.spec {
                if item.warn_layer {
                    self.warn_once(item.entity, Diagnostic::Layer, "InvalidPhysicsLayer3D: clamping runtime layer to 31");
                }
                if self.sync_collider(item.entity, spec, item.frame) {
                    changed.insert(item.entity);
                }
            }
            if self.push_transform(item.entity, item.frame, dt) {
                moved.insert(item.entity);
            }
        }

        // Advance kinematic bodies even when their `LocalTransform` did not change.
        let always_push = std::mem::take(&mut self.sync_cache.always_push);
        for &entity in &always_push {
            if dirty.binary_search_by_key(&order_key(&self.orders, entity), |&e| order_key(&self.orders, e)).is_ok() {
                continue;
            }
            if let Some(&frame) = frames.get(&entity)
                && self.push_transform(entity, frame, dt)
            {
                moved.insert(entity);
            }
        }
        self.sync_cache.always_push = always_push;

        wake.extend(self.overlaps.neighbors_to_wake(&changed));
        if dt.is_some() {
            self.overlaps.close_invalid(
                world,
                &self.orders,
                |entity| {
                    self.entity_to_collider
                        .get(&entity)
                        .and_then(|binding| self.collider_to_entity.get(&binding.handle))
                        .copied()
                },
                transitions,
            );
        }
        wake.extend(self.overlaps.neighbors_to_wake(&moved));
        wake.extend(changed.iter().copied());
        wake.extend(moved.iter().copied());
        me_base::sort::sort_unstable_by_key(&mut wake, |&entity| order_key(&self.orders, entity));
        wake.dedup();
        for &entity in &wake {
            self.wake_body(entity);
        }

        self.scratch.frames = frames;
        self.scratch.previous_frames = previous_frames;
        self.scratch.path = path;
        self.scratch.changed = changed;
        self.scratch.moved = moved;
        self.scratch.wake = wake;
        self.sync_cache.dirty = dirty;
        self.sync_cache.prepared = prepared;
        self.sync_cache.epoch.record(world, this_tick);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PhysicsSettings3D, PhysicsWorld3D, QueryFilter3D, sync_bodies_and_colliders_3d};
    use me_base::Vec3;
    use me_ecs::LocalTransform;

    #[test]
    fn external_ancestor_component_removal_invalidates_fast_sync_3d() {
        let mut app = me_app::App::new();
        app.add_plugin(crate::PhysicsPlugin);
        let grandparent = app.world.spawn(LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0))).id();
        let parent = app.world.spawn((
            LocalTransform::IDENTITY,
            ParentEntity(grandparent),
            SceneActive(true),
        )).id();
        let child = app.world.spawn((
            LocalTransform::IDENTITY,
            ParentEntity(parent),
            Collider3D::default(),
        )).id();
        // Pre-create the target archetype without `ParentEntity` so removal does not bump archetype generation.
        let _dummy = app.world.spawn((LocalTransform::IDENTITY, SceneActive(true))).id();

        app.tick_fixed_once();
        assert_eq!(
            app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::new(10.0, 0.0, 0.0), QueryFilter3D::default()),
            [child]
        );

        app.world.entity_mut(parent).remove::<ParentEntity>();
        app.tick_fixed_once();
        assert!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::new(10.0, 0.0, 0.0), QueryFilter3D::default()).is_empty());
        assert_eq!(
            app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::ZERO, QueryFilter3D::default()),
            [child]
        );
    }

    #[test]
    fn opposite_scene_layer_swap_triggers_full_sync_3d() {
        let mut app = me_app::App::new();
        app.add_plugin(crate::PhysicsPlugin);
        let a = app.world.spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, 0.0)),
            Collider3D::default(),
            SceneLayer(2),
        )).id();
        let b = app.world.spawn((
            LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            Collider3D::default(),
        )).id();

        app.tick_fixed_once();
        let filter_layer2 = QueryFilter3D { layer_mask: 1 << 2, ..Default::default() };
        assert_eq!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::ZERO, filter_layer2), [a]);
        assert!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::new(10.0, 0.0, 0.0), filter_layer2).is_empty());

        app.world.entity_mut(a).remove::<SceneLayer>();
        app.world.entity_mut(b).insert(SceneLayer(2));
        app.tick_fixed_once();

        assert!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::ZERO, filter_layer2).is_empty());
        assert_eq!(app.world.resource::<PhysicsWorld3D>().intersect_point(Vec3::new(10.0, 0.0, 0.0), filter_layer2), [b]);
    }

    #[test]
    fn mid_loop_fast_sync_fallback_preserves_neighbor_wakeup_3d() {
        let mut app = me_app::App::new();
        app.add_plugin(crate::PhysicsPlugin);
        app.world.insert_resource(PhysicsSettings3D { gravity: [0.0, -9.81, 0.0] });
        let floor = app.world.spawn((
            HierarchyOrder(0),
            LocalTransform::from_translation(Vec3::new(0.0, -1.0, 0.0)),
            Collider3D::default(),
        )).id();
        let sleeper = app.world.spawn((
            HierarchyOrder(1),
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, 0.0)),
            RigidBody3D { can_sleep: true, ..Default::default() },
            Collider3D::default(),
        )).id();
        let bad = app.world.spawn((
            HierarchyOrder(2),
            LocalTransform::from_translation(Vec3::new(20.0, 0.0, 0.0)),
            Collider3D::default(),
        )).id();

        for _ in 0..180 {
            app.tick_fixed_once();
        }
        {
            let physics = app.world.resource::<PhysicsWorld3D>();
            let handle = physics.body_handle(sleeper).unwrap();
            assert!(physics.rigid_body_set[handle].is_sleeping(), "sleeper must settle before test");
        }

        // First dirty entity moves under sleeper; second dirty entity triggers Phase-1 fallback via NaN scale.
        app.world.get_mut::<LocalTransform>(floor).unwrap().translation = [0.0, -5.0, 0.0];
        app.world.get_mut::<LocalTransform>(bad).unwrap().scale = [f32::NAN, 1.0, 1.0];
        sync_bodies_and_colliders_3d(&mut app.world);

        let physics = app.world.resource::<PhysicsWorld3D>();
        let handle = physics.body_handle(sleeper).unwrap();
        assert!(!physics.rigid_body_set[handle].is_sleeping(), "neighbor sleeper must be woken on fallback");
    }

    #[test]
    #[ignore = "Release microbenchmark"]
    fn bench_m3_physics_3d_sync_5k_static_50_dynamic() {
        use std::time::Instant;
        let mut app = me_app::App::new();
        app.add_plugin(crate::PhysicsPlugin);
        for i in 0..5_000 {
            app.world.spawn((
                LocalTransform::from_translation(Vec3::new((i % 100) as f32 * 3.0, 0.0, (i / 100) as f32 * 3.0)),
                Collider3D::default(),
            ));
        }
        let mut dynamic = Vec::with_capacity(50);
        for i in 0..50 {
            let e = app.world.spawn((
                LocalTransform::from_translation(Vec3::new(i as f32 * 3.0, 10.0, -10.0)),
                RigidBody3D::default(),
                Collider3D::default(),
            )).id();
            dynamic.push(e);
        }
        sync_bodies_and_colliders_3d(&mut app.world);

        let full_iters = 30u32;
        let mut full_ns = 0u128;
        for k in 0..full_iters {
            app.world.increment_change_tick();
            for &e in &dynamic {
                app.world.get_mut::<LocalTransform>(e).unwrap().translation[1] = 10.0 + k as f32 * 0.01;
            }
            app.world.resource_mut::<PhysicsWorld3D>().sync_cache.invalidate();
            let t = Instant::now();
            sync_bodies_and_colliders_3d(&mut app.world);
            full_ns += t.elapsed().as_nanos();
        }
        let full_us = full_ns as f64 / (full_iters as f64 * 1e3);

        // Verify fast path actually executes on subsequent frame tick.
        app.world.increment_change_tick();
        app.world.get_mut::<LocalTransform>(dynamic[0]).unwrap().translation[1] = 19.0;
        let hit_fast = app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld3D>| {
            physics.try_sync_fast_3d(world, None, &mut Vec::new())
        });
        assert!(hit_fast, "3D steady-state sync must hit O(changed) fast path");

        let fast_iters = 200u32;
        let mut dyn_ns = 0u128;
        for k in 0..fast_iters {
            app.world.increment_change_tick();
            for &e in &dynamic {
                app.world.get_mut::<LocalTransform>(e).unwrap().translation[1] = 20.0 + k as f32 * 0.01;
            }
            let t = Instant::now();
            sync_bodies_and_colliders_3d(&mut app.world);
            dyn_ns += t.elapsed().as_nanos();
        }
        let dyn_us = dyn_ns as f64 / (fast_iters as f64 * 1e3);

        let mut idle_ns = 0u128;
        for _ in 0..fast_iters {
            app.world.increment_change_tick();
            let t = Instant::now();
            sync_bodies_and_colliders_3d(&mut app.world);
            idle_ns += t.elapsed().as_nanos();
        }
        let idle_us = idle_ns as f64 / (fast_iters as f64 * 1e3);
        println!(
            "[BENCH me-physics 3D sync 5050 entities] full={full_us:.1}us | 50-dyn={dyn_us:.1}us ({:.1}x) | 0-dyn={idle_us:.1}us ({:.1}x)",
            full_us / dyn_us.max(1e-6),
            full_us / idle_us.max(1e-6)
        );
    }
}
