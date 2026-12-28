use super::PhysicsWorld2D;
use crate::{
    EffectiveJointGizmo2D, FixedJoint2D, HingeJoint2D, JointKind2D, RuntimeBodyBinding,
    PhysicsEvents2D, RigidBody2D,
    events2d::{ColliderPair, SolidEntityPair, order_key, solid_entity_pair},
    joints2d_math::{JointGeometry, JointSettings, effective_limits, effective_motor, wrap_joint_angle_2d},
    transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform},
};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Or, With, World};
use rapier2d::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

type JointOwner = (Entity, JointKind2D);

#[derive(Clone, Copy)]
pub(super) struct PendingJoint {
    owner: JointOwner,
    target: Entity,
    settings: JointSettings,
    geometry: JointGeometry,
    frames: [TransformFrame; 2],
}

struct JointBinding {
    handle: ImpulseJointHandle,
    bodies: [RigidBodyHandle; 2],
    joint: PendingJoint,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum JointDiagnostic {
    JointSelfConnection,
    JointConnectedBodyMissing,
    JointConnectedBodyNoRigidBody,
    DegenerateJointScale,
    InvalidJointPose2D,
    InvalidJointAnchor2D,
    InvalidJointReferenceAngle2D,
    InvalidJointLimits2D,
    InvalidJointMotor2D,
}

#[derive(Default)]
pub(super) struct JointState {
    entity_to_joints: BTreeMap<JointOwner, JointBinding>,
    joint_to_owner: HashMap<ImpulseJointHandle, JointOwner>,
    diagnostics: HashSet<(JointOwner, JointDiagnostic)>,
    legacy_blocked_contacts: HashSet<SolidEntityPair>,
    blocked_contacts: HashSet<SolidEntityPair>,
    pub(super) suppressed_overlaps: Vec<ColliderPair>,
}

impl JointState {
    pub(super) fn blocks_contacts(&self, pair: SolidEntityPair) -> bool { self.blocked_contacts.contains(&pair) }
}

impl PhysicsWorld2D {
    pub fn joint_count(&self) -> usize { self.impulse_joint_set.len() }

    pub fn fixed_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle> {
        self.joint_handle((entity, JointKind2D::Fixed))
    }

    pub fn hinge_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle> {
        self.joint_handle((entity, JointKind2D::Hinge))
    }

    pub fn hinge_angle_deg(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.hinge_joint_handle(entity)?)?;
        let frame_b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let frame_a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some(wrap_joint_angle_2d((frame_b.rotation.inverse() * frame_a.rotation).angle()).to_degrees())
    }

