//! Rapier 3D bindings and fixed-substep lifecycle.

pub use crate::components3d::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
pub use crate::queries3d::PhysicsRayHit3D;

use crate::{
    ColliderGeometry3D, PhysicsCombine3D, PhysicsCombineRule3D, PhysicsEvents3D, PhysicsLayerMatrix, PhysicsSettings3D,
    colliders3d::{collision_groups, collision_types},
    events2d::order_key,
    events3d::{EventCollector3D, Overlaps3D, Transition},
    joints3d_sync::JointState3D,
    transforms3d::{TransformFrame3D, hierarchy_transform_with_path, hierarchy_transform_with_previous, local_from_pose, pose_changed},
};
use me_app::Time;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, Resource, World, bevy_ecs, bevy_ecs::change_detection::Tick};
use rapier3d::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod character;
mod friction;
mod inputs;
mod sync_fast;
mod wave12;
pub use character::move_character_3d;
use character::Characters3D;
use friction::FrictionHooks3D;
use inputs::{PhysicsEntities, PhysicsInputs3D, PhysicsQuery3D};
use sync_fast::SyncCache3D;

struct BodyBinding3D {
    handle: RigidBodyHandle,
    config: RigidBody3D,
    observed_pose: Pose,
}

#[derive(Clone)]
enum ColliderShapeSpec3D {
    Primitive(ColliderShape3D),
    Cooked(SharedShape),
}

impl PartialEq for ColliderShapeSpec3D {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Primitive(a), Self::Primitive(b)) => a == b,
            (Self::Cooked(a), Self::Cooked(b)) => Arc::ptr_eq(&a.0, &b.0),
            _ => false,
        }
    }
}

impl ColliderShapeSpec3D {
    fn rapier_shape(&self) -> SharedShape {
        match self {
            Self::Primitive(shape) => shape.rapier_shape(),
            Self::Cooked(shape) => shape.clone(),
        }
    }
}

struct CookedCollider3D {
    source: ColliderGeometry3D,
    changed: Tick,
    synced: Tick,
    scale: Vec3,
    shape: Option<SharedShape>,
}

#[derive(Clone, PartialEq)]
struct ColliderSpec {
    shape: ColliderShapeSpec3D,
    offset: Vec3,
    groups: InteractionGroups,
    friction: f32,
    static_friction: Option<f32>,
    restitution: f32,
    combine: PhysicsCombine3D,
    density: f32,
    is_sensor: bool,
}

fn solver_combine(rule: PhysicsCombineRule3D) -> CoefficientCombineRule {
    match rule {
        PhysicsCombineRule3D::Average => CoefficientCombineRule::Average,
        PhysicsCombineRule3D::Min => CoefficientCombineRule::Min,
        PhysicsCombineRule3D::Multiply => CoefficientCombineRule::Multiply,
        PhysicsCombineRule3D::Max => CoefficientCombineRule::Max,
    }
}

fn refresh_pair_filters(collider: &mut Collider) {
    crate::reflect_macros::refresh_pair_filters!(collider, InteractionGroups);
}

struct ColliderBinding3D {
    handle: ColliderHandle,
    spec: ColliderSpec,
    aabb_dirty: bool,
}

#[derive(Default)]
struct SyncScratch3D {
    frames: HashMap<Entity, TransformFrame3D>,
    previous_frames: HashMap<Entity, TransformFrame3D>,
    inputs: PhysicsInputs3D,
    path: Vec<Entity>,
    states: HashMap<Entity, EntityState>,
    changed: HashSet<Entity>,
    moved: HashSet<Entity>,
    wake: Vec<Entity>,
    removed_colliders: Vec<Entity>,
    removed_bodies: Vec<Entity>,
    refresh_handles: Vec<ColliderHandle>,
    writeback_hierarchy: HashMap<Entity, TransformFrame3D>,
    writeback_bodies: Vec<(usize, (u32, u64), Entity, Pose)>,
    transitions: Vec<Transition>,
}

#[derive(Clone, Copy)]
pub(crate) struct ColliderOwner3D {
    pub entity: Entity,
    pub groups: InteractionGroups,
    pub is_sensor: bool,
    static_friction: Option<f32>,
}

