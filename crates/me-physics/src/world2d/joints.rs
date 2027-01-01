use super::PhysicsWorld2D;
use crate::{
    DistanceJoint2D, EffectiveJointGizmo2D, FixedJoint2D, HingeJoint2D, JointKind2D,
    PhysicsEvents2D, PrismaticJoint2D, RigidBody2D, RuntimeBodyBinding, SpringJoint2D,
    events2d::{ColliderPair, SolidEntityPair, order_key, solid_entity_pair},
    joints2d_math::{
        JointGeometry, JointSettings, effective_distance_2d, effective_limits,
        effective_linear_limits, effective_linear_motor, effective_motor,
        effective_spring_damping, effective_spring_stiffness, wrap_joint_angle_2d,
    },
    transforms2d::{HierarchyTransform, TransformFrame, hierarchy_transform},
};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Or, With, World};
use rapier2d::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

type JointOwner = (Entity, JointKind2D);

const ALL_JOINT_KINDS: [JointKind2D; 5] = [
    JointKind2D::Fixed,
    JointKind2D::Hinge,
    JointKind2D::Distance,
    JointKind2D::Spring,
    JointKind2D::Prismatic,
];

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
    InvalidJointAxis2D,
    InvalidJointDistance2D,
    InvalidJointSpring2D,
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

macro_rules! joint_handle_getters_2d {
    ($($method:ident => $kind:ident),* $(,)?) => {
        $(pub fn $method(&self, entity: Entity) -> Option<ImpulseJointHandle> {
            self.joint_handle((entity, JointKind2D::$kind))
        })*
    };
}

macro_rules! set_missing_connected_body_2d {
    ($world:expr, $owner:expr, $kind:expr, $missing:expr, $($variant:ident => $ty:ty),* $(,)?) => {
        match $kind {
            $(JointKind2D::$variant => if let Some(mut j) = $world.get_mut::<$ty>($owner) { j.connected_body = $missing; })*
        }
    };
}

impl PhysicsWorld2D {
    pub fn joint_count(&self) -> usize { self.impulse_joint_set.len() }

