//! A Creator color edit stays local until the dialog confirms the eight-digit value.
use super::*;
use crate::color_picker::{
    gpu::WHEEL,
    wheel::{Wheel, rgb},
};
use crate::controls_ctx::find_named_rect;
use crate::theme_ext::hex;
use me_ui::UiRect;

const DISC: &str = "LinkColorWheel";
const TRACKS: [&str; 4] = ["LinkColorR", "LinkColorG", "LinkColorB", "LinkColorA"];

#[derive(Clone, Copy)]
enum Drag {
    Hue,
    Square,
    Channel(usize),
}

pub(in crate::external_project_ui) struct Picker {
    original: [f32; 4],
    pub(in crate::external_project_ui) color: [f32; 4],
    pub(in crate::external_project_ui) hsv: [f32; 3],
    drag: Option<(Drag, UiRect)>,
}

impl Picker {
    pub(in crate::external_project_ui) fn new(rgba: u32) -> Self {
        let color = rgba.to_be_bytes().map(|v| v as f32 / 255.);
        Self {
            original: color,
            color,
            hsv: Wheel::rgb_to_hsv(color, [0.; 3]),
            drag: None,
        }
    }

    fn bytes(&self) -> [u8; 4] {
        self.color.map(|v| (v * 255.).round() as u8)
    }

    pub(in crate::external_project_ui) fn hex(&self) -> String {
        format!("{:08X}", u32::from_be_bytes(self.bytes()))
    }

    pub(in crate::external_project_ui) fn press(&mut self, tree: &UiTree, point: [f32; 2]) -> bool {
        self.release();
        for (i, id) in std::iter::once(DISC).chain(TRACKS).enumerate() {
            if let Some(rect) = find_named_rect(tree, id)
                && rect.contains(point[0], point[1])
            {
                return self.begin(i, rect, point);
            }
        }
        false
    }

    fn begin(&mut self, slot: usize, rect: UiRect, point: [f32; 2]) -> bool {
        if rect.width <= 0. || rect.height <= 0. {
            return false;
        }
        let drag = if slot == 0 {
            // Match the transparent gaps and square edges in color_picker/wheel.wgsl.
            let [x, y] = centered(rect, point);
            if (0.39..=0.49).contains(&x.hypot(y)) {
                Drag::Hue
            } else if x.abs().max(y.abs()) <= 0.26 {
                Drag::Square
            } else {
                return false;
            }
        } else {
            Drag::Channel(slot - 1)
        };
        self.drag = Some((drag, rect));
        self.motion(point)
    }

    pub(in crate::external_project_ui) fn release(&mut self) {
        self.drag = None;
    }

    pub(in crate::external_project_ui) fn motion(&mut self, point: [f32; 2]) -> bool {
        let Some((drag, rect)) = self.drag else {
            return false;
        };
        let [x, y] = centered(rect, point);
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        match drag {
            Drag::Hue => {
                if x != 0. || y != 0. {
                    self.hsv[0] = ((-y).atan2(x) / std::f32::consts::TAU).rem_euclid(1.);
                }
            }
            Drag::Square => {
                self.hsv[1] = (0.5 + x / 0.52).clamp(0., 1.);
                self.hsv[2] = (0.5 - y / 0.52).clamp(0., 1.);
            }
            Drag::Channel(i) => {
                // Track cursors in the shader are inset 2.5 pixels on either side.
                self.color[i] = (0.5 + x * rect.width / (rect.width - 5.).max(1.)).clamp(0., 1.);
                if i < 3 {
                    self.hsv = Wheel::rgb_to_hsv(self.color, self.hsv);
                }
                return true;
            }
        }
        self.color = rgb(self.hsv, self.color[3]);
        true
    }
}

fn centered(rect: UiRect, [x, y]: [f32; 2]) -> [f32; 2] {
    [
        (x - rect.x) / rect.width - 0.5,
        (y - rect.y) / rect.height - 0.5,
    ]
}

fn slot(ui: &mut Ui<'_>, panel: UiNodeId, i: usize, id: &str, title: &str, rect: Rect) {
    ui.node(
        panel,
        id,
        WidgetKind::ViewportSlot {
            view_id: WHEEL + i as u32,
            title: title.into(),
        },
        rect,
        UiStyle::default(),
    );
}

