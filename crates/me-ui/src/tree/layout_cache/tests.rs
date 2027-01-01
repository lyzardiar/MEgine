use super::*;
use crate::tree::{Align, FlexDir, LayoutEngine, UiStyle, UiTree, WidgetKind};

fn new(recorded: bool) -> UiTree {
    if recorded {
        UiTree::with_engine(LayoutEngine::Recorded(Inputs::default()))
    } else {
        UiTree::new()
    }
}

fn panel(tree: &mut UiTree, name: &str, style: UiStyle) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, style)
}

#[test]
fn horizontal_slider_marks_follow_their_own_rail_after_resize() {
    for recorded in [false, true] {
        let mut tree = new(recorded);
        let root = panel(&mut tree, "Panel", UiStyle { gap: 0.0, ..Default::default() });
        tree.set_root(root);
        let mut sliders = Vec::new();
        for t in [0.0, 0.25, 1.0, f32::NAN] {
            let rail = panel(&mut tree, "Volume", UiStyle { height: Some(24.0), ..Default::default() });
            tree.add_child(root, rail);
            let mark = UiStyle { absolute_pos: Some([0.0; 2]), hit_test_transparent: true, ..Default::default() };
            let fill = panel(&mut tree, "Fill", UiStyle { width: Some(0.0), height: Some(3.0), ..mark });
            let thumb = panel(&mut tree, "Thumb", UiStyle { width: Some(12.0), height: Some(12.0), ..mark });
            tree.add_slider_marks(rail, fill, thumb, t);
            sliders.push((rail, fill, thumb, if t.is_finite() { t } else { 0.0 }));
        }
        for width in [120.0_f32, 235.0, 12.0, 8.0] {
            tree.set_style(root, UiStyle { width: Some(width), height: Some(96.0), gap: 0.0, ..Default::default() });
            tree.compute_layout(width, 96.0);
            for &(rail, fill, thumb, t) in &sliders {
                let rect = tree.get(rail).unwrap().computed_rect;
                let f = tree.get(fill).unwrap().computed_rect;
                let h = tree.get(thumb).unwrap().computed_rect;
                assert_eq!(rect.width, width);
                assert_eq!((f.x, f.width, f.height), (rect.x, (width * t).round(), 3.0));
                assert_eq!(h.x - rect.x, (width * t - 6.0).clamp(0.0, (width - 12.0).max(0.0)).round());
                assert_eq!((h.y - rect.y, h.width, h.height), (6.0, 12.0, 12.0));
                assert_eq!(tree.hit_test(h.x + 6.0, h.y + 6.0), Some(rail));
            }
        }
    }
}

fn workspace(
    recorded: bool,
    tile_count: usize,
    scroll: f32,
    float_x: f32,
    decorated: bool,
) -> UiTree {
    let mut tree = new(recorded);
    let root = panel(
        &mut tree,
        "EditorRoot",
        UiStyle {
            direction: FlexDir::Row,
            padding: 4.25,
            gap: 2.25,
            ..Default::default()
        },
    );
    tree.set_root(root);
    let left = panel(
        &mut tree,
        "Hierarchy",
        UiStyle {
            width: Some(140.5),
            ..Default::default()
        },
    );
    tree.add_child(root, left);
    let project = panel(
        &mut tree,
        "Project",
        UiStyle {
            flex_grow: 1.0,
            flex_shrink: 2.0,
            clip_children: true,
            ..Default::default()
        },
    );
    tree.add_child(root, project);
    let row = panel(
        &mut tree,
        "ProjectRow",
        UiStyle {
            direction: FlexDir::Row,
            width: Some(440.0),
            height: Some(84.0),
            absolute_pos: Some([3.75, -scroll]),
            gap: 4.5,
            ..Default::default()
        },
    );
    tree.add_child(project, row);
    for i in 0..tile_count {
        let tile = tree.spawn(
            format!("Tile{i}"),
            WidgetKind::Button {
                label: if decorated {
                    "Selected".into()
                } else {
                    "Idle".into()
                },
                pressed: false,
                hovered: decorated,
            },
            UiStyle {
                height: Some(78.25),
                flex_grow: 1.0,
                fill_color: if decorated { [1.0; 4] } else { [0.0; 4] },
                ..Default::default()
            },
        );
        tree.add_child(row, tile);
        let label = panel(
            &mut tree,
            "Thumbnail",
            UiStyle {
                width: Some(56.5),
                height: Some(52.5),
                align_items: Some(Align::Center),
                ..Default::default()
            },
        );
        tree.add_child(tile, label);
    }
    let float = panel(
        &mut tree,
        "FloatDock",
        UiStyle {
            absolute_pos: Some([float_x, 28.25]),
            width: Some(180.5),
            height: Some(180.25),
            overlay: true,
            clip_children: true,
            direction: FlexDir::Row,
            ..Default::default()
        },
    );
    tree.add_child(root, float);
    let viewport = tree.spawn(
        "Scene",
        WidgetKind::ViewportSlot {
            view_id: 7,
            title: "Scene".into(),
        },
        UiStyle {
            flex_grow: 1.0,
            ..Default::default()
        },
    );
    tree.add_child(float, viewport);
    let popup = panel(
        &mut tree,
        "Popup",
        UiStyle {
            width: Some(80.75),
            height: Some(50.25),
            absolute_pos: Some([float_x + 50.25, 48.5]),
            popup: true,
            ..Default::default()
        },
    );
    tree.add_child(root, popup);
    tree
}

