//! Rapier 3D builder, telemetry, reaction computation, and break enforcement for configurable joints.

use crate::events2d::order_key;
use crate::joints3d_configurable::{
    ConfigurableSettings3D, JointAngularLimit3D, JointDrive3D, JointLinearLimit3D, JointMotion3D,
    JointReaction3D, orthonormal_frame_3d, validate_configurable_axes,
};
use crate::joints3d_math::{AutoAlignment3D, JointDiagnosticKind3D, JointGeometry3D, JointOwner3D};
use crate::joints3d_sync::PendingJoint3D;
use crate::transforms3d::TransformFrame3D;
use crate::{JointKind3D, PhysicsWorld3D};
use me_base::{EulerRot, Mat3, Quat, Vec3};
use me_ecs::Entity;
use rapier3d::dynamics::SpringCoefficients;
use rapier3d::prelude::*;

const LIN_AXES: [JointAxis; 3] = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ];
const ANG_AXES: [JointAxis; 3] = [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];
const LIN_MASKS: [JointAxesMask; 3] = [JointAxesMask::LIN_X, JointAxesMask::LIN_Y, JointAxesMask::LIN_Z];
const ANG_MASKS: [JointAxesMask; 3] = [JointAxesMask::ANG_X, JointAxesMask::ANG_Y, JointAxesMask::ANG_Z];

pub(crate) fn sanitize_configurable(
    mut s: ConfigurableSettings3D,
    warn: &mut impl FnMut(JointDiagnosticKind3D),
) -> ConfigurableSettings3D {
    use JointDiagnosticKind3D::*;
    for i in 0..3 {
        let lim = s.linear_limits[i];
        let min = if lim.min.is_finite() { lim.min } else { -1.0 };
        let max = if lim.max.is_finite() { lim.max } else { 1.0 };
        let fixed = JointLinearLimit3D { min, max: max.max(min) };
        if fixed != lim {
            warn(InvalidJointLimits3D);
        }
        s.linear_limits[i] = fixed;

        let ang = s.angular_limits[i];
        let min_deg = if ang.min_deg.is_finite() { ang.min_deg.clamp(-180.0, 180.0) } else { -45.0 };
        let max_deg = if ang.max_deg.is_finite() { ang.max_deg.clamp(-180.0, 180.0) } else { 45.0 };
        let fixed = JointAngularLimit3D { min_deg, max_deg: max_deg.max(min_deg) };
        if fixed != ang {
            warn(InvalidJointLimits3D);
        }
        s.angular_limits[i] = fixed;

        s.linear_drives[i] = sanitize_drive(s.linear_drives[i], warn);
        s.angular_drives[i] = sanitize_drive(s.angular_drives[i], warn);

        if !s.target_position[i].is_finite() {
            s.target_position[i] = 0.0;
            warn(InvalidJointAnchor3D);
        }
        if !s.target_velocity[i].is_finite() {
            s.target_velocity[i] = 0.0;
            warn(InvalidJointMotor3D);
        }
        if !s.target_rotation_deg[i].is_finite() {
            s.target_rotation_deg[i] = 0.0;
            warn(InvalidJointRotation3D);
        }
        if !s.target_angular_velocity_deg[i].is_finite() {
            s.target_angular_velocity_deg[i] = 0.0;
            warn(InvalidJointMotor3D);
        }
    }
    if !s.limit_stiffness.is_finite() || s.limit_stiffness < 0.0 {
        s.limit_stiffness = 0.0;
        warn(InvalidJointSpring3D);
    }
    if !s.limit_damping.is_finite() || s.limit_damping < 0.0 {
        s.limit_damping = 0.0;
        warn(InvalidJointSpring3D);
    }
    if !s.break_force.is_finite() || s.break_force < 0.0 {
        s.break_force = 0.0;
        warn(InvalidJointMotor3D);
    }
    if !s.break_torque.is_finite() || s.break_torque < 0.0 {
        s.break_torque = 0.0;
        warn(InvalidJointMotor3D);
    }
    s
}