fn sample(ui: &mut Ui<'_>, panel: UiNodeId, id: &str, [x, y, w, h]: Rect, color: [f32; 4]) {
    let base = ui.panel(panel, id, [x, y, w, h], hex(0x808080), true);
    let tile = h * 0.5;
    for i in 0..(w / tile).ceil() as usize {
        ui.panel(
            base,
            &format!("{id}Tile{i}"),
            [i as f32 * tile, (i % 2) as f32 * tile, tile, tile],
            hex(0xDDDDDD),
            false,
        );
    }
    ui.panel(base, &format!("{id}Fill"), [0., 0., w, h], color, false);
}

pub(super) fn attach(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, height: f32, picker: &Picker) {
    let w = width - 24.;
    let h = height - 88.;
    if w < 120. || h < 64. {
        return;
    }
    let stacked = w < 280. && h >= 186.;
    let size = if stacked {
        (h - 116.).min(w)
    } else {
        (w * 0.5).min(w - 136.).min(h).max(0.)
    };
    let (x, y, right, available) = if size < 64. {
        (12., 40., w, h)
    } else if stacked {
        slot(
            ui,
            panel,
            0,
            DISC,
            "Hue, saturation and value",
            [(width - size) * 0.5, 40., size, size],
        );
        (12., 48. + size, w, h - size - 8.)
    } else {
        slot(
            ui,
            panel,
            0,
            DISC,
            "Hue, saturation and value",
            [12., 40. + (h - size) * 0.5, size, size],
        );
        (24. + size, 40., w - size - 12., h)
    };
    let row = (available / 6.).clamp(16., 38.).min(available / 4.);
    let top = y + (available - row * 4.) * 0.5;
    if available >= 104. {
        let half = (right - 6.) * 0.5;
        let tile_h = (top - y - 4.).min(28.);
        sample(
            ui,
            panel,
            "LinkBefore",
            [x, top - tile_h - 4., half, tile_h],
            picker.original,
        );
        sample(
            ui,
            panel,
            "LinkAfter",
            [x + half + 6., top - tile_h - 4., half, tile_h],
            picker.color,
        );
        ui.label(
            panel,
            "LinkHex",
            format!("#{}", picker.hex()),
            [x, top + row * 4., right, top - y],
            pk::HI,
            13.,
        );
    }
    for (i, ((id, name), value)) in TRACKS
        .into_iter()
        .zip(["Red", "Green", "Blue", "Alpha"])
        .zip(picker.bytes())
        .enumerate()
    {
        let line = top + row * i as f32;
        let track = (row - 5.).min(22.);
        ui.label(
            panel,
            &format!("{id}Label"),
            &name[..1],
            [x, line, 16., row],
            pk::TEXT,
            12.,
        );
        slot(
            ui,
            panel,
            i + 1,
            id,
            name,
            [x + 18., line + (row - track) * 0.5, right - 52., track],
        );
        ui.label(
            panel,
            &format!("{id}Value"),
            value.to_string(),
            [x + right - 28., line, 28., row],
            pk::HI,
            12.,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: UiRect = UiRect {
        x: 10.,
        y: 20.,
        width: 100.,
        height: 100.,
    };

    #[test]
    fn hue_survives_black_and_alpha_edits_until_square_drag() {
        let mut p = Picker::new(0x00000012);
        assert_eq!(p.hex(), "00000012");
        assert!(!p.begin(0, RECT, [90., 70.])); // transparent gap
        assert!(p.begin(0, RECT, [104., 70.]));
        assert!(p.motion([16., 70.])); // cyan
        p.release();
        assert_eq!(p.hex(), "00000012");
        assert!(p.begin(4, RECT, [60., 70.]));
        p.release();
        assert_eq!(p.hex(), "00000080");
        assert!(p.begin(0, RECT, [60., 70.]));
        assert!(p.motion([120., 0.]));
        assert_eq!(p.hex(), "00FFFF80");
        p.release();
        assert!(!p.motion([0., 0.]));
        assert_eq!(p.hex(), "00FFFF80");
        assert_eq!(p.original, Picker::new(0x00000012).color);
    }

    #[test]
    fn channels_are_independent_and_clamped() {
        let mut p = Picker::new(0x00112233);
        for i in 0..4 {
            let mut expected = p.bytes();
            assert!(p.begin(i + 1, RECT, [60., 70.]));
            assert!(p.motion([150., 70.]));
            expected[i] = 255;
            assert_eq!(p.bytes(), expected);
            assert!(!p.motion([f32::NAN, 70.]));
            assert_eq!(p.bytes(), expected);
            assert!(p.motion([-20., 70.]));
            expected[i] = 0;
            assert_eq!(p.bytes(), expected);
            p.release();
        }
        assert_eq!(p.hex(), "00000000");
    }
}
