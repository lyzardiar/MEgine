use super::{PhysicsWorld2D, WheelJoint2D, WheelJointDiagnostic2D, WheelJointFrame2D, WheelJointReport2D, WheelJointStatus2D};
use crate::wheel_joint2d::suspension_axis;
use me_base::{DVec2, Vec2};
use rapier2d::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Default)]
struct Velocity {
    linear: DVec2,
    angular: f64,
}

#[derive(Clone, Copy)]
struct Endpoint {
    initial: Velocity,
    predicted: Velocity,
    inv_mass: DVec2,
    inv_inertia: f64,
    undamp_linear: f64,
    undamp_angular: f64,
}

impl Endpoint {
    fn new(body: &RigidBody, gravity: Vec2, dt: f32) -> Self {
        let initial = Velocity { linear: body.linvel().as_dvec2(), angular: f64::from(body.angvel()) };
        if !body.is_dynamic() {
            let predicted = match body.body_type() {
                RigidBodyType::KinematicPositionBased => {
                    let positions = RigidBodyPosition { position: *body.position(), next_position: *body.next_position() };
                    let velocity = positions.interpolate_velocity(dt.recip(), body.local_center_of_mass());
                    Velocity { linear: velocity.linvel.as_dvec2(), angular: f64::from(velocity.angvel) }
                }
                RigidBodyType::KinematicVelocityBased => initial,
                _ => Velocity::default(),
            };
            return Self { initial, predicted, inv_mass: DVec2::ZERO, inv_inertia: 0.0, undamp_linear: 1.0, undamp_angular: 1.0 };
        }
        let mass = body.mass_properties();
        let inv_mass = mass.effective_inv_mass.as_dvec2();
        let inv_inertia = f64::from(mass.effective_world_inv_inertia);
        let dt = f64::from(dt);
        let force = body.user_force().as_dvec2() + gravity.as_dvec2() * mass.effective_mass().as_dvec2() * f64::from(body.gravity_scale());
        let undamp_linear = 1.0 + dt * f64::from(body.linear_damping());
        let undamp_angular = 1.0 + dt * f64::from(body.angular_damping());
        let predicted = Velocity { linear: (initial.linear + dt * force * inv_mass) / undamp_linear,
            angular: (initial.angular + dt * f64::from(body.user_torque()) * inv_inertia) / undamp_angular };
        Self { initial, predicted, inv_mass, inv_inertia, undamp_linear, undamp_angular }
    }

    fn before_rapier(self, candidate: Velocity) -> Option<(Vec2, f32)> {
        let linear = (self.initial.linear + (candidate.linear - self.predicted.linear) * self.undamp_linear).as_vec2();
        let angular = (self.initial.angular + (candidate.angular - self.predicted.angular) * self.undamp_angular) as f32;
        (linear.is_finite() && angular.is_finite() && candidate.linear.as_vec2().is_finite() && (candidate.angular as f32).is_finite()).then_some((linear, angular))
    }
}

pub(super) struct Rows {
    report: usize,
    handles: [RigidBodyHandle; 2],
    arms: [DVec2; 2],
    axis: DVec2,
    displacement: DVec2,
    joint: WheelJoint2D,
    impulses: [f64; 3],
    failed: bool,
}

impl Rows {
    pub(super) fn new(physics: &PhysicsWorld2D, report: usize, handles: [RigidBodyHandle; 2], frames: [WheelJointFrame2D; 2], joint: WheelJoint2D) -> Self {
        let anchor_a = frames[0].world_anchor_wide(joint.local_anchor_a);
        let anchor_b = frames[1].world_anchor_wide(joint.local_anchor_b);
        // Use the same instantaneous world point for both arms so B's rotation also rotates the axis reference.
        let arms = handles.map(|handle| anchor_a - physics.rigid_body_set[handle].center_of_mass().as_dvec2());
        Self { report, handles, arms, axis: suspension_axis(frames[1], joint), displacement: anchor_a - anchor_b, joint, impulses: [0.0; 3], failed: false }
    }

