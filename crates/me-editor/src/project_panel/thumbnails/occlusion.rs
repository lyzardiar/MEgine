//! Float cards are drawn in child order. Thumbnails are batched after the overlay pass,
//! so fragments behind a later floating dock must be omitted without remapping their UVs.
use me_ui::{UiNodeId, UiRect, UiTree};

pub(super) fn windows_above(tree: &UiTree, mut id: UiNodeId, out: &mut Vec<UiRect>) {
    while let Some(node) = tree.get(id) {
        let Some(parent) = node.parent else { return };
        if node.style.overlay && node.name.starts_with("FloatWin_") {
            let Some(host) = tree.get(parent) else { return };
            let Some(index) = host.children.iter().position(|&child| child == id) else { return };
            for &sibling in &host.children[index + 1..] {
                if let Some(card) = tree.get(sibling)
                    && card.style.overlay && card.name.starts_with("FloatWin_")
                {
                    out.push(card.computed_rect);
                }
            }
            return;
        }
        id = parent;
    }
}

type Rect = [u32; 4];

#[derive(Default)]
pub(super) struct Fragments {
    pieces: Vec<Rect>,
    next: Vec<Rect>,
}

impl Fragments {
    pub(super) fn uncovered(&mut self, rect: Rect, covers: &[UiRect], size: [u32; 2]) -> &[Rect] {
        self.pieces.clear();
        self.pieces.push(rect);
        for &cover in covers {
            let Some([cx, cy, cw, ch]) = crate::compositor::scissor(cover, size) else { continue };
            for [x, y, w, h] in self.pieces.drain(..) {
                let left = x.max(cx);
                let top = y.max(cy);
                let right = (x + w).min(cx + cw);
                let bottom = (y + h).min(cy + ch);
                if left >= right || top >= bottom {
                    self.next.push([x, y, w, h]);
                    continue;
                }
                if top > y { self.next.push([x, y, w, top - y]); }
                if bottom < y + h { self.next.push([x, bottom, w, y + h - bottom]); }
                if left > x { self.next.push([x, top, left - x, bottom - top]); }
                if right < x + w { self.next.push([right, top, x + w - right, bottom - top]); }
            }
            std::mem::swap(&mut self.pieces, &mut self.next);
            if self.pieces.is_empty() { break; }
        }
        &self.pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    use me_ui::{UiStyle, WidgetKind};

    #[test]
    fn overlapping_windows_cover_each_pixel_at_most_once() {
        let mut fragments = Fragments::default();
        let cover = |x, y, w, h| UiRect { x, y, width: w, height: h };
        let covers = [cover(5., 7., 16., 12.), cover(13., 2., 5., 24.), cover(25., 0., 28., 32.)];
        let pieces = fragments.uncovered([2, 4, 30, 24], &covers, [32, 32]);
        for y in 0..32 {
            for x in 0..32 {
                let shown = (2..32).contains(&x) && (4..28).contains(&y)
                    && !((5..21).contains(&x) && (7..19).contains(&y))
                    && !((13..18).contains(&x) && (2..26).contains(&y)) && x < 25;
                let count = pieces.iter().filter(|&&[a,b,w,h]| (a..a+w).contains(&x) && (b..b+h).contains(&y)).count();
                assert_eq!(count, shown as usize, "pixel {x},{y}");
            }
        }
        assert!(fragments.uncovered([4, 4, 12, 12], &[cover(0.,0.,32.,32.)], [32,32]).is_empty());
    }

    #[test]
    fn floating_preview_respects_stack_order_and_keeps_the_uncovered_texture_region() {
        let dir = crate::project_panel::tests::stage();
        let path = dir.path().join("assets/halves.png");
        let red = [246u8, 15, 25, 255];
        let green = [13, 220, 50, 255];
        RgbaImage::from_fn(64, 64, |x,_| Rgba(if x < 32 { red } else { green })).save(&path).unwrap();
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
        let output = OffscreenCaptureTarget::new(&gpu, 96, 96);
        let mut comp = crate::compositor::EditorCompositor::new(gpu.clone(), output.format);
        for front in [false, true] {
            let mut tree = UiTree::new();
            let style = |overlay, x, w| UiStyle {
                width: Some(w), height: Some(64.0), absolute_pos: Some([x, 8.0]), overlay,
                fill_color: [0., 0., 0., 1.], ..Default::default()
            };
            let root = tree.spawn("Root", WidgetKind::Panel, UiStyle {
                width: Some(96.0), height: Some(96.0), ..Default::default()
            });
            let project = tree.spawn("FloatWin_1", WidgetKind::Panel, style(true, 8., 64.));
            let cover = tree.spawn("FloatWin_2", WidgetKind::Panel, style(true, 32., 16.));
            let tile = tree.spawn("ProjItem_0::preview", WidgetKind::ViewportSlot {
                view_id: super::super::FIRST, title: path.to_str().unwrap().into(),
            }, UiStyle { width: Some(64.), height: Some(64.), ..Default::default() });
            tree.add_child(project, tile);
            for card in if front { [cover, project] } else { [project, cover] } {
                tree.add_child(root, card);
            }
            tree.set_root(root);
            tree.compute_layout(96., 96.);
            let paint = comp.collect_ui_paint(&tree);
            comp.render_frame(&[], Default::default(), false, &paint, &output.view, [96,96]);
            let image = RgbaImage::from_raw(96, 96, output.readback_rgba8(&gpu).unwrap()).unwrap();
            for (x, wanted) in [(29, red), (52, green), (44, if front { green } else { [0,0,0,255] })] {
                let actual = image.get_pixel(x, 40).0;
                assert!(actual.into_iter().zip(wanted).all(|(a,b)| a.abs_diff(b) < 3), "{front} {x}: {actual:?}");
            }
        }
    }
}