struct EntityState {
    frame: TransformFrame3D,
    body: Option<RigidBody3D>,
    collider: Option<ColliderSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Diagnostic {
    GravityScale,
    Shape,
    DynamicTriMesh,
    Scale,
    Layer,
    Pose,
}

#[derive(Resource)]
pub struct PhysicsWorld3D {
    pub gravity: Vec3,
    script_forces: HashMap<RigidBodyHandle, (Entity, Vec3)>,
    pub integration_parameters: IntegrationParameters,
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    pub(crate) broad_phase: DefaultBroadPhase,
    pub(crate) narrow_phase: NarrowPhase,
    physics_pipeline: PhysicsPipeline,
    pub(crate) island_manager: IslandManager,
    pub(crate) impulse_joint_set: ImpulseJointSet,
    pub(crate) multibody_joint_set: MultibodyJointSet,
    pub(crate) soft_body_set: SoftBodySet,
    ccd_solver: CCDSolver,
    entity_to_body: HashMap<Entity, BodyBinding3D>,
    body_to_entity: HashMap<RigidBodyHandle, Entity>,
    entity_to_collider: HashMap<Entity, ColliderBinding3D>,
    cooked_geometry: HashMap<Entity, CookedCollider3D>,
    characters: Characters3D,
    pub(crate) collider_to_entity: HashMap<ColliderHandle, ColliderOwner3D>,
    pub(crate) orders: HashMap<Entity, u32>,
    pub(crate) overlaps: Overlaps3D,
    pub(crate) joints: JointState3D,
    pub(crate) ragdolls: crate::ragdoll3d_runtime::RagdollState3D,
    pub(crate) collision_layer_masks: [u32; 32],
    pub(crate) removed_colliders: bool,
    queries_dirty: bool,
    queries_full_refresh: bool,
    dirty_aabb_handles: Vec<ColliderHandle>,
    diagnostics: HashSet<(Entity, Diagnostic)>,
    warned_gravity: bool,
    sync_cache: SyncCache3D,
    scratch: SyncScratch3D,
}

crate::script_motion::impl_script_motion!(PhysicsWorld3D, Vec3, (|_: &PhysicsWorld3D, _| true));

impl Default for PhysicsWorld3D {
    fn default() -> Self {
        Self {
            gravity: PhysicsSettings3D::default().effective_gravity(),
            script_forces: HashMap::new(),
            integration_parameters: IntegrationParameters::default(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            soft_body_set: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
            entity_to_body: HashMap::new(),
            body_to_entity: HashMap::new(),
            entity_to_collider: HashMap::new(),
            cooked_geometry: HashMap::new(),
            characters: Characters3D::default(),
            collider_to_entity: HashMap::new(),
            orders: HashMap::new(),
            overlaps: Overlaps3D::default(),
            joints: JointState3D::default(),
            ragdolls: Default::default(),
            collision_layer_masks: [u32::MAX; 32],
            removed_colliders: false,
            queries_dirty: false,
            queries_full_refresh: false,
            dirty_aabb_handles: Vec::new(),
            diagnostics: HashSet::new(),
            warned_gravity: false,
            sync_cache: SyncCache3D::default(),
            scratch: SyncScratch3D::default(),
        }
    }
}

impl PhysicsWorld3D {
    /// Active solid contacts and sensor overlaps for the entity's registered collider.
    pub fn interaction_counts(&self, entity: Entity) -> (usize, usize) {
        let Some(handle) = self.collider_handle(entity) else { return (0, 0); };
        let contacts = self.narrow_phase.contact_pairs_with(handle).filter(|pair| {
            let other = if pair.collider1 == handle { pair.collider2 } else { pair.collider1 };
            pair.has_any_active_contact() && self.collider_entity(other).is_some_and(|other| !self.blocks_solid_contact_3d(entity, other))
        }).count();
        let overlaps = self.narrow_phase.intersection_pairs_with(handle).filter(|(a, b, intersects)| {
            let other = if *a == handle { *b } else { *a };
            *intersects && self.collider_entity(other).is_some()
        }).count();
        (contacts, overlaps)
    }

    pub fn body_velocity(&self, entity: Entity) -> Option<Vec3> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        body.is_dynamic().then(|| body.linvel())
    }

    pub fn set_body_velocity(&mut self, entity: Entity, velocity: Vec3) {
        if !velocity.is_finite() { return; }
        let Some(body) = self.body_handle(entity).and_then(|handle| self.rigid_body_set.get_mut(handle)) else { return; };
        if body.is_dynamic() && body.linvel() != velocity { body.set_linvel(velocity, true); }
    }

    pub fn rigid_body_count(&self) -> usize { self.rigid_body_set.len() }
    pub fn collider_count(&self) -> usize { self.collider_set.len() }
    pub fn body_handle(&self, entity: Entity) -> Option<RigidBodyHandle> { self.entity_to_body.get(&entity).map(|binding| binding.handle) }
    pub fn collider_handle(&self, entity: Entity) -> Option<ColliderHandle> { self.entity_to_collider.get(&entity).map(|binding| binding.handle) }
    pub fn body_entity(&self, handle: RigidBodyHandle) -> Option<Entity> { self.body_to_entity.get(&handle).copied() }
    pub fn collider_entity(&self, handle: ColliderHandle) -> Option<Entity> { self.collider_to_entity.get(&handle).map(|owner| owner.entity) }

    /// Drop physics bookkeeping and Rapier handles for entities already removed by a scene boundary sync.
    pub fn forget_scene_entities(&mut self, removed: &HashSet<Entity>) {
        if removed.is_empty() { return; }
        self.sync_cache.invalidate();
        self.queries_dirty = true;
        self.queries_full_refresh = true;
        self.overlaps.remove_entities(removed);
        self.orders.retain(|entity, _| !removed.contains(entity));
        self.characters.remove_entities(removed);
        self.joints.remove_entities(removed, &mut self.impulse_joint_set);
        self.script_forces.retain(|_, (entity, _)| !removed.contains(entity));
        self.cooked_geometry.retain(|entity, _| !removed.contains(entity));
        self.diagnostics.retain(|(entity, _)| !removed.contains(entity));
        self.scratch.frames.retain(|entity, _| !removed.contains(entity));
        self.scratch.previous_frames.retain(|entity, _| !removed.contains(entity));
        for &entity in removed {
            if let Some(binding) = self.entity_to_collider.remove(&entity) {
                self.collider_to_entity.remove(&binding.handle);
                if self.collider_set.get(binding.handle).is_some() {
                    self.collider_set.remove(binding.handle, &mut self.island_manager, &mut self.rigid_body_set, &mut self.soft_body_set, true);
                    self.removed_colliders = true;
                }
            }
            if let Some(binding) = self.entity_to_body.remove(&entity) {
                self.body_to_entity.remove(&binding.handle);
                if self.rigid_body_set.get(binding.handle).is_some() {
                    self.rigid_body_set.remove(
                        binding.handle,
                        &mut self.island_manager,
                        &mut self.collider_set,
                        &mut self.impulse_joint_set,
                        &mut self.multibody_joint_set,
                        &mut self.soft_body_set,
                        true,
                    );
                }
            }
        }
    }

    fn wake_body(&mut self, entity: Entity) {
        if let Some(handle) = self.body_handle(entity) {
            self.rigid_body_set[handle].wake_up(true);
        }
    }

