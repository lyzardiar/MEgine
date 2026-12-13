//! Hierarchy placement uses the same validation for preview and drop.
mod feedback;
pub(crate) use feedback::{GroupRow, GroupRows, RowLayout, attach_tooltip};

use crate::{controls_ctx::{find_named_rect, hover_name}, panels::SCENE_ROOT_KEY, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_render::SortingGroup;
use me_scene::transaction::{SceneOp, TransactionBatch, reparent_local_preserving_world, validate_reparent};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) fn parent_of(world: &World, e: Entity) -> Option<Entity> {
    world.get::<ParentEntity>(e).map(|p| p.0)
}

/// The nearest enabled ancestor, also used to ascend from a group to its outer group.
pub(crate) fn nearest_group(world: &World, entity: Entity) -> Option<Entity> {
    let mut cursor = parent_of(world, entity);
    for _ in 0..world.entities().len() {
        let e = cursor?;
        if world.get::<SortingGroup>(e).is_some_and(|g| g.enabled) { return Some(e); }
        cursor = parent_of(world, e);
    }
    None
}

pub(crate) fn select_group(state: &mut EditorState, app: &App) {
    if let Some(group) = state.selected.and_then(|e| nearest_group(&app.world, e)) {
        state.select_entity(Some(group), app);
        state.script_ui.reveal_hierarchy.set(Some(group));
    }
}

#[derive(Clone, Copy)]
enum DropBlock { PlayMode, PrefabMember, InvalidParent }

fn source_block(state: &EditorState, app: &App, entity: Entity) -> Option<DropBlock> {
    if state.is_playing { Some(DropBlock::PlayMode) }
    else if crate::inspector_panel::prefab::prefab_ops::child_locked(app, entity) { Some(DropBlock::PrefabMember) }
    else { None }
}

fn report_block(state: &mut EditorState, entity: Entity, block: DropBlock) {
    if let DropBlock::PrefabMember = block {
        crate::inspector_panel::prefab::prefab_ops::topology_feedback(state, entity);
    }
}

pub(crate) fn place(state: &mut EditorState, app: &mut App, entity: Entity, parent: Option<Entity>, index: usize) {
    if let Some(block) = source_block(state, app, entity) {
        report_block(state, entity, block);
        return;
    }
    let entity_bits = entity.to_bits();
    let new_sibling_index = index as u32;
    let order = parent_of(&app.world, entity) == parent;
    let mut ops = Vec::new();
    if order {
        ops.push(SceneOp::ReorderSibling { entity_bits, new_sibling_index });
    } else {
        let Ok(mut new_local) = reparent_local_preserving_world(&app.world, entity, parent) else { return };
        let placement = me_scene::prefab_diff::reparent_canvas_rect(&app.world, entity, parent, |root| {
            state.canvas_controls.frame.borrow().as_ref().and_then(|frame| frame.root(root)).map(|root| root.local_rect)
                .or_else(|| crate::canvas_layout_actions::frame(&app.world)?.root(root).map(|root| root.local_rect))
        });
        let placement = match placement {
            Ok(value) => value,
            Err(reason) => {
                state.status_message = format!("Cannot reparent UI element: {reason}.");
                return;
            }
        };
        if let Some((_, scale)) = placement { new_local.scale[..2].copy_from_slice(&scale); }
        ops.push(SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent.map(Entity::to_bits), new_sibling_index, new_local });
        if let Some((rect, _)) = placement && app.world.get::<me_scene::RectTransform>(entity) != Some(&rect) {
            ops.push(crate::canvas_ops::edit_op(entity, me_scene::transaction::CanvasComponentEdit::Rect(Some(rect))));
        }
    }
    let label = if order { "Reorder Siblings" } else if parent.is_some() { "Reparent" } else { "Detach to Root" };
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() && let Some(parent) = parent {
        state.collapsed_nodes.remove(&parent.to_bits());
    }
}

pub(crate) fn move_into(state: &mut EditorState, app: &mut App, entity: Entity, parent: Option<Entity>) {
    let index = crate::canvas_ops::siblings(&app.world, parent).into_iter().filter(|&e| e != entity).count();
    place(state, app, entity, parent, index);
}

pub(crate) fn delete_tree(world: &mut World, root: Entity) -> Vec<SceneOp> {
    let mut subtree = std::collections::HashSet::from([root]);
    let mut ordered = Vec::new();
    for e in me_scene::scene_preorder(world) {
        if e == root || parent_of(world, e).is_some_and(|p| subtree.contains(&p)) {
            subtree.insert(e);
            if world.get::<me_scene::PrefabInstanceNode>(e).is_none_or(|node| node.instance_root == e || !subtree.contains(&node.instance_root)) {
                ordered.push(e);
            }
        }
    }
    if !ordered.contains(&root) && world.get_entity(root).is_ok() { ordered.insert(0, root); }
    ordered.into_iter().rev().map(|e| SceneOp::Despawn { entity_bits: e.to_bits() }).collect()
}