    pub fn hinge_angular_speed_deg(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.hinge_joint_handle(entity)?)?;
        let a = self.rigid_body_set.get(joint.body2())?.angvel();
        let b = self.rigid_body_set.get(joint.body1())?.angvel();
        Some((a - b).to_degrees())
    }

    pub(crate) fn joint_gizmo(&self, owner: Entity, kind: JointKind2D) -> Option<EffectiveJointGizmo2D> {
        let binding = self.joints.entity_to_joints.get(&(owner, kind))?;
        let [mut a, mut b] = binding.joint.frames;
        a.pose = *self.rigid_body_set.get(binding.bodies[0])?.position();
        b.pose = *self.rigid_body_set.get(binding.bodies[1])?.position();
        Some(binding.joint.geometry.gizmo(binding.joint.settings, a, Some(b), true))
    }

    fn joint_handle(&self, owner: JointOwner) -> Option<ImpulseJointHandle> {
        let handle = self.joints.entity_to_joints.get(&owner)?.handle;
        (self.joints.joint_to_owner.get(&handle) == Some(&owner) && self.impulse_joint_set.get(handle).is_some()).then_some(handle)
    }

    /// Resolve desired joints and drop invalid edges before any attached body can be removed.
    pub(super) fn prepare_joints(&mut self, world: &mut World, hierarchy: &mut HashMap<Entity, HierarchyTransform>) -> Vec<PendingJoint> {
        if !has_joint::<FixedJoint2D>(world) && !has_joint::<HingeJoint2D>(world)
            && self.joints.entity_to_joints.is_empty() && self.joints.diagnostics.is_empty()
        {
            return Vec::new();
        }
        let mut query = world.query_filtered::<(Entity, Option<&HierarchyOrder>), Or<(With<FixedJoint2D>, With<HingeJoint2D>)>>();
        let mut owners: Vec<_> = query.iter(world).map(|(entity, order)| (order.map_or(u32::MAX, |order| order.0), entity)).collect();
        me_base::sort::sort_by_key(&mut owners, |&(order, entity)| (order, entity.to_bits()));

        let previous_diagnostics = std::mem::take(&mut self.joints.diagnostics);
        let mut pending = Vec::new();
        let mut retained = HashSet::new();
        for (_, entity) in owners {
            for kind in [JointKind2D::Fixed, JointKind2D::Hinge] {
                let owner = (entity, kind);
                let mut warn = |code| {
                    if self.joints.diagnostics.insert((owner, code)) && !previous_diagnostics.contains(&(owner, code)) {
                        tracing::warn!(?entity, ?kind, "{code:?}");
                        if matches!(code, JointDiagnostic::JointSelfConnection | JointDiagnostic::JointConnectedBodyMissing)
                            && let Some(binding) = self.entity_to_body.get(&entity)
                            && let Some(body) = self.rigid_body_set.get_mut(binding.handle).filter(|body| !body.is_fixed())
                        {
                            body.wake_up(true);
                        }
                    }
                };
                let Some((target, settings, frames)) = resolve_joint(world, hierarchy, owner, &mut warn) else { continue; };
                let keep = self.joints.entity_to_joints.get(&owner).filter(|binding| {
                    binding.joint.target == target && [entity, target].into_iter().zip(binding.bodies).all(|(entity, handle)| {
                        self.entity_to_body.get(&entity).is_some_and(|body| {
                            body.handle == handle && world.get::<RigidBody2D>(entity).is_some_and(|config| config.kind == body.config.kind)
                        })
                    }) && self.impulse_joint_set.get(binding.handle).is_some()
                });
                let locked = keep.and_then(|binding| binding.joint.geometry.alignment);
                let Some(geometry) = JointGeometry::new(settings.base, kind, frames[0], Some(frames[1]), locked) else {
                    warn(JointDiagnostic::InvalidJointAnchor2D);
                    continue;
                };
                if keep.is_some() { retained.insert(owner); }
                pending.push(PendingJoint { owner, target, settings, geometry, frames });
            }
        }
        let mut removed: Vec<_> = self.joints.entity_to_joints.keys().copied().filter(|owner| !retained.contains(owner)).collect();
        me_base::sort::sort_by_key(&mut removed, |&(entity, kind)| (order_key(&self.orders, entity), kind));
        for owner in removed {
            let binding = self.joints.entity_to_joints.remove(&owner).unwrap();
            self.joints.joint_to_owner.remove(&binding.handle);
            self.impulse_joint_set.remove(binding.handle, true);
            self.wake_joint_bodies(binding.bodies);
        }
        pending
    }

    /// Insert prepared edges after both Rapier bodies exist, and update retained edges in place.
    pub(super) fn sync_joints(&mut self, pending: Vec<PendingJoint>) {
        if pending.is_empty() && self.joints.legacy_blocked_contacts.is_empty() { return; }
        let mut blocked = HashSet::new();
        for next in pending {
            let (entity, kind) = next.owner;
            let [Some(a), Some(b)] = [self.body_handle(entity), self.body_handle(next.target)] else { continue; };
            let data = joint_data(next.settings, next.geometry, kind);
            if !data.contacts_enabled() { blocked.insert(solid_entity_pair(entity, next.target)); }
            if let Some(binding) = self.joints.entity_to_joints.get_mut(&next.owner) {
                let previous = self.impulse_joint_set.get(binding.handle).unwrap();
                if joint_data_changed(&previous.data, &data) {
                    self.impulse_joint_set.get_mut(binding.handle, true).unwrap().data = data;
                    binding.joint = next;
                    self.wake_joint_bodies([a, b]);
                } else {
                    // Keep the exact applied offsets for the runtime gizmo and the new auto-lock state.
                    binding.joint.geometry.alignment = next.geometry.alignment;
                    binding.joint.settings.base.auto_configure_connected_anchor = next.settings.base.auto_configure_connected_anchor;
                }
            } else {
                let handle = self.impulse_joint_set.insert(b, a, data, true);
                self.joints.entity_to_joints.insert(next.owner, JointBinding { handle, bodies: [a, b], joint: next });
                self.joints.joint_to_owner.insert(handle, next.owner);
                self.wake_joint_bodies([a, b]);
            }
        }
        self.joints.legacy_blocked_contacts = blocked;
    }

    fn wake_joint_bodies(&mut self, bodies: [RigidBodyHandle; 2]) {
        for handle in bodies {
            if let Some(body) = self.rigid_body_set.get_mut(handle).filter(|body| !body.is_fixed()) { body.wake_up(true); }
        }
    }

    pub(super) fn publish_joint_contacts(&mut self, events: &mut PhysicsEvents2D) {
        let blocked = self.joints.legacy_blocked_contacts.union(&self.relative_joints.blocked_contacts).copied().collect();
        let previously_blocked = std::mem::replace(&mut self.joints.blocked_contacts, blocked);
        let newly_blocked: HashSet<_> = self.joints.blocked_contacts.difference(&previously_blocked).copied().collect();
        if !newly_blocked.is_empty() {
            self.overlaps.suppress_solids(&newly_blocked, &self.orders, events, &mut self.joints.suppressed_overlaps);
        }
        let mut dirty: Vec<_> = self.joints.blocked_contacts.symmetric_difference(&previously_blocked).flat_map(|&(a, b)| [a, b]).collect();
        me_base::sort::sort_by_key(&mut dirty, |entity| order_key(&self.orders, *entity));
        dirty.dedup();
        for entity in dirty {
            for binding in self.entity_to_colliders.get(&entity).into_iter().flat_map(BTreeMap::values) {
                let collider = &mut self.collider_set[binding.handle];
                if !collider.is_sensor() {
                    // The GROUPS flag forces Rapier to recompute stationary contacts instead of recycling them.
                    let groups = collider.collision_groups();
                    collider.set_collision_groups(InteractionGroups::none());
                    collider.set_collision_groups(groups);
                }
            }
        }
    }
}