fn assert_equal(reference: &UiTree, retained: &UiTree) {
    let rects = |tree: &UiTree| {
        tree.iter()
            .map(|(_, node)| {
                let rect = node.computed_rect;
                (
                    node.name.clone(),
                    [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits),
                    node.layout_dirty,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(rects(reference), rects(retained));
    let hit = |tree: &UiTree, x, y| {
        tree.hit_test(x, y)
            .and_then(|id| tree.get(id))
            .map(|node| node.name.clone())
    };
    for x in (0..800).step_by(11) {
        for y in (0..450).step_by(9) {
            assert_eq!(
                hit(reference, x as f32, y as f32),
                hit(retained, x as f32, y as f32)
            );
        }
    }
}

#[test]
fn retained_layout_matches_fresh_solve_for_scroll_resize_floating_and_popup() {
    SOLVERS.with_borrow_mut(|solvers| *solvers = Solvers::default());
    for (tiles, scroll, float_x, w, decorated) in [
        (4, 15.5, 220.25, 800.0, false),
        (4, 15.5, 220.25, 800.0, true),
        (4, 43.25, 220.25, 800.0, true),
        (5, 43.25, 301.75, 720.0, false),
        (4, 15.5, 220.25, 800.0, true),
        (5, 43.25, 301.75, 720.0, true),
        (5, 44.5, 320.25, 670.0, true),
    ] {
        let mut reference = workspace(false, tiles, scroll, float_x, decorated);
        let mut retained = workspace(true, tiles, scroll, float_x, decorated);
        reference.compute_layout(w, 440.0);
        retained.compute_layout(w, 440.0);
        assert_equal(&reference, &retained);
    }
    SOLVERS.with_borrow(|solvers| {
        assert_eq!(solvers.recent.len(), 2);
        assert_eq!(solvers.reused, 5);
        assert_eq!(
            solvers.solved, 5,
            "identical layout inputs skip the full solve"
        );
    });
}

#[test]
fn retained_layout_preserves_frame_rects_and_relayouts_after_ui_mutation() {
    SOLVERS.with_borrow_mut(|solvers| *solvers = Solvers::default());
    let mut reference = workspace(false, 4, 19.25, 165.125, false);
    let mut retained = workspace(true, 4, 19.25, 165.125, false);
    reference.compute_layout(800.0, 440.0);
    retained.compute_layout(800.0, 440.0);
    let mut later_frame = workspace(true, 4, 49.75, 460.0, true);
    later_frame.compute_layout(720.0, 400.0);
    assert_equal(&reference, &retained);

    for tree in [&mut reference, &mut retained] {
        let popup = tree
            .iter()
            .find(|(_, node)| node.name == "Popup")
            .unwrap()
            .0;
        let style = UiStyle {
            absolute_pos: None,
            ..tree.get(popup).unwrap().style
        };
        tree.set_style(popup, style);
        tree.compute_layout(680.0, 400.0);
    }
    assert_equal(&reference, &retained);

    for tree in [&mut reference, &mut retained] {
        let root = tree.root().unwrap();
        let popup = tree
            .iter()
            .find(|(_, node)| node.name == "Popup")
            .unwrap()
            .0;
        let style = UiStyle {
            absolute_pos: Some([123.25, 39.5]),
            ..tree.get(popup).unwrap().style
        };
        tree.set_style(popup, style);
        let late = panel(
            tree,
            "LateMenu",
            UiStyle {
                popup: true,
                absolute_pos: Some([250.0, 80.0]),
                width: Some(170.0),
                height: Some(120.0),
                ..Default::default()
            },
        );
        tree.add_child(root, late);
        // Render/input order can be adjusted without changing the solver's edge order.
        tree.get_mut(root).unwrap().children.reverse();
        tree.compute_layout(680.0, 400.0);
    }
    assert_equal(&reference, &retained);
}

#[test]
fn mutable_node_layout_styles_sync_once_on_both_engines() {
    for recorded in [false, true] {
        let mut tree = new(recorded);
        let root = panel(&mut tree, "root", UiStyle { direction: FlexDir::Row, width: Some(200.0), height: Some(120.0), gap: 0.0, ..Default::default() });
        let a = panel(&mut tree, "a", UiStyle { width: Some(40.0), height: Some(20.0), flex_shrink: 0.0, ..Default::default() });
        let b = panel(&mut tree, "b", UiStyle { width: Some(40.0), height: Some(20.0), flex_shrink: 0.0, ..Default::default() });
        tree.set_root(root);
        tree.add_child(root, a);
        tree.add_child(root, b);
        // Multiple borrows and multiple field edits before the first layout coalesce.
        tree.get_mut(a).unwrap().style.width = Some(60.0);
        tree.get_mut(a).unwrap().style.height = Some(30.0);
        tree.get_mut(a).unwrap().style.absolute_pos = Some([10.0, 12.0]);
        {
            let style = &mut tree.get_mut(b).unwrap().style;
            style.width = Some(20.0);
            style.flex_grow = 1.0;
        }
        assert_eq!(tree.pending_style_checks.len(), 2);
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.solver_style_updates, 2);
        assert_eq!(tree.get(a).unwrap().computed_rect, UiRect { x: 10.0, y: 12.0, width: 60.0, height: 30.0 });
        assert_eq!(tree.get(b).unwrap().computed_rect.width, 200.0);
        assert!(tree.pending_style_checks.is_empty());

        // Interleave the explicit setter with an already queued borrow, then borrow again.
        tree.get_mut(a).unwrap().style.width = Some(99.0);
        let style = UiStyle { width: Some(80.0), absolute_pos: None, ..tree.get(a).unwrap().style };
        tree.set_style(a, style);
        tree.get_mut(a).unwrap().style.width = Some(70.0);
        tree.get_mut(a).unwrap().style.height = Some(40.0);
        {
            let style = &mut tree.get_mut(b).unwrap().style;
            style.width = Some(30.0);
            style.flex_grow = 0.0;
            style.flex_shrink = 2.0;
        }
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.get(a).unwrap().computed_rect, UiRect { x: 0.0, y: 0.0, width: 70.0, height: 40.0 });
        assert_eq!(tree.get(b).unwrap().computed_rect, UiRect { x: 70.0, y: 0.0, width: 30.0, height: 20.0 });
        assert_eq!(tree.solver_style_updates, 4);

        // A constrained row exercises actual flex shrink, not only stored style.
        tree.get_mut(root).unwrap().style.width = Some(80.0);
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.get(a).unwrap().computed_rect.width, 70.0);
        assert_eq!(tree.get(b).unwrap().computed_rect.width, 10.0);

        let previous = tree.solver_style_updates;
        let resized = UiStyle { width: Some(200.0), ..tree.get(root).unwrap().style };
        tree.set_style(root, resized);
        assert_eq!(tree.solver_style_updates, previous + 1, "unborrowed set_style updates immediately");
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.get(b).unwrap().computed_rect.width, 30.0);
        tree.get_mut(a).unwrap().style.width = Some(100.0);
        tree.get_mut(a).unwrap().style.width = Some(70.0);
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.solver_style_updates, previous + 1, "reverted changes do not invalidate the solver");

        let writes = tree.solver_style_updates;
        {
            let node = tree.get_mut(a).unwrap();
            node.style.fill_color = [0.5; 4];
            node.accessible_label = Some("changed".into());
            node.kind = WidgetKind::Label { text: "changed".into(), font_size: 10.0 };
            node.computed_rect.x = 999.0;
        }
        let paint_only = UiStyle { border_color: [1.0; 4], ..tree.get(a).unwrap().style };
        tree.set_style(a, paint_only);
        tree.compute_layout(200.0, 120.0);
        assert_eq!(tree.solver_style_updates, writes, "paint and text must not update Taffy");
        assert_eq!(tree.get(a).unwrap().computed_rect.x, 0.0);
    }
}