#[derive(Clone, Copy)]
struct Drop {
    target: Option<Entity>,
    rect: UiRect,
    edge: i8,
    blocked: Option<DropBlock>,
}

fn drop_at(tree: &UiTree, state: &EditorState, app: &App, source: Entity, [x, y]: [f32; 2], hit: &str) -> Option<Drop> {
    let blocked = |target| source_block(state, app, source).or_else(||
        validate_reparent(&app.world, source, target).err().map(|_| DropBlock::InvalidParent));
    let bits = ["EntityRow_", "Fold_Ent_", "HierVis_", "HierLock_"].into_iter().find_map(|p| hit.strip_prefix(p)).and_then(|s| s.parse::<u64>().ok());
    if let Some(target) = bits.and_then(Entity::try_from_bits) {
        let rect = find_named_rect(tree, &format!("EntityRow_{}", target.to_bits()))?;
        if !rect.contains(x, y) { return None; }
        let u = (y - rect.y) / rect.height;
        let edge = if u < 0.25 { -1 } else if u > 0.75 { 1 } else { 0 };
        return Some(Drop { target: Some(target), rect, edge, blocked: blocked(Some(target)) });
    }
    if !matches!(hit, "HierSceneRoot" | "Fold_SceneRoot" | "HierarchyBody") { return None; }
    let rect = find_named_rect(tree, "HierSceneRoot").or_else(|| find_named_rect(tree, "HierarchyBody"))?;
    Some(Drop { target: None, rect, edge: 0, blocked: blocked(None) })
}

pub(crate) fn track(tree: &UiTree, state: &mut EditorState, app: &App, source: Entity, cursor: [f32; 2]) {
    state.hier_drag_cursor = cursor;
    let hit = hover_name(tree, cursor[0], cursor[1]);
    state.canvas_nav.drop_slot = crate::canvas_nav_actions::slot_id(&hit);
    let drop = drop_at(tree, state, app, source, cursor, &hit);
    state.hier_drop_invalid = drop.is_some_and(|d| d.blocked.is_some());
    state.hier_drop_target = drop.filter(|d| d.blocked.is_none()).map(|d| d.target.map_or(SCENE_ROOT_KEY, Entity::to_bits));
}

pub(crate) fn finish(tree: &UiTree, state: &mut EditorState, app: &mut App, entity: Entity, cursor: [f32; 2], hit: &str) {
    if let Some(drop) = drop_at(tree, state, app, entity, cursor, hit) {
        match (drop.blocked, drop.target) {
            (Some(block), _) => report_block(state, entity, block),
            (None, Some(target)) if drop.edge != 0 => state.drop_sibling(app, entity, target, drop.edge > 0),
            (None, parent) => move_into(state, app, entity, parent),
        }
    }
    clear(state);
}

pub(crate) fn clear(state: &mut EditorState) {
    state.hier_drop_invalid = false;
    state.hier_drop_target = None;
    state.hier_drag_entity = None;
    state.canvas_nav.drop_slot = None;
}

pub(crate) fn overlay(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, bounds: [f32; 2]) -> bool {
    let Some(source) = state.hier_drag_entity else { return false };
    let cursor = state.hier_drag_cursor;
    if !cursor[0].is_finite() || !cursor[1].is_finite() { return false; }
    let hit = hover_name(tree, cursor[0], cursor[1]);
    let Some(drop) = drop_at(tree, state, app, source, cursor, &hit) else { return false };
    let rect = drop.rect;
    let color = if drop.blocked.is_none() { pk::INFO } else { pk::ERR };
    let id = "HierDragOverlay";
    let overlay = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0; 2]), width: Some(bounds[0]), height: Some(bounds[1]), popup: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(root, overlay);
    let wrap = drop.blocked.is_some() || drop.edge == 0;
    let y = if drop.edge > 0 { rect.y + rect.height - 2.0 } else { rect.y };
    let marker = tree.spawn(if wrap { "HierDragOverlay::wrap" } else { "HierDragOverlay::line" }, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect.x, if wrap { rect.y } else { y }]), width: Some(rect.width), height: Some(if wrap { rect.height } else { 2.0 }),
        fill_color: if wrap { pk::CLEAR } else { color }, border_color: color, border_width: if wrap { 1.5 } else { 0.0 }, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(overlay, marker);
    if !wrap {
        let dot = tree.spawn("HierDragOverlay::dot", WidgetKind::Panel, UiStyle { absolute_pos: Some([rect.x, y - 2.0]), width: Some(6.0), height: Some(6.0), corner_radius: 3.0, fill_color: color, ..Default::default() });
        tree.add_child(overlay, dot);
    }
    feedback::bubble(tree, overlay, "HierDragOverlay::PreviewBubble", &feedback::drop_message(&app.world, source, drop), cursor, bounds, color);
    true
}