fn has_joint<T: Component>(world: &World) -> bool {
    let archetypes = world.archetypes();
    world.component_id::<T>().and_then(|id| archetypes.component_index().get(&id))
        .is_some_and(|matching| matching.keys().any(|&id| !archetypes[id].is_empty()))
}

fn resolve_joint(
    world: &mut World, hierarchy: &mut HashMap<Entity, HierarchyTransform>, (owner, kind): JointOwner, warn: &mut impl FnMut(JointDiagnostic),
) -> Option<(Entity, JointSettings, [TransformFrame; 2])> {
    use JointDiagnostic::*;
    let mut settings = JointSettings::get(world, owner, kind)?;
    if !settings.base.enabled { return None; }
    let (target, stable_id) = match settings.base.connected_body {
        RuntimeBodyBinding::Unassigned => return None,
        RuntimeBodyBinding::Missing(_) => { warn(JointConnectedBodyMissing); return None; }
        RuntimeBodyBinding::Entity { entity, stable_id } => (entity, stable_id),
    };
    if target == owner { warn(JointSelfConnection); return None; }
    if world.get_entity(target).is_err() {
        let missing = RuntimeBodyBinding::Missing(stable_id);
        match kind {
            JointKind2D::Fixed => world.get_mut::<FixedJoint2D>(owner).unwrap().connected_body = missing,
            JointKind2D::Hinge => world.get_mut::<HingeJoint2D>(owner).unwrap().connected_body = missing,
        }
        warn(JointConnectedBodyMissing);
        return None;
    }
    let Some(target_body) = world.get::<RigidBody2D>(target) else { warn(JointConnectedBodyNoRigidBody); return None; };
    if !target_body.enabled || !world.get::<RigidBody2D>(owner).is_some_and(|body| body.enabled) { return None; }

    let mut frame = |entity| {
        let live = hierarchy_transform(world, entity, hierarchy);
        if !live.active { return None; }
        let frame = TransformFrame::new(live.matrix, world.get::<LocalTransform>(entity)?);
        if !frame.valid_scale() { warn(DegenerateJointScale); return None; }
        if !frame.valid_pose() { warn(InvalidJointPose2D); return None; }
        Some(frame)
    };
    let frames = [frame(owner)?, frame(target)?];
    let base = settings.base;
    if base.local_anchor_a.into_iter().chain(base.local_anchor_b).any(|value| !value.is_finite()) { warn(InvalidJointAnchor2D); }
    if !base.reference_angle_deg.is_finite() { warn(InvalidJointReferenceAngle2D); }
    if let Some(limits) = settings.limits {
        if !limits.min_angle_deg.is_finite() || !limits.max_angle_deg.is_finite() { warn(InvalidJointLimits2D); }
        settings.limits = Some(effective_limits(limits));
    }
    if let Some(motor) = settings.motor {
        if !motor.max_torque.is_finite() || !motor.target_speed_deg.is_finite() { warn(InvalidJointMotor2D); }
        settings.motor = Some(effective_motor(motor));
    }
    Some((target, settings, frames))
}

