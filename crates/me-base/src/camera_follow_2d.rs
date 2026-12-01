//! Continuous f64 camera follow and integer reference-grid bounds.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowBounds2D {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl FollowBounds2D {
    /// Normalize authored bounds and report whether a non-finite corner was repaired.
    pub fn from_authored(min: [f32; 2], max: [f32; 2]) -> (Self, bool) {
        let repaired = min.into_iter().chain(max).any(|value| !value.is_finite());
        let min = min.map(|value| finite_or(value, -10.0));
        let max = max.map(|value| finite_or(value, 10.0));
        (Self { min: [min[0].min(max[0]), min[1].min(max[1])], max: [min[0].max(max[0]), min[1].max(max[1])] }, repaired)
    }

    pub fn clamp_center(self, center: [f64; 2], half_extents: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|axis| {
            let lo = self.min[axis] + half_extents[axis];
            let hi = self.max[axis] - half_extents[axis];
            if lo <= hi { center[axis].clamp(lo, hi) } else { self.midpoint(axis) }
        })
    }

    /// Clamp integer edges inward or center the view when the integer interval is empty.
    pub fn reference_edges(self, center: [f64; 2], size: [u32; 2], ppu: u32) -> [f64; 2] {
        let ppu = f64::from(ppu);
        [0, 1].map(|axis| {
            let span = f64::from(size[axis]);
            let offset = if axis == 0 { -span * 0.5 } else { span * 0.5 };
            let lo = (self.min[axis] * ppu).ceil() + if axis == 1 { span } else { 0.0 };
            let hi = (self.max[axis] * ppu).floor() - if axis == 0 { span } else { 0.0 };
            if lo <= hi { (center[axis] * ppu + offset).round().clamp(lo, hi) }
            else { (self.midpoint(axis) * ppu + offset).round() }
        })
    }

    fn midpoint(self, axis: usize) -> f64 { 0.5 * (self.min[axis] + self.max[axis]) }
}

#[derive(Clone, Copy, Debug)]
pub struct SanitizedFollowParams2D {
    pub offset: [f64; 2],
    dead_zone_half: [f64; 2],
    damping: [f64; 2],
    pub teleport_distance: f64,
}

impl SanitizedFollowParams2D {
    pub fn new(offset: [f32; 2], dead_zone: [f32; 2], damping: [f32; 2], teleport_distance: f32) -> Self {
        let nonnegative = |value| finite_or(value, 0.0).max(0.0);
        Self {
            offset: offset.map(|value| finite_or(value, 0.0)),
            dead_zone_half: dead_zone.map(|value| nonnegative(value) * 0.5),
            damping: damping.map(nonnegative),
            teleport_distance: nonnegative(teleport_distance),
        }
    }

    pub fn anchor(self, target: [f64; 2]) -> [f64; 2] { [target[0] + self.offset[0], target[1] + self.offset[1]] }

    pub fn teleported(self, before: [f64; 2], after: [f64; 2]) -> bool {
        self.teleport_distance > 0.0 && (after[0] - before[0]).hypot(after[1] - before[1]) >= self.teleport_distance
    }

    pub fn step(self, center: [f64; 2], target: [f64; 2], dt: f64) -> [f64; 2] {
        let anchor = self.anchor(target);
        [0, 1].map(|axis| {
            let delta = anchor[axis] - center[axis];
            let half = self.dead_zone_half[axis];
            let overflow = delta - delta.clamp(-half, half);
            let tau = self.damping[axis];
            let alpha = if tau <= 1e-5 { 1.0 } else { -(-dt / tau).exp_m1() };
            center[axis] + alpha * overflow
        })
    }
}

fn finite_or(value: f32, fallback: f64) -> f64 { if value.is_finite() { f64::from(value) } else { fallback } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_follow_dead_zone_damping_and_subpixel_tail() {
        let params = SanitizedFollowParams2D::new([0.0; 2], [2.0, 1.0], [0.1; 2], 0.0);
        let mut center = [0.0; 2];
        for frame in 1..=150 {
            center = params.step(center, [0.1 * f64::from(frame.min(60)), 0.0], 1.0 / 60.0);
            match frame {
                1..=10 => assert_eq!(center, [0.0; 2]),
                11 => assert!((center[0] - 0.01535183).abs() < 1e-7),
                60 => assert!((center[0] - 4.44874429).abs() < 1e-7),
                82 => assert_eq!((center[0] * 32.0 - 160.0).round(), 0.0),
                _ => {}
            }
        }
        assert_eq!(center.map(|v| v as f32), [5.0, 0.0]);
    }

    #[test]
    fn camera_follow_independent_bounds_and_fractional_reference_edges() {
        let (bounds, repaired) = FollowBounds2D::from_authored([20.02, 3.0], [0.01, -1.0]);
        assert!(!repaired);
        let half = [5.0, 2.8125];
        let left = bounds.clamp_center([-100.0; 2], half);
        let right = bounds.clamp_center([100.0; 2], half);
        assert_eq!(bounds.reference_edges(left, [320, 180], 32), [1.0, 122.0]);
        assert_eq!(bounds.reference_edges(right, [320, 180], 32), [320.0, 122.0]);
        let (small, repaired) = FollowBounds2D::from_authored([-0.125, f32::NAN], [0.125, f32::INFINITY]);
        assert!(repaired);
        assert_eq!(small.reference_edges([100.0, 0.0], [5, 3], 4), [-3.0, 2.0]);
    }

    #[test]
    fn camera_follow_clamp_feedback_releases_boundary_on_reversal() {
        let params = SanitizedFollowParams2D::new([0.0; 2], [2.0, 1.0], [0.1; 2], 8.0);
        let bounds = FollowBounds2D::from_authored([-8.0, -1.0], [12.0, 3.0]).0;
        let mut center = [7.0, 1.0];
        for _ in 0..30 {
            center = bounds.clamp_center(params.step(center, [16.0, 8.0], 1.0 / 60.0), [5.0, 2.8125]);
        }
        assert_eq!(center, [7.0, 1.0]);
        center = bounds.clamp_center(params.step(center, [5.0, 1.0], 1.0 / 60.0), [5.0, 2.8125]);
        assert!((center[0] - 6.84648172).abs() < 1e-7);
        assert_eq!(center[1], 1.0);
        assert!(params.teleported([0.0, 0.0], [0.0, 8.0]));
    }
}
