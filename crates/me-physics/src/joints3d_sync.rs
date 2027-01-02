//! Fixed-substep 3D joint lifecycle and read-only runtime telemetry.

use crate::{EffectiveJointGizmo3D, FixedJoint3D, HingeJoint3D, JointKind3D, PhysicsWorld3D, RigidBody3D, RuntimeBodyBinding,
    compute_hinge_angle_rad_3d, events2d::order_key, events3d::{SolidEntityPair3D, Transition, solid_pair_3d},
    joints3d::{ConfigurableJoint3D, DistanceJoint3D, JointReaction3D, JointSpringModel, PrismaticJoint3D, SpringJoint3D},
    joints3d_configurable_sync::{build_configurable_joint, joint_break_thresholds},
    joints3d_math::{JointDiagnosticKind3D, JointGeometry3D, JointOwner3D, JointSettings3D, live_frame},
    transforms3d::{TransformFrame3D, pose_changed}};
use me_base::Vec3;
use me_ecs::{Entity, HierarchyOrder, Or, With, World};
use rapier3d::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const DEFAULT_VELOCITY_MOTOR_FACTOR: f32 = 1.0e6;
const ALL_JOINT_KINDS_3D: [JointKind3D; 6] = [
    JointKind3D::Fixed,
    JointKind3D::Hinge,
    JointKind3D::Distance,
    JointKind3D::Spring,
    JointKind3D::Prismatic,
    JointKind3D::Configurable,
];

pub(crate) struct PendingJoint3D {
    pub(crate) owner: JointOwner3D,
    pub(crate) target: Entity,
    pub(crate) auto: bool,
    pub(crate) collide_connected: bool,
    pub(crate) geometry: JointGeometry3D,
}

struct JointBinding3D {
    handle: ImpulseJointHandle,
    joint: PendingJoint3D,
}

#[derive(Default)]
pub(crate) struct JointState3D {
    entity_to_joints: BTreeMap<JointOwner3D, JointBinding3D>,
    joint_to_owner: HashMap<ImpulseJointHandle, JointOwner3D>,
    diagnostics: HashSet<(JointOwner3D, JointDiagnosticKind3D)>,
    blocked_contacts: HashSet<SolidEntityPair3D>,
    reactions: HashMap<JointOwner3D, JointReaction3D>,
    broken_joints: HashMap<JointOwner3D, Entity>,
}

impl JointState3D {
    pub(crate) fn has_active_joints(&self) -> bool { !self.entity_to_joints.is_empty() }

    pub(crate) fn is_empty(&self) -> bool {
        self.entity_to_joints.is_empty()
            && self.broken_joints.is_empty()
            && self.reactions.is_empty()
            && self.diagnostics.is_empty()
    }

    pub(crate) fn reaction(&self, owner: JointOwner3D) -> Option<JointReaction3D> {
        self.reactions.get(&owner).copied()
    }

    pub(crate) fn set_reaction(&mut self, owner: JointOwner3D, reaction: JointReaction3D) {
        self.reactions.insert(owner, reaction);
    }

    pub(crate) fn reset_broken(&mut self, owner: JointOwner3D) {
        self.broken_joints.remove(&owner);
        if let Some(reaction) = self.reactions.get_mut(&owner) {
            reaction.broken = false;
            reaction.force = 0.0;
            reaction.torque = 0.0;
        }
    }

