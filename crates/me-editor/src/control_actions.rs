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

fn open_and_focus_panel(state: &mut EditorState, id: &str, title: &str, siblings: &[&str]) {
    state.open_dock_panel(id, title, siblings);
    crate::controls_ctx::sync_focus_panel_from_tab(state, id);
}

fn run_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    mut renderer: Option<&mut SceneRenderer>,
) -> bool {
    // Reject stale/disabled actions before a draft guard can offer to discard changes.
    // The maximized header is a synthetic r/0 and must not address the underlying tabs.
    if let Some(wid) = name.strip_prefix("FloatClose_").and_then(|value| value.parse::<u64>().ok())
        && !state.dock.can_close_window(wid) { return true; }
    if matches!(name, "DockCtx_Close" | "DockCtx_Float") {
        let Some((path, index)) = &state.context_dock_target else { return true };
        if state.dock.maximized.is_some() || !state.dock.can_detach_tab(path, *index) { return true; }
        if name == "DockCtx_Close" {
            return handle_unity_command(&format!("DockClose_{path}_{index}"), state, app, renderer);
        }
    }
    if let Some((path, index)) = parse_dock_tab_id(name, "DockClose_")
        && (state.dock.maximized.is_some() || !state.dock.can_close_tab(&path, index)) { return true; }
    if crate::inspector_actions::folds::command(name, state, app)
        || crate::inspector_actions::components::reject_command(name, state, app)
        || crate::inspector_actions::components::order::command(name, state, app) { return true; }
    let shared_add = name.starts_with("AddComp_") && crate::inspector_actions::multi_components::targets(state).len() > 1
        && crate::inspector_actions::multi_components::kind_for_add(name).is_some();
    if crate::scene_ops::multi_selection::single_target(name) && !shared_add && state.block_single_entity_action() { return true; }
    if state.multi_selected() && matches!(name, "HierKeepPrimary" | "HierClearSelection") {
        let next = if name == "HierKeepPrimary" { state.selected } else { None };
        audio::actions::select(state, app, next, FocusPanel::Hierarchy);
        return true;
    }
    if crate::project_panel::selection::is_multi(state) || crate::project_panel::selection::has_foreign_target(state) {
        if matches!(name, "AssetCopyPathBtn" | "ProjCopyPathsBtn") {
            return crate::project_panel::selection::copy_paths(state);
        }
        if matches!(name,
            "AssetOpenSelectedBtn" | "AssetPlaceSpriteBtn" | "AssetDelBtn" | "AssetRestoreBtn"
            | "AssetRenameBtn" | "AssetDupBtn" | "AssetAttachToChatBtn" | "AssetReimportBtn"
            | "AssetFindRefsBtn" | "AssetFindProjectRefsBtn" | "AssetFindUnresolvedBtn" | "AssetRevealBtn" | "Win_Inspector"
        ) {
            return crate::project_panel::selection::block_single_action(state, "This command");
        }
    }
    if crate::inspector_panel::data_asset::command(name, state, app) || crate::physics_material_2d::asset::command(name, state, app) { return true; }
    if crate::inspector_lod_group::command(name, state, app) { return true; }
    if crate::viewport_tabs::scene_path::command(name, state, app) { return true; }
    if crate::viewport_scene::gizmo_types::toggle(state, name) { return true; }
    if name == crate::menus::creator_import::ACTION {
        crate::menus::creator_import::start(state);
        return true;
    }
    if crate::external_project_ui::command(name, state, app) { return true; }
    if crate::inspector_actions::multi_components::multi_command(name, state, app) { return true; }
    if crate::inspector_image_fill::gradient::command(name, state, app) { return true; }
    if crate::render_texture_actions::command(name, state, app) { return true; }
    if crate::nav_actions::command(name, state, app, renderer.as_deref()) { return true; }
    if crate::inspector_panel::line_renderer_2d::command(name, state, app) || crate::inspector_panel::trail::command(name, state, app) || crate::inspector_graphic_effects::command(name, state, app) { return true; }
    if crate::sprite_draft_leave::command(name, state, app, renderer.as_deref_mut()) || crate::sprite_draft_leave::guard_command(name, state) { return true; }
    if crate::sorting_group_gizmos::command(name, state, app) || name == crate::component_search::INPUT || crate::inspector_sorting_group::actions::command(name, state, app) { return true; }
    if crate::script_debug_ui::command(state, name) { return true; }
    if crate::inspector_panel::prefab::prefab_ops::click(name, state, app) { return true; }
    if crate::inspector_panel::tile_inspector_actions::command(name, state, app) || crate::rule_tile_actions::command(name, state, app) || crate::lighting_2d_actions::command(name, state, app) { return true; }
    // The File sample commands own both drafts through scene_leave. A
    // layout restore keeps its independent importer prompt.
    if !state.is_playing && matches!(name, "LoadCustomLayoutBtn" | "LayoutProfilesBtn")
        && audio::importer::guard(state, audio::importer::Deferred::Command(name.into()))
    {
        return true;
    }
    if crate::audio_mixer_input::leave_command(name, state, app) { return true; }
    if crate::audio_mixer_input::command(name, state, app) { return true; }
    if audio::importer::command(name, state, app, renderer.as_deref_mut()) || audio::actions::command(name, state, app) { return true; }
    if crate::state::input_actions_editor::command(name, state, app) { return true; }
    if name == "ProfMod_Audio" { return crate::gpu_profiler_ui::command(name, state); }
    if crate::font_settings_ui::command(name, state, app) || crate::font_importer::command(name, state, app, renderer.as_deref_mut()) || crate::inspector_font_ui::command(name, state, app) { return true; }
    if crate::localization_table_ui::leave_command(name, state, app, renderer.as_deref_mut()) || crate::localization_actions::command(name, state, app) { return true; }
    if crate::project_panel::pathnav::command(name, state, app) { return true; }
    if crate::project_panel::favorites::command(name, state, app) { return true; }
    if crate::inspector_particle_3d::handle(name, state, app) { return true; }
    if crate::inspector_particle_2d::handle(name, state, app) || crate::tile_palette::command(name, state, app)
        || crate::inspector_tilemap::command(name, state, app)
        || crate::inspector_components::physics_3d::command(name, state, app)
        || crate::physics_2d::handle_command(name, state, app)
        || crate::animator_override_layers::command(name, state, app)
        || crate::animator_override_preview::command(name, state, app)
        || crate::animator_sub_state_machine::input(name, state, app)
        || crate::animator_sub_state_machine::command(name, state, app)
        || crate::inspector_anim2d::blend::command(name, state, app)
        || crate::inspector_anim2d::events::command(name, state, app)
        || crate::timeline_2d_actions::command(name, state, app)
        || handle_dock_widget_command(name, state, app)
        || handle_inspector_command(name, state, app, renderer.as_deref_mut())
        || crate::sprite_importer::handle_command(name, state, app)
        || crate::sprite_atlas_ui::handle_command(name, state)
        || crate::inspector_skin2d::command(name, state, app)
        || crate::inspector_ik2d::command(name, state, app)
        || state.canvas_control_menu(app, name) || crate::inspector_2d_actions::handle_command(name, state, app)
        || handle_tool_command(name, state, app)
    {
        return true;
    }
    match name {
        "WinCloseBtn" => state.window_action = Some(crate::state::WindowAction::Close),
        "UndoButton" | "Toolbar_UndoBtn" => { if !state.is_playing { let _ = state.undo(app); } }
        "RedoButton" | "Toolbar_RedoBtn" => { if !state.is_playing { let _ = state.redo(app); } }

        // Play / Pause / Step
        "PlayButton" => {
            if !state.is_playing && audio::importer::guard(state, audio::importer::Deferred::Command(name.into())) { return true; }
            crate::inspector_panel::script_actions::prepare_play(state, app);
            toggle_play(state, app);
        }
        "PauseButton" => state.toggle_audio_pause(app),
        "StepButton" => {
            if !state.is_playing && audio::importer::guard(state, audio::importer::Deferred::Command(name.into())) { return true; }
            crate::inspector_panel::script_actions::prepare_play(state, app);
            state.step_play_frame(app);
        }
        "StopButton" => {
            if state.is_playing {
                state.exit_play_mode(app);
            }
        }

        // Window / Dock Panel focus & open
        "VpTab_Scene" | "Win_Scene" => {
            crate::controls_ctx::sync_focus_panel_from_tab(state, "scene_view");
            state.open_dock_panel("scene_view", "Scene", &["game_view"]);
        }
        "VpTab_Game" | "Win_Game" => {
            crate::controls_ctx::sync_focus_panel_from_tab(state, "game_view");
            state.open_dock_panel("game_view", "Game", &["scene_view"]);
        }
        "Win_Hierarchy" | "ToggleSidebarBtn" => open_and_focus_panel(state, "hierarchy", "Hierarchy", &["scene_view"]),
        "Win_Project" => open_and_focus_panel(state, "project", "Project", &["console", "profiler"]),
        "Win_Console" | "StatusProblemsBtn" => {
            state.open_dock_panel("console", "Console", &["project", "profiler"]);
            state.focus_panel = FocusPanel::Console;
            if name == "StatusProblemsBtn" { crate::console_panel::reveal_problem(state); }
        }
        "Win_FrameDebugger" => state.open_frame_debugger(),
        "Win_Profiler" => open_and_focus_panel(state, "profiler", "Profiler", &["console", "project"]),
        "Win_Timeline" | "TlOpenWindow" => {
            if name == "TlOpenWindow" { state.anim2d.exit_preview(); state.anim2d.legacy = true; }
            open_and_focus_panel(state, "timeline", "Timeline", &["console", "project"]);
        }
        "Win_Animator" => open_and_focus_panel(state, "animator", "Animator", &["scene_view", "timeline"]),
        "Win_Inspector" => open_and_focus_panel(state, "inspector", "Inspector", &["lighting", "copilot"]),
        "Win_Lighting" => state.open_dock_panel("lighting", "Lighting", &["inspector", "copilot"]),
        "Win_Code" => crate::code_editor::show(state),
        "Win_Chat" => state.open_dock_panel("copilot", "AI Chat", &["inspector", "lighting"]),
        "Win_MaximizeActivePanel" => state.toggle_maximize_focused_panel(),
        "ToggleActivityBarBtn" => state.show_activity_bar = !state.show_activity_bar,
        "ToggleSidebarAssetsBtn" => state.show_sidebar_assets = !state.show_sidebar_assets,

        // Game Toolbar
        id if crate::game_input::camera::command(id, state, app) => {}
        id if crate::game_input::resolution::menu_command(id, state, app) => {}
        "GameStatsBtn" => state.game_show_stats = !state.game_show_stats,
        id if crate::viewport_tabs::canvas_warnings::command(id, state, app) => {}
        "GameMaxOnPlayBtn" => state.game_maximize_on_play = !state.game_maximize_on_play,
        "GameMuteBtn" => {
            state.game_mute_audio = !state.game_mute_audio;
            audio::lifecycle(app, audio::Lifecycle::GameMute(state.game_mute_audio));
        }
        "GameGizmosBtn" => state.game_show_gizmos = !state.game_show_gizmos,

        // Scene View Tools & Context actions
        "GizmoViewBtn" => state.select_scene_gizmo(GizmoMode::View, app),
        "GizmoMoveBtn" => state.select_scene_gizmo(GizmoMode::Translate, app),
        "GizmoRotBtn" => state.select_scene_gizmo(GizmoMode::Rotate, app),
        "GizmoScaleBtn" => state.select_scene_gizmo(GizmoMode::Scale, app),
        "GizmoRectBtn" => state.select_scene_rect_tool(),
        "HandlePivotBtn" => {
            state.handle_pivot = match state.handle_pivot {
                HandlePivot::Pivot => HandlePivot::Center,
                HandlePivot::Center => HandlePivot::Pivot,
            };
        }
        "HandleSpaceBtn" if state.scene_is_2d && state.multi_selected() => {}
        "HandleSpaceBtn" => {
            state.handle_space = match state.handle_space {
                HandleSpace::Global => HandleSpace::Local,
                HandleSpace::Local => HandleSpace::Global,
            };
        }
        "SnapToggleBtn" => state.snap_enabled = !state.snap_enabled,
        "SnapStepBtn" => crate::state::snap_step::cycle(state),
        crate::state::snap_step::EDIT => crate::state::snap_step::begin(state),
        "SceneNavFlowBtn" => { state.canvas_nav.visualize = !state.canvas_nav.visualize; }
        "Scene2DBtn" => {
            state.set_scene_2d(!state.scene_is_2d, app);
            state.log("INFO", if state.scene_is_2d { "Scene View -> 2D mode" } else { "Scene View -> 3D mode" });
        }
        "ToggleGizmosBtn" => state.show_gizmos = !state.show_gizmos,
        "CamPreset_Iso" => {
            if state.scene_is_2d {
                state.set_scene_2d(false, app);
            } else {
                state.scene_is_iso = !state.scene_is_iso;
            }
        }
        "InspFocusBtn" => state.focus_selected(app),
        "SceneCtx_SelectHit" | "SceneCtx_DuplicateHit" | "SceneCtx_DeleteHit" => state.scene_hit_command(app, name),
        "HierDupBtn" | "HierDelBtn" if state.open_menu == OpenMenu::SceneContext => state.scene_hit_command(app, name),
        "SceneCtx_MoveHere" => state.move_selected_here(app),
        "SceneCtx_ResetCam" => {
            // Leave 2D through the normal tool cleanup. The default preset
            // restores orientation only; also restore the orbit and projection.
            state.scene_is_iso = false;
            state.scene_cam_fov = state.preferred_scene_fov;
            state.cam_target = crate::scene_camera::DEFAULT_TARGET;
            state.cam_distance = crate::scene_camera::DEFAULT_DISTANCE;
            state.set_camera_preset(None, app);
        }

        "Layout_Default" => state.apply_layout(EditorLayout::Default),
        "Layout_TwoByThree" => state.apply_layout(EditorLayout::TwoByThree),
        "Layout_Tall" => state.apply_layout(EditorLayout::Tall),
        "Layout_Wide" => state.apply_layout(EditorLayout::Wide),
        "Layout_CodeChat" => state.apply_layout(EditorLayout::CodeChat),
        "LayoutProfilesBtn" => crate::state::game_layout::profiles::open(state, app),
        crate::package_preview::OPEN => crate::package_preview::open(state, app),
        "ExtensionsBtn" => crate::extensions::open(state, app),
        "SaveCustomLayoutBtn" => state.save_custom_layout(),
        "LoadCustomLayoutBtn" => state.restore_custom_layout(app),

        // File & Project Asset actions
        "EditPrefabSourceBtn" => {
            if crate::scene_document::prefab::selected(state) && let Some(path) = state.selected_asset.clone() {
                scene_leave::request(SceneAction::EditPrefab(path, None), state, app, renderer);
            }
        }
        "OpenInstancePrefabBtn" => {
            if let Some(entity) = state.inspected_entity()
                && state.prefab_ui.layout_owner.get() == Some(entity)
                && let Some((path, guid)) = crate::inspector_panel::prefab::editable_instance_source(state, app, entity)
            {
                scene_leave::request(SceneAction::EditPrefab(path, Some(guid)), state, app, renderer);
            }
        }
        "ClosePrefabSourceBtn" | "BackToHostSceneBtn" if state.scene_document.prefab_document.is_some() =>
            scene_leave::request(SceneAction::ClosePrefab, state, app, renderer),
        "OpenSceneBtn" | "OpenRecentBtn" => crate::scene_document::open_recent::show(state, app, name == "OpenRecentBtn"),
        "SaveSceneAsBtn" => crate::scene_document::save_as::open(state, app),
        "SaveSceneBtn" | "Toolbar_SaveBtn" => { scene_leave::finish_scene_text(state, app); state.save_current_scene(app); }
        "ReloadSceneBtn" => {
            if let Some(path) = state.active_scene_path.clone() {
                scene_leave::request(SceneAction::Open(path), state, app, renderer);
            }
        }
        "New2DSceneBtn" => scene_leave::request(SceneAction::New2d, state, app, renderer),
        "GameCreateCam2DBtn" => {
            if state.is_playing {
                state.status_message = "Stop Play before adding a camera to the scene.".into();
            } else if !state.tools.frame_dbg.frozen(2) {
                app.tick_edit_only();
                if app.world.resource::<me_render::ExtractedScene>().active_camera.is_none() {
                    state.create_canvas_object(app, "MainCamera2D", None, None, None);
                }
            }
        }
        "HierEmptyCreateSpriteBtn" => state.create_canvas_object(app, "Sprite", None, None, None),
        "HierEmptyCreateCanvasBtn" => state.create_canvas_object(app, "Canvas", None, None, None),
        "HierMoveUpBtn" => state.move_sibling(app, -1),
        "HierMoveDownBtn" => state.move_sibling(app, 1),
        "HierToggleVisibility" => { if let Some(e) = state.selected { toggle_set(&mut state.hidden_entities, e.to_bits()); } },
        "HierTogglePicking" => { if let Some(e) = state.selected { toggle_set(&mut state.locked_entities, e.to_bits()); } },
        "AssetPlaceSpriteBtn" => {
            if let Some(path) = state.selected_asset.clone() { state.place_sprite(app, &path, None, None); }
        }
        "CreateSpriteBtn" | "CreateCamera2DBtn" | "CreateUiCanvasBtn" | "CreateUiPanelBtn" | "CreateUiImageBtn" | "CreateUiRawImageBtn" | "CreateUiTextBtn" | "CreateUiButtonBtn"
        | "CreateUiHBoxBtn" | "CreateUiVBoxBtn" | "CreateUiGridBtn" => {
            let kind = name.trim_start_matches("Create").trim_start_matches("Ui").trim_end_matches("Btn");
            let position = state.scene_ctx_point_2d.take();
            state.create_canvas_object(app, kind, None, position, None);
        }
        "ResetDefaultSceneBtn" => scene_leave::request(SceneAction::New, state, app, renderer),
        "LoadPhysics2DMvpBtn" => scene_leave::request(SceneAction::PhysicsSample, state, app, renderer),
        "LoadCanvas2DMvpBtn" => scene_leave::sample(crate::scene_document::CANVAS_SAMPLE, state, app, renderer),
        id if let Some(preset) = crate::sample_presets::SamplePreset::from_menu(id) => scene_leave::request(SceneAction::Sample(preset), state, app, renderer),
        "AssetCreate_Folder" => state.create_asset_file("folder"),
        "AssetCreate_Scene" => state.create_asset_file("scene"),
        "AssetCreate_Scene2D" => state.create_2d_scene_asset(),
        "AssetCreate_Material" => state.create_asset_file("material"),
        "AssetCreate_Shader" => state.create_asset_file("shader"),
        "AssetCreate_MaterialGraph" => state.create_asset_file("material_graph"),
        "AssetCreate_Script" => state.create_asset_file("script"),
        crate::asset_db::creation::data_asset::COMMAND => state.create_asset_file("data_asset"),
        "AssetCreate_TsScript" => { crate::inspector_panel::script_assets::create_ts(state); }
        "AssetRefreshScriptSdkBtn" => crate::inspector_panel::script_assets::refresh_sdk(state),
        "AssetCreate_Prefab" => state.create_asset_file("prefab"),
        id if let Some(generation) = id.strip_prefix(crate::asset_db::CREATE_PREFAB_VARIANT) => {
            if let Err(error) = state.create_prefab_variant(generation.parse().ok()) { state.log("ERR", format!("Create Prefab Variant failed: {error}")); }
        }
        "AssetCreate_PhysMat" => state.create_asset_file("physmat"),
        crate::asset_db::creation::physics_material_2d::COMMAND => crate::asset_db::creation::physics_material_2d::create_and_select(state, app),
        "AssetCreate_Timeline" => state.create_asset_file("timeline"),
        "AssetDupBtn" => state.duplicate_selected_asset_live(app),
        "AssetDelBtn" => state.delete_selected_asset(app),
        "AssetRestoreBtn" => crate::asset_db::trash::restore(state, app),
        "AssetRenameBtn" => state.begin_rename_selected_asset(),
        "AssetCopyPathBtn" => state.copy_selected_asset_path(),
        "ProjCopyPathsBtn" => { crate::project_panel::selection::copy_paths(state); }
        "AssetAttachToChatBtn" => crate::asset_db::file_actions::attach(state),
        "AssetReimportBtn" if state.project_sprite_slice != 0 => {}
        "AssetReimportBtn" => {
            let Some(path) = state.selected_asset.clone() else { return true };
            if !path.exists() {
                state.log("WARN", format!("Asset unavailable: {}", state.asset_rel(&path)));
            } else if path.is_file() && audio::is_audio(&path) {
                audio::importer::request_reimport(state, app, &path);
            } else if path.is_file() && crate::inspector_skinned_3d::is_model(&path) {
                if state.is_playing || state.is_paused {
                    state.status_message = "Stop Play mode before reimporting a model".into();
                    return true;
                }
                let Some(renderer) = renderer.as_deref_mut() else {
                    state.log("WARN", "Model reimport needs a renderer");
                    return true;
                };
                let result = state.reimport_skinned_model_3d(app, renderer, &path);
                match result {
                    Ok(()) => state.log("INFO", format!("Reimported {}", state.rel_path(&path))),
                    Err(error) => state.log("ERR", format!("Model reimport failed: {error}")),
                }
            } else if state.reimport_selected_asset() {
                audio::importer::invalidate_preview(state, app);
                audio::input::index_project(state, app);
            }
        }
        "AssetFindRefsBtn" => state.find_references_in_scene(app),
        "AssetFindProjectRefsBtn" => crate::asset_db::project_refs::open(state, false),
        "AssetFindUnresolvedBtn" => state.find_unresolved_in_scene(app),
        id if crate::asset_db::scene_refs::command(id, state, app) => {}
        "AssetRevealBtn" => state.show_in_explorer(),
        "AssetRefreshBtn" => state.request_asset_refresh(app),
        "ProjColumnsToggle" => {
            state.project_two_column = !state.project_two_column;
            crate::project_panel::split::save_view(state);
        }
        "ProjectClearFilterBtn" => {
            state.project_search.clear();
            state.project_type_filter = AssetTypeFilter::All;
            state.reset_project_scroll();
            state.focused_input = FocusedInput::ProjectSearch;
            state.focus_panel = FocusPanel::Project;
        }
        id if id.starts_with("ProjType_") => {
            state.project_type_filter = match id {
                "ProjType_All" => AssetTypeFilter::All,
                "ProjType_Models" => AssetTypeFilter::Models,
                "ProjType_Textures" => AssetTypeFilter::Textures,
                "ProjType_Sprites" => AssetTypeFilter::Sprites,
                "ProjType_Scenes" => AssetTypeFilter::Scenes,
                "ProjType_Materials" => AssetTypeFilter::Materials,
                "ProjType_Scripts" => AssetTypeFilter::Scripts,
                "ProjType_Fonts" => AssetTypeFilter::Fonts,
                "ProjType_Localization" => AssetTypeFilter::Localization,
                "ProjType_Audio" => AssetTypeFilter::Audio,
                _ => return false,
            };
            state.reset_project_scroll();
        }

        // Console actions
        "ConsoleClearBtn" | "ConsoleErrorPauseBtn"
        | crate::console_panel::auto_clear::PLAY | crate::console_panel::auto_clear::BUILD
        | crate::console_panel::auto_clear::RELOAD => {
            if state.code.debugger.paused.is_some() { return true; }
            state.focus_panel = FocusPanel::Console;
            match name {
                "ConsoleClearBtn" => state.clear_console(),
                "ConsoleErrorPauseBtn" => state.console_error_pause = !state.console_error_pause,
                _ => crate::console_panel::auto_clear::toggle(state, name),
            }
        }
        id if id.starts_with("Console") && crate::console_panel::view_command(state, id) => {}

        // Hierarchy & GameObject actions (all 6 primitives, lights, audio, timeline, clipboard, prefab)
        "HierClearSearch" => crate::panels::hierarchy_search::clear(state),
        "HierCutBtn" => state.cut_selected_entity(app),
        "HierCopyBtn" => state.copy_selected_entity(app),
        "HierPasteBtn" => state.paste_entity(false, app),
        "HierPasteChildBtn" => state.paste_entity(true, app),
        "HierCopyPathBtn" => state.copy_hierarchy_path(app),
        "HierDupBtn" => state.duplicate_selected(app),
        "HierDelBtn" => state.delete_selected(app),
        "HierSelectChildrenBtn" => state.select_first_child(app),
        "CreateParentBtn" => state.create_empty_parent_selected(app),
        "SavePrefabBtn" => state.save_selected_as_prefab(app),
        id if let Some(kind) = crate::scene_ops::create::menu_kind(id) => state.create_from_menu(kind, app),
        "AlignWithViewBtn" => state.align_selected_with_view(app),
        "MoveToViewBtn" => state.move_selected_to_view(app),
        "ToggleActiveBtn" => state.toggle_active_selected(app),
        "HierRenameBtn" => state.begin_rename_selected(app),
        "UnparentBtn" => state.unparent_selected(app),

        // Component menu & Add Component
        id if id.starts_with("AddComp_") && crate::inspector_actions::multi_components::kind_for_add(id).is_some() => {
            let targets = crate::inspector_actions::multi_components::targets(state).to_vec();
            state.close_menus();
            crate::inspector_actions::multi_components::add(state, app, targets, id);
        }
        crate::inspector_lod_group::ADD_COMPONENT => crate::inspector_lod_group::attach_component(state, app),
        crate::inspector_lod_group::HEADER => {
            state.lod_inspector.cancel();
            let fold = crate::inspector_lod_group::HEADER;
            if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        }
        crate::inspector_virtual_camera_2d::ADD => crate::inspector_virtual_camera_2d::add(state, app),
        "AddComp_Camera" => state.add_component_selected(app, "camera"),
        "AddComp_DirLight" => state.add_component_selected(app, "dir_light"),
        "AddComp_SpotLight" => state.add_component_selected(app, "spot_light"),
        "AddComp_Light" => state.add_component_selected(app, "point_light"),
        "AddComp_AudioSrc" | "AddComp_AudioLst" => {
            // Resolve the owner while the Inspector / Component menu is still known.
            state.add_component_selected(app, if name == "AddComp_AudioLst" { "audio_listener" } else { "audio_source" });
            state.close_menus();
        }
        "AddComp_Timeline" => state.add_component_selected(app, "timeline"),
        "AddComp_Animator" => state.add_component_selected(app, "animator"),
        "TimelinePickBtn" | "AnimatorPickBtn" => {
            let kind = if name == "AnimatorPickBtn" { crate::state::CompKind::Animator } else { crate::state::CompKind::Timeline };
            crate::component_search::reset(state);
            state.submenu_id = None;
            state.menu_navigation.reset();
            state.open_menu = OpenMenu::AnimationPick(kind);
        }

        // Shading modes (including Shaded Wireframe!)
        "ViewMode_Lit" => set_view_mode(app, DebugViewMode::Lit),
        "ViewMode_ShadedWire" => set_view_mode(app, DebugViewMode::ShadedWireframe),
        "ViewMode_Normal" => set_view_mode(app, DebugViewMode::Normal),
        "ViewMode_Albedo" => set_view_mode(app, DebugViewMode::Albedo),
        "ViewMode_Depth" => set_view_mode(app, DebugViewMode::Depth),
        "ViewMode_Wireframe" => set_view_mode(app, DebugViewMode::Wireframe),
        "ViewMode_Overdraw" => set_view_mode(app, DebugViewMode::Overdraw),

        "HelpAboutBtn" => state.log("INFO", format!("MEngine v{} · Unity-aligned Native Editor", env!("CARGO_PKG_VERSION"))),
        "HelpShortcutsBtn" => state.log_help_shortcuts(),
        _ => return false,
    }
    true
}

