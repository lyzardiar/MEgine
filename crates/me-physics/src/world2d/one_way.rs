use super::{Diagnostic, PhysicsWorld2D};
use crate::{
    Collider2D, OneWayPlatform2D, PassThroughTarget2D, TilemapCollider2D,
    one_way2d::{OVERLAP_HOLD_EPS, ResolvedOneWayCollider},
    transforms2d::{TransformFrame, hierarchy_transform},
};
use me_base::Mat4;
use me_ecs::{Entity, LocalTransform, World};
use rapier2d::{parry::query::distance, prelude::*};
use std::collections::{HashMap, HashSet};

impl PhysicsWorld2D {
    /// Validate a request against live scene components before staging or applying it.
    pub fn can_allow_one_way_pass_through(world: &World, actor: Entity, platform: Option<Entity>, duration_sec: f32) -> bool {
        duration_sec.is_finite() && duration_sec >= 0.0 && has_solid(world, actor)
            && platform.is_none_or(|platform| {
                platform != actor && world.get::<OneWayPlatform2D>(platform).is_some_and(|p| p.enabled)
                    && !has_sensor(world, platform) && has_solid(world, platform)
            })
    }

    /// Request fixed-step down-through for one platform or all single-sided platforms.
    pub fn allow_one_way_pass_through(&mut self, world: &World, actor: Entity, platform: Option<Entity>, duration_sec: f32) -> bool {
        if !Self::can_allow_one_way_pass_through(world, actor, platform, duration_sec) { return false; }
        self.one_way.pass_through.allow(actor, platform.map_or(PassThroughTarget2D::AnyOneWayPlatform, PassThroughTarget2D::Platform), duration_sec);
        true
    }

    /// Cancel every pending or overlap-held exemption for this actor.
    pub fn clear_one_way_pass_through(&mut self, actor: Entity) -> bool { self.one_way.pass_through.clear(actor) }

    pub fn is_one_way_pass_through_active(&self, platform: Entity, actor: Entity) -> bool {
        let table = &self.one_way.pass_through;
        table.durations.contains_key(&(actor, PassThroughTarget2D::Platform(platform)))
            || (self.one_way_platform_has_active_hooks(platform) && table.is_exempt(platform, actor))
    }

    /// Whether the last synchronization registered any solid one-way collider for this platform.
    pub fn one_way_platform_has_active_hooks(&self, platform: Entity) -> bool {
        self.collider_handles(platform).any(|handle| self.one_way.colliders.contains_key(&handle))
    }

    /// Count distinct actors with an exemption on a currently registered platform.
    pub fn one_way_pass_through_actor_count(&self, platform: Entity) -> usize {
        if !self.one_way_platform_has_active_hooks(platform) { return 0; }
        self.one_way.pass_through.durations.keys().filter_map(|&(actor, target)| {
            (actor != platform && (target == PassThroughTarget2D::Platform(platform) || target == PassThroughTarget2D::AnyOneWayPlatform)).then_some(actor)
        }).collect::<HashSet<_>>().len()
    }

    /// Count timed, pending and overlap-held entries in this simulation session.
    pub fn one_way_pass_through_count(&self) -> usize { self.one_way.pass_through.durations.len() }

    pub(super) fn sync_one_way_colliders(&mut self, world: &World, entity: Entity, frame: TransformFrame, matrix: Mat4) {
        let authored = world.get::<OneWayPlatform2D>(entity).copied();
        if authored.is_none() && self.one_way.colliders.is_empty() { return; }
        let sensor = authored.is_some() && has_sensor(world, entity);
        let signed_scale = frame.tilemap_frame(matrix).signed_scale;
        if let Some(config) = authored {
            self.one_way.preview.insert(entity, crate::one_way2d::OneWayPreviewFrame {
                config, signed_scale, z: frame.world_z, has_trigger: sensor,
            });
        }
        let config = authored.filter(|config| config.enabled);
        if sensor && config.is_some() {
            self.warn_once(entity, Diagnostic::OneWayOnSensor, "OneWayOnSensorIgnored");
        }
        let config = config.filter(|_| !sensor).filter(|_| self.entity_to_colliders.contains_key(&entity));
        if config.is_some_and(|config| !config.has_valid_local_up()) {
            self.warn_once(entity, Diagnostic::InvalidOneWayNormal, "InvalidOneWayNormal2D: using local +Y");
        }
        let resolved = config.map(|config| ResolvedOneWayCollider::new(config, signed_scale));
        let changed: Vec<_> = self.entity_to_colliders.get(&entity).into_iter().flat_map(|bindings| bindings.values())
            .map(|binding| binding.handle).filter(|handle| self.one_way.colliders.get(handle).copied() != resolved).collect();
        for handle in changed {
            if let Some(resolved) = resolved {
                self.one_way.colliders.insert(handle, resolved);
            } else {
                self.one_way.colliders.remove(&handle);
            }
            let hooks = self.sync_contact_hooks(handle);
            let collider = &mut self.collider_set[handle];
            // Flags alone neither refresh sleeping pairs nor invalidate recycled contacts.
            if hooks.is_empty() { collider.set_shape(collider.shared_shape().clone()); }
            else { collider.set_position(*collider.position()); }
            self.one_way.dirty_colliders.insert(handle);
        }
    }

    /// Whether a trigger disabled the selected platform's most recent physics mount.
    pub fn one_way_preview_has_trigger_2d(&self, entity: Entity) -> bool {
        self.one_way.preview.get(&entity).is_some_and(|frame| frame.has_trigger)
    }