    pub(crate) fn active_reaction_candidates(
        &self,
    ) -> impl Iterator<Item = (JointOwner3D, ImpulseJointHandle, f32, f32)> + '_ {
        self.entity_to_joints.iter().filter_map(|(&owner, binding)| {
            let (break_force, break_torque) = joint_break_thresholds(&binding.joint.geometry);
            (owner.1 == JointKind3D::Configurable || break_force > 0.0 || break_torque > 0.0)
                .then_some((owner, binding.handle, break_force, break_torque))
        })
    }

    pub(crate) fn remove_entities(&mut self, removed: &HashSet<Entity>, impulse_joint_set: &mut ImpulseJointSet) {
        let stale: Vec<_> = self.entity_to_joints.iter()
            .filter_map(|(&owner, binding)| (removed.contains(&owner.0) || removed.contains(&binding.joint.target)).then_some(owner))
            .collect();
        for owner in stale {
            if let Some(binding) = self.entity_to_joints.remove(&owner) {
                self.joint_to_owner.remove(&binding.handle);
                if impulse_joint_set.get(binding.handle).is_some() {
                    impulse_joint_set.remove(binding.handle, true);
                }
            }
        }
        self.diagnostics.retain(|(owner, _)| !removed.contains(&owner.0));
        self.blocked_contacts.retain(|&(a, b)| !removed.contains(&a) && !removed.contains(&b));
        self.reactions.retain(|owner, _| !removed.contains(&owner.0));
        self.broken_joints.retain(|owner, target| !removed.contains(&owner.0) && !removed.contains(target));
    }
}

impl PhysicsWorld3D {
    pub fn joint_count(&self) -> usize { self.impulse_joint_set.len() }

    crate::reflect_macros::joint_handle_getters! {
        JointKind3D;
        fixed_joint_handle => Fixed,
        hinge_joint_handle => Hinge,
        distance_joint_handle => Distance,
        spring_joint_handle => Spring,
        prismatic_joint_handle => Prismatic,
    }