fn sanitize_drive(drive: JointDrive3D, warn: &mut impl FnMut(JointDiagnosticKind3D)) -> JointDrive3D {
    let fixed = JointDrive3D {
        stiffness: if drive.stiffness.is_finite() { drive.stiffness.max(0.0) } else { 0.0 },
        damping: if drive.damping.is_finite() { drive.damping.max(0.0) } else { 0.0 },
        max_force: if drive.max_force.is_finite() { drive.max_force.max(0.0) } else { 0.0 },
        model: drive.model,
    };
    if fixed != drive {
        warn(JointDiagnosticKind3D::InvalidJointMotor3D);
    }
    fixed
}

pub(crate) fn align_configurable_frames(
    auto: bool,
    a: TransformFrame3D,
    frame_b: TransformFrame3D,
    has_b: bool,
    raw: ConfigurableSettings3D,
    locked: Option<AutoAlignment3D>,
    world_anchor_a: Vec3,
    warn: &mut impl FnMut(JointDiagnosticKind3D),
) -> Option<(Quat, Quat, [f32; 3], Option<AutoAlignment3D>, ConfigurableSettings3D)> {
    let settings = sanitize_configurable(raw, warn);
    let rot_a = resolve_frame_rotation(settings.axes[0], settings.secondary_axes[0], a, warn);
    let alignment = if auto && has_b {
        Some(match locked.filter(|item| item.has_anchor_b()) {
            Some(alignment) => alignment,
            None => {
                let zero_b = (frame_b.rotation.conjugate() * a.rotation * rot_a).normalize();
                let axis_b = zero_b * Vec3::X;
                let unscaled_b = axis_b / frame_b.signed_scale;
                let authored_b = if unscaled_b.is_finite() && unscaled_b.length_squared() > 0.0 {
                    unscaled_b.normalize()
                } else {
                    Vec3::X
                };
                let anchor_b = crate::joints3d_math::unscaled_anchor(frame_b, world_anchor_a)?;
                AutoAlignment3D::new_full(anchor_b, authored_b.to_array(), zero_b)
            }
        })
    } else {
        None
    };
    let (rot_b, axis_b) = match alignment {
        Some(item) => (item.rotation(), item.axis_b()),
        None => {
            let rot_b = resolve_frame_rotation(settings.axes[1], settings.secondary_axes[1], frame_b, warn);
            let axis_b = (rot_b * Vec3::X).to_array();
            (rot_b, axis_b)
        }
    };
    Some((rot_a, rot_b, axis_b, alignment, settings))
}

fn resolve_frame_rotation(
    primary: [f32; 3],
    secondary: [f32; 3],
    frame: TransformFrame3D,
    warn: &mut impl FnMut(JointDiagnosticKind3D),
) -> Quat {
    if !validate_configurable_axes(primary, secondary) {
        warn(JointDiagnosticKind3D::InvalidJointAxis3D);
    }
    let norm_or_raw = |axis: [f32; 3]| {
        let v = Vec3::from_array(axis);
        let max = v.abs().max_element();
        if v.is_finite() && max > 0.0 {
            let scaled = v / max;
            let len = scaled.length();
            if len.is_finite() && len > 0.0 {
                return scaled / len;
            }
        }
        v
    };
    let scaled_p = (norm_or_raw(primary) * frame.signed_scale).to_array();
    let scaled_s = (norm_or_raw(secondary) * frame.signed_scale).to_array();
    orthonormal_frame_3d(scaled_p, scaled_s).unwrap_or(Quat::IDENTITY)
}

fn inv_inertia_local(rb: &RigidBody, r_rot: Mat3) -> Mat3 {
    if rb.is_fixed() {
        return Mat3::ZERO;
    }
    let ii = rb.mass_properties().effective_world_inv_inertia;
    let world_inv_i = Mat3::from_cols(
        Vec3::new(ii.m11, ii.m12, ii.m13),
        Vec3::new(ii.m12, ii.m22, ii.m23),
        Vec3::new(ii.m13, ii.m23, ii.m33),
    );
    r_rot.transpose() * world_inv_i * r_rot
}