pub(crate) fn close_floating(state: &mut EditorState, wid: u64) -> bool {
    if !state.dock.can_close_window(wid) { return false; }
    let Some(index) = state.dock.floating.iter().position(|window| window.window_id == wid) else {
        return false;
    };
    let name = format!("FloatClose_{wid}");
    let closes = |id: &str| crate::sprite_draft_leave::closes_tab(&name, state, id);
    let sprite = closes("sprite_editor");
    let palette = closes(crate::tile_palette::ID);
    let mixer = closes(crate::audio_mixer_actions::PANEL);
    let maximized = state.dock.maximized.as_ref().is_some_and(|tab| closes(&tab.id));
    state.dock.floating.remove(index);
    if maximized { state.dock.maximized = None; }
    if palette {
        state.tile_palette.deactivate();
        state.tile_brush.deactivate("Tile Palette closed");
    }
    if sprite {
        // Dirty drafts were resolved by sprite_draft_leave before the mixer guard.
        state.sprite_ui.leave = None;
        state.sprite_ui.target = None;
        state.sprite_import = None;
    }
    if (sprite && state.focus_panel == FocusPanel::SpriteEditor)
        || (palette && state.focus_panel == FocusPanel::TilePalette)
        || (mixer && state.focus_panel == FocusPanel::AudioMixer)
    {
        state.focus_panel = if state.dock.is_tab_active("game_view") { FocusPanel::Game } else { FocusPanel::Scene };
    }
    crate::console_panel::reconcile_dock_focus(state);
    true
}

