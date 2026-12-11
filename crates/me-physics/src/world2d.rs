use crate::{
    BodyKind, ComputedTileColliderChunks2D, PhysicsEvents2D, PhysicsSettings2D, SceneLayer, TilemapCollider2D,
    colliders2d::{ColliderBinding, ColliderSlot, collider_specs},
    composite2d_geometry::CompositeGeometry2D,
    events2d::{Overlaps, order_key},
    one_way2d::OneWayState,
    transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform, local_from_pose, pose_changed},
};
pub use crate::components2d::{Collider2D, ColliderShape2D, RigidBody2D};
use me_base::{Mat4, Vec2};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, Or, ParentEntity, Resource, With, World, bevy_ecs};
use rapier2d::glamx::glam::DVec2;
use rapier2d::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

mod area_force;
mod buoyancy_effector;
mod collider_distance2d;
mod constant_force;
mod composite;
mod contacts;
#[cfg(test)]
mod composite_tests;
mod display;
pub(crate) mod edge;
pub(crate) mod ignore_collision;
mod joints;
mod one_way;
pub(crate) mod polygon;
#[cfg(test)]
mod point_velocity_tests;
mod report;
mod relative_joint;
mod step;
mod surface_effector;
use joints::JointState;
use composite::CompositeState;
pub use composite::{CompositeIssue2D, CompositeMemberStatus2D, CompositeSnapshot2D};
pub use buoyancy_effector::{BuoyancyBodySample2D, BuoyancyImmersionSample2D, BuoyancyStepReport2D};
pub use collider_distance2d::{ColliderDistance2D, ColliderDistanceRef2D};
#[doc(hidden)]
pub use collider_distance2d::replay as collider_distance_replay;
pub use contacts::{ContactPoint2D, ContactQuery2D};
use display::{BodyDisplayHistory, with_solver_config};
pub use display::{BodyDisplayPose2D, BodyDisplaySample2D, PhysicsStepEvents2D, refresh_display_bindings};
pub use edge::{EdgeColliderDiagnostic2D, EdgeColliderIssue2D};
pub use ignore_collision::ColliderRef2D;
pub(crate) use display::remove_display_binding;
use polygon::{CachedPolygon, PolygonGeometry};
pub use polygon::{PolygonColliderDiagnostic2D, PolygonColliderIssue2D};
pub use report::{BodyMassProperties2D, PhysicsBodySample2D, PhysicsContactSample2D, PhysicsRayProbe2D, PhysicsStepSample2D, sample_physics_2d};
pub use relative_joint::{RelativeJointBindingIssue2D, RelativeJointBodySample2D, RelativeJointDiagnostic2D, RelativeJointReport2D, RelativeJointStatus2D};
pub(crate) use step::step_physics_2d_system;
pub use step::{ParticleQuerySnapshot2D, reset_physics_2d, set_physics_settings_2d, sync_bodies_and_colliders_2d};

struct BodyBinding {
    handle: RigidBodyHandle,
    config: RigidBody2D,
    observed_pose: Pose,
    frozen: Option<FrozenBody>,
    display: BodyDisplayHistory,
    point_velocity: Option<BodyPointVelocity2D>,
}

struct BodyPointVelocity2D {
    pose: Pose,
    local_center: Vec2,
    linear: Vec2,
    angular: f32,
}

#[derive(Clone, Copy)]
struct FrozenBody {
    linear: Vec2,
    angular: f32,
    axes: LockedAxes,
}

#[derive(Clone, Copy)]
pub(crate) struct ColliderOwner {
    pub entity: Entity,
    pub group: u32,
    pub is_sensor: bool,
    pub slot: ColliderSlot,
    pub particle_enabled: bool,
    pub sensor_generation: u64,
}

