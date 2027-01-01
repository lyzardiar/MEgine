use super::*;
use crate::tree::UiStyle;

#[test]
fn scale_factor_scales_sdf_viewports_clips_and_accesskit() {
    let mut tree = UiTree::new();
    tree.set_scale_factor(1.5);
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle {
        width: Some(200.0), height: Some(100.0), clip_children: true,
        fill_color: [0.2, 0.2, 0.2, 1.0], border_width: 1.0, corner_radius: 4.0,
        ..Default::default()
    });
    let slot = tree.spawn("Scene", WidgetKind::ViewportSlot { view_id: 0, title: "scene".into() }, UiStyle {
        width: Some(120.0), height: Some(80.0), ..Default::default()
    });
    tree.add_child(root, slot);
    tree.set_root(root);
    tree.compute_layout(200.0, 100.0);

    let paint = UiPainter::collect(&tree);
    assert_eq!(paint.sdf_rects.len(), 1);
    assert_eq!(paint.sdf_rects[0].bounds, [0.0, 0.0, 300.0, 150.0]);
    assert_eq!(paint.sdf_rects[0].border_width, 1.5);
    assert_eq!(paint.sdf_rects[0].corner_radii, [6.0; 4]);
    assert_eq!(paint.sdf_rects[0].gradient_params, [0.0; 4]);
    assert_eq!(paint.viewports.len(), 1);
    assert_eq!(paint.viewports[0].rect, UiRect { x: 0.0, y: 0.0, width: 180.0, height: 120.0 });

    let ak = UiPainter::build_accesskit_update(&tree, Some(slot));
    let root_node = ak.nodes.iter().find(|(id, _)| *id == AkNodeId(root.to_raw_u64())).unwrap();
    assert_eq!(root_node.1.bounds(), Some(AkRect::new(0.0, 0.0, 300.0, 150.0)));
}

#[test]
fn gradient_and_checker_fields_map_to_sdf_instances() {
    let mut tree = UiTree::new();
    tree.set_scale_factor(2.0);
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle {
        width: Some(100.0), height: Some(40.0),
        fill_color: [1.0, 0.0, 0.0, 1.0],
        gradient_end_color: Some([0.0, 0.0, 1.0, 0.5]),
        gradient_direction: [0.0, 1.0],
        gradient_checker_px: 6.0,
        ..Default::default()
    });
    tree.set_root(root);
    tree.compute_layout(100.0, 40.0);

    let paint = UiPainter::collect(&tree);
    assert_eq!(paint.sdf_rects.len(), 1);
    assert_eq!(paint.sdf_rects[0].gradient_end, [0.0, 0.0, 1.0, 0.5]);
    assert_eq!(paint.sdf_rects[0].gradient_params, [0.0, 1.0, 12.0, 2.0]);
}

#[test]
fn paint_bands_follow_layer_order_and_skip_empty_physical_bounds() {
    let mut tree = UiTree::new();
    tree.set_scale_factor(1.5);
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(20.0), height: Some(16.0), ..Default::default() });
    let clip = tree.spawn("Clip", WidgetKind::Panel, UiStyle { absolute_pos: Some([2.0, 3.0]), width: Some(8.0), height: Some(6.0), overlay: true, clip_children: true, ..Default::default() });
    let color = [0.1, 0.3, 0.5, 1.0];
    let bands = [
        UiPaintBand { top: 0.0, bottom: 1.0, color },
        UiPaintBand { top: 3.0, bottom: 3.1, color },
        UiPaintBand { top: 1.0, bottom: 7.0, color },
        UiPaintBand { top: 8.5, bottom: 9.0, color },
    ];
    let bar = tree.spawn_with_paint_bands("Bar", WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        absolute_pos: Some([-2.0, -2.0]), width: Some(12.0), height: Some(10.0), ..Default::default()
    }, &bands);
    let cursor = tree.spawn("Bar::cur", WidgetKind::Panel, UiStyle { absolute_pos: Some([3.0, 4.0]), width: Some(2.0), height: Some(1.0), fill_color: [1.0; 4], hit_test_transparent: true, ..Default::default() });
    let empty = tree.spawn_with_paint_bands("Empty", WidgetKind::Panel, UiStyle { absolute_pos: Some([4.0, 0.0]), width: Some(0.0), height: Some(8.0), ..Default::default() }, &bands);
    let popup = tree.spawn_with_paint_bands("Popup", WidgetKind::Panel, UiStyle { absolute_pos: Some([16.0, 1.0]), width: Some(2.0), height: Some(8.0), popup: true, ..Default::default() }, &bands[2..3]);
    tree.add_child(root, clip);
    tree.add_child(clip, bar);
    tree.add_child(bar, cursor);
    tree.add_child(clip, empty);
    tree.add_child(root, popup);
    tree.set_root(root);
    tree.compute_layout(20.0, 16.0);

    let paint = UiPainter::collect(&tree);
    assert!(paint.sdf_rects.is_empty());
    assert_eq!(paint.overlay_sdf_rects.len(), 2);
    assert_eq!(paint.popup_sdf_rects.len(), 1);
    let overlay = &paint.overlay_sdf_rects;
    assert_eq!(overlay[0].bounds, [0.0, 3.0, 18.0, 9.0]);
    assert_eq!(overlay[0].fill_color, color);
    assert_eq!(overlay[0].clip_rect, [3.0, 4.5, 12.0, 9.0]);
    assert_eq!(overlay[1].fill_color, [1.0; 4]);
    assert_eq!(overlay[1].clip_rect, overlay[0].clip_rect);
    assert_eq!(tree.hit_test(3.0, 6.0), Some(bar));
}
