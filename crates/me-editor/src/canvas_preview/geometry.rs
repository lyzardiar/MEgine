//! Source-to-canvas geometry for the two authoring previews.

use me_ui::UiRect;

#[derive(Clone, Copy, Debug, Default)]
enum Magnification {
    #[default]
    Fit,
    OneToOne,
    Custom(f32),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PreviewCamera {
    zoom: Magnification,
    pub(crate) pan_px: [f32; 2],
}

impl PreviewCamera {
    pub(crate) fn one_to_one() -> Self { Self { zoom: Magnification::OneToOne, ..Self::default() } }

    pub(crate) fn is_fit(self) -> bool { matches!(self.zoom, Magnification::Fit) }

    pub(crate) fn is_one_to_one(self) -> bool { matches!(self.zoom, Magnification::OneToOne) }

    pub(crate) fn transform(self, view: UiRect, source: [u32; 2], inset: f32) -> PreviewTransform {
        // Editor layout, pointer events and viewport targets are already in physical pixels.
        let canvas = [view.width, view.height].map(|side| side.round().max(1.0));
        let size = source.map(|side| side.max(1) as f32);
        let scale = match self.zoom {
            Magnification::Fit => ((canvas[0] - 2.0 * inset).max(1.0) / size[0]).min((canvas[1] - 2.0 * inset).max(1.0) / size[1]),
            Magnification::OneToOne => 1.0,
            Magnification::Custom(scale) => scale,
        };
        let view_origin = [view.x.round(), view.y.round()];
        let origin = std::array::from_fn(|axis| {
            let offset = (canvas[axis] - size[axis] * scale) * 0.5 + self.pan_px[axis];
            // Keep integer pan deltas exact on both sides of a half-pixel tie.
            view_origin[axis] + if self.is_one_to_one() { (offset + 0.5).floor() } else { offset }
        });
        PreviewTransform { origin, scale }
    }

    pub(crate) fn zoom_at(&mut self, view: UiRect, source: [u32; 2], inset: f32, cursor: [f32; 2], lines: f32) {
        if lines == 0.0 || !lines.is_finite() || source.contains(&0) { return; }
        let before = self.transform(view, source, inset);
        let anchor = before.to_source(cursor);
        let scale = (before.scale * (lines * 0.13).exp()).clamp(before.scale.min(1.0 / 4096.0), before.scale.max(96.0));
        if scale == before.scale { return; }
        *self = Self { zoom: Magnification::Custom(scale), pan_px: [0.0; 2] };
        let after = self.transform(view, source, inset).to_canvas(anchor);
        self.pan_px = std::array::from_fn(|axis| cursor[axis] - after[axis]);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PreviewTransform {
    origin: [f32; 2],
    scale: f32,
}

impl PreviewTransform {
    pub(crate) fn to_canvas(self, source: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| self.origin[axis] + source[axis] * self.scale)
    }

    pub(crate) fn to_source(self, canvas: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| (canvas[axis] - self.origin[axis]) / self.scale)
    }

    pub(crate) fn rect(self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.to_canvas([x, y]);
        [x, y, w * self.scale, h * self.scale]
    }

    pub(crate) fn image(self, [w, h]: [u32; 2]) -> [f32; 4] { self.rect([0.0, 0.0, w as f32, h as f32]) }
}