struct ColliderReplacement {
    handle: ColliderHandle,
    owner: ColliderOwner,
    slot: ColliderSlot,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Diagnostic {
    InvalidGravityScale,
    InvalidColliderShape,
    DegenerateColliderScale,
    InvalidPose,
    InvalidOneWayNormal,
    OneWayOnSensor,
    ConstantForceLinearOverflow,
    ConstantForceAngularOverflow,
}

type PhysicsEntities = Or<(With<RigidBody2D>, With<Collider2D>, With<TilemapCollider2D>)>;

#[derive(Resource)]
pub struct PhysicsWorld2D {
    pub gravity: Vec2,
    integration_parameters: IntegrationParameters,
    physics_pipeline: PhysicsPipeline,
    island_manager: IslandManager,
    pub(crate) broad_phase: DefaultBroadPhase,
    pub(crate) narrow_phase: NarrowPhase,
    pub(crate) rigid_body_set: RigidBodySet,
    pub(crate) collider_set: ColliderSet,
    impulse_joint_set: ImpulseJointSet,
    joints: JointState,
    relative_joints: relative_joint::RelativeJointState,
    multibody_joint_set: MultibodyJointSet,
    soft_body_set: SoftBodySet,
    ccd_solver: CCDSolver,
    entity_to_body: HashMap<Entity, BodyBinding>,
    body_mass_properties: HashMap<Entity, BodyMassProperties2D>,
    body_to_entity: HashMap<RigidBodyHandle, Entity>,
    entity_to_colliders: HashMap<Entity, BTreeMap<ColliderSlot, ColliderBinding>>,
    distance_session: Option<std::num::NonZeroU64>,
    pub(crate) collider_to_entity: HashMap<ColliderHandle, ColliderOwner>,
    pub(crate) polygon_colliders: HashMap<ColliderHandle, Arc<PolygonGeometry>>,
    pub(crate) edge_colliders: HashMap<ColliderHandle, Arc<edge::EdgeGeometry>>,
    pub(crate) composite_colliders: HashMap<ColliderHandle, CompositeGeometry2D>,
    polygon_cache: HashMap<Entity, CachedPolygon>,
    polygon_diagnostic_counts: HashMap<Entity, u64>,
    edge_cache: HashMap<Entity, edge::CachedEdge>,
    edge_diagnostic_counts: HashMap<Entity, u64>,
    composites: CompositeState,
    pub(crate) orders: HashMap<Entity, u32>,
    overlaps: Overlaps,
    ignored_collisions: ignore_collision::IgnoredCollisions,
    fixed_steps: u64,
    contacts: contacts::ContactSnapshot,
    display_revision: u64,
    step_event_capture: Option<Vec<PhysicsStepEvents2D>>,
    area_force_contributions: HashMap<Entity, u32>,
    buoyancy_capture_enabled: bool,
    buoyancy_reports: Vec<BuoyancyStepReport2D>,
    replaced_colliders: Vec<ColliderReplacement>,
    changed_sensors: HashSet<ColliderHandle>,
    one_way: OneWayState,
    surface_effectors: surface_effector::SurfaceEffectors,
    diagnostics: HashSet<(Entity, Diagnostic)>,
    warned_gravity: bool,
}

impl Default for PhysicsWorld2D {
    fn default() -> Self {
        Self {
            gravity: PhysicsSettings2D::default().effective_gravity(),
            integration_parameters: IntegrationParameters::default(),
            physics_pipeline: PhysicsPipeline::new(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            joints: JointState::default(),
            relative_joints: relative_joint::RelativeJointState::default(),
            multibody_joint_set: MultibodyJointSet::new(),
            soft_body_set: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
            entity_to_body: HashMap::new(),
            body_mass_properties: HashMap::new(),
            body_to_entity: HashMap::new(),
            entity_to_colliders: HashMap::new(),
            distance_session: None,
            collider_to_entity: HashMap::new(),
            polygon_colliders: HashMap::new(),
            edge_colliders: HashMap::new(),
            composite_colliders: HashMap::new(),
            polygon_cache: HashMap::new(),
            polygon_diagnostic_counts: HashMap::new(),
            edge_cache: HashMap::new(),
            edge_diagnostic_counts: HashMap::new(),
            composites: CompositeState::default(),
            orders: HashMap::new(),
            overlaps: Overlaps::default(),
            ignored_collisions: ignore_collision::IgnoredCollisions::default(),
            fixed_steps: 0,
            contacts: contacts::ContactSnapshot::default(),
            display_revision: 0,
            step_event_capture: None,
            area_force_contributions: HashMap::new(),
            buoyancy_capture_enabled: false,
            buoyancy_reports: Vec::new(),
            replaced_colliders: Vec::new(),
            changed_sensors: HashSet::new(),
            one_way: OneWayState::default(),
            surface_effectors: surface_effector::SurfaceEffectors::default(),
            diagnostics: HashSet::new(),
            warned_gravity: false,
        }
    }
}

impl PhysicsWorld2D {
    pub fn rigid_body_count(&self) -> usize { self.rigid_body_set.len() }
    pub fn collider_count(&self) -> usize { self.collider_set.len() }

    pub fn body_handle(&self, entity: Entity) -> Option<RigidBodyHandle> {
        self.entity_to_body.get(&entity).map(|binding| binding.handle)
    }

    pub fn body_velocity(&self, entity: Entity) -> Option<Vec2> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        body.is_dynamic().then(|| body.linvel())
    }

