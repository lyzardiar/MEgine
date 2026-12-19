use accesskit::NodeId;
use accesskit_consumer::Tree;
use me_ui::{UiNodeId, UiPainter, UiStyle, UiTree, WidgetKind};

fn panel(tree: &mut UiTree, name: &str) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle::default())
}

#[test]
fn initial_tree_excludes_unmounted_hierarchy_status_strips() {
    let mut ui = UiTree::new();
    let root = panel(&mut ui, "Hierarchy");
    ui.set_root(root);
    for _ in 0..6 {
        let row = panel(&mut ui, "EntityRow");
        ui.add_child(root, row);
        panel(&mut ui, "EntityRow::statuses");
    }

    let update = UiPainter::build_accesskit_update(&ui, None);
    let count = update.nodes.len();
    // Use the same consumer as the Windows adapter. An orphan panics at activation.
    Tree::new(update, true);
    assert_eq!(count, 7);
}

#[test]
fn truncated_badges_drop_their_whole_branch_and_release_focus() {
    let mut ui = UiTree::new_reusing_layout();
    let root = panel(&mut ui, "row");
    let strip = panel(&mut ui, "statuses");
    let badge = panel(&mut ui, "badge");
    let caption = panel(&mut ui, "caption");
    let kept = panel(&mut ui, "kept");
    ui.set_root(root);
    ui.add_child(root, strip);
    ui.add_child(strip, kept);
    ui.add_child(strip, badge);
    ui.add_child(badge, caption);
    let visible = UiPainter::build_accesskit_update(&ui, Some(caption));
    assert_eq!(visible.focus, NodeId(caption.to_raw_u64()));
    assert_eq!(visible.nodes.len(), 5);
    Tree::new(visible, true);

    ui.truncate_children(strip, 1);
    let hidden = UiPainter::build_accesskit_update(&ui, Some(caption));
    assert_eq!(hidden.focus, NodeId(root.to_raw_u64()));
    assert_eq!(hidden.nodes.len(), 3);
    let strip_node = hidden
        .nodes
        .iter()
        .find(|(id, _)| id.0 == strip.to_raw_u64())
        .unwrap();
    assert_eq!(strip_node.1.children(), &[NodeId(kept.to_raw_u64())]);
    Tree::new(hidden, true);
}

#[test]
fn unmounted_tree_has_a_valid_fallback_root() {
    let mut ui = UiTree::new();
    let pending = panel(&mut ui, "pending");
    let update = UiPainter::build_accesskit_update(&ui, Some(pending));
    assert_eq!(update.nodes.len(), 1);
    assert_eq!(update.nodes[0].0, update.focus);
    assert_ne!(update.focus, NodeId(pending.to_raw_u64()));
    Tree::new(update, true);
}
