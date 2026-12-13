//! Pointer routing and transaction lifetime for the Scene audio handles.

use super::*;
use super::super::super::{Owner, production};
use crate::{controls_ctx::{find_named_rect, hover_name}, state::{ActiveModal, FocusPanel}};
use winit::event::{ElementState, MouseButton};

fn local_point(rect: UiRect, point: [f32; 2]) -> Vec2 { Vec2::new(point[0] - rect.x, point[1] - rect.y) }

fn scene_at(tree: &UiTree, state: &EditorState, point: [f32; 2]) -> Option<UiRect> {
    if !crate::viewport_scene::gizmo_types::audio(state) || state.tools.frame_dbg.frozen(0) || !matches!(state.active_modal, ActiveModal::None) { return None; }
    let rect = find_named_rect(tree, "scene_view")?;
    (rect.contains(point[0], point[1]) && hover_name(tree, point[0], point[1]) == "scene_view").then_some(rect)
}

pub(crate) fn captured(state: &EditorState) -> bool { state.audio.scene_gizmos.drag.is_some() }

pub(crate) fn pointer_left(state: &mut EditorState) { state.audio.scene_gizmos.cursor = None; }

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, point: [f32; 2], button: MouseButton, edge: ElementState, can_begin: bool, shift: bool) -> bool {
    if captured(state) {
        if button == MouseButton::Left {
            if !edge.is_pressed() {
                motion(state, app, Some(tree), point, shift);
                finish(state, app, true);
            } else if hover_name(tree, point[0], point[1]) == "PlayButton" {
                finish(state, app, false);
                return false;
            }
        }
        return true;
    }
    if !can_begin || button != MouseButton::Left || !edge.is_pressed() { return false; }
    let Some(rect) = scene_at(tree, state, point) else { return false };
    let cursor = local_point(rect, point);
    let view = View::new(state, Vec2::new(rect.width, rect.height));
    if !state.is_playing && let Some((entity, center, before)) = selected(app, state)
        && let Some(handle) = handle_at(&view, center, &before, cursor)
    {
        let normal = view.axes[0].cross(view.axes[1]);
        let Some(grab) = view.on_plane(cursor, center, normal) else { return false };
        crate::keyboard::finish_text_focus(state, app);
        let before = actions::source(app, entity).unwrap_or(before);
        state.release_game_input();
        state.close_menus();
        state.focus_panel = FocusPanel::Scene;
        state.audio.scene_gizmos.drag = Some(AudioRadiusDragSession { entity, before, center, normal, grab, handle });
        return true;
    }
    let Some(entity) = tree.hit_test(point[0], point[1]).and_then(|id| tree.get(id))
        .and_then(|node| node.name.strip_prefix(SOURCE_ICON)?.parse().ok()).and_then(Entity::try_from_bits)
    else { return false };
    if position(app, state, entity).is_none() || app.world.get::<AudioSource>(entity).is_none() { return false; }
    crate::keyboard::finish_text_focus(state, app);
    state.release_game_input();
    state.close_menus();
    actions::select(state, app, Some(entity), FocusPanel::Scene);
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &mut App, tree: Option<&UiTree>, point: [f32; 2], shift: bool) -> bool {
    state.audio.scene_gizmos.cursor = tree.and_then(|tree| scene_at(tree, state, point)).map(|rect| local_point(rect, point));
    let Some(drag) = state.audio.scene_gizmos.drag.as_ref() else { return false };
    let rect = tree.and_then(|tree| find_named_rect(tree, "scene_view"));
    if state.is_playing || !crate::viewport_scene::gizmo_types::audio(state) || state.tools.frame_dbg.frozen(0) || state.selected != Some(drag.entity) || rect.is_none()
        || position(app, state, drag.entity).is_none()
        || app.world.get::<AudioSource>(drag.entity).is_none_or(|source| !source.spatial)
    {
        return finish(state, app, false);
    }
    let rect = rect.unwrap();
    let view = View::new(state, Vec2::new(rect.width, rect.height));
    let Some(hit) = view.on_plane(local_point(rect, point), drag.center, drag.normal) else { return true };
    let entity = drag.entity;
    let (min, _) = drag.handle;
    let mut draft = drag.before.clone();
    if hit.distance_squared(drag.grab) > 1e-10 {
        let initial = radii(&draft)[usize::from(!min)];
        let value = initial + hit.distance(drag.center) - drag.grab.distance(drag.center);
        if !actions::adjust_distance(&mut draft, min, if shift { (value * 2.0).round() * 0.5 } else { value }) { return true; }
    }
    set_preview(state, app, entity, &draft);
    true
}

fn set_preview(state: &EditorState, app: &mut App, entity: Entity, value: &Source) {
    let Some(mut live) = app.world.get_mut::<AudioSource>(entity) else { return };
    if live.min_distance.to_bits() == value.min.to_bits() && live.max_distance.to_bits() == value.max.to_bits() { return; }
    (live.min_distance, live.max_distance) = (value.min, value.max);
    if state.audio.preview_owner == Some(Owner::Source(entity)) { production::sync_source_preview(app, entity, state.audio.preview_spatial); }
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.audio.scene_gizmos.drag.take() else { return false };
    let after = commit.then(|| actions::source(app, drag.entity)).flatten();
    set_preview(state, app, drag.entity, &drag.before);
    if let Some(after) = after { actions::commit_distance(state, app, drag.entity, after); }
    if !commit { pointer_left(state); }
    true
}