    fn solve(&mut self, mut v: [Velocity; 2], bodies: [Endpoint; 2], dt: f64) -> Option<[Velocity; 2]> {
        let frequency = f64::from(self.joint.frequency_hz);
        for (i, axis) in [self.axis.perp(), self.axis].into_iter().enumerate() {
            if i == 1 && frequency == 0.0 { continue; }
            let cross = self.arms.map(|arm| arm.perp_dot(axis));
            let w: f64 = (0..2).map(|i| axis.dot(bodies[i].inv_mass * axis) + bodies[i].inv_inertia * cross[i].powi(2)).sum();
            if w <= 0.0 { continue; }
            let speed = (v[0].linear - v[1].linear).dot(axis) + v[0].angular * cross[0] - v[1].angular * cross[1];
            let x = axis.dot(self.displacement);
            let delta = if i == 0 {
                -(speed + x / dt) / w
            } else {
                let omega = std::f64::consts::TAU * frequency;
                // Multiply through by w to avoid forming an unbounded effective mass.
                let stiffness = omega * omega;
                let damping = 2.0 * f64::from(self.joint.damping_ratio) * omega;
                let softness = dt * (damping + dt * stiffness);
                -(self.impulses[1] * w + dt * stiffness * x + softness * speed) / ((1.0 + softness) * w)
            };
            self.impulses[i] += delta;
            for (i, signed) in [delta, -delta].into_iter().enumerate() {
                v[i].linear += signed * bodies[i].inv_mass * axis;
                v[i].angular += signed * bodies[i].inv_inertia * cross[i];
            }
        }
        let w = bodies[0].inv_inertia + bodies[1].inv_inertia;
        if self.joint.motor_enabled && self.joint.max_motor_torque > 0.0 && w > 0.0 {
            let cap = f64::from(self.joint.max_motor_torque) * dt;
            let target = f64::from(self.joint.target_speed_deg_per_sec).to_radians();
            let next = (self.impulses[2] + (target - (v[0].angular - v[1].angular)) / w).clamp(-cap, cap);
            let delta = next - self.impulses[2];
            self.impulses[2] = next;
            v[0].angular += bodies[0].inv_inertia * delta;
            v[1].angular -= bodies[1].inv_inertia * delta;
        }
        (self.impulses.iter().all(|&impulse| (impulse as f32).is_finite())
            && (0..2).all(|i| bodies[i].before_rapier(v[i]).is_some())).then_some(v)
    }
}

impl PhysicsWorld2D {
    pub(super) fn solve_wheel_rows(&mut self, rows: &mut [Rows], reports: &mut [WheelJointReport2D], dt: f32) {
        if rows.is_empty() { return; }
        let mut endpoints = HashMap::new();
        for row in rows.iter() {
            for handle in row.handles {
                endpoints.entry(handle).or_insert_with(|| Endpoint::new(&self.rigid_body_set[handle], self.gravity, dt));
            }
        }
        let mut velocities = HashMap::with_capacity(endpoints.len());
        // Rapier owns contact solving and integration. Stage wheel rows against the fixed-step velocity prediction
        // and pass the resulting velocity deltas to Rapier before its pipeline advances the bodies.
        'solve: loop {
            velocities.extend(endpoints.iter().map(|(&handle, body)| (handle, body.predicted)));
            for row in rows.iter_mut() { row.impulses = [0.0; 3]; }
            for _ in 0..self.integration_parameters.num_solver_iterations.max(1) {
                for row in rows.iter_mut().filter(|row| !row.failed) {
                    let candidate = row.handles.map(|handle| velocities[&handle]);
                    let bodies = row.handles.map(|handle| endpoints[&handle]);
                    let Some(next) = row.solve(candidate, bodies, f64::from(dt)) else {
                        row.failed = true;
                        let report = &mut reports[row.report];
                        report.status = WheelJointStatus2D::SolveUnavailable;
                        report.diagnostics.push(WheelJointDiagnostic2D::SolveUnavailable);
                        // Rebuild the staged state without this row, including impulses from prior iterations.
                        continue 'solve;
                    };
                    velocities.extend(row.handles.into_iter().zip(next));
                }
            }
            break;
        }
        for row in rows.iter().filter(|row| !row.failed) { reports[row.report].impulses = row.impulses.map(|impulse| impulse as f32); }
        let mut handles: Vec<_> = endpoints.keys().copied().collect();
        handles.sort_unstable_by_key(|handle| handle.into_raw_parts());
        for handle in handles {
            let body = &mut self.rigid_body_set[handle];
            if !body.is_dynamic() { continue; }
            if let Some((linear, angular)) = endpoints[&handle].before_rapier(velocities[&handle]) {
                if linear != body.linvel() { body.set_linvel(linear, true); }
                if angular != body.angvel() { body.set_angvel(angular, true); }
            }
        }
    }
}