    joint_handle_getters_2d! {
        fixed_joint_handle => Fixed,
        hinge_joint_handle => Hinge,
        distance_joint_handle => Distance,
        spring_joint_handle => Spring,
        prismatic_joint_handle => Prismatic,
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

    pub fn joint_distance(&self, entity: Entity, kind: JointKind2D) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.joint_handle((entity, kind))?)?;
        let frame_b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let frame_a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some((frame_a.translation - frame_b.translation).length())
    }

    pub fn prismatic_position(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.prismatic_joint_handle(entity)?)?;
        let frame_b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let frame_a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        let axis_b = frame_b.rotation * Vector::X;
        Some((frame_a.translation - frame_b.translation).dot(axis_b))
    }

    pub fn prismatic_speed(&self, entity: Entity) -> Option<f32> {
        let joint = self.impulse_joint_set.get(self.prismatic_joint_handle(entity)?)?;
        let body_b = self.rigid_body_set.get(joint.body1())?;
        let body_a = self.rigid_body_set.get(joint.body2())?;
        let frame_b = *body_b.position() * joint.data.local_frame1;
        let frame_a = *body_a.position() * joint.data.local_frame2;
        let axis_b = frame_b.rotation * Vector::X;
        let vel_a = body_a.velocity_at_point(frame_a.translation);
        let vel_b = body_b.velocity_at_point(frame_b.translation);
        Some((vel_a - vel_b).dot(axis_b))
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
        if !has_joint::<FixedJoint2D>(world)
            && !has_joint::<HingeJoint2D>(world)
            && !has_joint::<DistanceJoint2D>(world)
            && !has_joint::<SpringJoint2D>(world)
            && !has_joint::<PrismaticJoint2D>(world)
            && self.joints.entity_to_joints.is_empty()
            && self.joints.diagnostics.is_empty()
        {
            return Vec::new();
        }
        let mut query = world.query_filtered::<
            (Entity, Option<&HierarchyOrder>),
            Or<(With<FixedJoint2D>, With<HingeJoint2D>, With<DistanceJoint2D>, With<SpringJoint2D>, With<PrismaticJoint2D>)>,
        >();
        let mut owners: Vec<_> = query.iter(world).map(|(entity, order)| (order.map_or(u32::MAX, |order| order.0), entity)).collect();
        me_base::sort::sort_by_key(&mut owners, |&(order, entity)| (order, entity.to_bits()));

        let previous_diagnostics = std::mem::take(&mut self.joints.diagnostics);
        let mut pending = Vec::new();
        let mut retained = HashSet::new();
        for (_, entity) in owners {
            for kind in ALL_JOINT_KINDS {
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
                let Some(geometry) = JointGeometry::new(settings, frames[0], Some(frames[1]), locked) else {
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
            let Some(binding) = self.joints.entity_to_joints.remove(&owner) else { continue; };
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
                let Some(previous) = self.impulse_joint_set.get(binding.handle) else { continue; };
                if joint_data_changed(&previous.data, &data) {
                    if let Some(joint) = self.impulse_joint_set.get_mut(binding.handle, true) {
                        joint.data = data;
                    }
                    binding.joint = next;
                    self.wake_joint_bodies([a, b]);
                } else {
                    // Keep the exact applied offsets for the runtime gizmo and the new auto-lock state.
                    binding.joint.geometry.alignment = next.geometry.alignment;
                    binding.joint.settings.base.auto_configure_connected_anchor = next.settings.base.auto_configure_connected_anchor;
                    binding.joint.settings.auto_configure_distance = next.settings.auto_configure_distance;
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
        set_missing_connected_body_2d!(world, owner, kind, missing,
            Fixed => FixedJoint2D,
            Hinge => HingeJoint2D,
            Distance => DistanceJoint2D,
            Spring => SpringJoint2D,
            Prismatic => PrismaticJoint2D,
        );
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
    if matches!(kind, JointKind2D::Fixed | JointKind2D::Hinge | JointKind2D::Prismatic) && !base.reference_angle_deg.is_finite() {
        warn(InvalidJointReferenceAngle2D);
    }
    if kind == JointKind2D::Prismatic {
        let axis = me_base::Vec2::from_array(settings.local_axis);
        if !axis.is_finite() || axis.length_squared() <= 1e-12 { warn(InvalidJointAxis2D); }
    }
    if let Some(distance) = settings.target_distance {
        if !distance.is_finite() || distance < 0.0 { warn(InvalidJointDistance2D); }
        settings.target_distance = Some(effective_distance_2d(distance));
    }
    if let Some(mut spring) = settings.spring {
        if !spring.stiffness.is_finite() || spring.stiffness < 0.0 || !spring.damping.is_finite() || spring.damping < 0.0 {
            warn(InvalidJointSpring2D);
        }
        spring.stiffness = effective_spring_stiffness(spring.stiffness);
        spring.damping = effective_spring_damping(spring.damping);
        settings.spring = Some(spring);
    }
    if let Some(limits) = settings.limits {
        if !limits.min_angle_deg.is_finite() || !limits.max_angle_deg.is_finite() { warn(InvalidJointLimits2D); }
        settings.limits = Some(effective_limits(limits));
    }
    if let Some(motor) = settings.motor {
        if !motor.max_torque.is_finite() || !motor.target_speed_deg.is_finite() { warn(InvalidJointMotor2D); }
        settings.motor = Some(effective_motor(motor));
    }
    if let Some(limits) = settings.linear_limits {
        if !limits.min_distance.is_finite() || !limits.max_distance.is_finite() { warn(InvalidJointLimits2D); }
        settings.linear_limits = Some(effective_linear_limits(limits));
    }
    if let Some(motor) = settings.linear_motor {
        if !motor.max_force.is_finite() || !motor.target_speed.is_finite() { warn(InvalidJointMotor2D); }
        settings.linear_motor = Some(effective_linear_motor(motor));
    }
    Some((target, settings, frames))
}

fn joint_data(settings: JointSettings, geometry: JointGeometry, kind: JointKind2D) -> GenericJoint {
    let collide = settings.base.collide_connected;
    // Rapier measures frame2 (host A) relative to frame1 (connected B).
    match kind {
        JointKind2D::Fixed => {
            let mut data: GenericJoint = FixedJointBuilder::new().into();
            data.local_frame1 = Pose::new(geometry.scaled_anchor_b, geometry.frame1_angle);
            data.local_frame2 = Pose::new(geometry.scaled_anchor_a, geometry.frame2_angle);
            data.set_contacts_enabled(collide);
            data
        }
        JointKind2D::Hinge => {
            let mut hinge = RevoluteJointBuilder::new();
            if let Some(limits) = settings.limits {
                hinge = hinge.limits([limits.min_angle_deg.to_radians(), limits.max_angle_deg.to_radians()]);
            }
            if let Some(motor) = settings.motor {
                hinge = hinge.motor_model(MotorModel::ForceBased).motor_velocity(motor.target_speed_deg.to_radians(), 1.0).motor_max_force(motor.max_torque);
            }
            let mut data: GenericJoint = hinge.into();
            data.local_frame1 = Pose::new(geometry.scaled_anchor_b, geometry.frame1_angle);
            data.local_frame2 = Pose::new(geometry.scaled_anchor_a, geometry.frame2_angle);
            data.set_contacts_enabled(collide);
            data
        }
        JointKind2D::Distance => {
            let d = geometry.target_distance.unwrap_or(1.0).max(0.0);
            if d <= 1e-5 {
                GenericJointBuilder::new(JointAxesMask::LIN_AXES)
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build()
            } else if settings.max_distance_only {
                RopeJointBuilder::new(d)
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build()
                    .into()
            } else {
                GenericJointBuilder::new(JointAxesMask::empty())
                    .coupled_axes(JointAxesMask::LIN_AXES)
                    .motor_model(JointAxis::LinX, MotorModel::AccelerationBased)
                    .motor_position(JointAxis::LinX, d, 1.0e6, 1.0e4)
                    .motor_max_force(JointAxis::LinX, f32::MAX)
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build()
            }
        }
        JointKind2D::Spring => {
            let rest = geometry.target_distance.unwrap_or(1.0).max(0.0);
            let Some(spring) = settings.spring else {
                return GenericJointBuilder::new(JointAxesMask::empty())
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build();
            };
            if spring.stiffness <= 0.0 && spring.damping <= 0.0 {
                GenericJointBuilder::new(JointAxesMask::empty())
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build()
            } else {
                SpringJointBuilder::new(rest, spring.stiffness, spring.damping)
                    .spring_model(spring.model.to_rapier_2d())
                    .local_anchor1(geometry.scaled_anchor_b)
                    .local_anchor2(geometry.scaled_anchor_a)
                    .contacts_enabled(collide)
                    .build()
                    .into()
            }
        }
        JointKind2D::Prismatic => {
            let mut builder = GenericJointBuilder::new(JointAxesMask::LOCKED_PRISMATIC_AXES)
                .local_frame1(Pose::new(geometry.scaled_anchor_b, geometry.frame1_angle))
                .local_frame2(Pose::new(geometry.scaled_anchor_a, geometry.frame2_angle))
                .contacts_enabled(collide);
            if let Some(limits) = settings.linear_limits {
                builder = builder.limits(JointAxis::LinX, [limits.min_distance, limits.max_distance]);
            }
            if let Some(motor) = settings.linear_motor.filter(|m| m.max_force > 0.0) {
                builder = builder
                    .motor_model(JointAxis::LinX, MotorModel::ForceBased)
                    .motor_velocity(JointAxis::LinX, motor.target_speed, 1.0e6)
                    .motor_max_force(JointAxis::LinX, motor.max_force);
            }
            builder.build()
        }
    }
}

fn joint_data_changed(previous: &GenericJoint, next: &GenericJoint) -> bool {
    const EPSILON: f32 = 1e-6;
    let differs = |a: f32, b: f32| (a - b).abs() > EPSILON;
    let frames_differ = [previous.local_frame1, previous.local_frame2].into_iter().zip([next.local_frame1, next.local_frame2]).any(|(a, b)| {
        (a.translation - b.translation).abs().max_element() > EPSILON || (a.rotation.inverse() * b.rotation).angle().abs() > EPSILON
    });
    let axis_changed = |axis: JointAxis| {
        let limits_differ = previous.limits(axis).zip(next.limits(axis))
            .is_some_and(|(a, b)| differs(a.min, b.min) || differs(a.max, b.max));
        let motor_differ = previous.motor(axis).zip(next.motor(axis)).is_some_and(|(a, b)| {
            differs(a.target_pos, b.target_pos)
                || differs(a.target_vel, b.target_vel)
                || differs(a.stiffness, b.stiffness)
                || differs(a.damping, b.damping)
                || differs(a.max_force, b.max_force)
                || a.model != b.model
        });
        limits_differ || motor_differ
    };
    previous.contacts_enabled() != next.contacts_enabled()
        || previous.locked_axes != next.locked_axes
        || previous.coupled_axes != next.coupled_axes
        || previous.limit_axes != next.limit_axes
        || previous.motor_axes != next.motor_axes
        || frames_differ
        || axis_changed(JointAxis::AngX)
        || axis_changed(JointAxis::LinX)
}