fn joint_data(settings: JointSettings, geometry: JointGeometry, kind: JointKind2D) -> GenericJoint {
    let mut data: GenericJoint = match kind {
        JointKind2D::Fixed => FixedJointBuilder::new().into(),
        JointKind2D::Hinge => {
            let mut hinge = RevoluteJointBuilder::new();
            if let Some(limits) = settings.limits {
                hinge = hinge.limits([limits.min_angle_deg.to_radians(), limits.max_angle_deg.to_radians()]);
            }
            if let Some(motor) = settings.motor {
                hinge = hinge.motor_model(MotorModel::ForceBased).motor_velocity(motor.target_speed_deg.to_radians(), 1.0).motor_max_force(motor.max_torque);
            }
            hinge.into()
        }
    };
    // Rapier measures frame2 (host A) relative to frame1 (connected B).
    data.local_frame1 = Pose::new(geometry.scaled_anchor_b, wrap_joint_angle_2d(geometry.reference_angle_deg.to_radians()));
    data.local_frame2 = Pose::new(geometry.scaled_anchor_a, 0.0);
    data.set_contacts_enabled(settings.base.collide_connected);
    data
}

fn joint_data_changed(previous: &GenericJoint, next: &GenericJoint) -> bool {
    const EPSILON: f32 = 1e-6;
    let differs = |a: f32, b: f32| (a - b).abs() > EPSILON;
    let frames_differ = [previous.local_frame1, previous.local_frame2].into_iter().zip([next.local_frame1, next.local_frame2]).any(|(a, b)| {
        (a.translation - b.translation).abs().max_element() > EPSILON || (a.rotation.inverse() * b.rotation).angle().abs() > EPSILON
    });
    previous.contacts_enabled() != next.contacts_enabled()
        || previous.limit_axes != next.limit_axes || previous.motor_axes != next.motor_axes || frames_differ
        || previous.limits(JointAxis::AngX).zip(next.limits(JointAxis::AngX)).is_some_and(|(a, b)| differs(a.min, b.min) || differs(a.max, b.max))
        || previous.motor(JointAxis::AngX).zip(next.motor(JointAxis::AngX)).is_some_and(|(a, b)| differs(a.target_vel, b.target_vel) || differs(a.max_force, b.max_force))
}