#[cfg(test)]
mod canvas_tests {
    use super::*;
    use me_ecs::LocalTransform;
    use me_scene::{RectTransform, SceneName, TransactionLog, UiCanvas};

    fn fixture(angle: f32) -> (App, EditorState, Entity, Entity, Entity) {
        let mut app = crate::build_editor_app(true);
        let root = app.world.spawn((SceneName("Canvas".into()), UiCanvas::default(),
            LocalTransform { scale: [4.0, 7.0, 1.0], ..Default::default() })).id();
        let group = app.world.spawn((SceneName("Group".into()), ParentEntity(root),
            RectTransform { anchored_position: [20.0, -10.0], rotation_degrees: 90.0, ..Default::default() },
            LocalTransform { scale: [-2.0, 3.0, 1.0], ..Default::default() })).id();
        let leaf = app.world.spawn((SceneName("Label".into()), ParentEntity(group),
            RectTransform { anchored_position: [7.0, 11.0], pivot: [0.25, 0.75], rotation_degrees: angle, ..Default::default() },
            LocalTransform { scale: [0.5, 2.0, 1.0], ..Default::default() })).id();
        (app, EditorState::default(), root, group, leaf)
    }

    #[test]
    fn hierarchy_reparent_canvas_preserves_pivot_and_reflection_in_one_undo() {
        let (mut app, mut state, root, group, leaf) = fixture(90.0);
        let original = *app.world.get::<RectTransform>(leaf).unwrap();
        let local = *app.world.get::<LocalTransform>(leaf).unwrap();
        let count = app.world.resource::<TransactionLog>().undo_len();
        move_into(&mut state, &mut app, leaf, Some(root));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count + 1);
        assert_eq!(parent_of(&app.world, leaf), Some(root));
        let rect = *app.world.get::<RectTransform>(leaf).unwrap();
        assert_eq!(rect.anchored_position, [-13.0, -24.0]);
        assert_eq!(rect.pivot, original.pivot);
        assert_eq!(rect.rotation_degrees, 0.0);
        assert_eq!(app.world.get::<LocalTransform>(leaf).unwrap().scale, [-1.5, 4.0, 1.0]);
        assert_eq!(state.undo(&mut app).as_deref(), Some("Reparent"));
        assert_eq!(parent_of(&app.world, leaf), Some(group));
        assert_eq!(app.world.get::<RectTransform>(leaf), Some(&original));
        assert_eq!(app.world.get::<LocalTransform>(leaf), Some(&local));
        assert_eq!(state.redo(&mut app).as_deref(), Some("Reparent"));
        assert_eq!(parent_of(&app.world, leaf), Some(root));
        assert_eq!(app.world.get::<RectTransform>(leaf), Some(&rect));
        assert_eq!(app.world.get::<LocalTransform>(leaf).unwrap().scale, [-1.5, 4.0, 1.0]);

        // A new placement into the reflected parent must invert its Canvas
        // matrix independently of the history snapshot.
        move_into(&mut state, &mut app, leaf, Some(group));
        assert_eq!(parent_of(&app.world, leaf), Some(group));
        let restored = app.world.get::<RectTransform>(leaf).unwrap();
        assert!((restored.rotation_degrees - original.rotation_degrees).abs() < 0.001);
        for axis in 0..2 {
            assert!((restored.anchored_position[axis] - original.anchored_position[axis]).abs() < 0.001);
            assert!((app.world.get::<LocalTransform>(leaf).unwrap().scale[axis] - local.scale[axis]).abs() < 0.001);
        }
    }

    #[test]
    fn hierarchy_reparent_canvas_rejects_shear_without_history() {
        let (mut app, mut state, root, group, leaf) = fixture(45.0);
        let count = app.world.resource::<TransactionLog>().undo_len();
        move_into(&mut state, &mut app, leaf, Some(root));
        assert!(state.status_message.contains("shear"));
        assert_eq!(parent_of(&app.world, leaf), Some(group));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count);
        assert_eq!(app.world.get::<RectTransform>(leaf).unwrap().rotation_degrees, 45.0);
        assert_eq!(app.world.get::<LocalTransform>(leaf).unwrap().scale, [0.5, 2.0, 1.0]);
    }

    #[test]
    fn hierarchy_reparent_canvas_singular_target_keeps_original_parent() {
        let (mut app, mut state, root, group, leaf) = fixture(90.0);
        let collapsed = app.world.spawn((SceneName("Collapsed".into()), ParentEntity(root), RectTransform::default(),
            LocalTransform { scale: [0.0, 1.0, 1.0], ..Default::default() })).id();
        let count = app.world.resource::<TransactionLog>().undo_len();
        move_into(&mut state, &mut app, leaf, Some(collapsed));
        assert!(state.status_message.contains("singular"));
        assert_eq!(parent_of(&app.world, leaf), Some(group));
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), count);
    }
}
