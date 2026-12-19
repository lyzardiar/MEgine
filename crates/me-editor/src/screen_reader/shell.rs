//! Compose one AccessKit tree using the editor shell's existing node identity.

use accesskit::TreeUpdate;
use me_ui::{UiNodeId, UiPainter, UiTree, WidgetKind};
use crate::inspector_particle_2d::{focused_control, trails};
use crate::state::{EditorState, FocusPanel};

pub(crate) fn game_node(tree: &UiTree) -> Option<UiNodeId> {
    tree.iter().find_map(|(id, node)| {
        (node.name == "game_view" && matches!(node.kind, WidgetKind::ViewportSlot { view_id: 2, .. })
            && crate::game_input::physical_game_slot(node.computed_rect).is_some()).then_some(id)
    })
}

pub(super) fn shell_update(tree: &UiTree, state: &EditorState) -> TreeUpdate {
    let focus = tree.iter().find_map(|(id, node)| matches!(node.kind, WidgetKind::TextInput { focused: true, .. }).then_some(id))
        .or_else(|| {
            let name = focused_control(state).filter(|name| state.focus_panel == FocusPanel::Inspector
                && (matches!(*name, trails::FOLD | trails::ENABLED | trails::EDIT_GRADIENT) || name.starts_with("Particle2DField_trails.")))?;
            tree.iter().find_map(|(id, node)| (node.name == name && matches!(node.kind, WidgetKind::Button { .. })).then_some(id))
        })
        .or_else(|| panel_focus(tree, state.focus_panel));
    let mut update = UiPainter::build_accesskit_update(tree, focus);
    if let Some((id, _)) = tree.iter().find(|(_, n)| n.name == crate::panels::hierarchy_scroll::TRACK)
        && let Some((_, node)) = update.nodes.iter_mut().find(|(key, _)| key.0 == id.to_raw_u64())
    {
        let row = f64::from(crate::kit::ROW_H);
        let scroll = state.script_ui.hierarchy_scroll.get().unwrap_or(state.hier_scroll);
        node.set_role(accesskit::Role::ScrollBar);
        node.set_orientation(accesskit::Orientation::Vertical);
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(f64::from(state.scroll_max.get()[0]) / row);
        node.set_numeric_value((f64::from(scroll) / row).floor());
        node.set_numeric_value_step(1.0);
        node.set_read_only();
    }
    let scrollbar_check = tree.iter().find(|(_, node)| node.name == crate::inspector_standard_controls::scrollbar::CHECK);
    if let Some((id, checkbox)) = scrollbar_check && let Some((_, node)) = update.nodes.iter_mut().find(|(node_id, _)| node_id.0 == id.to_raw_u64()) {
        node.set_role(accesskit::Role::CheckBox);
        node.set_label("Interactable");
        node.set_toggled(if checkbox.children.is_empty() { accesskit::Toggled::False } else { accesskit::Toggled::True });
        if checkbox.style.hit_test_transparent { node.set_disabled(); }
    }
    for (id, control) in tree.iter().filter(|(_, node)| matches!(node.name.as_str(), trails::FOLD | trails::ENABLED)) {
        let Some((_, node)) = update.nodes.iter_mut().find(|(node_id, _)| node_id.0 == id.to_raw_u64()) else { continue; };
        if control.name == trails::FOLD {
            node.set_expanded(trails::expanded(state));
        } else {
            node.set_role(accesskit::Role::CheckBox);
            node.set_toggled(if control.children.is_empty() { accesskit::Toggled::False } else { accesskit::Toggled::True });
            if !matches!(control.kind, WidgetKind::Button { .. }) { node.set_disabled(); }
        }
    }
    update
}

fn panel_focus(tree: &UiTree, panel: FocusPanel) -> Option<UiNodeId> {
    let name = match panel {
        FocusPanel::Scene => "scene_view",
        FocusPanel::Hierarchy => "HierarchySection",
        FocusPanel::Inspector | FocusPanel::SpriteAssetInspector => "InspectorBody",
        _ => return None,
    };
    tree.iter().find_map(|(id, node)| (node.name == name).then_some(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Node, NodeId, Role};
    use me_ui_bridge::CanvasA11ySnapshot;
    use me_ui::{UiRect, UiStyle};

    #[test]
    fn game_branch_keeps_shell_nodes_and_restores_shell_focus_when_frozen() {
        let mut tree = UiTree::new();
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle::default());
        let editor = tree.spawn("HierarchySection", WidgetKind::Panel, UiStyle::default());
        let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle::default());
        tree.set_root(root);
        tree.add_child(root, editor);
        tree.add_child(root, game);
        tree.get_mut(game).unwrap().computed_rect = UiRect { x: 80.0, y: 40.0, width: 640.0, height: 360.0 };
        assert_eq!(game_node(&tree), Some(game));
        let state = EditorState::default();
        let shell = shell_update(&tree, &state);
        assert_eq!(shell.focus, NodeId(editor.to_raw_u64()));
        let anchor = NodeId(game.to_raw_u64());
        let item = NodeId(1 << 63);
        let mut snapshot = CanvasA11ySnapshot { revision: 1, nodes: vec![(item, Node::new(Role::Button))], focus: Some(item) };
        let mut active = shell.clone();
        assert!(snapshot.attach_to(&mut active, anchor));
        assert_eq!(active.focus, item);
        assert_eq!(active.tree, shell.tree);
        assert_eq!(active.nodes.iter().find(|(id, _)| *id == anchor).unwrap().1.children(), &[item]);
        let mut frozen = shell.clone();
        snapshot.focus = None;
        assert!(snapshot.attach_to(&mut frozen, anchor));
        assert_eq!(frozen.focus, shell.focus);
        assert_eq!(frozen.nodes.len(), shell.nodes.len() + 1);
    }
}