    fn apply_settings(&mut self, settings: PhysicsSettings3D) {
        if !self.warned_gravity && settings.gravity.iter().any(|value| !value.is_finite()) {
            tracing::warn!("InvalidGravity3D: using default gravity for non-finite axes");
            self.warned_gravity = true;
        }
        let gravity = settings.effective_gravity();
        if self.gravity != gravity {
            self.gravity = gravity;
            for (_, body) in self.rigid_body_set.iter_mut() {
                if body.is_dynamic() { body.wake_up(true); }
            }
        }
    }

    fn warn_once(&mut self, entity: Entity, code: Diagnostic, message: &'static str) {
        if self.diagnostics.insert((entity, code)) { tracing::warn!(?entity, "{message}"); }
    }

    pub(crate) fn cached_geometry_shape(&self, entity: Entity, source: &ColliderGeometry3D, scale: Vec3) -> Option<&Option<SharedShape>> {
        let entry = self.cooked_geometry.get(&entity)?;
        (entry.scale == scale && &entry.source == source).then_some(&entry.shape)
    }

    fn cooked_shape(&mut self, world: &World, entity: Entity, changed: Tick, scale: Vec3, kind: Option<BodyKind>) -> Option<SharedShape> {
        let geometry = world.get::<ColliderGeometry3D>(entity)?;
        if !geometry.supports_body_kind(kind) {
            self.warn_once(entity, Diagnostic::DynamicTriMesh, "DynamicTriMesh3D: use convex hull or compound geometry on a dynamic body");
            return None;
        }
        let synced = world.read_change_tick();
        let cached = self.cooked_geometry.entry(entity).or_insert_with(|| CookedCollider3D {
            source: geometry.clone(), changed, synced, scale, shape: geometry.cook(scale),
        });
        // Direct world edits and explicit sync calls can share one ECS change tick.
        if cached.scale != scale || ((cached.changed != changed || cached.synced == changed) && cached.source != *geometry) {
            *cached = CookedCollider3D { source: geometry.clone(), changed, synced, scale, shape: geometry.cook(scale) };
        }
        cached.changed = changed;
        cached.synced = synced;
        let shape = cached.shape.clone();
        if shape.is_none() { self.warn_once(entity, Diagnostic::Shape, "InvalidColliderGeometry3D"); }
        shape
    }

    fn read_states(
        &mut self,
        world: &World,
        query: &mut PhysicsQuery3D,
        frames: &mut HashMap<Entity, TransformFrame3D>,
        previous_frames: &HashMap<Entity, TransformFrame3D>,
        inputs: &mut PhysicsInputs3D,
        path: &mut Vec<Entity>,
        states: &mut HashMap<Entity, EntityState>,
    ) {
        inputs.read(world, query, &mut self.orders);
        states.clear();
        states.reserve(inputs.len());
        for input in inputs.ordered() {
            let entity = input.entity;
            let frame = hierarchy_transform_with_previous(world, entity, frames, path, Some(previous_frames));
            if !frame.active { continue; }
            let body = input.body.filter(|body| body.enabled);
            let collider = input.collider.filter(|collider| collider.enabled);
            if body.is_none() && collider.is_none() { continue; }
            if body.is_some_and(|body| !body.gravity_scale.is_finite()) {
                self.warn_once(entity, Diagnostic::GravityScale, "InvalidGravityScale3D: using 1.0");
            }
            if !frame.valid_pose() {
                self.warn_once(entity, Diagnostic::Pose, "InvalidPhysicsPose3D");
                continue;
            }
            if !frame.valid_scale() {
                if collider.is_some() { self.warn_once(entity, Diagnostic::Scale, "DegenerateColliderScale3D"); }
                continue;
            }
            let collider = collider.and_then(|collider| {
                let mut collider = collider.sanitized();
                if let Some(surface) = input.material {
                    collider.friction = surface.dynamic_friction;
                    collider.restitution = surface.bounciness;
                }
                let Some(offset) = frame.collider_offset(collider) else {
                    self.warn_once(entity, Diagnostic::Shape, "InvalidColliderShape3D");
                    return None;
                };
                let shape = if let Some(changed) = input.geometry_changed {
                    ColliderShapeSpec3D::Cooked(self.cooked_shape(world, entity, changed, frame.signed_scale, body.map(|body| body.kind))?)
                } else {
                    let Some(shape) = collider.shape.scaled(frame.scale()) else {
                        self.warn_once(entity, Diagnostic::Shape, "InvalidColliderShape3D");
                        return None;
                    };
                    ColliderShapeSpec3D::Primitive(shape)
                };
                let layer = input.layer;
                if layer > 31 { self.warn_once(entity, Diagnostic::Layer, "InvalidPhysicsLayer3D: clamping runtime layer to 31"); }
                let static_friction = input.material.filter(|surface| !collider.is_sensor && surface.static_friction != collider.friction).map(|surface| surface.static_friction);
                let mask = collider.collision_mask & self.collision_layer_masks[usize::from(layer.min(31))];
                Some(ColliderSpec { shape, offset, groups: collision_groups(layer, mask), friction: collider.friction,
                    static_friction, restitution: collider.restitution, combine: input.combine, density: collider.density, is_sensor: collider.is_sensor })
            });
            states.insert(entity, EntityState { frame, body: body.map(RigidBody3D::sanitized), collider });
        }
    }

    fn mark_query_aabb_dirty(&mut self, handle: ColliderHandle) {
        self.queries_dirty = true;
        if self.queries_full_refresh {
            return;
        }
        if self.dirty_aabb_handles.len() >= self.collider_set.len().max(64) {
            self.queries_full_refresh = true;
            self.dirty_aabb_handles.clear();
            return;
        }
        self.dirty_aabb_handles.push(handle);
    }

