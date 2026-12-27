use super::*;
use accesskit::{Node, Role};
use me_ui::{UiPainter, UiStyle, WidgetKind};
use me_ui_bridge::CanvasA11ySnapshot;

fn rect(x: f32, y: f32, width: f32, height: f32) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

fn panel(tree: &mut UiTree, name: &str, bounds: UiRect, style: UiStyle) -> UiNodeId {
    let id = tree.spawn(name, WidgetKind::Panel, style);
    tree.get_mut(id).unwrap().computed_rect = bounds;
    id
}

fn node_id(id: UiNodeId) -> NodeId {
    NodeId(id.to_raw_u64())
}

fn node(update: &TreeUpdate, id: NodeId) -> &Node {
    &update.nodes.iter().find(|(key, _)| *key == id).unwrap().1
}

#[test]
fn native_shell_filters_windows_and_restores_in_window_focus() {
    let first_region = rect(32768.0, 0.0, 600.0, 400.0);
    let second_region = rect(65536.0, 0.0, 700.0, 500.0);
    let regions = [(2, first_region), (3, second_region)];
    let mut tree = UiTree::new();
    let root = panel(
        &mut tree,
        "EditorRoot",
        rect(0.0, 0.0, 1600.0, 1000.0),
        UiStyle::default(),
    );
    tree.set_root(root);
    let main = panel(
        &mut tree,
        "HierarchySection",
        rect(20.0, 40.0, 300.0, 400.0),
        UiStyle::default(),
    );
    let first = panel(&mut tree, "FloatWin_2", first_region, UiStyle::default());
    let second = panel(&mut tree, "FloatWin_3", second_region, UiStyle::default());
    let first_content = panel(
        &mut tree,
        "InspectorBody",
        rect(32778.0, 10.0, 100.0, 200.0),
        UiStyle::default(),
    );
    let second_content = panel(
        &mut tree,
        "ProjectMain",
        rect(65556.0, 20.0, 100.0, 300.0),
        UiStyle::default(),
    );
    let popup = panel(
        &mut tree,
        "Popup",
        rect(32868.0, 100.0, 200.0, 200.0),
        UiStyle {
            popup: true,
            ..Default::default()
        },
    );
    for child in [main, first, second, popup] {
        tree.add_child(root, child);
    }
    tree.add_child(first, first_content);
    tree.add_child(second, second_content);

    let shell = UiPainter::build_accesskit_update(&tree, Some(first_content));
    let first_scope = Scope::for_tree(&tree, &regions, Host::Native(2)).unwrap();
    let second_scope = Scope::for_tree(&tree, &regions, Host::Native(3)).unwrap();
    let main_scope = Scope::for_tree(&tree, &regions, Host::Main).unwrap();
    assert!(first_scope.contains(&tree, first_content));
    assert!(first_scope.contains(&tree, popup));
    assert!(!main_scope.contains(&tree, first_content));
    assert!(!second_scope.contains(&tree, popup));

    let mut scoped = shell.clone();
    // Even invalid disconnected nodes cannot escape into the published native tree.
    scoped.nodes.push((NodeId(1 << 62), Node::new(Role::Label)));
    first_scope.apply(&mut scoped);
    assert_eq!(scoped.nodes.len(), 4);
    assert_eq!(scoped.focus, node_id(first_content));
    assert_eq!(
        node(&scoped, node_id(root)).children(),
        &[node_id(first), node_id(popup)]
    );
    assert_eq!(
        node(&scoped, node_id(root)).bounds(),
        Some(Rect::new(0.0, 0.0, 600.0, 400.0))
    );
    assert_eq!(
        node(&scoped, node_id(first_content)).bounds(),
        Some(Rect::new(10.0, 10.0, 110.0, 210.0))
    );

    let mut other = shell.clone();
    second_scope.apply(&mut other);
    assert_eq!(other.nodes.len(), 3);
    assert_eq!(other.focus, node_id(second));
    assert_eq!(
        node(&other, node_id(second_content)).bounds(),
        Some(Rect::new(20.0, 20.0, 120.0, 320.0))
    );

    let mut main_tree = shell;
    main_scope.apply(&mut main_tree);
    assert_eq!(main_tree.nodes.len(), 2);
    assert_eq!(main_tree.focus, node_id(root));
    assert_eq!(
        node(&main_tree, node_id(main)).bounds(),
        Some(Rect::new(20.0, 40.0, 320.0, 440.0))
    );

    let mut focused_again = UiPainter::build_accesskit_update(&tree, Some(first_content));
    first_scope.apply(&mut focused_again);
    assert_eq!(focused_again.focus, node_id(first_content));
}