#[test]
fn recorded_borrows_preserve_cache_reuse_for_unchanged_layout() {
    SOLVERS.with_borrow_mut(|solvers| *solvers = Solvers::default());
    let mut tree = workspace(true, 4, 19.25, 165.125, false);
    let root = tree.root().unwrap();
    tree.compute_layout(800.0, 440.0);
    SOLVERS.with_borrow(|s| assert_eq!((s.reused, s.solved), (0, 1)));
    for _ in 0..3 { tree.get_mut(root).unwrap().accessible_label = Some("label".into()); }
    tree.get_mut(root).unwrap().style.fill_color = [0.7; 4];
    assert_eq!(tree.pending_style_checks.len(), 1);
    tree.compute_layout(800.0, 440.0);
    SOLVERS.with_borrow(|s| assert_eq!((s.reused, s.solved), (1, 1)));
    assert_eq!(tree.solver_style_updates, 0);
    let mut same = workspace(true, 4, 19.25, 165.125, true);
    let same_root = same.root().unwrap();
    same.get_mut(same_root).unwrap().style.text_color = [0.2; 4];
    same.compute_layout(800.0, 440.0);
    SOLVERS.with_borrow(|s| assert_eq!((s.reused, s.solved), (2, 1)));
    assert_equal(&tree, &same);
}