    /// Read world-space point velocity from the last completed physics publication.
    /// Local points are relative to the body's unscaled physics origin.
    pub fn body_point_velocity(&self, entity: Entity, point: Vec2, local: bool) -> Option<Vec2> {
        if !point.is_finite() { return None; }
        let sample = self.entity_to_body.get(&entity)?.point_velocity.as_ref()?;
        if sample.angular == 0.0 { return sample.linear.is_finite().then_some(sample.linear); }
        let axis = (sample.pose.rotation * Vec2::X).as_dvec2();
        let rotate = |point: DVec2| axis * point.x + axis.perp() * point.y;
        let point = point.as_dvec2();
        let center = sample.local_center.as_dvec2();
        let radius = if local {
            rotate(point - center)
        } else {
            (point - sample.pose.translation.as_dvec2()) - rotate(center)
        };
        let velocity = (sample.linear.as_dvec2() + radius.perp() * f64::from(sample.angular)).as_vec2();
        velocity.is_finite().then_some(velocity)
    }

    fn publish_point_velocities(&mut self) {
        for binding in self.entity_to_body.values_mut() {
            let body = &self.rigid_body_set[binding.handle];
            let moving = !body.is_fixed() && (!body.is_dynamic() || (!body.is_sleeping() && binding.frozen.is_none()));
            binding.point_velocity = Some(BodyPointVelocity2D {
                pose: *body.position(),
                local_center: body.local_center_of_mass(),
                linear: if moving { body.linvel() } else { Vec2::ZERO },
                angular: if moving && !(body.is_dynamic() && binding.config.lock_rotation) { body.angvel() } else { 0.0 },
            });
        }
    }

    /// Read the Rapier sleep state of a registered dynamic body.
    pub fn body_is_sleeping(&self, entity: Entity) -> Option<bool> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        body.is_dynamic().then(|| body.is_sleeping())
    }

    /// Whether an explicitly frozen dynamic body still has a live binding.
    pub fn body_is_frozen(&self, entity: Entity) -> bool {
        self.entity_to_body.get(&entity).is_some_and(|binding| binding.frozen.is_some())
    }