    fn cleanup_removed_or_inactive_3d(
        &mut self,
        states: &HashMap<Entity, EntityState>,
        changed: &mut HashSet<Entity>,
        removed_colliders: &mut Vec<Entity>,
        removed_bodies: &mut Vec<Entity>,
    ) {
        removed_colliders.clear();
        removed_colliders.extend(self.entity_to_collider.keys().copied().filter(|entity| states.get(entity).and_then(|state| state.collider.as_ref()).is_none()));
        me_base::sort::sort_unstable_by_key(removed_colliders, |&entity| order_key(&self.orders, entity));
        for &entity in removed_colliders.iter() {
            let Some(binding) = self.entity_to_collider.remove(&entity) else { continue; };
            self.collider_to_entity.remove(&binding.handle);
            self.collider_set.remove(binding.handle, &mut self.island_manager, &mut self.rigid_body_set, &mut self.soft_body_set, true);
            self.removed_colliders = true;
            self.queries_dirty = true;
            self.queries_full_refresh = true;
            changed.insert(entity);
        }

        removed_bodies.clear();
        removed_bodies.extend(self.entity_to_body.iter().filter_map(|(&entity, binding)| {
            let next_body = states.get(&entity).and_then(|state| state.body);
            next_body.is_none_or(|body| body.kind != binding.config.kind).then_some(entity)
        }));
        me_base::sort::sort_unstable_by_key(removed_bodies, |&entity| order_key(&self.orders, entity));
        for &entity in removed_bodies.iter() {
            let detached_handle = if let Some(binding) = self.entity_to_collider.get_mut(&entity) {
                self.collider_set.set_parent(binding.handle, None, &mut self.rigid_body_set);
                binding.aabb_dirty = true;
                Some(binding.handle)
            } else {
                None
            };
            if let Some(handle) = detached_handle {
                self.mark_query_aabb_dirty(handle);
            }
            let Some(binding) = self.entity_to_body.remove(&entity) else { continue; };
            self.body_to_entity.remove(&binding.handle);
            self.script_forces.remove(&binding.handle);
            if let Some(state) = states.get(&entity) && let Some(config) = state.body {
                self.sync_body(entity, config, state.frame.pose());
                if let Some(new_handle) = self.body_handle(entity) {
                    self.rebind_body_joints_3d(binding.handle, new_handle);
                }
            }
            self.rigid_body_set.remove(binding.handle, &mut self.island_manager, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, true);
            changed.insert(entity);
        }
    }

    fn sync_body(&mut self, entity: Entity, config: RigidBody3D, pose: Pose) -> bool {
        if let Some(binding) = self.entity_to_body.get_mut(&entity) {
            if binding.config == config { return false; }
            let body = &mut self.rigid_body_set[binding.handle];
            configure_body(body, config, Some(binding.config));
            binding.config = config;
            return true;
        }
        let builder = match config.kind {
            BodyKind::Fixed => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::KinematicPosition => RigidBodyBuilder::kinematic_position_based(),
        };
        let mut body = builder.pose(pose).build();
        configure_body(&mut body, config, None);
        let handle = self.rigid_body_set.insert(body);
        self.entity_to_body.insert(entity, BodyBinding3D { handle, config, observed_pose: pose });
        self.body_to_entity.insert(handle, entity);
        true
    }

    fn sync_collider(&mut self, entity: Entity, spec: &ColliderSpec, frame: TransformFrame3D) -> bool {
        let parent = self.body_handle(entity);
        let relative = Pose::from_translation(spec.offset);
        if let Some(binding) = self.entity_to_collider.get_mut(&entity) {
            let handle = binding.handle;
            let previous = &binding.spec;
            let reparent = self.collider_set[handle].parent() != parent;
            if reparent { self.collider_set.set_parent(handle, parent, &mut self.rigid_body_set); }
            if previous == spec && !reparent { return false; }
            let shape_dirty = spec.shape != previous.shape;
            let offset_dirty = spec.offset != previous.offset;
            let collider = &mut self.collider_set[handle];
            if shape_dirty { collider.set_shape(spec.shape.rapier_shape()); }
            if spec.groups != previous.groups { collider.set_collision_groups(spec.groups); }
            if spec.is_sensor != previous.is_sensor {
                collider.set_sensor(spec.is_sensor);
                collider.set_active_collision_types(collision_types(spec.is_sensor));
                if parent.is_none_or(|parent| self.rigid_body_set[parent].is_fixed()) {
                    // Rapier needs GROUPS dirty to rediscover already overlapping fixed pairs.
                    refresh_pair_filters(collider);
                }
            }
            let surface_dirty = spec.friction != previous.friction || spec.static_friction != previous.static_friction || spec.restitution != previous.restitution || spec.combine != previous.combine;
            if surface_dirty {
                collider.set_friction(spec.friction);
                collider.set_restitution(spec.restitution);
                collider.set_friction_combine_rule(solver_combine(spec.combine.friction));
                collider.set_restitution_combine_rule(solver_combine(spec.combine.restitution));
                if spec.static_friction.is_some() != previous.static_friction.is_some() {
                    let mut hooks = collider.active_hooks();
                    hooks.set(ActiveHooks::MODIFY_SOLVER_CONTACTS, spec.static_friction.is_some());
                    collider.set_active_hooks(hooks);
                }
                // Material setters alone do not invalidate cached contact coefficients.
                refresh_pair_filters(collider);
            }
            if spec.density != previous.density { collider.set_density(spec.density); }
            if reparent || offset_dirty { collider.set_position_wrt_parent(relative); }
            binding.spec = spec.clone();
            let aabb_dirty = reparent || shape_dirty || offset_dirty;
            binding.aabb_dirty |= aabb_dirty;
            if aabb_dirty {
                self.mark_query_aabb_dirty(handle);
            }
            if surface_dirty { self.wake_surface_contacts(handle, parent); }
        } else {
            let pose = if parent.is_some() { relative } else { frame.with_offset(spec.offset) };
            let hooks = if spec.static_friction.is_some() { ActiveHooks::MODIFY_SOLVER_CONTACTS } else { ActiveHooks::empty() };
            let collider = ColliderBuilder::new(spec.shape.rapier_shape()).position(pose).sensor(spec.is_sensor).density(spec.density)
                .friction(spec.friction).friction_combine_rule(solver_combine(spec.combine.friction))
                .restitution(spec.restitution).restitution_combine_rule(solver_combine(spec.combine.restitution)).collision_groups(spec.groups)
                .active_collision_types(collision_types(spec.is_sensor)).active_events(ActiveEvents::COLLISION_EVENTS).active_hooks(hooks).build();
            let handle = match parent {
                Some(parent) => self.collider_set.insert_with_parent(collider, parent, &mut self.rigid_body_set),
                None => self.collider_set.insert(collider),
            };
            self.mark_query_aabb_dirty(handle);
            self.entity_to_collider.insert(entity, ColliderBinding3D { handle, spec: spec.clone(), aabb_dirty: true });
        }
        let handle = self.entity_to_collider[&entity].handle;
        self.collider_to_entity.insert(handle, ColliderOwner3D { entity, groups: spec.groups, is_sensor: spec.is_sensor, static_friction: spec.static_friction });
        true
    }