fn is_simd_eligible_joint(data: &GenericJoint) -> bool {
    (data.motor_axes & !data.locked_axes).is_empty()
        && (data.limit_axes & data.coupled_axes).is_empty()
}

/// Rapier 0.36 `staged_island_solver::joints` minimum color size for SIMD batching
/// (`JOINT_BATCH * LAYOUT_REF_WORKERS / 2 = 16 * 8 / 2 = 64`).
const RAPIER_SIMD_MIN_COLOR_JOINTS: usize = 64;

pub(crate) fn build_configurable_joint(next: &PendingJoint3D) -> GenericJoint {
    let geometry = &next.geometry;
    let Some(s) = geometry.configurable.as_deref() else {
        return GenericJointBuilder::new(JointAxesMask::empty())
            .local_frame1(geometry.local_b)
            .local_frame2(geometry.local_a)
            .contacts_enabled(next.collide_connected)
            .build();
    };
    let mut locked = JointAxesMask::empty();
    for i in 0..3 {
        if s.linear_motions[i] == JointMotion3D::Locked {
            locked |= LIN_MASKS[i];
        }
        if s.angular_motions[i] == JointMotion3D::Locked {
            locked |= ANG_MASKS[i];
        }
    }
    let mut joint = GenericJoint::new(locked);
    joint.set_local_frame1(geometry.local_b);
    joint.set_local_frame2(geometry.local_a);
    joint.set_contacts_enabled(next.collide_connected);

    for i in 0..3 {
        let lin_motion = s.linear_motions[i];
        if lin_motion == JointMotion3D::Limited {
            let lim = s.linear_limits[i];
            joint.set_limits(LIN_AXES[i], [lim.min, lim.max]);
        }
        let lin_drive = s.linear_drives[i];
        if lin_motion != JointMotion3D::Locked && lin_drive.is_active() && lin_drive.max_force > 0.0 {
            joint.set_motor_model(LIN_AXES[i], lin_drive.model.to_rapier_3d());
            joint.set_motor(
                LIN_AXES[i],
                s.target_position[i],
                s.target_velocity[i],
                lin_drive.stiffness,
                lin_drive.damping,
            );
            joint.set_motor_max_force(LIN_AXES[i], lin_drive.max_force);
        }

        let ang_motion = s.angular_motions[i];
        if ang_motion == JointMotion3D::Limited {
            let lim = s.angular_limits[i];
            joint.set_limits(ANG_AXES[i], [lim.min_deg.to_radians(), lim.max_deg.to_radians()]);
        }
        let ang_drive = s.angular_drives[i];
        if ang_motion != JointMotion3D::Locked && ang_drive.is_active() && ang_drive.max_force > 0.0 {
            joint.set_motor_model(ANG_AXES[i], ang_drive.model.to_rapier_3d());
            joint.set_motor(
                ANG_AXES[i],
                s.target_rotation_deg[i].to_radians(),
                s.target_angular_velocity_deg[i].to_radians(),
                ang_drive.stiffness,
                ang_drive.damping,
            );
            joint.set_motor_max_force(ANG_AXES[i], ang_drive.max_force);
        }
    }

    if s.limit_stiffness > 0.0 || s.limit_damping > 0.0 {
        let nat_freq = if s.limit_stiffness > 0.0 { s.limit_stiffness } else { 1.0e6 };
        let damp_ratio = if s.limit_damping > 0.0 { s.limit_damping } else { 1.0 };
        let _ = joint.set_softness(SpringCoefficients::new(nat_freq, damp_ratio));
    }
    joint
}

pub(crate) fn joint_break_thresholds(geometry: &JointGeometry3D) -> (f32, f32) {
    geometry
        .configurable
        .as_deref()
        .map_or((0.0, 0.0), |s| (s.break_force, s.break_torque))
}