    /// The current rigid-body pose without display interpolation.
    pub fn relative_joint_body_pose(&self, entity: Entity) -> Option<crate::RelativeJointPose2D> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        Some(crate::RelativeJointPose2D { position: body.translation(), angle_rad: body.rotation().angle() })
    }

    /// Set a live body's extra Rapier solver iterations for the current binding.
    pub fn set_body_additional_solver_iterations(&mut self, entity: Entity, iterations: u16) -> bool {
        let Some(handle) = self.body_handle(entity) else { return false; };
        let Some(body) = self.rigid_body_set.get_mut(handle) else { return false; };
        body.set_additional_solver_iterations(usize::from(iterations));
        true
    }

    /// Whether this pair currently contributes an active solid collision event.
    pub fn has_active_collision_pair(&self, a: Entity, b: Entity) -> bool {
        self.overlaps.has_solid_pair(a, b)
    }

    pub fn set_body_velocity(&mut self, entity: Entity, velocity: Vec2) {
        if !velocity.is_finite() { return; }
        let Some(binding) = self.entity_to_body.get(&entity).filter(|binding| binding.frozen.is_none()) else { return; };
        let body = &mut self.rigid_body_set[binding.handle];
        if body.is_dynamic() && body.linvel() != velocity { body.set_linvel(velocity, true); }
    }

    /// Freeze a live dynamic body in place, retaining its exact pre-freeze velocity.
    pub fn set_body_frozen(&mut self, entity: Entity, frozen: bool) {
        let Some(binding) = self.entity_to_body.get_mut(&entity) else { return; };
        let body = &mut self.rigid_body_set[binding.handle];
        if !body.is_dynamic() || frozen == binding.frozen.is_some() { return; }
        if frozen {
            binding.frozen = Some(FrozenBody { linear: body.linvel(), angular: body.angvel(), axes: body.locked_axes() });
            freeze_body(body);
        } else if let Some(saved) = binding.frozen.take() {
            body.set_locked_axes(saved.axes, true);
            body.lock_rotations(binding.config.lock_rotation, true);
            body.set_gravity_scale(binding.config.gravity_scale, true);
            body.set_linvel(saved.linear, true);
            if !binding.config.lock_rotation { body.set_angvel(saved.angular, true); }
        }
    }

    pub fn body_entity(&self, handle: RigidBodyHandle) -> Option<Entity> {
        self.body_to_entity.get(&handle).copied()
    }

    pub fn collider_entity(&self, handle: ColliderHandle) -> Option<Entity> {
        self.collider_to_entity.get(&handle).map(|owner| owner.entity)
    }

    /// Check the Rapier slot independently of the entity reverse index.
    pub fn collider_handle_is_live(&self, handle: ColliderHandle) -> bool { self.collider_set.get(handle).is_some() }

    pub fn polygon_collider_diagnostic(&self, entity: Entity) -> Option<PolygonColliderDiagnostic2D> {
        let issue = *self.polygon_cache.get(&entity)?.result.as_ref().err()?;
        Some(PolygonColliderDiagnostic2D { issue, occurrences: self.polygon_diagnostic_counts[&entity] })
    }

    pub fn collider_handles(&self, entity: Entity) -> impl Iterator<Item = ColliderHandle> + '_ {
        self.entity_to_colliders.get(&entity).into_iter().flat_map(|bindings| bindings.values().map(|binding| binding.handle))
            .chain(self.composite_snapshot(entity).into_iter().flat_map(|snapshot| snapshot.handles.iter().copied()))
    }

    pub fn chunk_collider_handle(&self, entity: Entity, coord: [i32; 2]) -> Option<ColliderHandle> {
        self.entity_to_colliders.get(&entity)?.get(&ColliderSlot::Chunk(coord)).map(|binding| binding.handle)
    }

    fn apply_settings(&mut self, settings: PhysicsSettings2D) {
        if !self.warned_gravity && settings.gravity.into_iter().any(|value| !value.is_finite()) {
            tracing::warn!("InvalidGravity2D: using default gravity for non-finite axes");
            self.warned_gravity = true;
        }
        let gravity = settings.effective_gravity();
        if self.gravity != gravity {
            self.gravity = gravity;
            for (_, body) in self.rigid_body_set.iter_mut() {
                if !body.is_fixed() {
                    body.wake_up(true);
                }
            }
        }
    }

    fn warn_once(&mut self, entity: Entity, code: Diagnostic, message: &'static str) {
        if self.diagnostics.insert((entity, code)) {
            tracing::warn!(?entity, "{message}");
        }
    }

    fn cleanup(&mut self, world: &World, active: &HashSet<Entity>, events: &mut PhysicsEvents2D) {
        let mut removed: Vec<_> = self.orders.keys().copied().filter(|entity| !active.contains(entity)).collect();
        removed.sort_by_key(|entity| order_key(&self.orders, *entity));
        for entity in removed {
            self.ignored_collisions.revoke(entity);
            self.remove_body_and_colliders(world, entity, events);
            if world.get::<Collider2D>(entity).is_none() { self.edge_cache.remove(&entity); }
            if world.get_entity(entity).is_err() {
                self.diagnostics.retain(|(owner, _)| *owner != entity);
                self.polygon_cache.remove(&entity);
                self.polygon_diagnostic_counts.remove(&entity);
                self.edge_diagnostic_counts.remove(&entity);
            }
        }
    }

    fn remove_body_and_colliders(&mut self, world: &World, entity: Entity, events: &mut PhysicsEvents2D) {
        if let Some(bindings) = self.entity_to_colliders.remove(&entity) {
            for binding in bindings.into_values() {
                self.remove_collider(world, binding.handle, None, events);
            }
        }
        if let Some(binding) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&binding.handle);
            self.rigid_body_set.remove(binding.handle, &mut self.island_manager, &mut self.collider_set, &mut self.impulse_joint_set,
                &mut self.multibody_joint_set, &mut self.soft_body_set, true);
        }
    }

    fn remove_collider(&mut self, world: &World, handle: ColliderHandle, replacement: Option<ColliderSlot>, events: &mut PhysicsEvents2D) {
        let owner = self.collider_to_entity.remove(&handle).unwrap();
        self.polygon_colliders.remove(&handle);
        self.edge_colliders.remove(&handle);
        self.changed_sensors.remove(&handle);
        self.one_way.colliders.remove(&handle);
        self.one_way.dirty_colliders.remove(&handle);
        self.surface_effectors.remove(handle);
        let composite = self.composite_colliders.remove(&handle).is_some();
        let touches_composite = self.overlaps.has_neighbor(handle, |other| self.composite_colliders.contains_key(&other) || self.composites.retired.contains(&other));
        let consumed = owner.slot == ColliderSlot::Single && self.composites.consumes(owner.entity);
        if (composite || touches_composite || consumed) && self.overlaps.has_collider(handle) {
            self.composites.retired.insert(handle);
        } else if let Some(slot) = replacement.filter(|_| self.overlaps.has_collider(handle)) {
            // The solver can report contact on the replacement in this substep.
            self.replaced_colliders.push(ColliderReplacement { handle, owner, slot });
        } else {
            self.overlaps.remove_collider(handle, world, &self.orders, events);
        }
        self.collider_set.remove(handle, &mut self.island_manager, &mut self.rigid_body_set, &mut self.soft_body_set, true);
    }

    fn sync_body(&mut self, world: &World, entity: Entity, config: Option<RigidBody2D>, frame: TransformFrame, events: &mut PhysicsEvents2D) -> Option<RigidBodyHandle> {
        let config = config.filter(|config| config.enabled);
        if let Some(binding) = self.entity_to_body.get(&entity) {
            if let Some(config) = config.filter(|config| config.kind == binding.config.kind) {
                let config = with_solver_config(config, config.sanitized());
                let binding = self.entity_to_body.get_mut(&entity).unwrap();
                binding.track_display_config(config);
                if config != binding.config {
                    update_body(&mut self.rigid_body_set[binding.handle], config, binding.config);
                    if binding.frozen.is_some() { freeze_body(&mut self.rigid_body_set[binding.handle]); }
                    binding.config = config;
                }
                return Some(binding.handle);
            }
            self.remove_body_and_colliders(world, entity, events);
        }
        let config = config?;
        let config = with_solver_config(config, config.sanitized());
        let builder = match config.kind {
            BodyKind::Fixed => RigidBodyBuilder::fixed(),
            BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
            BodyKind::KinematicPosition => RigidBodyBuilder::kinematic_position_based(),
        };
        let mut body = builder.pose(frame.pose).build();
        update_body(&mut body, config, RigidBody2D::default());
        if config.kind == BodyKind::Dynamic {
            body.set_linvel(Vec2::from_array(config.linear_velocity), true);
            if !config.lock_rotation {
                body.set_angvel(config.angular_velocity, true);
            }
        }
        let handle = self.rigid_body_set.insert(body);
        self.entity_to_body.insert(entity, BodyBinding { handle, config, observed_pose: frame.pose, frozen: None, display: BodyDisplayHistory::default(), point_velocity: None });
        self.body_to_entity.insert(handle, entity);
        Some(handle)
    }

    fn sync_colliders(&mut self, world: &World, entity: Entity, frame: TransformFrame, matrix: Mat4, parent: Option<RigidBodyHandle>,
        outline: Option<(crate::colliders2d::Geometry, Vec2)>, events: &mut PhysicsEvents2D,
    ) {
        let group = 1u32 << world.get::<SceneLayer>(entity).map_or(0, |layer| layer.0.min(31));
        let particle_enabled = step::particle_body_enabled(world, entity);
        let computed = world.get::<ComputedTileColliderChunks2D>(entity);
        let collider = world.get::<Collider2D>(entity).filter(|_| !self.composites.consumes(entity));
        let specs = collider_specs(frame, matrix, parent.is_some(), group, collider,
            world.get::<TilemapCollider2D>(entity).copied(), computed, outline);
        let mut previous = self.entity_to_colliders.remove(&entity).unwrap_or_default();
        let mut current = BTreeMap::new();
        for (slot, spec) in specs {
            let mut previous = previous.remove(&slot);
            if let Some(mut binding) = previous.take_if(|previous| {
                self.collider_set[previous.handle].parent() == parent && previous.spec.geometry.matches(&spec.geometry)
            }) {
                let pose_dirty = pose_changed(binding.spec.pose, spec.pose);
                let surface_dirty = binding.spec.surface != spec.surface;
                let owner = self.collider_to_entity.get_mut(&binding.handle).unwrap();
                owner.particle_enabled = particle_enabled;
                if pose_dirty || surface_dirty {
                    let collider = &mut self.collider_set[binding.handle];
                    if surface_dirty {
                        // A SceneLayer edit changes collision groups, so Rapier wakes and refreshes the affected pairs.
                        spec.surface.apply(collider);
                        owner.group = group;
                        if owner.is_sensor != spec.surface.sensor {
                            collider.set_sensor(spec.surface.sensor);
                            owner.is_sensor = spec.surface.sensor;
                            owner.sensor_generation += 1;
                            self.changed_sensors.insert(binding.handle);
                        }
                        binding.spec.surface = spec.surface;
                    }
                    if pose_dirty {
                        if parent.is_some() {
                            collider.set_position_wrt_parent(spec.pose);
                        } else {
                            collider.set_position(spec.pose);
                        }
                        binding.spec.pose = spec.pose;
                    }
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry {
                    self.edge_colliders.insert(binding.handle, Arc::clone(edge));
                    binding.spec.geometry = spec.geometry;
                }
                current.insert(slot, binding);
                continue;
            }

            let shape = spec.geometry.build(frame, computed, slot);
            if let Some(previous) = previous {
                let replacing = shape.is_some() && self.collider_set[previous.handle].parent() == parent
                    && previous.spec.surface.sensor == spec.surface.sensor;
                self.remove_collider(world, previous.handle, replacing.then_some(slot), events);
            }
            if let Some(shape) = shape {
                let mut collider = spec.surface.build(shape, spec.pose);
                if matches!(&spec.geometry, crate::colliders2d::Geometry::Edge(_))
                    || matches!(&spec.geometry, crate::colliders2d::Geometry::Polygon(polygon) if polygon.needs_contact_filter())
                {
                    collider.set_active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
                }
                let handle = if let Some(parent) = parent {
                    self.collider_set.insert_with_parent(collider, parent, &mut self.rigid_body_set)
                } else {
                    self.collider_set.insert(collider)
                };
                self.collider_to_entity.insert(handle, ColliderOwner { entity, group, is_sensor: spec.surface.sensor, slot, particle_enabled, sensor_generation: 0 });
                if let crate::colliders2d::Geometry::Polygon(polygon) = &spec.geometry {
                    self.polygon_colliders.insert(handle, Arc::clone(polygon));
                }
                if let crate::colliders2d::Geometry::Edge(edge) = &spec.geometry {
                    self.edge_colliders.insert(handle, Arc::clone(edge));
                }
                if self.relative_joints.contact_owners.contains(&entity) { self.sync_contact_hooks(handle); }
                current.insert(slot, ColliderBinding { handle, spec });
            }
        }
        let surviving_chunk = current.range(ColliderSlot::Chunk([i32::MIN; 2])..).next().map(|(_, binding)| binding.spec.surface.sensor);
        for (slot, binding) in previous {
            // A contour may move to another owner chunk after a split or merge.
            // Keep the old pair counted until the solver sees the new owner.
            let replacing = matches!(slot, ColliderSlot::Chunk(_)) && surviving_chunk == Some(binding.spec.surface.sensor);
            self.remove_collider(world, binding.handle, replacing.then_some(slot), events);
        }
        if !current.is_empty() {
            self.entity_to_colliders.insert(entity, current);
        }
    }

    fn sync_polygon(&mut self, entity: Entity, matrix: Mat4, collider: Option<&Collider2D>, log_issues: bool) -> Option<(Arc<PolygonGeometry>, Vec2)> {
        let Some(collider) = collider.filter(|collider| collider.enabled) else {
            self.polygon_cache.remove(&entity);
            return None;
        };
        let ColliderShape2D::Polygon { vertices } = &collider.shape else {
            self.polygon_cache.remove(&entity);
            return None;
        };
        let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset);
        if !self.polygon_cache.get(&entity).is_some_and(|entry| entry.matches(vertices, mapping)) {
            let entry = CachedPolygon::build(vertices, mapping);
            if let Err(issue) = entry.result {
                *self.polygon_diagnostic_counts.entry(entity).or_default() += 1;
                if log_issues {
                    match issue {
                        PolygonColliderIssue2D::InvalidShape(error) => tracing::warn!(?entity, ?error, "InvalidColliderShape2D"),
                        PolygonColliderIssue2D::DegenerateTransform => tracing::warn!(?entity, "DegenerateColliderScale"),
                    }
                }
            }
            self.polygon_cache.insert(entity, entry);
        }
        Some((Arc::clone(self.polygon_cache.get(&entity)?.result.as_ref().ok()?), mapping?.scaled_offset()))
    }

    fn synchronize(&mut self, world: &mut World, events: &mut PhysicsEvents2D, preview: bool) -> Vec<(Entity, TransformFrame)> {
        self.apply_settings(world.get_resource::<PhysicsSettings2D>().copied().unwrap_or_default());
        self.unpublish_removed_colliders(world, events);
        let mut hierarchy = HashMap::new();
        let mut frames = Vec::new();
        let mut active = HashSet::new();
        let mut query = world.query_filtered::<(Entity, &LocalTransform, Option<&HierarchyOrder>), PhysicsEntities>();
        let mut entities: Vec<_> = query.iter(world).map(|(e, local, order)| (e, *local, order.map_or(u32::MAX, |order| order.0))).collect();
        entities.sort_by_key(|(entity, _, order)| (*order, entity.to_bits()));
        for (entity, local, order) in entities {
            self.orders.insert(entity, order);
            let node = hierarchy_transform(world, entity, &mut hierarchy);
            if !node.active {
                self.edge_cache.remove(&entity);
                continue;
            }
            let frame = TransformFrame::new(node.matrix, &local);
            if let Some(body) = world.get::<RigidBody2D>(entity).filter(|body| body.enabled)
                && !body.gravity_scale.is_finite()
            {
                self.warn_once(entity, Diagnostic::InvalidGravityScale, "InvalidGravityScale2D: using 1.0");
            }
            let collider = world.get::<Collider2D>(entity).filter(|collider| collider.enabled);
            let primitive = collider.filter(|collider| !matches!(collider.shape, ColliderShape2D::Polygon { .. } | ColliderShape2D::Edge { .. }));
            if primitive.is_some_and(|collider| !collider.shape.is_valid()) {
                self.warn_once(entity, Diagnostic::InvalidColliderShape, "InvalidColliderShape2D");
            }
            if !frame.valid_scale() && (primitive.is_some() || world.get::<TilemapCollider2D>(entity).is_some_and(|config| config.enabled)) {
                self.warn_once(entity, Diagnostic::DegenerateColliderScale, "DegenerateColliderScale");
            }
            if !frame.valid_pose() {
                self.warn_once(entity, Diagnostic::InvalidPose, "InvalidPhysicsPose2D");
            }
            if frame.valid_pose() && frame.valid_scale() {
                frames.push((entity, frame));
                active.insert(entity);
            } else {
                self.sync_polygon(entity, node.matrix, collider, true);
                let dynamic = world.get::<RigidBody2D>(entity).is_some_and(|body| body.enabled && body.kind == BodyKind::Dynamic);
                self.sync_edge(entity, node.matrix, collider, dynamic, true);
            }
        }
        let pending_joints = (!preview).then(|| self.prepare_joints(world, &mut hierarchy));
        self.sync_composites(world, &mut hierarchy, events, !preview);
        self.cleanup(world, &active, events);
        for &(entity, frame) in &frames {
            let handle = self.sync_body(world, entity, world.get::<RigidBody2D>(entity).copied(), frame, events);
            let matrix = hierarchy[&entity].matrix;
            let collider = world.get::<Collider2D>(entity);
            let polygon = self.sync_polygon(entity, matrix, collider, true).map(|(polygon, offset)| (crate::colliders2d::Geometry::Polygon(polygon), offset));
            let edge = self.sync_edge(entity, matrix, collider, handle.is_some_and(|handle| self.rigid_body_set[handle].is_dynamic()), true);
            self.sync_colliders(world, entity, frame, matrix, handle, polygon.or(edge), events);
            if !preview {
                if self.entity_to_colliders.get(&entity).is_some_and(|bindings| bindings.contains_key(&ColliderSlot::Single)) {
                    self.ignored_collisions.publish(world.id(), entity);
                } else {
                    self.ignored_collisions.revoke(entity);
                }
            }
            self.sync_one_way_colliders(world, entity, frame, matrix);
            self.sync_surface_effector(world, entity, matrix, handle);
        }
        self.cleanup_pass_through();
        self.replaced_colliders.retain(|replacement| {
            let bindings = self.entity_to_colliders.get(&replacement.owner.entity);
            let live = bindings.and_then(|bindings| match replacement.slot {
                ColliderSlot::Single => bindings.get(&ColliderSlot::Single),
                ColliderSlot::Chunk(_) => bindings.range(ColliderSlot::Chunk([i32::MIN; 2])..).next().map(|(_, binding)| binding),
            });
            let retain = live.is_some_and(|binding| binding.spec.surface.sensor == replacement.owner.is_sensor);
            if !retain { self.overlaps.remove_collider(replacement.handle, world, &self.orders, events); }
            retain
        });
        if let Some(pending_joints) = pending_joints { self.sync_joints(pending_joints); }
        frames
    }

    fn push_transforms(&mut self, frames: Vec<(Entity, TransformFrame)>, dt: Option<f32>) {
        for (entity, frame) in frames {
            if let Some(binding) = self.entity_to_body.get_mut(&entity) {
                push_transform(&mut self.rigid_body_set, binding, frame.pose, dt);
            }
        }
    }

    fn refresh_queries(&mut self) {
        for (_, body) in self.rigid_body_set.iter_mut() {
            body.recompute_mass_properties_from_colliders(&self.collider_set);
        }
        // Rapier's normal position propagation only covers moved bodies. A zero-step
        // refresh also applies changed offsets on colliders whose parent stayed still.
        for (&handle, _) in self.collider_to_entity.iter().filter(|(_, owner)| self.entity_to_body.contains_key(&owner.entity)) {
            let collider = &self.collider_set[handle];
            if let (Some(parent), Some(relative)) = (collider.parent(), collider.position_wrt_parent()) {
                let pose = *self.rigid_body_set[parent].position() * *relative;
                if pose_changed(*collider.position(), pose) {
                    self.collider_set[handle].set_position(pose);
                }
            }
        }
        for (handle, collider) in self.collider_set.iter() {
            let aabb = collider.compute_aabb();
            if aabb.mins.is_finite() && aabb.maxs.is_finite() {
                self.broad_phase.set_aabb(&self.integration_parameters, handle, aabb);
            }
        }
    }

    fn writeback(&mut self, world: &mut World) {
        let mut pre_step = HashMap::new();
        let mut bodies: Vec<_> = self.entity_to_body.iter().filter_map(|(&entity, binding)| {
            let body = &self.rigid_body_set[binding.handle];
            (binding.display.writeback_reset || (!body.is_fixed() && !body.is_sleeping()))
                .then(|| (hierarchy_transform(world, entity, &mut pre_step).depth, entity, *body.position()))
        }).collect();
        // The child's inverse parent transform must include its parent's writeback from this step.
        bodies.sort_by_key(|&(depth, entity, _)| (depth, entity.to_bits()));
        let mut hierarchy = HashMap::<Entity, HierarchyTransform>::new();
        for (_, entity, pose) in bodies {
            let Some(local) = world.get::<LocalTransform>(entity).copied() else { continue };
            let live = hierarchy_transform(world, entity, &mut hierarchy);
            let frame = TransformFrame::new(live.matrix, &local);
            let parent = world.get::<ParentEntity>(entity).map(|link| hierarchy_transform(world, link.0, &mut hierarchy).matrix);
            let polygon = self.polygon_cache.contains_key(&entity);
            let mut observed_pose = frame.pose;
            if let Some(result) = local_from_pose(local, pose, frame, parent, polygon) {
                *world.get_mut::<LocalTransform>(entity).unwrap() = result;
                hierarchy.remove(&entity);
                observed_pose = TransformFrame::new(hierarchy_transform(world, entity, &mut hierarchy).matrix, &result).pose;
            }
            self.entity_to_body.get_mut(&entity).unwrap().observed_pose = observed_pose;
        }
    }
}

