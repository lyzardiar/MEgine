//! Closed-form two-bone IK in the rig XY plane.
use me_base::{Mat4, Vec2};

pub const IK_BONE_EPS: f32 = 1e-5;
pub const IK_SINGULAR_DET_EPS: f32 = 1e-8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveError { ZeroLengthBone, NonFinite }

#[derive(Clone, Copy)]
pub struct Plane2D {
    pub x: Vec2,
    pub y: Vec2,
    pub origin: Vec2,
}

impl From<Mat4> for Plane2D {
    fn from(matrix: Mat4) -> Self {
        Self { x: matrix.x_axis.truncate().truncate(), y: matrix.y_axis.truncate().truncate(), origin: matrix.w_axis.truncate().truncate() }
    }
}

impl Plane2D {
    pub fn determinant(self) -> f32 { self.x.perp_dot(self.y) }

    pub fn inverse_vector(self, vector: Vec2) -> Option<Vec2> {
        let det = self.determinant();
        if !det.is_finite() || det.abs() < IK_SINGULAR_DET_EPS { return None; }
        let local = Vec2::new(vector.perp_dot(self.y), self.x.perp_dot(vector)) / det;
        local.is_finite().then_some(local)
    }

    pub fn inverse_point(self, point: Vec2) -> Option<Vec2> { self.inverse_vector(point - self.origin) }
}

pub fn wrap_180(angle: f32) -> f32 {
    let angle = angle % 360.0;
    if angle > 180.0 { angle - 360.0 } else if angle < -180.0 { angle + 360.0 } else { angle }
}

pub fn blend_angle(from: f32, delta: f32, weight: f32) -> f32 {
    if weight == 0.0 { return from; }
    wrap_180(from + weight * wrap_180(delta))
}

fn signed_angle(from: Vec2, to: Vec2, sign: f32) -> f32 {
    let from = from.normalize();
    let to = to.normalize();
    let cross = from.perp_dot(to);
    let dot = from.dot(to);
    if dot < 0.0 && cross.abs() <= 1e-7 { sign * std::f32::consts::PI } else { cross.atan2(dot) }
}

/// Returns rig-space root and mid rotation increments in degrees.
pub fn solve_two_bone(root: Vec2, mid: Vec2, tip: Vec2, target: Vec2, bend_sign: f32) -> Result<[f32; 2], SolveError> {
    let upper = mid - root;
    let lower = tip - mid;
    let ray = target - root;
    let (a, b, d) = (upper.length(), lower.length(), ray.length());
    if ![a, b, d, bend_sign].into_iter().all(f32::is_finite) { return Err(SolveError::NonFinite); }
    if a < IK_BONE_EPS || b < IK_BONE_EPS { return Err(SolveError::ZeroLengthBone); }
    let (desired_upper, desired_lower) = if d < IK_BONE_EPS {
        (upper, -(upper / a) * b)
    } else {
        let axis = ray / d;
        if d >= a + b {
            (axis * a, axis * b)
        } else if d <= (a - b).abs() {
            let axis = if a >= b { axis } else { -axis };
            (axis * a, -axis * b)
        } else {
            let (a64, b64, d64) = (f64::from(a), f64::from(b), f64::from(d));
            let cos = (((a64 - b64) * (a64 + b64) + d64 * d64) / (2.0 * a64 * d64)).clamp(-1.0, 1.0);
            let upper = a * (cos as f32 * axis - bend_sign * (1.0 - cos * cos).sqrt() as f32 * axis.perp());
            (upper, ray - upper)
        }
    };
    let root_delta = signed_angle(upper, desired_upper, bend_sign);
    let mid_delta = signed_angle(Vec2::from_angle(root_delta).rotate(lower), desired_lower, bend_sign);
    let result = [root_delta.to_degrees(), mid_delta.to_degrees()];
    if result.into_iter().all(f32::is_finite) { Ok(result) } else { Err(SolveError::NonFinite) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ik2d_closed_form_and_shortest_arc() {
        let cases = [
            (Vec2::X, Vec2::new(2.0, 0.0), Vec2::ONE, 1.0, [0.0, 90.0]),
            (Vec2::X, Vec2::new(2.0, 0.0), Vec2::ONE, -1.0, [90.0, -90.0]),
            (Vec2::NEG_Y, 2.0 * Vec2::NEG_Y, Vec2::new(1.0, -1.0), 1.0, [0.0, 90.0]),
            (Vec2::X, 2.0 * Vec2::X, Vec2::new(3.0, 4.0), 1.0, [53.1301, 0.0]),
            (2.0 * Vec2::X, 3.0 * Vec2::X, 0.5 * Vec2::X, 1.0, [0.0, 180.0]),
            (Vec2::X, 3.0 * Vec2::X, 0.5 * Vec2::X, 1.0, [180.0, 180.0]),
            (Vec2::X, 2.0 * Vec2::X, Vec2::ZERO, -1.0, [0.0, -180.0]),
        ];
        for (mid, tip, target, sign, expected) in cases {
            let result = solve_two_bone(Vec2::ZERO, mid, tip, target, sign).unwrap();
            assert!(result.into_iter().zip(expected).all(|(out, want)| (out - want).abs() < 1e-4), "{result:?}");
        }
        assert_eq!(solve_two_bone(Vec2::ZERO, Vec2::ZERO, Vec2::X, Vec2::Y, 1.0), Err(SolveError::ZeroLengthBone));
        assert_eq!(blend_angle(170.0, -340.0, 0.5), 180.0);
        assert_eq!(blend_angle(-0.0, 90.0, 0.0).to_bits(), (-0.0_f32).to_bits());
        let reflected = Plane2D { x: -2.0 * Vec2::X, y: 3.0 * Vec2::Y, origin: Vec2::ONE };
        assert_eq!(reflected.determinant().signum(), -1.0);
        assert_eq!(reflected.inverse_point(Vec2::new(-1.0, 4.0)), Some(Vec2::ONE));
        let double = Plane2D { x: -reflected.x, ..reflected };
        assert_eq!(double.determinant().signum(), 1.0);
        assert!(Plane2D { x: Vec2::ZERO, ..double }.inverse_point(Vec2::ONE).is_none());
    }
}