    pub fn joint_distance(&self, entity: Entity, kind: JointKind3D) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.joint_handle((entity, kind))?)?;
        let b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some((a.translation - b.translation).length())
    }

    pub fn prismatic_position(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.prismatic_joint_handle(entity)?)?;
        let b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some((a.translation - b.translation).dot(b.rotation * Vec3::X))
    }

    pub fn prismatic_speed(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.prismatic_joint_handle(entity)?)?;
        let b = self.rigid_body_set.get(joint.body1())?;
        let a = self.rigid_body_set.get(joint.body2())?;
        let world_b = *b.position() * joint.data.local_frame1;
        let world_a = *a.position() * joint.data.local_frame2;
        let v_a = a.velocity_at_point(world_a.translation);
        let v_b = b.velocity_at_point(world_b.translation);
        Some((v_a - v_b).dot(world_b.rotation * Vec3::X))
    }

    pub fn hinge_angle_deg(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.hinge_joint_handle(entity)?)?;
        let b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some(compute_hinge_angle_rad_3d(b.rotation, a.rotation).to_degrees())
    }

    pub fn hinge_angular_speed_deg(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.hinge_joint_handle(entity)?)?;
        let b = self.rigid_body_set.get(joint.body1())?;
        let a = self.rigid_body_set.get(joint.body2())?;
        let axis = (b.rotation() * joint.data.local_frame1.rotation) * Vec3::X;
        Some((a.angvel() - b.angvel()).dot(axis).to_degrees())
    }

    pub(crate) fn joint_gizmo(&self, entity: Entity, kind: JointKind3D) -> Option<EffectiveJointGizmo3D> {
        let binding = self.joints.entity_to_joints.get(&(entity, kind))?;
        let joint = self.impulse_joint_set.get(binding.handle)?;
        let a = *self.rigid_body_set.get(joint.body2())?.position();
        let b = *self.rigid_body_set.get(joint.body1())?.position();
        Some(binding.joint.geometry.gizmo(binding.joint.auto, a, Some(b), true))
    }

    pub(crate) fn joint_handle_public(&self, owner: JointOwner3D) -> Option<ImpulseJointHandle> {
        self.joint_handle(owner)
    }

    pub(crate) fn break_joint_3d(&mut self, owner: JointOwner3D) -> Option<(RigidBodyHandle, RigidBodyHandle)> {
        let old = self.joints.entity_to_joints.remove(&owner)?;
        self.joints.broken_joints.insert(owner, old.joint.target);
        self.joints.joint_to_owner.remove(&old.handle);
        self.impulse_joint_set.remove(old.handle, true).map(|joint| (joint.body1(), joint.body2()))
    }

    pub(crate) fn active_blocked_contacts_3d(&self) -> HashSet<SolidEntityPair3D> {
        self.joints.entity_to_joints.values()
            .filter(|binding| !binding.joint.collide_connected)
            .map(|binding| solid_pair_3d(binding.joint.owner.0, binding.joint.target))
            .collect()
    }

    pub(crate) fn wake_joint_bodies_pub(&mut self, handles: impl IntoIterator<Item = RigidBodyHandle>) {
        self.wake_joint_bodies(handles);
    }

    pub(crate) fn sync_joint_contacts_3d_pub(&mut self, blocked: HashSet<SolidEntityPair3D>, stepping: bool, transitions: &mut Vec<Transition>) {
        self.sync_joint_contacts_3d(blocked, stepping, transitions);
    }

    fn joint_handle(&self, owner: JointOwner3D) -> Option<ImpulseJointHandle> {
        let handle = self.joints.entity_to_joints.get(&owner)?.handle;
        (self.joints.joint_to_owner.get(&handle) == Some(&owner) && self.impulse_joint_set.get(handle).is_some()).then_some(handle)
    }

    /// Drop invalid joints before any rigid bodies are removed. Valid pairs retain their auto frames.
    pub(crate) fn cleanup_invalid_joints_3d(&mut self, world: &mut World, frames: &mut HashMap<Entity, TransformFrame3D>) -> Vec<PendingJoint3D> {
        if self.joints.entity_to_joints.is_empty()
            && self.joints.broken_joints.is_empty()
            && self.joints.reactions.is_empty()
            && self.joints.diagnostics.is_empty()
            && !has_any_joint_3d(world)
        {
            return Vec::new();
        }
        let mut query = world.query_filtered::<(Entity, Option<&HierarchyOrder>),
            Or<(With<FixedJoint3D>, With<HingeJoint3D>, With<DistanceJoint3D>, With<SpringJoint3D>, With<PrismaticJoint3D>, With<ConfigurableJoint3D>)>>();
        let mut owners: Vec<_> = query.iter(world).map(|(entity, order)| (order.map_or(u32::MAX, |order| order.0), entity)).collect();
        me_base::sort::sort_unstable_by_key(&mut owners, |&(order, entity)| (order, entity.to_bits()));
        let previous_diagnostics = std::mem::take(&mut self.joints.diagnostics);
        let mut pending = Vec::new();
        let mut retained = HashSet::new();
        let mut valid_broken = HashSet::new();
        for (_, entity) in owners {
            for kind in ALL_JOINT_KINDS_3D {
                let owner = (entity, kind);
                let Some(settings) = JointSettings3D::get(world, owner) else { continue; };
                let mut wake_owner = false;
                let next = resolve_joint(world, owner, &settings, frames, self.joints.entity_to_joints.get(&owner), &mut |code| {
                    if self.joints.diagnostics.insert((owner, code)) && !previous_diagnostics.contains(&(owner, code)) {
                        tracing::warn!(?entity, ?kind, "{code:?}");
                        wake_owner |= matches!(code, JointDiagnosticKind3D::JointSelfConnection3D | JointDiagnosticKind3D::JointConnectedBodyMissing3D);
                    }
                });
                if wake_owner && let Some(handle) = self.body_handle(entity) { self.wake_joint_bodies([handle]); }
                if let Some(next) = next {
                    if self.joints.broken_joints.get(&owner) == Some(&next.target) {
                        valid_broken.insert(owner);
                    } else {
                        self.joints.broken_joints.remove(&owner);
                        if self.joints.entity_to_joints.get(&owner).is_some_and(|old| old.joint.target == next.target)
                            && self.joint_handle(owner).is_some() { retained.insert(owner); }
                        pending.push(next);
                    }
                }
            }
        }
        self.joints.broken_joints.retain(|owner, _| valid_broken.contains(owner));
        self.joints.reactions.retain(|owner, _| valid_broken.contains(owner) || retained.contains(owner)
            || pending.iter().any(|next| next.owner == *owner));
        let mut removed: Vec<_> = self.joints.entity_to_joints.keys().copied().filter(|owner| !retained.contains(owner)).collect();
        me_base::sort::sort_unstable_by_key(&mut removed, |&(entity, kind)| (order_key(&self.orders, entity), kind));
        for owner in removed {
            let Some(old) = self.joints.entity_to_joints.remove(&owner) else { continue; };
            self.joints.joint_to_owner.remove(&old.handle);
            if let Some(joint) = self.impulse_joint_set.remove(old.handle, true) {
                self.wake_joint_bodies([joint.body1(), joint.body2()]);
            }
        }
        pending
    }

    /// Move retained edges before Rapier removes the old body's attached joints.
    pub(crate) fn rebind_body_joints_3d(&mut self, old: RigidBodyHandle, new: RigidBodyHandle) {
        let mut joints: Vec<_> = self.impulse_joint_set.attached_joints(old)
            .map(|(_, _, handle, joint)| (handle, joint.body1(), joint.body2())).collect();
        me_base::sort::sort_unstable_by_key(&mut joints, |(handle, ..)| {
            self.joints.joint_to_owner.get(handle).map_or(((u32::MAX, u64::MAX), JointKind3D::Fixed), |&(entity, kind)| (order_key(&self.orders, entity), kind))
        });
        for (handle, b, a) in joints {
            let b = if b == old { new } else { b };
            let a = if a == old { new } else { a };
            if self.impulse_joint_set.set_bodies(handle, b, a, true).is_some() {
                self.wake_joint_bodies([b, a]);
            }
        }
    }

    pub(crate) fn sync_joints_3d(&mut self, pending: Vec<PendingJoint3D>, stepping: bool, transitions: &mut Vec<Transition>) {
        let mut blocked = HashSet::new();
        for mut next in pending {
            let (owner, kind) = next.owner;
            let [Some(a), Some(b)] = [self.body_handle(owner), self.body_handle(next.target)] else { continue; };
            if !next.collide_connected { blocked.insert(solid_pair_3d(owner, next.target)); }
            if let Some(binding) = self.joints.entity_to_joints.get_mut(&next.owner) {
                let old = &binding.joint;
                let input_changed = old.collide_connected != next.collide_connected
                    || !old.geometry.settings_eq(&next.geometry)
                    || pose_changed(old.geometry.local_a, next.geometry.local_a)
                    || pose_changed(old.geometry.local_b, next.geometry.local_b);
                if input_changed {
                    if let Some(joint) = self.impulse_joint_set.get_mut(binding.handle, true) {
                        joint.data = joint_data(kind, &next);
                    }
                } else {
                    // Runtime gizmos report the exact frames the solver is using.
                    next.geometry.local_a = old.geometry.local_a;
                    next.geometry.local_b = old.geometry.local_b;
                }
                binding.joint = next;
                if input_changed { self.wake_joint_bodies([b, a]); }
            } else {
                let handle = self.impulse_joint_set.insert(b, a, joint_data(kind, &next), true);
                self.joints.joint_to_owner.insert(handle, next.owner);
                self.joints.entity_to_joints.insert(next.owner, JointBinding3D { handle, joint: next });
                self.wake_joint_bodies([b, a]);
            }
        }
        self.sync_joint_contacts_3d(blocked, stepping, transitions);
    }

    fn wake_joint_bodies(&mut self, handles: impl IntoIterator<Item = RigidBodyHandle>) {
        for handle in handles {
            if let Some(body) = self.rigid_body_set.get_mut(handle).filter(|body| !body.is_fixed()) { body.wake_up(true); }
        }
    }

    pub(crate) fn blocks_solid_contact_3d(&self, a: Entity, b: Entity) -> bool {
        self.joints.blocked_contacts.contains(&solid_pair_3d(a, b))
    }

    fn sync_joint_contacts_3d(&mut self, blocked: HashSet<SolidEntityPair3D>, stepping: bool, transitions: &mut Vec<Transition>) {
        if stepping { self.overlaps.suppress_solids(&blocked, transitions); }
        let previous = std::mem::replace(&mut self.joints.blocked_contacts, blocked);
        let mut dirty: Vec<_> = self.joints.blocked_contacts.symmetric_difference(&previous).flat_map(|&(a, b)| [a, b]).collect();
        me_base::sort::sort_unstable_by_key(&mut dirty, |&entity| order_key(&self.orders, entity));
        dirty.dedup();
        for entity in dirty {
            let Some(handle) = self.collider_handle(entity) else { continue; };
            let collider = &mut self.collider_set[handle];
            if !collider.is_sensor() {
                // Invalidate stationary contact pairs when only joint filtering changed.
                let groups = collider.collision_groups();
                collider.set_collision_groups(InteractionGroups::none());
                collider.set_collision_groups(groups);
            }
        }
    }
}

