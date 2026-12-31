//! Convert physical window insets to the Canvas output coordinates.

use crate::rect_layout::{CanvasViewport, UiRect};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScreenOrientation {
    #[default]
    LandscapeLeft,
    Portrait,
    LandscapeRight,
    PortraitUpsideDown,
}

impl ScreenOrientation {
    pub fn from_size([width, height]: [u32; 2]) -> Self {
        if width >= height { Self::LandscapeLeft } else { Self::Portrait }
    }
}

impl SafeAreaInsets {
    pub const ZERO: Self = Self { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };

    pub fn rotate_cutout_from_portrait(self, orientation: ScreenOrientation) -> Self {
        let Self { left, top, right, bottom } = self;
        match orientation {
            ScreenOrientation::Portrait => self,
            ScreenOrientation::LandscapeLeft => Self { left: top, top: right, right: bottom, bottom: left },
            ScreenOrientation::LandscapeRight => Self { left: bottom, top: left, right: top, bottom: right },
            ScreenOrientation::PortraitUpsideDown => Self { left: right, top: bottom, right: left, bottom: top },
        }
    }

    pub fn sanitize(self, slot: UiRect) -> Self {
        let [left, right] = sanitize_pair([self.left, self.right], slot.width);
        let [top, bottom] = sanitize_pair([self.top, self.bottom], slot.height);
        Self { left, top, right, bottom }
    }

    pub fn target_rect(self, viewport: CanvasViewport) -> Option<UiRect> {
        if !viewport.is_valid() || viewport.dpi_scale <= 0.0 { return None; }
        let slot = viewport.window_slot;
        let Self { left, top, right, bottom } = self.sanitize(slot);
        let [width, height] = viewport.target_size.map(|size| size as f32);
        let sx = width / slot.width;
        let sy = height / slot.height;
        Some(UiRect { x: left * sx, y: top * sy, width: (slot.width - left - right).max(0.0) * sx,
            height: (slot.height - top - bottom).max(0.0) * sy })
    }
}

fn sanitize_pair(insets: [f32; 2], extent: f32) -> [f32; 2] {
    let insets = insets.map(|edge| f64::from(if edge.is_finite() { edge.max(0.0) } else { 0.0 }));
    let total = insets[0] + insets[1];
    let scale = if total > f64::from(extent) { f64::from(extent.max(0.0)) / total } else { 1.0 };
    insets.map(|edge| (edge * scale) as f32)
}
