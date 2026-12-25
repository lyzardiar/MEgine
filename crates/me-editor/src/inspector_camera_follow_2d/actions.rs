//! Authoring commands and draft values for Camera Follow 2D.

use super::{geometry::{self, Target}, BOUNDS, FOLD, MENU, PICK, TRANSITIONS};
use crate::{menu_engine::{MenuEntry, item_ex}, state::{EditorState, FocusPanel, FocusedInput, OpenMenu, ViewportTab}};
use me_app::App;
use me_base::FollowTransitionMode;
use me_ecs::{Entity, ParentEntity, World};
use me_render::{Camera3D, CameraFollow2D, RuntimeEntityBinding};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, UiCanvas};
use me_ui::icons::lucide as ic;

pub(crate) const CREATE: &str = "CreateCameraFollow2DBtn";
pub(crate) const ADD: &str = "Add2D_CameraFollow";
pub(super) const FIELDS: [&str; 11] = ["CamFollow2DOffsetX", "CamFollow2DOffsetY", "CamFollow2DDeadZoneW", "CamFollow2DDeadZoneH", "CamFollow2DDampingX",
    "CamFollow2DDampingY", "CamFollow2DTeleportDist", "CamFollow2DBoundsMinX", "CamFollow2DBoundsMinY", "CamFollow2DBoundsMaxX", "CamFollow2DBoundsMaxY"];

pub(crate) fn add_reason(state: &EditorState, world: &World, entity: Option<Entity>) -> &'static str {
    let Some(entity) = entity.filter(|e| world.get_entity(*e).is_ok()) else { return "Select a GameObject"; };
    if state.is_playing { "Read-only while playing" }
    else if world.get::<Camera3D>(entity).is_none() && world.get::<me_render::VirtualCamera2D>(entity).is_none() { "Requires a Camera component" }
    else if world.get::<CameraFollow2D>(entity).is_some() { "Already added" }
    else if state.locked_entities.contains(&entity.to_bits()) { "GameObject is locked" }
    else { "" }
}

pub(crate) fn entry(state: &EditorState, app: &App, entity: Option<Entity>) -> MenuEntry {
    let reason = add_reason(state, &app.world, entity);
    item_ex(ADD, Some(ic::VIDEO), "Camera Follow 2D", reason, reason.is_empty(), false)
}

pub(crate) fn camera_remove_reason(state: &EditorState, app: &App, kind: crate::state::CompKind) -> &'static str {
    if kind != crate::state::CompKind::Camera { return ""; }
    state.inspected_entities().iter().map(|&e| removal_reason(app, e)).find(|reason| !reason.is_empty()).unwrap_or("")
}

fn removal_reason(app: &App, e: me_ecs::Entity) -> &'static str {
    if app.world.get::<CameraFollow2D>(e).is_some() && app.world.get::<me_render::VirtualCamera2D>(e).is_none() { "Cannot remove Camera while Camera Follow 2D depends on it" }
    else if app.world.get::<me_scene::CameraTargetTexture>(e).is_some() { "Switch to Main Display first" }
    else if let Some(reason) = crate::inspector_camera_stack_2d::rig_dependency(&app.world, e) { reason }
    else if crate::inspector_camera_stack_2d::removal_blocked(&app.world, e) { "Camera Stack uses this camera" }
    else { "" }
}

fn mount(state: &mut EditorState, app: &mut App) {
    let entity = if state.open_menu == OpenMenu::Component { state.selected } else { state.inspected_entity() };
    if !add_reason(state, &app.world, entity).is_empty() { return; }
    let entity = entity.unwrap();
    if commit(state, app, "Add Camera Follow 2D", SceneOp::AddCameraFollow2D { entity_bits: entity.to_bits(), follow: CameraFollow2D::default() }) {
        state.camera_follow.folded.remove(FOLD);
        state.camera_follow.reveal.set(Some(FOLD.into()));
    }
}

fn create(state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    let origin = state.open_menu;
    let parent = if origin == OpenMenu::HierContext {
        state.selected.filter(|&e| app.world.get_entity(e).is_ok() && app.world.get::<UiCanvas>(e).is_none())
    } else { None };
    let point = state.scene_ctx_point_2d.take().filter(|_| origin == OpenMenu::SceneContext && state.scene_is_2d);
    let position = point.map_or([0.0; 2], |point| [state.snap_val(point.x, false), state.snap_val(point.y, false)]);
    let index = crate::canvas_ops::next_sibling(&app.world, parent);
    let batch = TransactionBatch::create_camera_follow_2d(parent, position, index);
    let Some(entity) = state.commit_tx(app, batch).and_then(|entities| entities.first().copied()) else { return; };
    state.select_entity(Some(entity), app);
    state.scene_is_2d = true;
    state.scene_is_iso = false;
    state.show_gizmos = true;
    state.viewport_tab = ViewportTab::Scene;
    state.focus_panel = FocusPanel::Scene;
    state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    state.camera_follow.folded.remove(FOLD);
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, label: &str, op: SceneOp) -> bool {
    let batch = TransactionBatch { label: label.into(), ops: vec![op] };
    if !state.is_playing { return state.commit_tx(app, batch).is_some(); }
    match TransactionLog::default().apply(&mut app.world, batch) {
        Ok(_) => true,
        Err(error) => { state.log("WARN", error.to_string()); false }
    }
}