#[test]
fn scaled_native_popup_uses_physical_client_bounds() {
    let physical = rect(32769.0, 0.0, 511.0, 631.0);
    let logical = crate::native_dock::logical_rect(physical, 1.5);
    let regions = [(2, physical)];
    let mut tree = UiTree::new();
    tree.set_scale_factor(1.5);
    let root = panel(&mut tree, "EditorRoot", rect(0.0, 0.0, 1200.0, 720.0), UiStyle::default());
    let host = panel(&mut tree, "FloatWin_2", logical, UiStyle::default());
    let popup = panel(&mut tree, "Popup", rect(logical.x + 20.0, 40.0, 100.0, 80.0),
        UiStyle { popup: true, ..Default::default() });
    tree.set_root(root);
    tree.add_child(root, host);
    tree.add_child(root, popup);

    let scope = Scope::for_tree(&tree, &regions, Host::Native(2)).unwrap();
    assert!(scope.contains(&tree, popup));
    assert!(!Scope::for_tree(&tree, &regions, Host::Main).unwrap().contains(&tree, popup));
    let mut shell = UiPainter::build_accesskit_update(&tree, Some(popup));
    scope.apply(&mut shell);
    assert_eq!(shell.focus, node_id(popup));
    assert_eq!(node(&shell, node_id(root)).bounds(), Some(Rect::new(0.0, 0.0, 511.0, 631.0)));
    assert_eq!(node(&shell, node_id(popup)).bounds(), Some(Rect::new(30.0, 60.0, 180.0, 180.0)));
}

#[test]
fn only_game_owner_keeps_canvas_graft_and_translates_canvas_bounds() {
    let host_region = rect(32768.0, 0.0, 640.0, 480.0);
    let regions = [(2, host_region)];
    let mut tree = UiTree::new();
    let root = panel(
        &mut tree,
        "EditorRoot",
        rect(0.0, 0.0, 1600.0, 1000.0),
        UiStyle::default(),
    );
    tree.set_root(root);
    let main = panel(
        &mut tree,
        "HierarchySection",
        rect(0.0, 40.0, 300.0, 920.0),
        UiStyle::default(),
    );
    let floating = panel(&mut tree, "FloatWin_2", host_region, UiStyle::default());
    let game = tree.spawn(
        "game_view",
        WidgetKind::ViewportSlot {
            view_id: 2,
            title: "Game".into(),
        },
        UiStyle::default(),
    );
    tree.get_mut(game).unwrap().computed_rect = rect(32778.0, 30.0, 620.0, 400.0);
    tree.add_child(root, main);
    tree.add_child(root, floating);
    tree.add_child(floating, game);

    let shell = UiPainter::build_accesskit_update(&tree, Some(main));
    let canvas_id = NodeId(1 << 63);
    let mut button = Node::new(Role::Button);
    button.set_bounds(Rect::new(32788.0, 50.0, 32848.0, 90.0));
    let mut combined = shell.clone();
    let mut snapshot = CanvasA11ySnapshot {
        revision: 1,
        nodes: vec![(canvas_id, button)],
        focus: Some(canvas_id),
    };
    assert!(snapshot.attach_to(&mut combined, node_id(game)));
    let native = Scope::for_tree(&tree, &regions, Host::Native(2)).unwrap();
    let main_scope = Scope::for_tree(&tree, &regions, Host::Main).unwrap();
    assert!(native.contains(&tree, game));
    assert!(!main_scope.contains(&tree, game));

    let mut active = combined.clone();
    native.apply(&mut active);
    assert_eq!(active.focus, canvas_id);
    assert_eq!(node(&active, node_id(game)).children(), &[canvas_id]);
    assert_eq!(
        node(&active, canvas_id).bounds(),
        Some(Rect::new(20.0, 50.0, 80.0, 90.0))
    );
    main_scope.apply(&mut combined);
    assert_eq!(combined.focus, node_id(root));
    assert!(
        !combined
            .nodes
            .iter()
            .any(|(id, _)| *id == canvas_id || *id == node_id(game))
    );

    snapshot.focus = None;
    let mut readable = shell;
    assert!(snapshot.attach_to(&mut readable, node_id(game)));
    native.apply(&mut readable);
    assert_eq!(readable.focus, node_id(floating));
    assert_eq!(node(&readable, node_id(game)).children(), &[canvas_id]);
}

#[test]
fn legacy_main_is_unfiltered_and_missing_native_window_has_empty_root() {
    let mut tree = UiTree::new();
    let root = panel(
        &mut tree,
        "EditorRoot",
        rect(0.0, 0.0, 500.0, 500.0),
        UiStyle::default(),
    );
    let floating = panel(
        &mut tree,
        "FloatWin_2",
        rect(10.0, 40.0, 400.0, 300.0),
        UiStyle::default(),
    );
    tree.set_root(root);
    tree.add_child(root, floating);
    assert!(Scope::for_tree(&tree, &[], Host::Main).is_none());
    assert!(Scope::for_tree(&tree, &[], Host::Combined).is_none());
    let mut shell = UiPainter::build_accesskit_update(&tree, Some(floating));
    Scope::for_tree(&tree, &[], Host::Native(2))
        .unwrap()
        .apply(&mut shell);
    assert_eq!(shell.nodes.len(), 1);
    assert_eq!(shell.focus, node_id(root));
    assert_eq!(
        node(&shell, node_id(root)).bounds(),
        Some(Rect::new(0.0, 0.0, 0.0, 0.0))
    );
}
