use super::{PhysicsWorld2D, RelativeJoint2D, RelativeJointDiagnostic2D, RelativeJointReport2D};
use crate::wrap_relative_joint_angle_2d;
use me_base::Vec2;
use rapier2d::prelude::*;

#[derive(Clone, Copy, Default)]
struct DriveBody {
    linear: Vec2,
    angular: f32,
    inv_mass: Vec2,
    inv_inertia: f32,
}

impl DriveBody {
    fn new(body: &RigidBody, dt: f32) -> Self {
        if body.is_fixed() { return Self::default(); }
        if body.is_kinematic() {
            let positions = RigidBodyPosition { position: *body.position(), next_position: *body.next_position() };
            let velocity = positions.interpolate_velocity(dt.recip(), body.local_center_of_mass());
            return Self { linear: velocity.linvel, angular: velocity.angvel, ..Self::default() };
        }
        let mass = body.mass_properties();
        Self { linear: body.linvel(), angular: body.angvel(), inv_mass: mass.effective_inv_mass, inv_inertia: mass.effective_world_inv_inertia }
    }
}

impl PhysicsWorld2D {
    pub(super) fn drive_relative_joint(&mut self, a: RigidBodyHandle, b: Option<RigidBodyHandle>, joint: RelativeJoint2D, dt: f32,
        report: &mut RelativeJointReport2D) -> [Option<RigidBodyHandle>; 2] {
        let handles = [Some(a), b];
        let mut angular_driven = [None; 2];
        let ends = handles.map(|handle| handle.map(|handle| &self.rigid_body_set[handle]));
        let [pa, pb] = ends.map(|body| body.map_or(Pose::IDENTITY, |body| *body.position()));
        let bias = f64::from(joint.correction_factor) / f64::from(dt);
        let mut motion = ends.map(|body| body.map_or(DriveBody::default(), |body| DriveBody::new(body, dt)));
        if joint.max_force > 0.0 {
            let goal = pb * Vec2::from_array(joint.linear_offset);
            let points = [pa.translation, goal];
            let tangents = std::array::from_fn(|i| ends[i].map_or(Vec2::ZERO, |body| (points[i] - body.center_of_mass()).perp()));
            match linear_drive(motion, tangents, goal - pa.translation, bias, f64::from(joint.max_force) * f64::from(dt)) {
                Some((impulse, linear, angular)) => {
                    report.linear_impulse = impulse;
                    if impulse != Vec2::ZERO {
                        for (i, handle) in handles.into_iter().enumerate() {
                            if let Some(handle) = handle {
                                if motion[i].inv_mass != Vec2::ZERO { self.rigid_body_set[handle].set_linvel(linear[i], true); }
                                if motion[i].inv_inertia != 0.0 && angular[i] != motion[i].angular {
                                    self.rigid_body_set[handle].set_angvel(angular[i], true);
                                    angular_driven[i] = Some(handle);
                                }
                            }
                            motion[i].angular = angular[i];
                        }
                    }
                }
                None => report.diagnostics.push(RelativeJointDiagnostic2D::InvalidLinearDrive),
            }
        }
        if joint.max_torque > 0.0 {
            let error = wrap_relative_joint_angle_2d(pb.rotation.angle() + joint.angular_offset_deg.to_radians() - pa.rotation.angle());
            match angular_drive(motion, error, bias, f64::from(joint.max_torque) * f64::from(dt)) {
                Some((impulse, angular)) => {
                    report.angular_impulse = impulse;
                    if impulse != 0.0 {
                        for (i, handle) in handles.into_iter().enumerate() {
                            if let Some(handle) = handle && motion[i].inv_inertia != 0.0 {
                                self.rigid_body_set[handle].set_angvel(angular[i], true);
                                angular_driven[i] = Some(handle);
                            }
                        }
                    }
                }
                None => report.diagnostics.push(RelativeJointDiagnostic2D::InvalidAngularDrive),
            }
        }
        angular_driven
    }
}

// Solve and validate both endpoints before writing either velocity. Use wider arithmetic
// for the matrix, the magnitude cap and velocity sums, then check the stored precision.
fn linear_drive(bodies: [DriveBody; 2], t: [Vec2; 2], error: Vec2, bias: f64, cap: f64) -> Option<(Vec2, [Vec2; 2], [f32; 2])> {
    let [a, b] = bodies;
    let [ax, ay] = t[0].to_array().map(f64::from);
    let [bx, by] = t[1].to_array().map(f64::from);
    let [a_inertia, b_inertia] = [a.inv_inertia, b.inv_inertia].map(f64::from);
    let mx = f64::from(a.inv_mass.x) + f64::from(b.inv_mass.x);
    let my = f64::from(a.inv_mass.y) + f64::from(b.inv_mass.y);
    let xx = mx + a_inertia * ax * ax + b_inertia * bx * bx;
    let yy = my + a_inertia * ay * ay + b_inertia * by * by;
    let xy = a_inertia * ax * ay + b_inertia * bx * by;
    let determinant = mx * yy + my * (xx - mx) + a_inertia * b_inertia * (ax * by - ay * bx).powi(2);
    let rhs = b.linear.as_dvec2() - a.linear.as_dvec2() + t[1].as_dvec2() * f64::from(b.angular)
        - t[0].as_dvec2() * f64::from(a.angular) + error.as_dvec2() * bias;
    if !determinant.is_finite() || !rhs.is_finite() { return None; }
    let mut impulse = Vec2::ZERO;
    if determinant > 0.0 {
        let x = (yy * rhs.x - xy * rhs.y) / determinant;
        let y = (xx * rhs.y - xy * rhs.x) / determinant;
        let length = x.hypot(y);
        if !length.is_finite() { return None; }
        let scale = if length > cap { cap / length } else { 1.0 };
        impulse = Vec2::new((x * scale) as f32, (y * scale) as f32);
    }
    let signed = [impulse.as_dvec2(), -impulse.as_dvec2()];
    let linear = std::array::from_fn(|i| (bodies[i].linear.as_dvec2() + bodies[i].inv_mass.as_dvec2() * signed[i]).as_vec2());
    let angular = std::array::from_fn(|i| (f64::from(bodies[i].angular) + f64::from(bodies[i].inv_inertia) * t[i].as_dvec2().dot(signed[i])) as f32);
    (impulse.is_finite() && linear.iter().all(|velocity| velocity.is_finite()) && angular.iter().all(|velocity| velocity.is_finite()))
        .then_some((impulse, linear, angular))
}

fn angular_drive(bodies: [DriveBody; 2], error: f32, bias: f64, cap: f64) -> Option<(f32, [f32; 2])> {
    let [a, b] = bodies;
    let denominator = f64::from(a.inv_inertia) + f64::from(b.inv_inertia);
    let rhs = f64::from(b.angular) - f64::from(a.angular) + f64::from(error) * bias;
    if !denominator.is_finite() || !rhs.is_finite() { return None; }
    let impulse = if denominator > 0.0 { (rhs / denominator).clamp(-cap, cap) as f32 } else { 0.0 };
    let signed = [impulse, -impulse];
    let angular = std::array::from_fn(|i| (f64::from(bodies[i].angular) + f64::from(bodies[i].inv_inertia) * f64::from(signed[i])) as f32);
    (impulse.is_finite() && angular.iter().all(|velocity| velocity.is_finite())).then_some((impulse, angular))
}