pub(crate) fn write(state: &mut EditorState, app: &mut App, entity: Entity, value: CameraFollow2D, label: &str) -> bool {
    if state.locked_entities.contains(&entity.to_bits())
        || app.world.get::<CameraFollow2D>(entity).is_none_or(|old| *old == value) { return false; }
    commit(state, app, label, SceneOp::UpdateCameraFollow2D { entity_bits: entity.to_bits(), follow: value })
}

pub(crate) fn bind(state: &mut EditorState, app: &mut App, camera: Entity, target: Option<Entity>) -> bool {
    let Some(mut value) = app.world.get::<CameraFollow2D>(camera).cloned() else { return false; };
    value.target = match target {
        Some(entity) if me_scene::is_camera_follow_target_allowed(&app.world, camera, entity) =>
            RuntimeEntityBinding::Entity { entity, stable_id: me_scene::scene_record_id(&app.world, entity).unwrap_or(entity.to_bits()) },
        Some(_) => return false,
        None => RuntimeEntityBinding::Unassigned,
    };
    write(state, app, camera, value, "Set Camera Follow 2D Target")
}

fn locate(state: &mut EditorState, app: &mut App, target: Entity) {
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    state.hierarchy_search.clear();
    state.fold_hierarchy = false;
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    let mut entity = target;
    for _ in 0..128 {
        let Some(parent) = app.world.get::<ParentEntity>(entity) else { break; };
        entity = parent.0;
        state.collapsed_nodes.remove(&entity.to_bits());
    }
    state.script_ui.reveal_hierarchy.set(Some(target));
    state.script_ui.hierarchy_flash = Some((target, std::time::Instant::now()));
    if state.canvas_pick_modifiers[1] { state.select_entity(Some(target), app); }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == CREATE { create(state, app); state.close_menus(); return true; }
    if id == ADD { mount(state, app); state.close_menus(); return true; }
    let Some(camera) = state.inspected_entity() else { return false; };
    let Some(mut value) = app.world.get::<CameraFollow2D>(camera).cloned() else { return false; };
    if let Some(fold) = [FOLD, BOUNDS, TRANSITIONS].into_iter().find(|&fold| fold == id) {
        if !state.camera_follow.folded.remove(fold) {
            super::polygon::finish_field(state);
            state.camera_follow.folded.insert(fold);
            state.camera_follow.polygon_shape_menu = false;
        }
        return true;
    }
    if matches!(id, "CamFollow2DPinGizmoBtn" | "CamFollow2DCtx_Pin") {
        state.camera_follow.pinned = (state.camera_follow.pinned != Some(camera)).then_some(camera);
        state.close_menus();
        return true;
    }
    if id == MENU {
        crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, MENU);
        return true;
    }
    if id == "CamFollow2DPingBtn" {
        if let Target::Live(target, _, _, _) = geometry::target(app, camera, value.target) { locate(state, app, target); }
        return true;
    }
    if super::polygon::command(id, state, app, camera, &value) { return true; }
    let bits = camera.to_bits();
    if state.locked_entities.contains(&bits) { return id.starts_with("CamFollow"); }
    if let Some(field) = FIELDS.into_iter().find(|&field| field == id) {
        if state.numeric_field.as_deref() != Some(field) || state.focused_input != FocusedInput::InspectorCanvas {
            state.numeric_field = Some(field.into());
            state.numeric_draft = number(&value, field).unwrap().to_string();
            state.focused_input = FocusedInput::InspectorCanvas;
            state.camera_follow.invalid_draft = false;
            state.canvas_replace_draft = true;
        }
        state.focus_panel = FocusPanel::Inspector;
        return true;
    }
    match id {
        PICK | "CamFollow2DRebindBtn" => super::picker::open(state, camera, if id == PICK { PICK } else { "CamFollow2DRebindBtn" }),
        "CamFollow2DClearBtn" | "CamFollow2DClearMissingBtn" => { bind(state, app, camera, None); }
        "CamFollow2DSwitchOrthoBtn" => {
            if !state.is_playing { commit(state, app, "Switch Camera to Orthographic", SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits: bits }); }
        }
        "CamFollow2DAlignNowBtn" | "CamFollow2DCtx_AlignNow" => {
            state.close_menus();
            if !state.is_playing && let Some(local) = geometry::align(app, camera, &value) {
                commit(state, app, "Align Camera to Target", SceneOp::SetTransform { entity_bits: bits, translation: local.translation, rotation: local.rotation, scale: local.scale });
            }
        }
        "CamFollow2DCtx_Remove" => {
            state.close_menus();
            if !state.is_playing && commit(state, app, "Remove Camera Follow 2D", SceneOp::RemoveCameraFollow2D { entity_bits: bits }) { super::polygon::discard(state, true); }
        }
        _ => {
            let label = match id {
                "CamFollow2DEnabled" => { value.enabled = !value.enabled; "Toggle Camera Follow 2D" }
                "CamFollow2DSnapOnStart" => { value.snap_on_start = !value.snap_on_start; "Edit Camera Follow 2D" }
                "CamFollow2DModeSmooth" => { value.on_target_changed = FollowTransitionMode::Smooth; "Edit Camera Follow 2D" }
                "CamFollow2DModeSnap" => { value.on_target_changed = FollowTransitionMode::Snap; "Edit Camera Follow 2D" }
                "CamFollow2DBoundsEnabled" => { value.bounds_enabled = !value.bounds_enabled; "Edit Camera Follow 2D" }
                "CamFollow2DCtx_Reset" if !state.is_playing => { state.close_menus(); super::polygon::discard(state, true); value = CameraFollow2D::default(); "Reset Camera Follow 2D" }
                "CamFollow2DNormalizeBoundsBtn" => { [value.bounds_min, value.bounds_max] = geometry::bounds(&value).map(|v| v.to_array()); "Normalize Camera Follow 2D Bounds" }
                "CamFollow2DSetViewBoundsBtn" => {
                    let Some(view) = geometry::framing(app, camera) else { return true; };
                    value.bounds_min = (view.center - view.half).to_array();
                    value.bounds_max = (view.center + view.half).to_array();
                    value.bounds_enabled = true;
                    "Set Camera Follow 2D Bounds From View"
                }
                _ => return false,
            };
            write(state, app, camera, value, label);
        }
    }
    true
}