fn handle_dock_widget_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(wid) = name.strip_prefix("FloatClose_").and_then(|s| s.parse::<u64>().ok()) {
        if crate::sprite_draft_leave::closes_tab(name, state, crate::audio_mixer_actions::PANEL) {
            if crate::audio_mixer_actions::request_leave(state, app, crate::audio_mixer_actions::MixerLeave::Floating(wid)) {
                return true;
            }
            state.mixer.stop_audition(app);
        }
        close_floating(state, wid);
        return true;
    }
    let target = parse_dock_tab_id(name, "DockClose_");
    let closing = target.is_some();
    if let Some((path, index)) = &target
        && state.dock.get_tab(path, *index).is_some_and(|tab| tab.id == "audio_mixer")
    {
        if crate::audio_mixer_actions::request_leave(state, app, crate::audio_mixer_actions::MixerLeave::Tab(path.clone(), *index)) { return true; }
        state.mixer.stop_audition(app);
    }
    if let Some((path, index)) = target && state.dock.get_tab(&path, index).is_some_and(|tab| tab.id == "sprite_editor") {
        use crate::sprite_authoring_ui::leave::{self, Leave};
        leave::request(state, Leave::Close);
        return true;
    }
    let palette_was_open = closing && state.dock.is_tab_present("tile_palette");
    let input_actions = crate::state::input_actions_editor::ID;
    let input_actions_was_open = closing && state.dock.is_tab_present(input_actions);
    let input_actions_was_active = closing && state.dock.is_tab_active(input_actions);
    let result = route_dock_widget_command(name, state);
    if result { crate::console_panel::reconcile_dock_focus(state); }
    if palette_was_open && !state.dock.is_tab_present("tile_palette") { state.tile_brush.deactivate("Tile Palette closed"); }
    if input_actions_was_open && !state.dock.is_tab_present(input_actions)
        || input_actions_was_active && !state.dock.is_tab_active(input_actions)
    {
        state.input_actions.suspend_capture();
        if state.focus_panel == FocusPanel::InputActions { state.focus_panel = FocusPanel::Hierarchy; }
    }
    result
}

