//! Canvas rectangle layout and viewport mapping without ECS.

use crate::UiRect;
use me_base::{Mat3, Vec2};

/// Transform from pivot-relative, Y-up RectTransform coordinates to the parent's
/// local plane. Layout sizes and anchor offsets are resolved before this step.
pub fn rect_local_transform(origin: Vec2, rotation_degrees: f32, scale: Vec2) -> Mat3 {
    let angle = rotation_degrees % 360.0;
    // Keep quarter turns exact for nested transforms and half-pixel edges.
    if angle % 90.0 == 0.0 {
        let x = match angle.rem_euclid(360.0) as u32 {
            0 => Vec2::X,
            90 => Vec2::Y,
            180 => Vec2::NEG_X,
            _ => Vec2::NEG_Y,
        };
        Mat3::from_cols((x * scale.x).extend(0.0), (x.perp() * scale.y).extend(0.0), origin.extend(1.0))
    } else {
        Mat3::from_scale_angle_translation(scale, angle.to_radians(), origin)
    }
}

/// A rectangle in Y-up Canvas space, represented by its lower-left and upper-right edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasRect {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl CanvasRect {
    pub fn size(self) -> Vec2 { Vec2::from_array(self.max) - Vec2::from_array(self.min) }

    pub fn contains(self, point: Vec2) -> bool {
        point.x >= self.min[0] && point.x < self.max[0] && point.y > self.min[1] && point.y <= self.max[1]
    }

    pub fn top_down(self) -> UiRect {
        let size = self.size();
        UiRect { x: self.min[0], y: -self.max[1], width: size.x, height: size.y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectTransformSpec {
    pub anchor_min: [f32; 2],
    pub anchor_max: [f32; 2],
    pub pivot: [f32; 2],
    pub anchored_position: [f32; 2],
    pub size_delta: [f32; 2],
}

impl Default for RectTransformSpec {
    fn default() -> Self {
        Self { anchor_min: [0.5; 2], anchor_max: [0.5; 2], pivot: [0.5; 2], anchored_position: [0.0; 2], size_delta: [100.0; 2] }
    }
}

impl RectTransformSpec {
    fn anchor_size(self, parent_size: Vec2) -> Vec2 {
        let min = Vec2::from_array(self.anchor_min);
        (Vec2::from_array(self.anchor_max).max(min) - min) * parent_size
    }

    /// Authored size before layout clamps a collapsed axis to zero.
    pub fn unclamped_size(self, parent: CanvasRect) -> [f32; 2] {
        let parent_size = Vec2::from_array(parent.max) - Vec2::from_array(parent.min);
        (self.anchor_size(parent_size) + Vec2::from_array(self.size_delta)).to_array()
    }

    pub fn solve(self, parent: CanvasRect) -> CanvasRect {
        let parent_min = Vec2::from_array(parent.min);
        let parent_size = Vec2::from_array(parent.max) - parent_min;
        let anchor_min = Vec2::from_array(self.anchor_min);
        let pivot = Vec2::from_array(self.pivot);
        let anchor_size = self.anchor_size(parent_size);
        let size = (anchor_size + Vec2::from_array(self.size_delta)).max(Vec2::ZERO);
        let min = parent_min + anchor_min * parent_size + pivot * (anchor_size - size) + Vec2::from_array(self.anchored_position);
        CanvasRect { min: min.to_array(), max: (min + size).to_array() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasScaleSpec {
    ConstantPixelSize { scale_factor: f32 },
    ScaleWithScreenSize { reference_resolution: [f32; 2], match_width_or_height: f32 },
    Expand { reference_resolution: [f32; 2] },
    Shrink { reference_resolution: [f32; 2] },
}

impl Default for CanvasScaleSpec {
    fn default() -> Self {
        Self::ScaleWithScreenSize { reference_resolution: [1920.0, 1080.0], match_width_or_height: 0.5 }
    }
}

/// The physical window slot and the dimensions of the game render target can differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasViewport {
    pub window_slot: UiRect,
    pub target_size: [u32; 2],
    pub dpi_scale: f32,
}

impl CanvasViewport {
    pub fn from_target(width: u32, height: u32, dpi_scale: f32) -> Self {
        Self { window_slot: UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }, target_size: [width, height], dpi_scale }
    }

    pub fn target_rect(self) -> UiRect {
        UiRect { x: 0.0, y: 0.0, width: self.target_size[0] as f32, height: self.target_size[1] as f32 }
    }

    pub fn is_valid(self) -> bool {
        let slot = self.window_slot;
        [slot.x, slot.y, slot.width, slot.height, self.dpi_scale].into_iter().all(f32::is_finite)
            && slot.width > 0.0 && slot.height > 0.0 && !self.target_size.contains(&0)
    }

    /// Unbounded mapping for captured pointers. Test containment separately.
    pub fn window_to_target_unbounded(self, position: [f32; 2]) -> Option<[f32; 2]> {
        if !self.is_valid() || !position.into_iter().all(f32::is_finite) { return None; }
        let slot = self.window_slot;
        let target = self.target_rect();
        let x = position[0] - slot.x;
        let y = position[1] - slot.y;
        let mapped = [if slot.width == target.width { x } else { x / slot.width * target.width },
            if slot.height == target.height { y } else { y / slot.height * target.height }];
        mapped.into_iter().all(f32::is_finite).then_some(mapped)
    }

    pub fn target_to_window(self, target: [f32; 2]) -> Option<[f32; 2]> {
        if !self.is_valid() || !target.into_iter().all(f32::is_finite) { return None; }
        let slot = self.window_slot;
        Some([slot.x + target[0] / self.target_size[0] as f32 * slot.width, slot.y + target[1] / self.target_size[1] as f32 * slot.height])
    }

    /// Window pixels are top-left inclusive and bottom-right exclusive.
    /// Captured drags outside the viewport use the unbounded transform.
    pub fn window_to_target(self, position: [f32; 2]) -> Option<[f32; 2]> {
        if !contains_pixel(self.window_slot, position) { return None; }
        self.window_to_target_unbounded(position)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLayout {
    pub logical_size: [f32; 2],
    pub scale_factor: f32,
    pub viewport: CanvasViewport,
}

impl CanvasScaleSpec {
    pub fn solve(self, viewport: CanvasViewport) -> CanvasLayout {
        let size = Vec2::new(viewport.window_slot.width, viewport.window_slot.height).max(Vec2::ONE);
        let ratio = |reference| size / Vec2::from_array(reference).max(Vec2::ONE);
        let scale_factor = match self {
            Self::ConstantPixelSize { scale_factor } => scale_factor.clamp(0.01, 100.0) * viewport.dpi_scale.max(0.5),
            Self::Expand { reference_resolution } => ratio(reference_resolution).min_element(),
            Self::Shrink { reference_resolution } => ratio(reference_resolution).max_element(),
            Self::ScaleWithScreenSize { reference_resolution, match_width_or_height } => {
                let ratio = ratio(reference_resolution);
                let t = match_width_or_height.clamp(0.0, 1.0);
                ((1.0 - t) * ratio.x.log2() + t * ratio.y.log2()).exp2()
            }
        };
        CanvasLayout { logical_size: (size / scale_factor).to_array(), scale_factor, viewport }
    }
}

impl CanvasLayout {
    pub fn root(self) -> CanvasRect {
        CanvasRect { min: [0.0; 2], max: self.logical_size }
    }

    pub fn target_scale(self) -> [f32; 2] {
        let target = self.viewport.target_rect();
        [target.width / self.logical_size[0], target.height / self.logical_size[1]]
    }

    pub fn to_target(self, rect: CanvasRect, pixel_perfect: bool) -> UiRect {
        let [sx, sy] = self.target_scale();
        let size = Vec2::from_array(rect.max) - Vec2::from_array(rect.min);
        let pixels = UiRect { x: rect.min[0] * sx, y: (self.logical_size[1] - rect.max[1]) * sy, width: size.x * sx, height: size.y * sy };
        if pixel_perfect { snap_rect(pixels) } else { pixels }
    }

    pub fn window_to_canvas(self, position: [f32; 2]) -> Option<[f32; 2]> {
        let [x, y] = self.viewport.window_to_target(position)?;
        let [w, h] = self.viewport.target_size;
        Some([x / w as f32 * self.logical_size[0], (1.0 - y / h as f32) * self.logical_size[1]])
    }
}

/// Round both edges so adjacent rectangles share a pixel boundary.
pub fn snap_rect(rect: UiRect) -> UiRect {
    let x = rect.x.round();
    let y = rect.y.round();
    UiRect { x, y, width: (rect.x + rect.width).round() - x, height: (rect.y + rect.height).round() - y }
}

pub fn intersect_rect(a: UiRect, b: UiRect) -> Option<UiRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0.0 && height > 0.0).then_some(UiRect { x, y, width, height })
}

pub fn contain_aspect(rect: UiRect, [width, height]: [u32; 2]) -> UiRect {
    if width == 0 || height == 0 {
        return rect;
    }
    let width = width as f32;
    let height = height as f32;
    let scale = (rect.width / width).min(rect.height / height);
    let width = width * scale;
    let height = height * scale;
    UiRect { x: rect.x + (rect.width - width) * 0.5, y: rect.y + (rect.height - height) * 0.5, width, height }
}

pub fn contains_pixel(rect: UiRect, [x, y]: [f32; 2]) -> bool {
    x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height
}

pub fn clip_bounds(rect: UiRect) -> [f32; 4] {
    [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    #[test]
    fn screen_match_modes_preserve_logical_limits_and_hit_coordinates() {
        let reference_resolution = [800.0, 600.0];
        for (width, height, expand, shrink) in [(1600, 600, 1.0, 2.0), (400, 1200, 0.5, 2.0), (400, 300, 0.5, 0.5)] {
            let view = CanvasViewport::from_target(width, height, 1.0);
            for (spec, expected) in [
                (CanvasScaleSpec::Expand { reference_resolution }, expand),
                (CanvasScaleSpec::Shrink { reference_resolution }, shrink),
            ] {
                let result = spec.solve(view);
                near(result.scale_factor, expected);
                assert_eq!(result.to_target(result.root(), true), view.target_rect());
                let center = [width as f32 * 0.5, height as f32 * 0.5];
                assert_eq!(result.window_to_canvas(center).unwrap(), center.map(|v| v / expected));
                assert_eq!(result.window_to_canvas([-1.0, center[1]]), None);
            }
        }
    }

    #[test]
    fn point_and_stretch_anchors_with_reversed_and_negative_sizes() {
        let parent = CanvasRect { min: [30.0, 20.0], max: [530.0, 420.0] };
        let stretch = RectTransformSpec { anchor_min: [0.0; 2], anchor_max: [1.0; 2], anchored_position: [-5.0, 6.0], size_delta: [-30.0, -32.0], ..Default::default() };
        assert_eq!(stretch.solve(parent), CanvasRect { min: [40.0, 42.0], max: [510.0, 410.0] });
        let point = RectTransformSpec { anchor_min: [0.5, 0.0], anchor_max: [0.25, 0.0], pivot: [0.5, 0.0], anchored_position: [0.0, 48.0], size_delta: [320.0, 68.0] };
        assert_eq!(point.solve(parent), CanvasRect { min: [120.0, 68.0], max: [440.0, 136.0] });
        let empty = RectTransformSpec { size_delta: [-1.0, -2.0], ..point }.solve(parent);
        assert_eq!(empty.min, empty.max);
    }

    #[test]
    fn viewport_half_open_edges_match_canvas_and_captured_pointers() {
        for target_size in [[320, 180], [1280, 720]] {
            let viewport = CanvasViewport {
                window_slot: UiRect { x: 20.0, y: 30.0, width: 320.0, height: 180.0 },
                target_size,
                dpi_scale: 1.5,
            };
            let layout = CanvasScaleSpec::default().solve(viewport);
            let corner = [20.0, 30.0];
            assert_eq!(viewport.window_to_target(corner), Some([0.0, 0.0]));
            let canvas_corner = layout.window_to_canvas(corner).unwrap();
            assert_eq!(canvas_corner, [0.0, layout.logical_size[1]]);
            assert!(layout.root().contains(Vec2::from_array(canvas_corner)));
            for point in [[19.5, 30.0], [20.0, 29.5], [340.0, 30.0], [20.0, 210.0]] {
                assert_eq!(layout.window_to_canvas(point), None);
                assert_eq!(viewport.window_to_target(point), None);
                assert!(viewport.window_to_target_unbounded(point).is_some());
            }
            assert_eq!(viewport.window_to_target_unbounded([20.0, 210.0]), Some([0.0, target_size[1] as f32]));
            assert_eq!(viewport.window_to_target([f32::NAN, 120.0]), None);
        }
    }

    #[test]
    fn viewport_resolution_dpi_supersampling_and_letterbox() {
        for [width, height] in [[1280, 720], [1024, 768], [1080, 1920]] {
            let (w, h) = (width as f32, height as f32);
            let viewport = CanvasViewport {
                window_slot: UiRect { x: 20.0, y: 30.0, width: w, height: h },
                target_size: [width * 5 / 4, height * 5 / 4],
                dpi_scale: 1.5,
            };
            let layout = CanvasScaleSpec::default().solve(viewport);
            let expected = ((w / 1920.0) * (h / 1080.0)).sqrt();
            near(layout.scale_factor, expected);
            let center = [20.0 + w * 0.5, 30.0 + h * 0.5];
            let [x, y] = layout.window_to_canvas(center).unwrap();
            near(x, layout.logical_size[0] * 0.5);
            near(y, layout.logical_size[1] * 0.5);
            assert_eq!(viewport.window_to_target(center), Some([w * 0.625, h * 0.625]));
            assert_eq!(layout.to_target(layout.root(), true), viewport.target_rect());
            assert_eq!(layout.window_to_canvas([19.0, center[1]]), None);
            assert_eq!(layout.window_to_canvas([center[0], 29.0]), None);
            let constant = CanvasScaleSpec::ConstantPixelSize { scale_factor: 2.0 }.solve(viewport);
            assert_eq!(constant.scale_factor, 3.0);
            near(constant.logical_size[1], h / 3.0);
        }
    }

    #[test]
    fn pixel_projection_and_nested_clipping_use_shared_edges() {
        let layout = CanvasScaleSpec::default().solve(CanvasViewport::from_target(1280, 720, 1.0));
        let button = CanvasRect { min: [800.0, 48.0], max: [1120.0, 116.0] };
        let px = layout.to_target(button, false);
        near(px.x, 533.3333);
        near(px.y, 642.6667);
        near(px.width, 213.33333);
        near(px.height, 45.33333);
        let px = layout.to_target(button, true);
        let clip = UiRect { x: 550.0, y: 625.0, width: 20.0, height: 55.0 };
        let visible = intersect_rect(px, clip).unwrap();
        assert_eq!(visible, UiRect { x: 550.0, y: 643.0, width: 20.0, height: 37.0 });
        assert!(contains_pixel(visible, [550.0, 643.0]));
        assert!(!contains_pixel(visible, [570.0, 643.0]));
        assert!(intersect_rect(visible, UiRect { x: 570.0, ..clip }).is_none());
    }
}
