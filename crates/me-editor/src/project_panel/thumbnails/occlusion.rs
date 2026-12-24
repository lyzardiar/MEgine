//! Float cards are drawn in child order. Thumbnails are batched after the overlay pass,
//! so fragments behind a later floating dock must be omitted without remapping their UVs.
use me_ui::{UiNodeId, UiRect, UiTree};

pub(crate) fn windows_above(tree: &UiTree, mut id: UiNodeId, out: &mut Vec<UiRect>) {
    while let Some(node) = tree.get(id) {
        let Some(parent) = node.parent else { return };
        if node.style.overlay && node.name.starts_with("FloatWin_") {
            let Some(host) = tree.get(parent) else { return };
            let Some(index) = host.children.iter().position(|&child| child == id) else { return };
            let s = tree.scale_factor;
            for &sibling in &host.children[index + 1..] {
                if let Some(card) = tree.get(sibling)
                    && card.style.overlay && card.name.starts_with("FloatWin_")
                {
                    let r = card.computed_rect;
                    out.push(UiRect { x: r.x * s, y: r.y * s, width: r.width * s, height: r.height * s });
                }
            }
            return;
        }
        id = parent;
    }
}

type Rect = [u32; 4];

#[derive(Default)]
pub(crate) struct Fragments {
    pieces: Vec<Rect>,
    next: Vec<Rect>,
}

impl Fragments {
    pub(crate) fn uncovered(&mut self, rect: Rect, covers: &[UiRect], size: [u32; 2]) -> &[Rect] {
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
    #[ignore = "reads back popup thumbnail layering on a headless GPU"]
    fn texture_picker_thumbnail_draws_above_floating_windows_and_respects_popup_clip() {
        use super::super::{FIRST, picker_id};

        let stage = crate::project_panel::tests::stage();
        let red = [241, 19, 30, 255];
        let blue = [24, 80, 231, 255];
        let [red_path, blue_path] = [("red.png", red), ("blue.png", blue)].map(|(name, color)| {
            let path = stage.path().join("assets").join(name);
            RgbaImage::from_pixel(8, 8, Rgba(color)).save(&path).unwrap();
            path
        });
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
        let output = OffscreenCaptureTarget::new(&gpu, 96, 96);
        let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), output.format);
        let mut render = |picker: Option<&std::path::Path>| {
            let mut tree = UiTree::new();
            let black = [0.0, 0.0, 0.0, 1.0];
            let position = |x, y, width, height| UiStyle {
                width: Some(width), height: Some(height), absolute_pos: Some([x, y]), ..Default::default()
            };
            let root = tree.spawn("Root", WidgetKind::Panel, UiStyle {
                width: Some(96.0), height: Some(96.0), fill_color: black, ..Default::default()
            });
            let project = tree.spawn("FloatWin_1", WidgetKind::Panel, UiStyle {
                overlay: true, fill_color: black, ..position(12.0, 12.0, 44.0, 44.0)
            });
            let front = tree.spawn("FloatWin_2", WidgetKind::Panel, UiStyle {
                overlay: true, fill_color: black, ..position(36.0, 20.0, 52.0, 24.0)
            });
            let sprite = |tree: &mut UiTree, name, view_id, path: &std::path::Path, style| tree.spawn(
                name, WidgetKind::ViewportSlot { view_id, title: path.to_str().unwrap().into() }, style,
            );
            let base = sprite(&mut tree, "Base", FIRST, &red_path, position(4.0, 60.0, 16.0, 16.0));
            let floating = sprite(&mut tree, "Floating", FIRST + 1, &red_path, position(0.0, 0.0, 44.0, 44.0));
            tree.add_child(root, base);
            tree.add_child(project, floating);
            tree.add_child(root, project);
            tree.add_child(root, front);
            if let Some(path) = picker {
                let popup = tree.spawn("Popup", WidgetKind::Panel, UiStyle {
                    popup: true, clip_children: true, fill_color: black, ..position(44.0, 24.0, 32.0, 32.0)
                });
                let preview = sprite(&mut tree, "Picker", picker_id(0), path, position(-8.0, -8.0, 48.0, 48.0));
                tree.add_child(popup, preview);
                tree.add_child(root, popup);
            }
            tree.set_root(root);
            tree.compute_layout(96.0, 96.0);
            let paint = compositor.collect_ui_paint(&tree);
            compositor.render_frame(&[], Default::default(), false, &paint, &output.view, [96, 96]);
            RgbaImage::from_raw(96, 96, output.readback_rgba8(&gpu).unwrap()).unwrap()
        };

        let pixel = |image: &RgbaImage, x, y, wanted: [u8; 4]| {
            let actual = image.get_pixel(x, y).0;
            assert!(actual.into_iter().zip(wanted).all(|(a,b)| a.abs_diff(b) < 3), "({x}, {y}): {actual:?}");
        };
        let black = [0, 0, 0, 255];
        for (path, color) in [(&blue_path, blue), (&red_path, red)] {
            let image = render(Some(path));
            pixel(&image, 10, 68, red); // Main Project tile.
            pixel(&image, 20, 32, red); // Uncovered floating tile.
            pixel(&image, 38, 32, black); // Floating cover in front of the tile and outside the popup.
            pixel(&image, 50, 32, color); // Popup thumbnail over both floating cards.
            pixel(&image, 78, 32, black); // Clipped despite lying within the thumbnail slot.
        }
        let image = render(None);
        pixel(&image, 50, 32, black); // Removing the popup removes its atlas draw immediately.
        pixel(&image, 50, 52, red);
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