    fn wake_surface_contacts(&mut self, handle: ColliderHandle, parent: Option<RigidBodyHandle>) {
        let neighbors = self.narrow_phase.contact_pairs_with(handle).filter(|pair| pair.has_any_active_contact()).filter_map(|pair| {
            let other = if pair.collider1 == handle { pair.collider2 } else { pair.collider1 };
            self.collider_set.get(other)?.parent()
        });
        for body in parent.into_iter().chain(neighbors) {
            if self.rigid_body_set.get(body).is_some_and(|body| body.is_dynamic()) {
                self.island_manager.wake_up(&mut self.rigid_body_set, body, true);
            }
        }
    }

    fn synchronize(&mut self, world: &mut World, query: &mut PhysicsQuery3D, dt: Option<f32>, transitions: &mut Vec<Transition>) {
        self.apply_settings(*world.resource::<PhysicsSettings3D>());
        let layer_masks = world.get_resource::<PhysicsLayerMatrix>().map_or([u32::MAX; 32], |matrix| matrix.layers_3d);
        self.apply_collision_layer_masks(layer_masks);
        if self.try_sync_fast_3d(world, dt, transitions) {
            return;
        }
        let previous_frames = std::mem::take(&mut self.scratch.frames);
        let mut frames = std::mem::take(&mut self.scratch.previous_frames);
        let mut inputs = std::mem::take(&mut self.scratch.inputs);
        let mut path = std::mem::take(&mut self.scratch.path);
        let mut states = std::mem::take(&mut self.scratch.states);
        let mut changed = std::mem::take(&mut self.scratch.changed);
        let mut moved = std::mem::take(&mut self.scratch.moved);
        let mut wake = std::mem::take(&mut self.scratch.wake);
        let mut removed_colliders = std::mem::take(&mut self.scratch.removed_colliders);
        let mut removed_bodies = std::mem::take(&mut self.scratch.removed_bodies);
        frames.clear();
        changed.clear();
        moved.clear();
        wake.clear();
        self.read_states(world, query, &mut frames, &previous_frames, &mut inputs, &mut path, &mut states);
        let joints = self.cleanup_invalid_joints_3d(world, &mut frames);
        self.cleanup_removed_or_inactive_3d(&states, &mut changed, &mut removed_colliders, &mut removed_bodies);
        for entity in inputs.ordered().map(|input| input.entity) {
            let Some(state) = states.get(&entity) else { continue; };
            if let Some(config) = state.body && self.sync_body(entity, config, state.frame.pose()) { changed.insert(entity); }
            if let Some(spec) = &state.collider && self.sync_collider(entity, spec, state.frame) { changed.insert(entity); }
        }
        wake.extend(self.overlaps.neighbors_to_wake(&changed));
        if dt.is_some() {
            self.overlaps.close_invalid(world, &self.orders,
                |entity| self.entity_to_collider.get(&entity).and_then(|binding| self.collider_to_entity.get(&binding.handle)).copied(), transitions);
        }
        for entity in inputs.ordered().map(|input| input.entity) {
            if let Some(state) = states.get(&entity) && self.push_transform(entity, state.frame, dt) { moved.insert(entity); }
        }
        wake.extend(self.overlaps.neighbors_to_wake(&moved));
        wake.extend(changed.iter().copied());
        wake.extend(moved.iter().copied());
        me_base::sort::sort_unstable_by_key(&mut wake, |&entity| order_key(&self.orders, entity));
        wake.dedup();
        for &entity in &wake { self.wake_body(entity); }
        self.sync_joints_3d(joints, dt.is_some(), transitions);
        self.prune_characters(world);
        self.cooked_geometry.retain(|&entity, _| world.get::<ColliderGeometry3D>(entity).is_some());
        self.diagnostics.retain(|(entity, _)| world.get_entity(*entity).is_ok());
        self.scratch.frames = frames;
        self.scratch.previous_frames = previous_frames;
        self.scratch.inputs = inputs;
        self.scratch.path = path;
        self.scratch.states = states;
        self.scratch.changed = changed;
        self.scratch.moved = moved;
        self.scratch.wake = wake;
        self.scratch.removed_colliders = removed_colliders;
        self.scratch.removed_bodies = removed_bodies;
        self.record_sync_cache_3d(world);
    }