#[test]
fn remove_last_children_handles_tail_and_interleaved_edges() {
    let mut inputs = Inputs::default();
    inputs.add_child(1, 10);
    inputs.add_child(2, 20);
    inputs.add_child(1, 11);
    inputs.add_child(2, 21);
    inputs.add_child(1, 12);
    inputs.add_child(1, 13);

    inputs.remove_last_children(1, 0);
    assert_eq!(inputs.edges.len(), 6);

    // Removes 13 and 12 via tail fast path.
    inputs.remove_last_children(1, 2);
    assert_eq!(inputs.edges, [(1, 10), (2, 20), (1, 11), (2, 21)]);
    assert_eq!(inputs.edges_hash(), hash_edges(&inputs.edges));

    // Removes interleaved children 10 and 11 via O(E) compaction while preserving parent 2.
    inputs.remove_last_children(1, 2);
    assert_eq!(inputs.edges, [(2, 20), (2, 21)]);
    assert_eq!(inputs.edges_hash(), hash_edges(&inputs.edges));
}

#[test]
fn solver_cache_retains_eight_topologies_and_supports_16k_limit() {
    assert_eq!(MAX_SOLVERS, 8);
    assert_eq!(MAX_NODES, 16384);
    SOLVERS.with_borrow_mut(|solvers| *solvers = Solvers::default());
    let trees: Vec<_> = (0..MAX_SOLVERS).map(|n| workspace(true, n + 1, 0.0, 100.0, false)).collect();
    for mut tree in trees {
        tree.compute_layout(800.0, 440.0);
    }
    SOLVERS.with_borrow(|s| {
        assert_eq!(s.recent.len(), MAX_SOLVERS);
        assert_eq!(s.reused, 0);
    });
    // First topology (tiles = 1) must still be cached and reused.
    let mut first_again = workspace(true, 1, 0.0, 100.0, false);
    first_again.compute_layout(800.0, 440.0);
    SOLVERS.with_borrow(|s| {
        assert_eq!(s.recent.len(), MAX_SOLVERS);
        assert_eq!(s.reused, 1);
    });
}
