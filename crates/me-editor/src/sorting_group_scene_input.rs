//! Scene stack controls, group focus and leaf-to-group selection.

use super::{data, ROW, SELECT, TOGGLE};
use crate::{rect_tool, state::{EditorState, FocusPanel}};
use me_app::App;
use me_base::Vec2;
use me_ecs::Entity;
use me_render::SortingGroup;
use me_ui::UiRect;

pub(super) fn enabled(state: &EditorState) -> bool { state.scene_is_2d && !state.tools.frame_dbg.frozen(0) }

pub(crate) fn select_parent(state: &mut EditorState, app: &App) -> bool {
    if state.focus_panel == FocusPanel::Scene && !enabled(state) { return false; }
    let Some(group) = state.selected.and_then(|entity| data::parent_group(&app.world, entity, false)) else { return false };
    if state.focus_panel == FocusPanel::Scene && !data::selectable(app, state, group) { return false; }
    state.sorting_scene.last_pick = None;
    state.select_entity(Some(group), app);
    true
}

pub(crate) fn pick_click(app: &mut App, state: &mut EditorState, cursor: [f32; 2], vp: UiRect, immediate: bool) -> bool {
    let Some(hit) = rect_tool::pick(app, state, cursor, vp) else { state.sorting_scene.last_pick = None; return false };
    select_hit(state, app, hit, Vec2::from_array(cursor), immediate)
}

pub(crate) fn pick_before_tools(app: &mut App, state: &mut EditorState, cursor: [f32; 2], vp: UiRect, [space, alt, shift]: [bool; 3]) -> bool {
    if space || !enabled(state) { return false; }
    if alt { return shift && pick_click(app, state, cursor, vp, true); }
    if !state.rect_tool && state.gizmo_mode == me_render::GizmoMode::View { return false; }
    let Some(selected) = state.selected else { return false; };
    let click = Vec2::from_array(cursor);
    let group_selected = app.world.get::<SortingGroup>(selected).is_some();
    if !group_selected && (state.rect_tool || !same_pick(state, selected, click)) { return false; }
    let Some(hit) = rect_tool::pick(app, state, cursor, vp) else { return false; };
    let child = group_selected && hit != selected && app.world.get::<me_render::SpriteRenderer>(hit).is_some();
    (child || (!state.rect_tool && hit == selected)) && select_hit(state, app, hit, click, false)
}

fn same_pick(state: &EditorState, hit: Entity, cursor: Vec2) -> bool {
    state.selected == Some(hit) && state.sorting_scene.last_pick.is_some_and(|(entity, p)| entity == hit && p.distance_squared(cursor) < 4.0)
}

pub(crate) fn finish_sprite_click(state: &mut EditorState, app: &mut App, hit: Entity, start: Vec2) {
    if same_pick(state, hit, start) { select_hit(state, app, hit, start, false); }
}

pub(super) fn select_hit(state: &mut EditorState, app: &mut App, hit: Entity, cursor: Vec2, immediate: bool) -> bool {
    let repeat = same_pick(state, hit, cursor);
    state.sorting_scene.last_pick = None;
    let parent = (enabled(state) && app.world.get::<me_render::SpriteRenderer>(hit).is_some())
        .then(|| data::parent_group(&app.world, hit, false)).flatten().filter(|&e| data::selectable(app, state, e));
    if immediate && parent.is_none() { return false; }
    let selected = match parent.filter(|_| immediate || repeat) {
        Some(group) => group,
        None => { state.sorting_scene.last_pick = parent.map(|_| (hit, cursor)); hit }
    };
    crate::state::audio::actions::select(state, app, Some(selected), FocusPanel::Scene);
    true
}

pub(crate) fn shortcut(state: &mut EditorState, app: &App, ctrl: bool, shift: bool) -> bool {
    if shift || !matches!((state.focus_panel, ctrl), (FocusPanel::Scene, false) | (FocusPanel::Hierarchy, true)) { return false; }
    select_parent(state, app);
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &App) -> bool {
    if !matches!(name, SELECT | TOGGLE) && !name.starts_with(ROW) { return false; }
    if !enabled(state) || !state.show_gizmos { return true; }
    state.focus_panel = FocusPanel::Scene;
    let target = match name {
        TOGGLE => { state.sorting_scene.collapsed = !state.sorting_scene.collapsed; None }
        SELECT => state.sorting_scene.group.get().filter(|&group| Some(group) != state.selected).or_else(|| state.selected.and_then(|e| data::parent_group(&app.world, e, false))),
        _ => name.strip_prefix(ROW).and_then(|s| s.parse::<usize>().ok()).and_then(|i| state.sorting_scene.rows.borrow().get(i).copied()),
    };
    if let Some(entity) = target.filter(|&entity| data::selectable(app, state, entity)) {
        state.sorting_scene.last_pick = None;
        state.select_entity(Some(entity), app);
    }
    true
}

pub(crate) fn scroll(state: &EditorState, lines: f32) {
    let ui = &state.sorting_scene;
    if lines.is_finite() { ui.scroll.set((ui.scroll.get() - lines * 3.0).clamp(0.0, ui.scroll_max.get())); }
}

pub(crate) fn clear_view(state: &EditorState) { state.sorting_scene.viewport.set(None); }

pub(crate) fn remember_view(state: &EditorState, size: [f32; 2]) { state.sorting_scene.viewport.set(Some(size)); }

pub(crate) fn focus(state: &mut EditorState, app: &App, entity: Entity) -> bool {
    if !enabled(state) || app.world.get::<SortingGroup>(entity).is_none() || !data::visible(app, state, entity) { return false; }
    let Some(origin) = data::origin(&app.world, entity) else { return false };
    let bounds = data::scope(app, state, entity).bounds;
    let [w, h] = state.sorting_scene.viewport.get().unwrap_or([1.0, 1.0]);
    let (position, height) = bounds.map_or((origin, 6.0), |bounds| {
        let extent = bounds.max - bounds.min;
        (((bounds.min + bounds.max) * 0.5).extend(origin.z), (extent.y.max(extent.x * h / w.max(1.0)) * 1.1).max(1.0))
    });
    state.cam_target = position;
    state.cam_distance = height / 0.9;
    true
}
