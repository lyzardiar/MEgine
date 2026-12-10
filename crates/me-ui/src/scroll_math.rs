//! Local Y-up geometry for rectangular masks and scroll views.

use crate::rect_layout::CanvasRect;
use me_base::Vec2;

/// Apply [left, bottom, right, top] in the node's unrotated local coordinates.
/// Push the result into `CanvasClip` with the node's inverse transform. `None`
/// means an empty subtree. Intersect with the original rect for UiImage clipping.
pub fn padded_mask_rect(rect: CanvasRect, padding: [f32; 4], clip_to_original: bool) -> Option<CanvasRect> {
    if !valid_rect(rect) { return None; }
    let [l, b, r, t] = padding.map(|v| if v.is_finite() { v } else { 0.0 });
    let mut padded = CanvasRect { min: [rect.min[0] + l, rect.min[1] + b], max: [rect.max[0] - r, rect.max[1] - t] };
    if clip_to_original {
        for i in 0..2 {
            padded.min[i] = padded.min[i].max(rect.min[i]);
            padded.max[i] = padded.max[i].min(rect.max[i]);
        }
    }
    valid_rect(padded).then_some(padded)
}

fn valid_rect(rect: CanvasRect) -> bool {
    (0..2).all(|i| rect.min[i].is_finite() && rect.max[i].is_finite() && rect.min[i] < rect.max[i])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollMovement {
    #[default]
    Clamped,
    Unrestricted,
}

#[derive(Clone, Copy, Debug)]
pub struct ScrollBounds {
    axes: [ScrollAxis; 2],
    movement: ScrollMovement,
}

#[derive(Clone, Copy, Debug, Default)]
struct ScrollAxis {
    start: f64,
    travel: f64,
    low: f64,
    high: f64,
    enabled: bool,
}

impl ScrollBounds {
    /// Both rectangles are in viewport-local coordinates. Returned deltas are
    /// in the same space, so callers can transform them into the content parent's space.
    pub fn new(viewport: CanvasRect, content: CanvasRect, enabled: [bool; 2], movement: ScrollMovement) -> Self {
        let axes = std::array::from_fn(|i| {
            let [v_min, v_max, c_min, c_max] = [viewport.min[i], viewport.max[i], content.min[i], content.max[i]].map(f64::from);
            if ![v_min, v_max, c_min, c_max].into_iter().all(f64::is_finite) || v_min >= v_max || c_min >= c_max {
                return ScrollAxis::default();
            }
            let leading = v_min - c_min;
            let trailing = v_max - c_max;
            ScrollAxis {
                start: leading,
                travel: ((c_max - c_min) - (v_max - v_min)).max(0.0),
                low: leading.min(trailing),
                high: leading.max(trailing),
                enabled: enabled[i],
            }
        });
        Self { axes, movement }
    }

    pub fn overflow(self) -> Vec2 { Vec2::from_array(self.axes.map(|axis| finite_f32(axis.travel))) }

    /// Apply a viewport-local displacement, pinning each enabled axis to the current geometry.
    /// Fitting content keeps its alignment while inside the viewport, and is brought back
    /// inside if a resize leaves it beyond either edge.
    pub fn clamp_delta(self, delta: Vec2) -> Vec2 {
        Vec2::from_array(std::array::from_fn(|i| self.axis_delta(i, input(delta[i], 0.0))))
    }

    /// Compute the displacement to a target normalized position. A fitting axis
    /// simply clamps its current position. X=0 is left, Y=1 is top.
    pub fn delta_to_normalized(self, target: Vec2) -> Vec2 {
        Vec2::from_array(std::array::from_fn(|i| {
            let axis = self.axes[i];
            let delta = if axis.travel > 0.0 { axis.start - input(target[i], i as f64) * axis.travel } else { 0.0 };
            self.axis_delta(i, delta)
        }))
    }

    pub fn normalized_position(self) -> Vec2 {
        Vec2::from_array(self.normalized_position_f64().map(finite_f32))
    }

    pub fn normalized_position_f64(self) -> [f64; 2] {
        std::array::from_fn(|i| {
            let axis = self.axes[i];
            if axis.travel == 0.0 { return i as f64; }
            let value = axis.start / axis.travel;
            if self.movement == ScrollMovement::Clamped { value.clamp(0.0, 1.0) } else { value }
        })
    }

    /// Solve both writable axes before narrowing. Fitting and disabled axes retain their position.
    pub fn checked_normalized_delta(self, value: [f64; 2]) -> Option<([f64; 2], [f64; 2], [bool; 2])> {
        let writable = self.axes.map(|axis| axis.enabled && axis.travel > 0.0);
        let mut position = self.normalized_position_f64();
        let mut delta = [0.0; 2];
        for i in 0..2 {
            if !writable[i] { continue; }
            let axis = self.axes[i];
            let target = if self.movement == ScrollMovement::Clamped { value[i].clamp(0.0, 1.0) } else { value[i] };
            delta[i] = axis.start - target * axis.travel;
            if !delta[i].is_finite() { return None; }
            position[i] = target;
        }
        Some((delta, position, writable))
    }

    fn axis_delta(self, i: usize, delta: f64) -> f32 {
        let axis = self.axes[i];
        if !axis.enabled { return 0.0; }
        if self.movement == ScrollMovement::Unrestricted { return finite_f32(delta); }
        let delta = if axis.travel > 0.0 { delta } else { 0.0 };
        finite_f32(delta.clamp(axis.low, axis.high))
    }
}

/// Difference of two samples inverse-projected through the same viewport.
pub fn scroll_drag_delta(previous_local: Vec2, current_local: Vec2) -> Vec2 {
    Vec2::from_array(std::array::from_fn(|i| {
        let previous = input(previous_local[i], f64::NAN);
        finite_f32(input(current_local[i], previous) - previous)
    }))
}

/// Translate standard wheel lines into content displacement in viewport-local units.
pub fn scroll_wheel_delta(lines: Vec2, sensitivity: f32) -> Vec2 {
    let sensitivity = input(sensitivity, 24.0).max(0.0);
    Vec2::from_array(lines.to_array().map(|v| finite_f32(-input(v, 0.0) * sensitivity)))
}

fn input(value: f32, default: f64) -> f64 {
    if value.is_finite() { f64::from(value) } else { default }
}

fn finite_f32(value: f64) -> f32 {
    if value.is_nan() { return 0.0; }
    value.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas_clip::CanvasClip;
    use crate::rect_layout::{CanvasScaleSpec, CanvasViewport};
    use me_base::Mat3;

    #[test]
    fn scroll_mask_intersects_mixed_padding_in_rotated_local_space() {
        let outer = CanvasRect { min: [-4.0, -3.0], max: [4.0, 3.0] };
        let padding = [-2.0, 1.0, 1.0, -3.0];
        let extended = padded_mask_rect(outer, padding, false).unwrap();
        assert_eq!(extended, CanvasRect { min: [-6.0, -2.0], max: [3.0, 6.0] });
        let bounded = padded_mask_rect(outer, padding, true).unwrap();
        assert_eq!(bounded, CanvasRect { min: [-4.0, -2.0], max: [3.0, 3.0] });
        let rotation = Mat3::from_angle(std::f32::consts::FRAC_PI_2);
        let mut chain = CanvasClip::default();
        let root = chain.push_rect(None, CanvasRect { min: [-5.0; 2], max: [5.0; 2] }, Some(Mat3::IDENTITY));
        let mask = chain.push_rect(Some(root), extended, Some(rotation.inverse()));
        let visible = |x, y| chain.contains(Some(mask), rotation.transform_point2(Vec2::new(x, y)));
        assert!(visible(-4.5, 0.0));
        assert!(!visible(-5.5, 0.0));
        assert!(!visible(0.0, -2.5));
        assert!(!visible(3.5, 0.0));
    }

    #[test]
    fn scroll_mask_empty_and_nonfinite_padding() {
        let rect = CanvasRect { min: [0.0; 2], max: [8.0, 6.0] };
        assert_eq!(padded_mask_rect(rect, [f32::NAN, 0.0, f32::INFINITY, 0.0], false), Some(rect));
        assert!(padded_mask_rect(rect, [4.0, 0.0, 4.0, 0.0], false).is_none());
        assert!(padded_mask_rect(CanvasRect { max: [0.0, 6.0], ..rect }, [-10.0; 4], false).is_none());
    }

    #[test]
    fn scroll_scaled_drag_wheel_and_exact_boundaries() {
        let viewport = CanvasRect { min: [0.0; 2], max: [460.0, 320.0] };
        let content = CanvasRect { min: [0.0, -320.0], max: [560.0, 320.0] };
        let bounds = ScrollBounds::new(viewport, content, [true; 2], ScrollMovement::Clamped);
        assert_eq!(bounds.normalized_position(), Vec2::Y);
        assert_eq!(bounds.overflow(), Vec2::new(100.0, 320.0));
        assert_eq!(bounds.delta_to_normalized(Vec2::ZERO), Vec2::new(0.0, 320.0));
        assert_eq!(bounds.delta_to_normalized(Vec2::splat(0.5)), Vec2::new(-50.0, 160.0));
        let scaler = CanvasScaleSpec::ScaleWithScreenSize { reference_resolution: [1280.0, 720.0], match_width_or_height: 0.5 };
        for (w, h, px) in [(1280, 720, 160.0), (960, 540, 120.0)] {
            let scale = scaler.solve(CanvasViewport::from_target(w, h, 1.0)).scale_factor;
            let drag = scroll_drag_delta(Vec2::ZERO, Vec2::Y * px / scale);
            assert!((bounds.clamp_delta(drag).y - 160.0).abs() < 0.001);
        }
        let at_middle = CanvasRect { min: [0.0, -160.0], max: [560.0, 480.0] };
        let middle = ScrollBounds::new(viewport, at_middle, [false, true], ScrollMovement::Clamped);
        assert_eq!(middle.normalized_position().y, 0.5);
        let delta = middle.clamp_delta(scroll_wheel_delta(Vec2::new(10.0, -10.0), 32.0));
        assert_eq!(delta, Vec2::Y * 160.0);
        let at_bottom = CanvasRect { min: [0.0; 2], max: [560.0, 640.0] };
        let bottom = ScrollBounds::new(viewport, at_bottom, [false, true], ScrollMovement::Clamped);
        assert_eq!(bottom.normalized_position(), Vec2::ZERO);
        assert_eq!(bottom.clamp_delta(Vec2::splat(500.0)), Vec2::ZERO);
    }

    #[test]
    fn scroll_no_overflow_resize_and_nonfinite_inputs() {
        let viewport = CanvasRect { min: [0.0; 2], max: [100.0; 2] };
        let content = CanvasRect { min: [15.0, -60.0], max: [90.0, 10.0] };
        let bounds = ScrollBounds::new(viewport, content, [false, true], ScrollMovement::Clamped);
        assert_eq!(bounds.overflow(), Vec2::ZERO);
        assert_eq!(bounds.normalized_position(), Vec2::Y);
        assert_eq!(bounds.delta_to_normalized(Vec2::splat(f32::NAN)), Vec2::Y * 60.0);
        let fit = ScrollBounds::new(viewport, CanvasRect { min: [15.0, 0.0], max: [90.0, 70.0] }, [true; 2], ScrollMovement::Clamped);
        assert_eq!(fit.delta_to_normalized(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(fit.clamp_delta(Vec2::splat(30.0)), Vec2::ZERO);
        let free = ScrollBounds::new(viewport, content, [true; 2], ScrollMovement::Unrestricted);
        assert_eq!(free.clamp_delta(Vec2::new(f32::NAN, -200.0)), Vec2::new(0.0, -200.0));
        assert_eq!(scroll_wheel_delta(Vec2::new(f32::NAN, -1.0), f32::INFINITY), Vec2::Y * 24.0);
        assert_eq!(scroll_drag_delta(Vec2::new(f32::NAN, 1.0), Vec2::new(4.0, f32::INFINITY)), Vec2::ZERO);
        assert!(scroll_wheel_delta(Vec2::splat(f32::MAX), f32::MAX).is_finite());
    }
}
