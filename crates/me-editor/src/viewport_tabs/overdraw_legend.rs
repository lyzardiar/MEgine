use super::*;

// Display colours from fs_tonemap in tonemap_agx.wgsl. The counters exclude the grid and UI.
const SCALE: [(&str, [f32; 4]); 4] = [
    ("1", [0.12, 0.45, 0.95, 1.0]),
    ("2", [0.14, 0.85, 0.34, 1.0]),
    ("3", [0.96, 0.78, 0.10, 1.0]),
    ("4+", [1.0, 0.22, 0.10, 1.0]),
];

pub(super) fn build(tree: &mut UiTree, viewport: UiNodeId, width: f32, height: f32) {
    if width < 156.0 || height < 42.0 { return; }
    let w = (width - 16.0).min(188.0);
    let h = if height >= 96.0 { 48.0 } else { 26.0 };
    let legend = tree.spawn("OverdrawLegend", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), absolute_pos: Some([8.0, height - h - 8.0]),
        fill_color: pk::FLOAT_BG, border_width: 1.0, border_color: pk::FLOAT_BORDER, corner_radius: 5.0,
        overlay: true, hit_test_transparent: true, ..Default::default()
    });
    if h > 26.0 {
        let caption = if w < 180.0 { "3D mesh fragments" } else { "3D meshes before depth test" };
        label(tree, legend, "scope", caption, 8.0, 4.0, w - 16.0);
    }
    let stride = (w - 12.0) / 4.0;
    for (i, (count, color)) in SCALE.into_iter().enumerate() {
        let x = 7.0 + stride * i as f32;
        let chip = tree.spawn(format!("OverdrawLegend::Chip{count}"), WidgetKind::Panel, UiStyle {
            width: Some(10.0), height: Some(10.0), absolute_pos: Some([x, h - 18.0]),
            fill_color: color, corner_radius: 2.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(legend, chip);
        label(tree, legend, count, count, x + 14.0, h - 21.5, stride - 14.0);
    }
    tree.add_child(viewport, legend);
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, x: f32, y: f32, w: f32) {
    let id = kit::text(tree, format!("OverdrawLegend::{id}"), text, 11.0, pk::HI, FontKind::Sans, Some(w));
    let style = tree.get(id).unwrap().style;
    tree.set_style(id, UiStyle { absolute_pos: Some([x, y]), hit_test_transparent: true, ..style });
    tree.add_child(parent, id);
}

#[test]
fn overdraw_legend_paints_all_levels_above_the_viewport_without_intercepting_clicks() {
    for (w, h) in [(156.0, 50.0), (188.0, 145.0), (640.0, 480.0)] {
        let mut tree = UiTree::new();
        let root = tree.spawn("Scene", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
            width: Some(w), height: Some(h), clip_children: true, ..Default::default()
        });
        build(&mut tree, root, w, h);
        tree.set_root(root);
        tree.compute_layout(w, h);
        let paint = me_ui::paint::UiPainter::collect(&tree);
        for (_, color) in SCALE {
            assert!(!paint.sdf_rects.iter().any(|r| r.fill_color == color));
            let [x, y, cw, ch] = paint.overlay_sdf_rects.iter().find(|r| r.fill_color == color).unwrap().bounds;
            assert!(x > 0.0 && y > 0.0 && x + cw < w && y + ch < h);
            assert_eq!(tree.hit_test(x + cw * 0.5, y + ch * 0.5), Some(root));
        }
    }
}
