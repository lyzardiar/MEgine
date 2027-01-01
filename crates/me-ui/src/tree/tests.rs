use super::*;

#[test]
fn reorder_children_validates_permutation_and_updates_both_layout_engines() {
    for mut tree in [
        UiTree::new(),
        UiTree::with_engine(LayoutEngine::Recorded(layout_cache::Inputs::default())),
    ] {
        let style = UiStyle {
            direction: FlexDir::Column,
            width: Some(120.0),
            height: Some(30.0),
            ..Default::default()
        };
        let root = tree.spawn("root", WidgetKind::Panel, UiStyle { height: Some(120.0), ..style });
        tree.set_root(root);
        let a = tree.spawn("a", WidgetKind::Panel, style);
        let b = tree.spawn("b", WidgetKind::Panel, style);
        let nested = tree.spawn("nested", WidgetKind::Panel, style);
        tree.add_child(root, a);
        tree.add_child(a, nested);
        tree.add_child(root, b);
        tree.compute_layout(120.0, 120.0);
        assert!(!tree.reorder_children(root, &[b, b]));
        assert!(!tree.reorder_children(root, &[b, nested]));
        assert!(!tree.reorder_children(root, &[b]));
        assert_eq!(tree.get(root).unwrap().children, [a, b]);
        for [first, second] in [[b, a], [a, b]] {
            assert!(tree.reorder_children(root, &[first, second]));
            tree.compute_layout(120.0, 120.0);
            let top = |id| tree.get(id).unwrap().computed_rect.y;
            assert!(top(first) < top(second));
            assert_eq!(top(nested), top(a));
            assert_eq!(tree.get(nested).unwrap().parent, Some(a));
        }
    }
}

#[test]
fn truncate_children_updates_layout_and_preserves_other_edges() {
    for mut tree in [
        UiTree::new(),
        UiTree::with_engine(LayoutEngine::Recorded(layout_cache::Inputs::default())),
    ] {
        let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, width: Some(100.0), height: Some(24.0), gap: 0.0,
            ..Default::default()
        });
        tree.set_root(root);
        let strip = tree.spawn("strip", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, gap: 0.0, ..Default::default()
        });
        let badge_style = UiStyle { width: Some(30.0), flex_shrink: 0.0, ..Default::default() };
        let kept = tree.spawn("kept", WidgetKind::Panel, badge_style);
        let removed = tree.spawn("removed", WidgetKind::Panel, badge_style);
        let removed_last = tree.spawn("removed-last", WidgetKind::Panel, badge_style);
        let kept_child = tree.spawn("kept-child", WidgetKind::Panel, UiStyle::default());
        let suffix = tree.spawn("suffix", WidgetKind::Panel, badge_style);
        tree.add_child(root, strip);
        tree.add_child(strip, kept);
        tree.add_child(strip, removed);
        tree.add_child(kept, kept_child);
        tree.add_child(strip, removed_last);
        tree.add_child(root, suffix);
        tree.truncate_children(strip, 1);
        tree.compute_layout(100.0, 24.0);

        assert_eq!(tree.get(strip).unwrap().children, [kept]);
        assert_eq!(tree.get(kept_child).unwrap().parent, Some(kept));
        assert_eq!(tree.get(removed).unwrap().parent, None);
        assert_eq!(tree.get(removed_last).unwrap().parent, None);
        assert_eq!(tree.get(suffix).unwrap().computed_rect.x, 30.0);
        assert_eq!(tree.hit_test(45.0, 12.0), Some(suffix));
    }
}

#[test]
fn truncate_children_cleans_detached_slider_and_inline_edit_marks() {
    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
        width: Some(200.0), height: Some(100.0), ..Default::default()
    });
    tree.set_root(root);
    let kept_rail = tree.spawn("kept_rail", WidgetKind::Panel, UiStyle { height: Some(20.0), ..Default::default() });
    let mark_style = UiStyle { absolute_pos: Some([0.0; 2]), hit_test_transparent: true, ..Default::default() };
    let kf = tree.spawn("kf", WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(4.0), ..mark_style });
    let kt = tree.spawn("kt", WidgetKind::Panel, UiStyle { width: Some(10.0), height: Some(10.0), ..mark_style });
    tree.add_child(root, kept_rail);
    tree.add_slider_marks(kept_rail, kf, kt, 0.5);

    let detached_container = tree.spawn("detached", WidgetKind::Panel, UiStyle::default());
    let gone_rail = tree.spawn("gone_rail", WidgetKind::Panel, UiStyle { height: Some(20.0), ..Default::default() });
    let gf = tree.spawn("gf", WidgetKind::Panel, UiStyle { width: Some(0.0), height: Some(4.0), ..mark_style });
    let gt = tree.spawn("gt", WidgetKind::Panel, UiStyle { width: Some(10.0), height: Some(10.0), ..mark_style });
    let gone_edit = tree.spawn("gone_edit", WidgetKind::Panel, UiStyle { clip_children: true, ..Default::default() });
    tree.add_child(root, detached_container);
    tree.add_child(detached_container, gone_rail);
    tree.add_slider_marks(gone_rail, gf, gt, 0.25);
    tree.add_child(detached_container, gone_edit);
    tree.follow_inline_edit_caret(gone_edit, 12.0);
    assert_eq!(tree.slider_marks.len(), 2);
    assert_eq!(tree.inline_edit_marks.len(), 1);

    tree.truncate_children(root, 1);
    assert_eq!(tree.slider_marks.len(), 1);
    assert_eq!(tree.slider_marks[0].0, kept_rail);
    assert!(tree.inline_edit_marks.is_empty());
}

#[test]
fn name_index_self_heals_after_rename_and_ignores_style_edits() {
    let mut tree = UiTree::new();
    let a = tree.spawn("old_a", WidgetKind::Panel, UiStyle::default());
    let b = tree.spawn("old_a", WidgetKind::Panel, UiStyle::default());
    assert_eq!(tree.find_by_name("old_a"), Some(a));

    tree.get_mut_style(a).unwrap().fill_color = [1.0, 0.0, 0.0, 1.0];
    assert!(!tree.name_index_dirty.get(), "get_mut_style must not dirty name_index");

    tree.get_mut(a).unwrap().name = "new_a".into();
    assert!(tree.name_index_dirty.get());
    assert_eq!(tree.find_by_name("new_a"), Some(a));
    assert!(!tree.name_index_dirty.get(), "find_by_name lazily rebuilds and clears dirty flag");
    assert_eq!(tree.find_by_name("old_a"), Some(b));
}

#[test]
fn taffy_layout_computes_nested_flex_and_hit_tests() {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        "root",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(1280.0),
            height: Some(720.0),
            padding: 8.0,
            gap: 8.0,
            ..Default::default()
        },
    );
    let sidebar = tree.spawn(
        "sidebar",
        WidgetKind::Panel,
        UiStyle {
            width: Some(260.0),
            height: Some(704.0),
            ..Default::default()
        },
    );
    let viewport = tree.spawn(
        "viewport",
        WidgetKind::ViewportSlot {
            view_id: 0,
            title: "Scene".into(),
        },
        UiStyle {
            flex_grow: 1.0,
            height: Some(704.0),
            ..Default::default()
        },
    );
    tree.add_child(root, sidebar);
    tree.add_child(root, viewport);
    tree.set_root(root);
    tree.compute_layout(1280.0, 720.0);

    let vp_rect = tree.get(viewport).unwrap().computed_rect;
    assert!((vp_rect.x - 276.0).abs() < 1.0);
    assert!(vp_rect.width > 980.0);
    assert_eq!(tree.hit_test(500.0, 300.0), Some(viewport));
}
