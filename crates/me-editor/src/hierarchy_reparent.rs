//! Hierarchy placement uses the same validation for preview and drop.
mod feedback;
mod group;
mod placement;
pub(crate) use placement::{DragSet, begin};
mod rect;
pub(crate) use feedback::{GroupRow, GroupRows, RowLayout, attach_tooltip};

use crate::{controls_ctx::{find_named_rect, hover_name}, panels::SCENE_ROOT_KEY, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use me_render::SortingGroup;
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
struct Drop {
    target: Option<Entity>,
    rect: UiRect,
    edge: i8,
    error: Option<&'static str>,
}

fn drop_at(tree: &UiTree, state: &EditorState, app: &App, [x, y]: [f32; 2], hit: &str) -> Option<Drop> {
    let bits = ["EntityRow_", "Fold_Ent_", "HierVis_", "HierLock_"].into_iter().find_map(|p| hit.strip_prefix(p)).and_then(|s| s.parse::<u64>().ok());
    if let Some(target) = bits.and_then(Entity::try_from_bits) {
        let rect = find_named_rect(tree, &format!("EntityRow_{}", target.to_bits()))?;
        if !rect.contains(x, y) { return None; }
        let u = (y - rect.y) / rect.height;
        let edge = if u < 0.25 { -1 } else if u > 0.75 { 1 } else { 0 };
        let error = placement::problem(state, app, Some(target), edge);
        return Some(Drop { target: Some(target), rect, edge, error });
    }
    if !matches!(hit, "HierSceneRoot" | "Fold_SceneRoot" | "HierarchyBody") { return None; }
    let rect = find_named_rect(tree, "HierSceneRoot").or_else(|| find_named_rect(tree, "HierarchyBody"))?;
    Some(Drop { target: None, rect, edge: 0, error: placement::problem(state, app, None, 0) })
}

pub(crate) fn track(tree: &UiTree, state: &mut EditorState, app: &App, cursor: [f32; 2]) {
    state.hier_drag_cursor = cursor;
    let hit = hover_name(tree, cursor[0], cursor[1]);
    state.canvas_nav.drop_slot = crate::canvas_nav_actions::slot_id(&hit);
    let drop = drop_at(tree, state, app, cursor, &hit);
    state.hier_drop_invalid = drop.is_some_and(|d| d.error.is_some());
    state.hier_drop_target = drop.filter(|d| d.error.is_none()).map(|d| d.target.map_or(SCENE_ROOT_KEY, Entity::to_bits));
}

pub(crate) fn finish(tree: &UiTree, state: &mut EditorState, app: &mut App, entity: Entity, cursor: [f32; 2], hit: &str) {
    if let Some(drop) = drop_at(tree, state, app, cursor, hit).filter(|d| d.error.is_none()) {
        placement::drop_rows(state, app, entity, drop.target, drop.edge);
    }
}

pub(crate) fn clear(state: &mut EditorState) {
    state.hier_drop_invalid = false;
    state.hier_drop_target = None;
    state.hier_drag_entity = None;
    state.hier_drag_set = DragSet::default();
    state.canvas_nav.drop_slot = None;
}

pub(crate) fn overlay(tree: &mut UiTree, root: UiNodeId, state: &EditorState, app: &App, bounds: [f32; 2]) -> bool {
    let Some(source) = state.hier_drag_entity else { return false };
    let cursor = state.hier_drag_cursor;
    if !cursor[0].is_finite() || !cursor[1].is_finite() { return false; }
    let hit = hover_name(tree, cursor[0], cursor[1]);
    let Some(drop) = drop_at(tree, state, app, cursor, &hit) else { return false };
    let rect = drop.rect;
    let color = if drop.error.is_none() { pk::INFO } else { pk::ERR };
    let id = "HierDragOverlay";
    let overlay = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([0.0; 2]), width: Some(bounds[0]), height: Some(bounds[1]), popup: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(root, overlay);
    let wrap = drop.error.is_some() || drop.edge == 0;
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
    feedback::bubble(tree, overlay, "HierDragOverlay::PreviewBubble", &feedback::drop_message(&app.world, source, drop, state.hier_drag_set.roots.len()), cursor, bounds, color);
    true
}
