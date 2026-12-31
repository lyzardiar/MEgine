//! Click / drag action helpers and Unity menu/toolbar/Dock command routing used by `controls.rs`.

use crate::inspector_actions::{apply_inspector_slider, handle_inspector_command};
use crate::panels::SCENE_ROOT_KEY;
use crate::state::audio;
use crate::scene_leave::{self, Action as SceneAction};
use crate::project_panel::{LIST_MODE_ZOOM, ZOOM_MAX, ZOOM_MIN};
use crate::state::{
    AssetFavorite, AssetTypeFilter, EditorLayout, EditorState, FocusPanel, FocusedInput, HandlePivot,
    HandleSpace, OpenMenu,
};
use crate::tool_actions::{apply_tool_slider, handle_tool_command};
use me_agent::ContextAttachment;
use me_app::App;
use me_ecs::Entity;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode, SceneRenderer};
use me_ui::DockTab;

#[cfg(test)]
mod floating_tests;
#[cfg(test)]
#[path = "hierarchy_entry_tests.rs"]
mod hierarchy_entry_tests;
use std::path::PathBuf;
mod commands;
mod dock;
mod dynamic_click;

use commands::run_command;
pub(crate) use dock::close_floating;
pub use dynamic_click::route_dynamic_click;

pub fn parse_dock_tab_id(name: &str, prefix: &str) -> Option<(String, usize)> {
    let rest = name.strip_prefix(prefix)?;
    let (path, idx_s) = rest.rsplit_once('_')?;
    Some((path.to_owned(), idx_s.parse().ok()?))
}

pub fn zoom_camera(state: &mut EditorState, app: &mut App, lines: f32) {
    state.zoom_scene(-lines * 0.12);
    state.apply_camera_to_world(app);
}

pub fn toggle_play(state: &mut EditorState, app: &mut App) {
    if state.is_playing {
        state.exit_play_mode(app);
    } else if !audio::importer::guard(state, audio::importer::Deferred::Play) && !state.code.debugger.queue_play_request(crate::script_debug_ui::PlayRequest::Start) {
        state.enter_play_mode(app);
    }
}

pub fn set_view_mode(app: &mut App, mode: DebugViewMode) {
    app.world.resource_mut::<ExtractedScene>().debug_mode = mode;
}

pub fn toggle_set(set: &mut std::collections::HashSet<u64>, key: u64) {
    if !set.remove(&key) {
        set.insert(key);
    }
}

pub fn toggle_dir(state: &mut EditorState, dir: PathBuf) {
    state.project_folders.cancel_reveal();
    if !state.expanded_dirs.remove(&dir) {
        state.expanded_dirs.insert(dir);
    }
}

pub fn click_asset(
    state: &mut EditorState,
    path: PathBuf,
    is_dir: bool,
    dbl: bool,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    state.project_keyboard_cursor = None;
    // A scene double-click resolves both drafts in the same leave flow.
    if dbl && !is_dir && state.audio.draft.as_ref().is_some_and(|draft| draft.dirty())
        && (crate::scene_document::is_scene_document(&path)
            || path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("mscene")))
    {
        state.open_asset(&path, app, renderer);
        return;
    }
    let changed = state.selected_asset.as_ref() != Some(&path) || is_dir;
    let leaving_source = matches!(state.audio.preview_owner, Some(audio::Owner::Source(_)));
    if changed && audio::importer::guard(state, audio::importer::Deferred::Asset { path: path.clone(), directory: is_dir, double: dbl }) { return; }
    crate::project_panel::selection::clear(state);
    if leaving_source { audio::importer::invalidate_preview(state, app); }
    if changed { audio::importer::inspect(state, app, &path); state.insp_scroll = 0.0; }
    if is_dir {
        state.selected_asset = None;
        state.texture_inspector.invalidate_changed_target(state);
        state.open_folder(path.clone());
        if dbl {
            toggle_dir(state, path);
        }
    } else if dbl && !audio::is_audio(&path) && !audio::unsupported(&path) {
        state.open_asset(&path, app, renderer);
    } else {
        if !audio::is_audio(&path) && !audio::unsupported(&path) && let Some(parent) = path.parent()
            && state.current_dir != parent
        {
            state.open_folder(parent.to_path_buf());
        }
        inspect_asset(state, path);
    }
}