    fn push_transform(&mut self, entity: Entity, frame: TransformFrame3D, dt: Option<f32>) -> bool {
        let pose = frame.pose();
        if let Some(binding) = self.entity_to_body.get_mut(&entity) {
            let externally_moved = pose_changed(binding.observed_pose, pose);
            let mut dirty_handle = None;
            if let Some(dt) = dt && binding.config.kind == BodyKind::KinematicPosition {
                let body = &self.rigid_body_set[binding.handle];
                let target = if externally_moved { pose } else { kinematic_target(*body.position(), binding.config, dt) };
                // Authoring noise is filtered when detecting external edits. A velocity-derived
                // target must accumulate even when a single fixed step is below that threshold.
                if target.translation.is_finite() && target.rotation.is_finite() && *body.next_position() != target {
                    self.rigid_body_set[binding.handle].set_next_kinematic_position(target);
                }
            } else if externally_moved {
                self.rigid_body_set[binding.handle].set_position(pose, true);
                if let Some(collider) = self.entity_to_collider.get_mut(&entity) {
                    collider.aabb_dirty = true;
                    dirty_handle = Some(collider.handle);
                }
            }
            binding.observed_pose = pose;
            if let Some(handle) = dirty_handle {
                self.mark_query_aabb_dirty(handle);
            }
            return externally_moved;
        }
        let dirty_handle = if let Some(binding) = self.entity_to_collider.get_mut(&entity) {
            let pose = frame.with_offset(binding.spec.offset);
            if pose_changed(*self.collider_set[binding.handle].position(), pose) {
                self.collider_set[binding.handle].set_position(pose);
                binding.aabb_dirty = true;
                Some(binding.handle)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(handle) = dirty_handle {
            self.mark_query_aabb_dirty(handle);
            return true;
        }
        false
    }

    /// Update an independent query world from the author scene, without stepping bodies or publishing events.
    pub fn sync_query_scene(&mut self, world: &mut World) -> bool {
        if self.sync_cache.epoch.world_id.is_some()
            && self.sync_cache.epoch.world_id != Some(world.id())
        {
            self.sync_cache.query = None;
            self.sync_cache.invalidate();
        }
        let mut query = self
            .sync_cache
            .query
            .take()
            .unwrap_or_else(|| world.query_filtered::<_, PhysicsEntities>());
        self.synchronize(world, &mut query, None, &mut Vec::new());
        self.sync_cache.query = Some(query);
        self.refresh_queries();
        !self.scratch.changed.is_empty() || !self.scratch.moved.is_empty()
    }

    fn refresh_queries(&mut self) {
        if !self.queries_dirty && self.dirty_aabb_handles.is_empty() {
            return;
        }
        let mut handles = std::mem::take(&mut self.scratch.refresh_handles);
        handles.clear();
        if !self.queries_full_refresh && self.dirty_aabb_handles.len().saturating_mul(2) <= self.collider_to_entity.len() {
            handles.extend(self.dirty_aabb_handles.iter().copied());
        } else {
            handles.extend(self.collider_to_entity.keys().copied());
        }
        self.dirty_aabb_handles.clear();
        me_base::sort::sort_unstable_by_key(&mut handles, |handle| handle.into_raw_parts());
        handles.dedup();
        for &handle in &handles {
            let Some(owner) = self.collider_to_entity.get(&handle).copied() else { continue; };
            let Some(collider) = self.collider_set.get(handle) else { continue; };
            let mut pose_dirty = false;
            if let (Some(parent), Some(relative)) = (collider.parent(), collider.position_wrt_parent()) {
                let pose = *self.rigid_body_set[parent].position() * *relative;
                if pose_changed(*collider.position(), pose) {
                    self.collider_set[handle].set_position(pose);
                    pose_dirty = true;
                }
            }
            let entity = owner.entity;
            let dirty = pose_dirty || self.entity_to_collider.get(&entity).is_none_or(|binding| binding.aabb_dirty);
            if dirty {
                let aabb = self.collider_set[handle].compute_aabb();
                if aabb.mins.is_finite() && aabb.maxs.is_finite() {
                    self.broad_phase.set_aabb(&self.integration_parameters, handle, aabb);
                }
                if let Some(binding) = self.entity_to_collider.get_mut(&entity) {
                    binding.aabb_dirty = false;
                }
            }
        }
        self.scratch.refresh_handles = handles;
        self.queries_dirty = false;
        self.queries_full_refresh = false;
    }

    fn step_rapier_3d(&mut self, dt: f32, collector: &EventCollector3D) {
        if self.rigid_body_set.is_empty() && self.collider_set.is_empty() && !self.removed_colliders {
            self.dirty_aabb_handles.clear();
            self.queries_dirty = false;
            self.queries_full_refresh = false;
            return;
        }
        self.integration_parameters.dt = dt;
        let script_forces = self.begin_script_forces(dt);
        let hooks = FrictionHooks3D(&self.collider_to_entity);
        self.physics_pipeline.step(self.gravity, &self.integration_parameters, &mut self.island_manager, &mut self.broad_phase,
            &mut self.narrow_phase, &mut self.rigid_body_set, &mut self.collider_set, &mut self.impulse_joint_set,
            &mut self.multibody_joint_set, &mut self.soft_body_set, &mut self.ccd_solver, &hooks, collector);
        self.end_script_forces(script_forces);
        self.removed_colliders = false;
        self.dirty_aabb_handles.clear();
        self.queries_dirty = false;
        self.queries_full_refresh = false;
    }

    fn writeback(&mut self, world: &mut World) {
        let mut hierarchy = std::mem::take(&mut self.scratch.writeback_hierarchy);
        let mut bodies = std::mem::take(&mut self.scratch.writeback_bodies);
        let frames = &self.scratch.frames;
        let path = &mut self.scratch.path;
        hierarchy.clear();
        bodies.clear();
        bodies.extend(self.entity_to_body.iter().filter_map(|(&entity, binding)| {
            let body = self.rigid_body_set.get(binding.handle)?;
            (!body.is_fixed() && !body.is_sleeping()).then(|| {
                // Rapier changes poses without changing the ECS hierarchy.
                (frames.get(&entity).map_or(0, |f| f.depth), order_key(&self.orders, entity), entity, *body.position())
            })
        }));
        me_base::sort::sort_unstable_by_key(&mut bodies, |&(depth, order, ..)| (depth, order));
        for &(_, _, entity, pose) in &bodies {
            let Some(local) = world.get::<LocalTransform>(entity).copied() else { continue; };
            let frame = hierarchy_transform_with_path(world, entity, &mut hierarchy, path);
            let parent = world.get::<ParentEntity>(entity).map_or_else(TransformFrame3D::default, |link| hierarchy_transform_with_path(world, link.0, &mut hierarchy, path));
            let mut observed = frame.pose();
            if let Some(local) = local_from_pose(local, pose, frame, parent)
                && let Some(mut slot) = world.get_mut::<LocalTransform>(entity)
            {
                *slot = local;
                hierarchy.remove(&entity);
                observed = hierarchy_transform_with_path(world, entity, &mut hierarchy, path).pose();
            }
            if let Some(binding) = self.entity_to_body.get_mut(&entity) {
                binding.observed_pose = observed;
            }
        }
        self.scratch.writeback_hierarchy = hierarchy;
        self.scratch.writeback_bodies = bodies;
    }
}

fn configure_body(body: &mut RigidBody, config: RigidBody3D, previous: Option<RigidBody3D>) {
    body.set_gravity_scale(config.gravity_scale, true);
    body.set_linear_damping(config.linear_damping);
    body.set_angular_damping(config.angular_damping);
    let mut locks = LockedAxes::empty();
    for (axis, locked) in [LockedAxes::ROTATION_LOCKED_X, LockedAxes::ROTATION_LOCKED_Y, LockedAxes::ROTATION_LOCKED_Z].into_iter().zip(config.lock_rotation) {
        if locked { locks.insert(axis); }
    }
    body.set_locked_axes(locks, true);
    body.enable_ccd(config.kind == BodyKind::Dynamic && config.ccd_enabled);
    if previous.is_none_or(|previous| config.can_sleep != previous.can_sleep) {
        *body.activation_mut() = if config.can_sleep { RigidBodyActivation::default() } else { RigidBodyActivation::cannot_sleep() };
    }
    if config.kind == BodyKind::Dynamic {
        if previous.is_none_or(|previous| config.linear_velocity != previous.linear_velocity) { body.set_linvel(Vec3::from_array(config.linear_velocity), true); }
        if previous.is_none_or(|previous| config.angular_velocity != previous.angular_velocity) { body.set_angvel(Vec3::from_array(config.angular_velocity), true); }
    }
    body.wake_up(true);
}

fn kinematic_target(pose: Pose, config: RigidBody3D, dt: f32) -> Pose {
    let linear = Vec3::from_array(config.linear_velocity);
    let translation = if linear.is_finite() { pose.translation + linear * dt } else { pose.translation };
    let angular = Vec3::from_array(std::array::from_fn(|i| if config.lock_rotation[i] { 0.0 } else { config.angular_velocity[i] }));
    let delta = if angular.is_finite() { Quat::from_scaled_axis(angular * dt) } else { Quat::IDENTITY };
    let raw = delta * pose.rotation;
    let len_sq = raw.length_squared();
    let rotation = if len_sq.is_finite() && len_sq > 1e-12 {
        let q = raw.normalize();
        if q.is_finite() { q } else { Quat::IDENTITY }
    } else {
        Quat::IDENTITY
    };
    Pose::from_parts(translation, rotation)
}

/// Store authoring settings and immediately apply their sanitized gravity.
pub fn set_physics_settings_3d(world: &mut World, settings: PhysicsSettings3D) {
    world.insert_resource(settings);
    if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld3D>() { physics.apply_settings(settings); }
}

/// Clear the simulation and event stream while applying the supplied scene settings.
/// The host owns the shared fixed-step clock and can synchronize the restored scene afterward.
pub fn reset_physics_3d(world: &mut World, settings: PhysicsSettings3D) {
    crate::vehicle3d_solver::clear_vehicle_wheel_visual_cache(world);
    world.insert_resource(PhysicsWorld3D::default());
    world.insert_resource(PhysicsEvents3D::default());
    set_physics_settings_3d(world, settings);
}

/// Register or refresh bodies, colliders and joints at F0 without stepping or publishing events.
pub fn sync_bodies_and_colliders_3d(world: &mut World) {
    world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld3D>| { physics.sync_query_scene(world); });
}

pub(crate) fn step_physics_3d_system(world: &mut World, query: &mut PhysicsQuery3D) {
    let dt = world.resource::<Time>().fixed_dt.max(1e-4);
    world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld3D>| {
        let mut transitions = std::mem::take(&mut physics.scratch.transitions);
        transitions.clear();
        physics.synchronize(world, query, Some(dt), &mut transitions);
        physics.step_characters(dt);
        physics.step_vehicles_3d(world, dt);
        let collector = EventCollector3D::default();
        physics.step_rapier_3d(dt, &collector);
        physics.update_joint_reactions_3d(dt, &mut transitions);
        physics.collect_events(collector, &mut transitions);
        world.resource_mut::<PhysicsEvents3D>().append_step(&mut transitions, &physics.orders);
        transitions.clear();
        physics.scratch.transitions = transitions;
        physics.writeback(world);
        crate::vehicle3d_solver::sync_vehicle_visual_wheels(world);
        physics.orders.retain(|entity, _| world.get_entity(*entity).is_ok());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_kind_change_clears_stale_script_force_handle() {
        let mut world = World::new();
        world.insert_resource(PhysicsWorld3D::default());
        world.insert_resource(PhysicsSettings3D::default());
        let entity = world
            .spawn((
                LocalTransform::IDENTITY,
                RigidBody3D {
                    kind: BodyKind::Dynamic,
                    ..Default::default()
                },
            ))
            .id();

        sync_bodies_and_colliders_3d(&mut world);
        let old_handle = world.resource::<PhysicsWorld3D>().body_handle(entity).unwrap();
        assert!(world.resource_mut::<PhysicsWorld3D>().apply_force(entity, Vec3::new(0.0, 10.0, 0.0)));
        assert!(world.resource::<PhysicsWorld3D>().script_forces.contains_key(&old_handle));

        world.get_mut::<RigidBody3D>(entity).unwrap().kind = BodyKind::KinematicPosition;
        sync_bodies_and_colliders_3d(&mut world);

        let physics = world.resource::<PhysicsWorld3D>();
        assert!(!physics.script_forces.contains_key(&old_handle));
        assert!(physics.script_forces.is_empty());
        let new_handle = physics.body_handle(entity).unwrap();
        assert_ne!(new_handle, old_handle);
    }

    #[test]
    fn kinematic_target_guards_degenerate_rotation_and_non_finite_velocity() {
        let zero_rot = Pose::from_parts(Vec3::ZERO, Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
        let target = kinematic_target(zero_rot, RigidBody3D::default(), 1.0 / 60.0);
        assert!(target.rotation.is_finite());
        assert_eq!(target.rotation, Quat::IDENTITY);

        let pos = Vec3::new(1.0, 2.0, 3.0);
        let config = RigidBody3D {
            linear_velocity: [f32::NAN, 1.0, 0.0],
            angular_velocity: [f32::INFINITY, 0.0, 0.0],
            ..Default::default()
        };
        let target2 = kinematic_target(Pose::from_parts(pos, Quat::IDENTITY), config, 1.0 / 60.0);
        assert!(target2.translation.is_finite());
        assert_eq!(target2.translation, pos);
        assert!(target2.rotation.is_finite());
        assert_eq!(target2.rotation, Quat::IDENTITY);
    }

    #[test]
    fn incremental_sync_3d_handles_1000_static_20_dynamic_same_tick_despawn_and_parent_move() {
        let mut app = me_app::App::new();
        app.add_plugin(crate::PhysicsPlugin);
        let mut statics = Vec::with_capacity(1000);
        for i in 0..1000 {
            statics.push(app.world.spawn((
                LocalTransform::from_translation(Vec3::new((i as f32) * 3.0, -10.0, 0.0)),
                Collider3D::default(),
            )).id());
        }
        let mut dynamics = Vec::with_capacity(20);
        for i in 0..20 {
            dynamics.push(app.world.spawn((
                LocalTransform::from_translation(Vec3::new((i as f32) * 3.0, 5.0, 0.0)),
                RigidBody3D::default(),
                Collider3D::default(),
            )).id());
        }
        let parent = app.world.spawn(LocalTransform::from_translation(Vec3::new(0.0, 50.0, 0.0))).id();
        let child = app.world.spawn((
            ParentEntity(parent),
            LocalTransform::IDENTITY,
            Collider3D::default(),
        )).id();

        app.tick_fixed_once();
        let y_after_1 = app.world.get::<LocalTransform>(dynamics[0]).unwrap().translation[1];
        for _ in 0..5 {
            app.tick_fixed_once();
        }
        let y_after_6 = app.world.get::<LocalTransform>(dynamics[0]).unwrap().translation[1];
        assert!(y_after_6 < y_after_1, "dynamic body must keep falling under fast sync");
        assert_eq!(app.world.resource::<PhysicsWorld3D>().collider_count(), 1021);

        // Same-tick consecutive direct mutations via `sync_bodies_and_colliders_3d`.
        let moved_static = statics[500];
        app.world.get_mut::<LocalTransform>(moved_static).unwrap().translation = [1234.0, 123.0, 0.0];
        sync_bodies_and_colliders_3d(&mut app.world);
        let hit1 = app.world.resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(1234.0, 130.0, 0.0), Vec3::NEG_Y, 10.0);
        assert_eq!(hit1.and_then(|h| h.entity), Some(moved_static));

        app.world.get_mut::<LocalTransform>(moved_static).unwrap().translation = [1334.0, 123.0, 0.0];
        sync_bodies_and_colliders_3d(&mut app.world);
        assert!(app.world.resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(1234.0, 130.0, 0.0), Vec3::NEG_Y, 10.0).is_none());
        let hit2 = app.world.resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(1334.0, 130.0, 0.0), Vec3::NEG_Y, 10.0);
        assert_eq!(hit2.and_then(|h| h.entity), Some(moved_static));

        // Non-physics parent move must propagate to child collider.
        app.world.get_mut::<LocalTransform>(parent).unwrap().translation = [-50.0, 80.0, 0.0];
        app.tick_fixed_once();
        let child_hit = app.world.resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(-50.0, 85.0, 0.0), Vec3::NEG_Y, 10.0);
        assert_eq!(child_hit.and_then(|h| h.entity), Some(child));

        // Despawn must remove collider cleanly.
        app.world.despawn(statics[10]);
        app.tick_fixed_once();
        assert_eq!(app.world.resource::<PhysicsWorld3D>().collider_count(), 1020);
    }
}
