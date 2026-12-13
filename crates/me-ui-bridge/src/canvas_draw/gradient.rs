//! Canvas Image and Text color evaluation shared with the Inspector swatch.

use me_gpu::OrderedQuad;
use me_scene::{UiImageGradientDirection, UiImageLinearGradient};
use me_ui::UiRect;

#[derive(Clone, Copy, Debug)]
pub(super) struct CanvasGradient {
    axis: usize,
    reverse: bool,
    start: [f32; 4],
    end: [f32; 4],
}

impl CanvasGradient {
    fn new(gradient: &UiImageLinearGradient) -> Option<Self> {
        if !gradient.is_valid() { return None; }
        let axis = match gradient.direction {
            UiImageGradientDirection::Horizontal => 0,
            UiImageGradientDirection::Vertical => 1,
            UiImageGradientDirection::Unknown => return None,
        };
        Some(Self { axis, reverse: gradient.reverse, start: linear_rgba(gradient.start_color), end: linear_rgba(gradient.end_color) })
    }

    pub(super) fn for_rect(gradient: Option<&UiImageLinearGradient>, rect: UiRect) -> Option<(Self, UiRect)> {
        if rect.width <= 0.0 || rect.height <= 0.0 || ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite) { return None; }
        Some((Self::new(gradient?)?, rect))
    }

    pub(super) fn apply(self, quad: OrderedQuad, rect: UiRect) -> OrderedQuad {
        let range = if self.axis == 0 { [rect.x, rect.width] } else { [rect.y, rect.height] };
        quad.with_canvas_gradient(self.axis, range, self.reverse, self.start, self.end)
    }
}

/// Evaluate the Inspector swatch in straight-alpha linear RGBA at a top-down normalized position.
/// The effective tint comes from `CanvasRuntime::effective_image_tint`. Invalid values return `None`.
pub fn evaluate_image_gradient(gradient: &UiImageLinearGradient, tint: [f32; 4], position: [f32; 2]) -> Option<[f32; 4]> {
    let gradient = CanvasGradient::new(gradient)?;
    let t = position[gradient.axis].clamp(0.0, 1.0);
    let t = if gradient.reverse { 1.0 - t } else { t };
    let tint = linear_rgba(tint);
    Some(std::array::from_fn(|i| (gradient.start[i] * (1.0 - t) + gradient.end[i] * t) * tint[i]))
}

fn linear_rgba([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let decode = |value: f32| {
        let value = value.clamp(0.0, 1.0);
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    [decode(r), decode(g), decode(b), a.clamp(0.0, 1.0)]
}