pub(crate) fn has_any_joint_3d(world: &World) -> bool {
    crate::has_live_component::<FixedJoint3D>(world)
        || crate::has_live_component::<HingeJoint3D>(world)
        || crate::has_live_component::<DistanceJoint3D>(world)
        || crate::has_live_component::<SpringJoint3D>(world)
        || crate::has_live_component::<PrismaticJoint3D>(world)
        || crate::has_live_component::<ConfigurableJoint3D>(world)
}

fn resolve_joint(world: &mut World, owner: JointOwner3D, settings: &JointSettings3D, frames: &mut HashMap<Entity, TransformFrame3D>,
    previous: Option<&JointBinding3D>, warn: &mut impl FnMut(JointDiagnosticKind3D)) -> Option<PendingJoint3D> {
    use JointDiagnosticKind3D::*;
    let target = match settings.connected_body {
        RuntimeBodyBinding::Unassigned => return None,
        RuntimeBodyBinding::Missing(_) => {
            if settings.enabled { warn(JointConnectedBodyMissing3D); }
            return None;
        }
        RuntimeBodyBinding::Entity { entity, stable_id } => {
            if world.get_entity(entity).is_err() {
                let missing = RuntimeBodyBinding::Missing(stable_id);
                crate::reflect_macros::set_missing_connected_body!(world, owner.0, JointKind3D, owner.1, missing,
                    Fixed => FixedJoint3D,
                    Hinge => HingeJoint3D,
                    Distance => DistanceJoint3D,
                    Spring => SpringJoint3D,
                    Prismatic => PrismaticJoint3D,
                    Configurable => ConfigurableJoint3D,
                );
                if settings.enabled { warn(JointConnectedBodyMissing3D); }
                return None;
            }
            entity
        }
    };
    if !settings.enabled { return None; }
    if target == owner.0 { warn(JointSelfConnection3D); return None; }
    let Some(host_body) = world.get::<RigidBody3D>(owner.0) else { warn(JointHostNoRigidBody3D); return None; };
    let Some(target_body) = world.get::<RigidBody3D>(target) else { warn(JointConnectedBodyNoRigidBody3D); return None; };
    if !host_body.enabled || !target_body.enabled { return None; }
    let mut resolve_frame = |entity| {
        if frames.get(&entity).is_some_and(|frame| !frame.active) { return None; }
        match live_frame(world, entity, frames) {
            Some(frame) => frame.active.then_some(frame),
            None => { warn(DegenerateJointScale3D); None }
        }
    };
    let [a, b] = [resolve_frame(owner.0)?, resolve_frame(target)?];
    let locked = previous.filter(|previous| previous.joint.target == target).and_then(|previous| previous.joint.geometry.alignment);
    let geometry = JointGeometry3D::new(settings, a, Some(b), locked, warn).or_else(|| { warn(InvalidJointAnchor3D); None })?;
    Some(PendingJoint3D { owner, target, auto: settings.auto, collide_connected: settings.collide_connected, geometry })
}