fn freeze_body(body: &mut RigidBody) {
    body.set_linvel(Vec2::ZERO, true);
    body.set_angvel(0.0, true);
    body.set_gravity_scale(0.0, true);
    body.lock_translations(true, true);
    body.lock_rotations(true, true);
}

fn update_body(body: &mut RigidBody, config: RigidBody2D, previous: RigidBody2D) {
    body.set_gravity_scale(config.gravity_scale, true);
    body.set_linear_damping(config.linear_damping);
    body.set_angular_damping(config.angular_damping);
    body.lock_rotations(config.lock_rotation, true);
    if config.lock_rotation && config.kind == BodyKind::Dynamic {
        body.set_angvel(0.0, true);
    }
    body.enable_ccd(config.kind == BodyKind::Dynamic && config.ccd_enabled);
    if config.can_sleep != previous.can_sleep {
        *body.activation_mut() = if config.can_sleep { RigidBodyActivation::default() } else { RigidBodyActivation::cannot_sleep() };
    }
    body.wake_up(true);
}

fn push_transform(bodies: &mut RigidBodySet, binding: &mut BodyBinding, pose: Pose, dt: Option<f32>) {
    let handle = binding.handle;
    if dt.is_some() && let Some(target) = binding.display.pending_reset.take() {
        bodies[handle].set_position(target, true);
        binding.display.break_on_commit = true;
        binding.display.writeback_reset = true;
        return;
    }
    let externally_moved = pose_changed(binding.observed_pose, pose);
    if let Some(dt) = dt
        && binding.config.kind == BodyKind::KinematicPosition
    {
        let config = binding.config;
        let target = if externally_moved {
            pose
        } else {
            let angular_velocity = if config.lock_rotation { 0.0 } else { config.angular_velocity };
            let current = bodies[handle].position();
            Pose::new(current.translation + Vec2::from_array(config.linear_velocity) * dt, current.rotation.angle() + angular_velocity * dt)
        };
        if target.translation.is_finite() && target.rotation.angle().is_finite() && pose_changed(*bodies[handle].next_position(), target) {
            bodies[handle].set_next_kinematic_position(target);
        }
    } else if externally_moved && (*bodies[handle].position() != pose || *bodies[handle].next_position() != pose) {
        bodies[handle].set_position(pose, true);
        binding.display.break_on_commit = true;
    }
    binding.observed_pose = pose;
}