impl PhysicsWorld3D {
    pub fn configurable_joint_handle(&self, entity: Entity) -> Option<ImpulseJointHandle> {
        self.joint_handle_public((entity, JointKind3D::Configurable))
    }

    /// Position of host anchor A expressed in connected joint frame B.
    pub fn configurable_linear_offset(&self, entity: Entity) -> Option<[f32; 3]> {
        let joint = self.impulse_joint_set.get(self.configurable_joint_handle(entity)?)?;
        let b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        Some((b.rotation.conjugate() * (a.translation - b.translation)).to_array())
    }

    /// Orientation of host joint frame A relative to connected joint frame B, in XYZ Euler degrees.
    pub fn configurable_angular_offset_deg(&self, entity: Entity) -> Option<[f32; 3]> {
        let joint = self.impulse_joint_set.get(self.configurable_joint_handle(entity)?)?;
        let b = *self.rigid_body_set.get(joint.body1())?.position() * joint.data.local_frame1;
        let a = *self.rigid_body_set.get(joint.body2())?.position() * joint.data.local_frame2;
        let rel = (b.rotation.conjugate() * a.rotation).normalize();
        let (rx, ry, rz) = rel.to_euler(EulerRot::XYZ);
        Some([rx.to_degrees(), ry.to_degrees(), rz.to_degrees()])
    }

    /// Latest solver reaction force/torque and breakage state for a configurable joint.
    pub fn configurable_reaction(&self, entity: Entity) -> Option<JointReaction3D> {
        self.joints.reaction((entity, JointKind3D::Configurable))
    }

    /// Clears a joint's broken state so the next sync or physics step re-creates it.
    pub fn reset_broken_joint_3d(&mut self, entity: Entity, kind: JointKind3D) {
        self.joints.reset_broken((entity, kind));
    }