fn joint_data(kind: JointKind3D, next: &PendingJoint3D) -> GenericJoint {
    let geometry = &next.geometry;
    match kind {
        JointKind3D::Configurable => build_configurable_joint(next),
        JointKind3D::Fixed => FixedJointBuilder::new().local_frame1(geometry.local_b).local_frame2(geometry.local_a)
            .contacts_enabled(next.collide_connected).build().into(),
        JointKind3D::Hinge => {
            let mut hinge = GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES)
                .local_frame1(geometry.local_b).local_frame2(geometry.local_a).contacts_enabled(next.collide_connected);
            if let Some(limits) = geometry.limits {
                hinge = hinge.limits(JointAxis::AngX, [limits.min_angle_deg.to_radians(), limits.max_angle_deg.to_radians()]);
            }
            if let Some(motor) = geometry.motor.filter(|motor| motor.max_torque > 0.0) {
                hinge = hinge.motor_model(JointAxis::AngX, MotorModel::ForceBased)
                    .motor_velocity(JointAxis::AngX, motor.target_speed_deg.to_radians(), DEFAULT_VELOCITY_MOTOR_FACTOR)
                    .motor_max_force(JointAxis::AngX, motor.max_torque);
            }
            hinge.build()
        }
        JointKind3D::Distance => {
            let d = geometry.target_distance.unwrap_or(1.0).max(0.0);
            if d <= 1e-5 {
                GenericJointBuilder::new(JointAxesMask::LIN_AXES)
                    .local_frame1(geometry.local_b)
                    .local_frame2(geometry.local_a)
                    .contacts_enabled(next.collide_connected)
                    .build()
            } else if geometry.max_distance_only {
                RopeJointBuilder::new(d)
                    .local_anchor1(geometry.local_b.translation)
                    .local_anchor2(geometry.local_a.translation)
                    .contacts_enabled(next.collide_connected)
                    .build()
                    .into()
            } else {
                GenericJointBuilder::new(JointAxesMask::empty())
                    .coupled_axes(JointAxesMask::LIN_AXES)
                    .motor_model(JointAxis::LinX, MotorModel::AccelerationBased)
                    .motor_position(JointAxis::LinX, d, 1.0e6, 1.0e4)
                    .motor_max_force(JointAxis::LinX, f32::MAX)
                    .local_anchor1(geometry.local_b.translation)
                    .local_anchor2(geometry.local_a.translation)
                    .contacts_enabled(next.collide_connected)
                    .build()
            }
        }
        JointKind3D::Spring => {
            let rest = geometry.target_distance.unwrap_or(1.0).max(0.0);
            let (stiffness, damping, model) = geometry.spring_params.unwrap_or((100.0, 10.0, JointSpringModel::ForceBased));
            if stiffness <= 0.0 && damping <= 0.0 {
                GenericJointBuilder::new(JointAxesMask::empty())
                    .local_anchor1(geometry.local_b.translation)
                    .local_anchor2(geometry.local_a.translation)
                    .contacts_enabled(next.collide_connected)
                    .build()
            } else {
                SpringJointBuilder::new(rest, stiffness, damping)
                    .spring_model(model.to_rapier_3d())
                    .local_anchor1(geometry.local_b.translation)
                    .local_anchor2(geometry.local_a.translation)
                    .contacts_enabled(next.collide_connected)
                    .build()
                    .into()
            }
        }
        JointKind3D::Prismatic => {
            let mut prismatic = GenericJointBuilder::new(JointAxesMask::LOCKED_PRISMATIC_AXES)
                .local_frame1(geometry.local_b)
                .local_frame2(geometry.local_a)
                .contacts_enabled(next.collide_connected);
            if let Some(limits) = geometry.linear_limits {
                prismatic = prismatic.limits(JointAxis::LinX, [limits.min_distance, limits.max_distance]);
            }
            if let Some(motor) = geometry.linear_motor.filter(|motor| motor.max_force > 0.0) {
                prismatic = prismatic.motor_model(JointAxis::LinX, MotorModel::ForceBased)
                    .motor_velocity(JointAxis::LinX, motor.target_speed, DEFAULT_VELOCITY_MOTOR_FACTOR)
                    .motor_max_force(JointAxis::LinX, motor.max_force);
            }
            prismatic.build()
        }
    }
}