pub(crate) fn inspect_asset(state: &mut EditorState, path: PathBuf) {
    if state.selected_asset.as_ref() != Some(&path) && (crate::asset_db::is_prefab_asset(&path)
        || state.selected_asset.as_deref().is_some_and(crate::asset_db::is_prefab_asset))
    {
        state.insp_scroll = 0.0;
        state.prefab_ui.reveal_scroll.set(None);
        state.prefab_ui.keyboard = None;
        state.prefab_ui.focus_fallbacks.clear();
        state.prefab_asset_focus = false;
    }
    if state.tile_palette.project_reveal().as_ref().is_some_and(|asset| *asset != path) {
        if let Some(scroll) = state.tile_palette.take_project_reveal_offset() { state.project_scroll = scroll; }
    }
    if state.selected_asset.as_ref() != Some(&path) && me_asset::physics_material_2d::is_material_path(&path) {
        state.insp_scroll = 0.0;
        state.pmat_drafts.invalidate();
    }
    crate::inspector_panel::tile_inspector_actions::inspect(state, &path);
    state.rule_tile.show_inspector = crate::rule_tile_actions::is_asset(&path) || crate::rule_tile_variant::is_asset(&path);
    crate::rule_tile_actions::inspect(state, &path);
    crate::rule_tile_variant::inspect(state, &path);
    crate::asset_db::material_inspector::inspect(state, &path);
    crate::sprite_atlas_ui::inspect(state, &path);
    crate::render_texture_actions::inspect(state, &path);
    crate::sprite_importer::inspect(state, &path);
    crate::inspector_skin2d::inspect(state, &path);
    if state.selected_asset.as_ref() != Some(&path) && crate::inspector_skinned_3d::is_model(&path) { state.insp_scroll = 0.0; }
    if state.selected_asset.as_ref() != Some(&path) { state.sprite_normal_preview = Default::default(); }
    state.selected_asset = Some(path);
    state.project_sprite_slice = 0;
    state.texture_inspector.invalidate_changed_target(state);
}

pub fn apply_slider_value(id: &str, t: f32, state: &mut EditorState, app: &mut App) {
    if id == "Slider_TlPreview" {
        if crate::timeline_panel::preview::current(state).is_some() && t.is_finite() { crate::timeline_panel::preview::seek(state, app, |_, dur| t * dur); }
        return;
    }
    if id == "Slider_TlScrub" && state.dock.is_tab_active("timeline") {
        if t.is_finite() { crate::timeline_panel::preview::seek(state, app, |_, dur| t * dur); }
        return;
    }
    if id == "Slider_TlClipDur" { apply_tool_slider(id, t, state, app); return; }
    if crate::audio_mixer_input::set_slider(id, t, state, app) { return; }
    use crate::sprite_importer::normal_map as normal;
    if id == normal::HEIGHT { state.sprite_normal_preview.height = normal::MIN_HEIGHT + t * (normal::MAX_HEIGHT - normal::MIN_HEIGHT); return; }
    if crate::inspector_panel::tile_inspector_actions::input::slider(id, t, state) || crate::skinning_3d::edit_slider(state, app, id, t) || crate::lighting_2d_actions::slider(id, t, state, app) || crate::tool_state::frame_debugger_actions::slider(id, t, &mut state.tools.frame_dbg) || apply_inspector_slider(id, t, state, app) || apply_tool_slider(id, t, state, app) {
        return;
    }
    if id == "Slider_ProjZoom" {
        state.project_zoom = ZOOM_MIN + t * (ZOOM_MAX - ZOOM_MIN);
        if state.project_zoom < LIST_MODE_ZOOM {
            state.project_zoom = ZOOM_MIN;
        }
    }
}

pub fn handle_unity_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) -> bool {
    if crate::color_picker::cancel_stale_canvas_picker(app, state) && name.starts_with("ColorSwatch_") { return true; }
    if crate::modal_windows::blocks_workspace(state) {
        crate::modal_windows::confirm_command(name, state, app, renderer);
        return true;
    }
    if state.open_menu == OpenMenu::AddComponent && crate::component_search::stale_targets(state) {
        state.close_menus();
        state.status_message = "Inspector target changed. Reopen Add Component.".into();
        return true;
    }
    if state.open_menu == OpenMenu::Component && let Some(enabled) = crate::component_search::top_entry(name, state, app) {
        if state.selected_entities().len() > 1 {
            if enabled { crate::inspector_actions::multi_components::multi_command(name, state, app); }
            return true;
        }
        let Some(owner) = state.component_menu_target().filter(|_| enabled) else { return true; };
        let saved = state.component_command_target.replace(owner);
        if name == "ScriptAddMenu" {
            let cursor = state.context_pos;
            state.close_menus();
            crate::inspector_panel::script_input::press(state, app, name, cursor, false);
        } else {
            run_command(name, state, app, renderer);
        }
        state.component_command_target = saved;
        return true;
    }
    run_command(name, state, app, renderer)
}
