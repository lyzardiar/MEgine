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