fn maximize_dock_tab(state: &mut EditorState, path: &str, idx: usize, tab: DockTab) {
    let console_related = tab.id == "console" || state.focus_panel == FocusPanel::Console;
    if console_related {
        state.dock.activate_tab(path, idx);
        crate::controls_ctx::sync_focus_panel_from_tab(state, &tab.id);
    }
    state.dock.toggle_maximize(tab);
}

fn route_dock_widget_command(name: &str, state: &mut EditorState) -> bool {
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockClose_") {
        if let Some(removed) = state.dock.close_tab(&path, idx) {
            if removed.id == "timeline" { state.tools.tl_preview = None; }
            if removed.id == crate::tile_palette::ID {
                state.tile_palette.deactivate();
                if state.focus_panel == FocusPanel::TilePalette { state.focus_panel = FocusPanel::Project; }
            }
            state.log("INFO", format!("Closed '{}' tab", removed.title));
        }
        return true;
    }
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockMax_") {
        // The maximized header occupies a synthetic r/0 in the view tree.
        if path == "r" && idx == 0 && state.dock.maximized.take().is_some() {
            return true;
        }
        if let Some(tab) = state.dock.get_tab(&path, idx) {
            maximize_dock_tab(state, &path, idx, tab);
        }
        return true;
    }
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockMenu_") {
        state.context_dock_target = Some((path, idx));
        state.context_anchor_id = name.to_owned();
        state.submenu_id = None;
        state.open_menu = OpenMenu::DockTabContext;
        return true;
    }
    if let Some(wid) = name.strip_prefix("FloatRedock_").and_then(|s| s.parse::<u64>().ok()) {
        let moved = if state.native_docks.enabled() {
            state.dock.redock_native_window(wid)
        } else {
            state.dock.redock_window(wid)
        };
        if moved { state.layout = crate::state::EditorLayout::Custom; }
        return true;
    }
    if let Some(panel_id) = name.strip_prefix("DockAdd_") {
        let title = match panel_id {
            "scene_view" => "Scene",
            "game_view" => "Game",
            "hierarchy" => "Hierarchy",
            "project" => "Project",
            "console" => "Console",
            "inspector" => "Inspector",
            crate::state::input_actions_editor::ID => crate::state::input_actions_editor::TITLE,
            "lighting" => "Lighting",
            "ai_navigation" => "Navigation",
            "profiler" => "Profiler",
            "audio_mixer" => "Audio Mixer",
            "timeline" => "Timeline",
            "animator" => "Animator",
            "code_editor" => "Code",
            "copilot" => "AI Chat",
            _ => return false,
        };
        let target_path = state.context_dock_target.as_ref().map(|(p, _)| p.clone()).unwrap_or_else(|| "r".into());
        state.dock.add_tab_to_group(&target_path, DockTab::new(panel_id, title, panel_id != "scene_view"));
        crate::controls_ctx::sync_focus_panel_from_tab(state, panel_id);
        return true;
    }
    match name {
        "DockCtx_Maximize" => {
            if state.dock.maximized.take().is_some() { return true; }
            if let Some((path, idx)) = state.context_dock_target.clone()
                && let Some(tab) = state.dock.get_tab(&path, idx)
            {
                maximize_dock_tab(state, &path, idx, tab);
            } else {
                state.toggle_maximize_focused_panel();
            }
            true
        }
        "DockCtx_Float" => {
            if let Some((path, idx)) = state.context_dock_target.clone()
                && state.dock.float_existing_tab(&path, idx, [360.0, 140.0], [480.0, 340.0]).is_some()
            {
                state.layout = crate::state::EditorLayout::Custom;
            }
            true
        }
        _ => false,
    }
}

