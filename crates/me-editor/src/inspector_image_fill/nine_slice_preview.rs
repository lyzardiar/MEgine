//! 9-slice border overlay guide lines inside the 68×68 UiImage preview box and Flip X/Y row.

use crate::insp_widgets::{checkbox_box, property_rows};
use crate::theme_ext::pk;
use me_asset::SpriteRegion;
use me_scene::UiImage;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

const PREVIEW_SIZE: f32 = 68.0;
const GUIDE_COLOR: [f32; 4] = [0.18, 0.86, 0.78, 0.95];

pub(crate) fn has_border(border: [f32; 4]) -> bool {
    border.into_iter().any(|v| v.is_finite() && v > 0.0)
}

pub(crate) fn overlay_guides(tree: &mut UiTree, slot: UiNodeId, region: Option<SpriteRegion>, [w, h]: [u32; 2]) {
    let Some(region) = region else { return; };
    if w == 0 || h == 0 || !has_border(region.border) { return; }
    let [left, bottom, right, top] = region.border;
    let [wf, hf] = [w as f32, h as f32];
    let x_l = (left.max(0.0) / wf * PREVIEW_SIZE).clamp(0.0, PREVIEW_SIZE - 1.0);
    let x_r = ((wf - right.max(0.0)) / wf * PREVIEW_SIZE).clamp(0.0, PREVIEW_SIZE - 1.0);
    let y_t = (top.max(0.0) / hf * PREVIEW_SIZE).clamp(0.0, PREVIEW_SIZE - 1.0);
    let y_b = ((hf - bottom.max(0.0)) / hf * PREVIEW_SIZE).clamp(0.0, PREVIEW_SIZE - 1.0);

    let guides = [
        ("UiImagePreview::slice_l", [x_l, 0.0], [1.0, PREVIEW_SIZE], left),
        ("UiImagePreview::slice_r", [x_r, 0.0], [1.0, PREVIEW_SIZE], right),
        ("UiImagePreview::slice_t", [0.0, y_t], [PREVIEW_SIZE, 1.0], top),
        ("UiImagePreview::slice_b", [0.0, y_b], [PREVIEW_SIZE, 1.0], bottom),
    ];
    for (name, pos, size, edge) in guides {
        if !edge.is_finite() || edge <= 0.0 { continue; }
        let line = tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos),
            width: Some(size[0]),
            height: Some(size[1]),
            corner_radius: 0.0,
            fill_color: GUIDE_COLOR,
            hit_test_transparent: true,
            ..Default::default()
        });
        tree.add_child(slot, line);
    }
}

pub(crate) fn border_label(tree: &mut UiTree, info: UiNodeId, region: Option<SpriteRegion>) {
    let Some(region) = region else { return; };
    if !has_border(region.border) { return; }
    let [l, b, r, t] = region.border;
    let text = format!("Border: {l:.0}/{b:.0}/{r:.0}/{t:.0} px");
    let label = tree.spawn("UiImagePreview::border", WidgetKind::Label { text, font_size: 11.0 }, UiStyle {
        height: Some(16.0),
        text_color: GUIDE_COLOR,
        ellipsis: true,
        ..Default::default()
    });
    tree.add_child(info, label);
}

pub(crate) fn flip_row(tree: &mut UiTree, body: UiNodeId, image: &UiImage) {
    let row = property_rows(tree, body, "UiImgFlipRow", "Flip", 64.0, 6.0).1;
    for (id, caption, checked) in [
        ("UiImgFlipXToggle", "X", image.flip_x),
        ("UiImgFlipYToggle", "Y", image.flip_y),
    ] {
        let label = tree.spawn(format!("{id}::lbl"), WidgetKind::Label { text: caption.into(), font_size: 11.5 }, UiStyle {
            height: Some(20.0),
            text_color: pk::TEXT,
            ..Default::default()
        });
        let control = checkbox_box(tree, id, checked);
        tree.set_style(control, UiStyle { width: Some(20.0), height: Some(20.0), ..tree.get(control).unwrap().style });
        tree.add_child(row, control);
        tree.add_child(row, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::SpriteFilterMode;

    fn region_with_border(border: [f32; 4]) -> SpriteRegion {
        SpriteRegion {
            rect_px: [0, 0, 100, 100],
            pixels_per_unit: 100.0,
            pivot: [0.5, 0.5],
            border,
            filter_mode: SpriteFilterMode::Linear,
        }
    }

    #[test]
    fn nine_slice_guides_render_only_for_nonzero_borders() {
        let mut tree = UiTree::new();
        let slot = tree.spawn("UiImagePreview::texture", WidgetKind::Panel, UiStyle::default());
        overlay_guides(&mut tree, slot, Some(region_with_border([0.0; 4])), [100, 100]);
        assert!(tree.get(slot).unwrap().children.is_empty());

        let mut tree = UiTree::new();
        let slot = tree.spawn("UiImagePreview::texture", WidgetKind::Panel, UiStyle::default());
        let info = tree.spawn("UiImagePreview::info", WidgetKind::Panel, UiStyle::default());
        let region = Some(region_with_border([10.0, 20.0, 30.0, 40.0]));
        overlay_guides(&mut tree, slot, region, [100, 100]);
        border_label(&mut tree, info, region);
        let names: Vec<_> = tree.get(slot).unwrap().children.iter().map(|&id| tree.get(id).unwrap().name.clone()).collect();
        assert_eq!(names, vec![
            "UiImagePreview::slice_l",
            "UiImagePreview::slice_r",
            "UiImagePreview::slice_t",
            "UiImagePreview::slice_b",
        ]);
        assert_eq!(tree.get(info).unwrap().children.len(), 1);
        let l = tree.get(tree.get(slot).unwrap().children[0]).unwrap();
        assert_eq!(l.style.absolute_pos, Some([6.8, 0.0]));
    }
}