    /// Scene preview of the most recently synchronized mount. Edit mode may supply a draft.
    pub fn one_way_preview_2d(&self, entity: Entity, draft: Option<OneWayPlatform2D>) -> Option<(Vec2, f32, Vec2, OneWayPlatform2D)> {
        let frame = self.one_way.preview.get(&entity)?;
        if frame.has_trigger { return None; }
        let config = draft.unwrap_or(frame.config).sanitized();
        let z = frame.z;
        let up = ResolvedOneWayCollider::new(config, frame.signed_scale).collider_up;
        let bindings = self.entity_to_colliders.get(&entity)?;
        let mut bounds = None;
        let mut single = None;
        for (slot, binding) in bindings {
            let collider = &self.collider_set[binding.handle];
            if collider.is_sensor() { continue; }
            let pose = collider.position();
            if matches!(slot, super::ColliderSlot::Single) {
                single = Some((pose.translation, z, pose.rotation * up, config));
                continue;
            }
            let aabb = collider.compute_aabb();
            let (min, max, _) = bounds.unwrap_or((aabb.mins, aabb.maxs, pose.rotation));
            bounds = Some((min.min(aabb.mins), max.max(aabb.maxs), pose.rotation));
        }
        bounds.map(|(min, max, rotation)| ((min + max) * 0.5, z, rotation * up, config)).or(single)
    }

    pub(super) fn cleanup_pass_through(&mut self) {
        let owners = &self.collider_to_entity;
        let bindings = &self.entity_to_colliders;
        let platforms = &self.one_way.colliders;
        self.one_way.pass_through.durations.retain(|&(actor, target), _| {
            let has_solid = bindings.get(&actor).is_some_and(|bindings| bindings.values().any(|b| !owners[&b.handle].is_sensor));
            has_solid && match target {
                PassThroughTarget2D::Platform(platform) => bindings.get(&platform).is_some_and(|bindings| bindings.values().any(|b| platforms.contains_key(&b.handle))),
                PassThroughTarget2D::AnyOneWayPlatform => true,
            }
        });
    }

    pub(super) fn wake_one_way_pairs(&mut self) {
        let mut bodies = HashSet::new();
        for entity in std::mem::take(&mut self.one_way.pass_through.dirty_wake) {
            if let Some(body) = self.body_handle(entity) { bodies.insert(body); }
            for handle in self.collider_handles(entity) { self.collect_contact_bodies(handle, &mut bodies); }
        }
        for &handle in &self.one_way.dirty_colliders { self.collect_contact_bodies(handle, &mut bodies); }
        let mut bodies: Vec<_> = bodies.into_iter().collect();
        bodies.sort_unstable_by_key(|handle| handle.into_raw_parts());
        for handle in bodies {
            if self.rigid_body_set.get(handle).is_some_and(|body| !body.is_fixed()) {
                self.island_manager.wake_up(&mut self.rigid_body_set, handle, true);
            }
        }
    }

    fn collect_contact_bodies(&self, handle: ColliderHandle, bodies: &mut HashSet<RigidBodyHandle>) {
        bodies.extend(self.collider_set[handle].parent());
        for pair in self.narrow_phase.contact_pairs_with(handle) {
            let other = if pair.collider1 == handle { pair.collider2 } else { pair.collider1 };
            bodies.extend(self.collider_set.get(other).and_then(Collider::parent));
        }
    }

    pub(super) fn advance_pass_through(&mut self, dt: f32) {
        if self.one_way.pass_through.durations.is_empty() { return; }
        let owners = &self.collider_to_entity;
        let bindings = &self.entity_to_colliders;
        let platforms = &self.one_way.colliders;
        let colliders = &self.collider_set;
        let queries = self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.rigid_body_set, colliders, QueryFilter::default());
        self.one_way.pass_through.advance(dt, |actor| {
            let mut overlapping = HashSet::new();
            for binding in bindings.get(&actor).into_iter().flat_map(|bindings| bindings.values()).filter(|b| !owners[&b.handle].is_sensor) {
                let collider = &colliders[binding.handle];
                for (other, platform) in queries.intersect_aabb_conservative(collider.compute_aabb().loosened(OVERLAP_HOLD_EPS)) {
                    if platforms.contains_key(&other) && owners[&other].entity != actor
                        && collider.collision_groups().test(platform.collision_groups())
                        && distance(collider.position(), collider.shape(), platform.position(), platform.shape()).is_ok_and(|gap| gap.distance <= OVERLAP_HOLD_EPS)
                    {
                        overlapping.insert(owners[&other].entity);
                    }
                }
            }
            overlapping
        });
    }
}

fn has_sensor(world: &World, entity: Entity) -> bool {
    world.get::<Collider2D>(entity).is_some_and(|c| c.enabled && c.is_sensor)
        || world.get::<TilemapCollider2D>(entity).is_some_and(|c| c.enabled && c.is_sensor)
}

fn has_solid(world: &World, entity: Entity) -> bool {
    let Some(local) = world.get::<LocalTransform>(entity) else { return false; };
    let node = hierarchy_transform(world, entity, &mut HashMap::new());
    if !node.active { return false; }
    let frame = TransformFrame::new(node.matrix, local);
    frame.valid_pose() && frame.valid_scale()
        && (world.get::<Collider2D>(entity).is_some_and(|c| !c.is_sensor && frame.geometry(c, node.matrix).is_some())
            || world.get::<TilemapCollider2D>(entity).is_some_and(|c| c.enabled && !c.is_sensor))
}