pub fn route_dynamic_click(
    other: &str,
    dbl: bool,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    // Lighting rows are separate controls, but select through the same draft guards and
    // hierarchy reveal as an entity row.
    let light_row = other.strip_prefix("LightingSunSelect_").map(|bits| ("Sun", bits))
        .or_else(|| other.strip_prefix("LightingSelect_")?.split_once('_'))
        .or_else(|| other.strip_prefix("Btn_Lighting2dSelect@").map(|bits| ("2D", bits)));
    let light_selection = if let Some((kind, bits)) = light_row {
        let Some(entity) = bits.parse().ok().and_then(Entity::try_from_bits) else { return };
        let valid = match kind {
            "Sun" => crate::lighting_panel::find_sun_entity(app) == Some(entity),
            "Directional" => app.world.get::<me_render::DirectionalLight>(entity).is_some(),
            "Point" => app.world.get::<me_render::PointLight>(entity).is_some(),
            "Spot" => app.world.get::<me_render::SpotLight>(entity).is_some(),
            "2D" => app.world.get::<me_render::Light2D>(entity).is_some(),
            _ => false,
        };
        if !valid { return; }
        Some(format!("EntityRow_{bits}"))
    } else {
        None
    };
    let other = light_selection.as_deref().unwrap_or(other);
    if crate::project_panel::pathnav::command(other, state, app) { return; }
    if crate::font_importer::guard_dynamic(other, dbl, state) || crate::sprite_draft_leave::guard_dynamic(other, dbl, state) || crate::localization_table_ui::guard_dynamic(other, dbl, state) { return; }
    if (other.starts_with("Fav_") || matches!(other, "AssetDir_Root" | "ProjDir_Root")) && state.selected_asset.is_some() {
        if audio::importer::guard(state, audio::importer::Deferred::Command(other.into())) { return; }
        audio::importer::invalidate_preview(state, app);
        state.audio.draft = None;
    }
    if crate::project_panel::favorites::is_activation(other) { crate::project_panel::favorites::activate(other, state, app); return; }
    match other {
        "Fold_Hierarchy" => { state.fold_hierarchy = !state.fold_hierarchy; return; }
        "Fold_SceneRoot" => { toggle_set(&mut state.collapsed_nodes, SCENE_ROOT_KEY); return; }
        "HierSceneRoot" | "HierarchyBody" | "HierarchyNoResults" => {
            audio::actions::select(state, app, None, FocusPanel::Hierarchy);
            return;
        }
        "HierCollapseAll" => {
            let all: Vec<u64> = app.world.query_filtered::<Entity, me_ecs::With<me_ecs::ParentEntity>>().iter(&app.world).filter_map(|e| app.world.get::<me_ecs::ParentEntity>(e).map(|p| p.0.to_bits())).collect();
            state.collapsed_nodes.extend(all);
            crate::panels::hierarchy_search::reset_scroll(state);
            return;
        }
        "Fold_Assets" => { state.fold_assets = !state.fold_assets; return; }
        "AssetCancelRefreshBtn" => { state.cancel_asset_refresh(); return; }
        "AssetCollapseAll" => {
            state.project_folders.cancel_reveal();
            let root = state.assets_root.clone();
            state.expanded_dirs.clear();
            state.expanded_dirs.insert(root);
            state.assets_scroll = 0.0;
            state.project_folders.scroll.set(0.0);
            return;
        }
        "AssetFold_Root" => { toggle_dir(state, state.assets_root.clone()); return; }
        "AssetDir_Root" | "ProjDir_Root" => {
            state.focus_panel = if other == "AssetDir_Root" { FocusPanel::Assets } else { FocusPanel::Project };
            state.selected_asset = None;
            let root = state.assets_root.clone();
            state.open_folder(root);
            return;
        }
        "Fav_Models" | "Fav_Textures" | "Fav_Scenes" | "Fav_Materials" | "Fav_Scripts" | "Fav_Audio" | "Fav_Fonts" => {
            state.focus_panel = FocusPanel::Project;
            state.project_favorite = Some(match other {
                "Fav_Models" => AssetFavorite::AllModels,
                "Fav_Textures" => AssetFavorite::AllTextures,
                "Fav_Scenes" => AssetFavorite::AllScenes,
                "Fav_Materials" => AssetFavorite::AllMaterials,
                "Fav_Audio" => AssetFavorite::AllAudio,
                "Fav_Fonts" => AssetFavorite::AllFonts,
                _ => AssetFavorite::AllScripts,
            });
            state.reset_project_scroll();
            state.selected_asset = None;
            return;
        }
        "ProjZoomList" | "ProjZoomGrid" => {
            state.project_zoom = if other == "ProjZoomList" { ZOOM_MIN } else { 96.0 };
            crate::project_panel::split::save_view(state);
            return;
        }
        name if name.starts_with("Agent") && crate::agent_panel::action(state, name) => return,
        "AgentModelSettings" if !state.agent_busy() => {
            crate::external_project_ui::command(crate::external_project_ui::PREFERENCES, state, app);
            crate::external_project_ui::command("PrefCopilot", state, app);
            return;
        }
        name if name.starts_with("Agent") && crate::code_editor::assistant::context_action(state, app, name) => return,
        name if name.starts_with("Agent") && crate::code_editor::assistant::action(state, name) => return,
        "AgentNewChatBtn" | "AgentPanelNewChatBtn" => {
            state.open_agent_session(None);
            return;
        }
        "AgentHistoryBtn" | "AgentPanelHistoryBtn" => { state.toggle_chat_drawer(); return; }
        "AgentToggleSave" => { state.toggle_chat_history(); return; }
        "AgentClearChats" => {
            if state.agent.show_sessions_drawer && !state.agent_busy() && state.agent.ui.pending_erase.is_none() {
                state.agent.ui.pending_erase = Some(crate::state::ChatErase::Conversations);
            }
            return;
        }
        "AgentStopSavingConfirm" => { state.confirm_stop_chat_saving(); return; }
        "AgentClearConfirm" => { state.clear_chat_history(); return; }
        "AgentClearCancel" => { state.agent.ui.pending_erase = None; return; }
        "AgentAttachBtn" => {
            if !state.agent_busy() { state.agent.orchestrator.sessions.active_mut().attach(ContextAttachment::ActiveScene); }
            return;
        }
        "AgentSendBtn" => {
            state.send_agent_draft(app, renderer);
            return;
        }
        "AgentStopBtn" => { state.cancel_agent("Stopped. Completed scene edits remain in scene Undo history."); return; }
        "AgentOlderTurns" => { state.agent.ui.history_page = state.agent.ui.history_page.saturating_add(1); return; }
        "AgentNewerTurns" => { state.agent.ui.history_page = state.agent.ui.history_page.saturating_sub(1); return; }
        "AgentOlderSessions" => {
            let last = state.agent.orchestrator.sessions.sessions.len().saturating_sub(1) / crate::agent_panel::SESSIONS_PER_PAGE;
            state.agent.ui.session_page = state.agent.ui.session_page.saturating_add(1).min(last);
            return;
        }
        "AgentNewerSessions" => { state.agent.ui.session_page = state.agent.ui.session_page.saturating_sub(1); return; }
        "AgentContextNext" => {
            state.agent.ui.attachment_page = (state.agent.ui.attachment_page + 1).min(state.agent.orchestrator.sessions.active().attachments.len().saturating_sub(1));
            return;
        }
        "AgentContextPrevious" => { state.agent.ui.attachment_page = state.agent.ui.attachment_page.saturating_sub(1); return; }
        _ => {}
    }

    if let Some(bits) = other.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
        audio::actions::select(state, app, Some(Entity::from_bits(bits)), FocusPanel::Hierarchy);
        if dbl {
            state.focus_selected(app);
        }
    } else if let Some(bits) = other.strip_prefix("Fold_Ent_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.collapsed_nodes, bits);
    } else if let Some(bits) = other.strip_prefix("HierVis_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.hidden_entities, bits);
    } else if let Some(bits) = other.strip_prefix("HierLock_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.locked_entities, bits);
    } else if let Some(i) = other.strip_prefix("AssetFold_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(e) = state.asset_index.get(i) {
            toggle_dir(state, e.path.clone());
        }
    } else if let Some(i) = other.strip_prefix("AssetRow_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Assets;
        if let Some(e) = state.asset_index.get(i).cloned() {
            click_asset(state, e.path, e.is_dir, dbl, app, renderer);
        }
    } else if let Some(i) = other.strip_prefix("ProjDir_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Project;
        if let Some(e) = state.asset_index.get(i).filter(|e| e.is_dir).cloned() {
            // The first click opens the folder and reveals its children. Keep it
            // open on the second click; the chevron explicitly collapses it.
            click_asset(state, e.path, true, false, app, renderer);
        }
    } else if let Some(i) = other.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Project;
        if let Some(e) = state.project_item(i) {
            if audio::is_audio(&e.path) || audio::unsupported(&e.path) { click_asset(state, e.path, e.is_dir, dbl, app, renderer); }
            else if !audio::importer::guard(state, audio::importer::Deferred::Asset { path: e.path.clone(), directory: e.is_dir, double: dbl }) {
                audio::importer::inspect(state, app, &e.path);
                inspect_asset(state, e.path.clone());
                if dbl { state.open_asset(&e.path, app, renderer); }
            }
        }
    } else if other.starts_with("AgentChip_") {
        let session = state.agent.orchestrator.sessions.active();
        let last = session.attachments.len().saturating_sub(1);
        let page = state.agent.ui.attachment_page.min(last);
        if !state.agent_busy() && session.attachments.get(page).is_some_and(|item|
            crate::agent_panel::chip_action_id(&session.id, page, item) == other) {
            state.agent.orchestrator.sessions.active_mut().detach(page);
            state.agent.ui.attachment_page = page.min(last.saturating_sub(1));
        }
    } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
        state.open_agent_session(Some(sid));
    } else if let Some(id) = other.strip_prefix("AgentApprove_").and_then(|id| id.parse::<u64>().ok()) {
        state.approve_agent(id, app, renderer);
    }
}