    /// Reads post-step solver impulses, updates reaction telemetry, and enforces break thresholds.
    pub(crate) fn update_joint_reactions_3d(
        &mut self,
        dt: f32,
        transitions: &mut Vec<crate::events3d::Transition>,
    ) {
        if !self.joints.has_active_joints() {
            return;
        }
        let substeps = self.integration_parameters.num_solver_iterations.max(1) as f32;
        let inv_dt = if dt.is_finite() && dt > 1e-6 { substeps / dt } else { 0.0 };
        let mut owners: Vec<(JointOwner3D, ImpulseJointHandle, f32, f32)> = self
            .joints
            .active_reaction_candidates()
            .collect();
        if owners.is_empty() {
            return;
        }
        me_base::sort::sort_unstable_by_key(&mut owners, |&((entity, kind), ..)| {
            (order_key(&self.orders, entity), kind)
        });
        let awake_simd_eligible_count = self
            .impulse_joint_set
            .iter()
            .filter(|(_, joint)| {
                let awake = self.rigid_body_set.get(joint.body1()).is_some_and(|b| b.is_dynamic() && !b.is_sleeping())
                    || self.rigid_body_set.get(joint.body2()).is_some_and(|b| b.is_dynamic() && !b.is_sleeping());
                awake && is_simd_eligible_joint(&joint.data)
            })
            .count();
        let simd_possible = awake_simd_eligible_count >= RAPIER_SIMD_MIN_COLOR_JOINTS;
        let mut broken = Vec::new();
        for (owner, handle, break_force, break_torque) in owners {
            let Some(joint) = self.impulse_joint_set.get(handle) else { continue; };
            let lin_locked = Vec3::new(joint.impulses[0], joint.impulses[1], joint.impulses[2]);
            let lin = Vec3::new(
                lin_locked.x + joint.data.limits[0].impulse + joint.data.motors[0].impulse,
                lin_locked.y + joint.data.limits[1].impulse + joint.data.motors[1].impulse,
                lin_locked.z + joint.data.limits[2].impulse + joint.data.motors[2].impulse,
            );
            // Rapier's `lock_angular` uses `diff_conj1_2_tr` (0.5x angular Jacobian),
            // whereas angular limits and motors use unit axis Jacobians.
            let ang_locked = Vec3::new(
                0.5 * joint.impulses[3],
                0.5 * joint.impulses[4],
                0.5 * joint.impulses[5],
            );
            let ang_raw = Vec3::new(
                ang_locked.x + joint.data.limits[3].impulse + joint.data.motors[3].impulse,
                ang_locked.y + joint.data.limits[4].impulse + joint.data.motors[4].impulse,
                ang_locked.z + joint.data.limits[5].impulse + joint.data.motors[5].impulse,
            );
            // Scalar Rapier emits locked angular rows before locked linear rows, leaving
            // `ang_locked` in the inertia-weighted orthogonalized frame; recover anchor
            // torque via `r_eff x F_locked` across both bodies. When Rapier batches 64+
            // SIMD-eligible joints in one color, linear rows run first so `ang_locked`
            // already captures the anchor moment — guard against double-counting it.
            let mut ang_anchor = -ang_raw;
            let locked = joint.data.locked_axes;
            if locked.intersects(JointAxesMask::ANG_AXES) && locked.intersects(JointAxesMask::LIN_AXES)
                && let (Some(rb1), Some(rb2)) = (self.rigid_body_set.get(joint.body1()), self.rigid_body_set.get(joint.body2()))
            {
                let frame1 = *rb1.position() * joint.data.local_frame1;
                let frame1_rot = frame1.rotation;
                let world_anchor1 = frame1.translation;
                let world_anchor2 = (*rb2.position() * joint.data.local_frame2).translation;
                let inv_rot = frame1_rot.conjugate();
                let r1_local = inv_rot * (world_anchor1 - rb1.center_of_mass());
                let r2_local = inv_rot * (world_anchor2 - rb2.center_of_mass());
                let r_rot = Mat3::from_quat(frame1_rot);
                let inv_i1 = inv_inertia_local(rb1, r_rot);
                let inv_i2 = inv_inertia_local(rb2, r_rot);
                let sum_inv_i = inv_i1 + inv_i2;
                let r_eff = if sum_inv_i.determinant().abs() > 1e-12 {
                    sum_inv_i.inverse() * (inv_i1 * r1_local + inv_i2 * r2_local)
                } else {
                    Vec3::ZERO
                };
                let moment = r_eff.cross(lin_locked);
                let mut moment_locked = Vec3::ZERO;
                if locked.contains(JointAxesMask::ANG_X) { moment_locked.x = moment.x; }
                if locked.contains(JointAxesMask::ANG_Y) { moment_locked.y = moment.y; }
                if locked.contains(JointAxesMask::ANG_Z) { moment_locked.z = moment.z; }
                let m_len_sq = moment_locked.length_squared();
                let simd_already_applied = simd_possible
                    && is_simd_eligible_joint(&joint.data)
                    && m_len_sq > 1e-6
                    && (-ang_locked).dot(moment_locked) > 0.5 * m_len_sq;
                if !simd_already_applied {
                    ang_anchor += moment_locked;
                }
            }
            let force = if lin.is_finite() { lin.length() * inv_dt } else { 0.0 };
            let torque = if ang_anchor.is_finite() { ang_anchor.length() * inv_dt } else { 0.0 };
            let is_broken = (break_force > 0.0 && force > break_force)
                || (break_torque > 0.0 && torque > break_torque);
            self.joints.set_reaction(owner, JointReaction3D { force, torque, broken: is_broken });
            if is_broken {
                broken.push(owner);
            }
        }
        if !broken.is_empty() {
            for owner in broken {
                if let Some((body1, body2)) = self.break_joint_3d(owner) {
                    self.wake_joint_bodies_pub([body1, body2]);
                }
            }
            let blocked = self.active_blocked_contacts_3d();
            self.sync_joint_contacts_3d_pub(blocked, true, transitions);
        }
    }
}