fn number_index(id: &str) -> Option<usize> {
    FIELDS.iter().position(|&field| field == id)
}

fn number_slot(value: &mut CameraFollow2D, index: usize) -> &mut f32 {
    match index {
        0..=1 => &mut value.offset[index], 2..=3 => &mut value.dead_zone[index - 2], 4..=5 => &mut value.damping[index - 4],
        6 => &mut value.teleport_distance, 7..=8 => &mut value.bounds_min[index - 7], _ => &mut value.bounds_max[index - 9],
    }
}

pub(super) fn number(value: &CameraFollow2D, id: &str) -> Option<f32> {
    Some(match number_index(id)? {
        i @ 0..=1 => value.offset[i], i @ 2..=3 => value.dead_zone[i - 2], i @ 4..=5 => value.damping[i - 4],
        6 => value.teleport_distance, i @ 7..=8 => value.bounds_min[i - 7], i => value.bounds_max[i - 9],
    })
}

pub(super) fn edit_number(mut value: CameraFollow2D, id: &str, input: f32) -> Option<CameraFollow2D> {
    if !input.is_finite() { return None; }
    *number_slot(&mut value, number_index(id)?) = if nonnegative(id) { input.max(0.0) } else { input };
    Some(value)
}

fn nonnegative(id: &str) -> bool { FIELDS[2..=6].contains(&id) }

pub(crate) fn finish_field(state: &mut EditorState, app: &mut App) -> Option<bool> {
    if super::polygon::finish_field(state) { return Some(true); }
    let id = state.numeric_field.clone().filter(|id| FIELDS.contains(&id.as_str()))?;
    let Some(camera) = state.inspected_entity() else { state.focused_input = FocusedInput::None; state.numeric_field = None; return Some(true); };
    let Some(value) = app.world.get::<CameraFollow2D>(camera).cloned() else { state.focused_input = FocusedInput::None; state.numeric_field = None; return Some(true); };
    let input = match state.numeric_draft.trim().parse::<f32>() {
        Ok(input) if input.is_finite() => input,
        _ => { state.camera_follow.invalid_draft = true; return Some(false); }
    };
    let next = edit_number(value, &id, input).unwrap();
    state.camera_follow.invalid_draft = false;
    if FIELDS[2..=3].contains(&id.as_str()) && input < 0.0 { state.camera_follow.clamped = Some(std::time::Instant::now()); }
    state.numeric_field = None;
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    write(state, app, camera, next, "Edit Camera Follow 2D");
    Some(true)
}
