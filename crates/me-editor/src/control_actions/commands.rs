//! Unity menu, toolbar, asset, hierarchy, and component command execution.

use super::{
    App, AssetTypeFilter, DebugViewMode, EditorLayout, EditorState, FocusPanel, FocusedInput,
    GizmoMode, HandlePivot, HandleSpace, OpenMenu, SceneAction, SceneRenderer, audio,
    dock::handle_dock_widget_command, handle_inspector_command, handle_tool_command,
    handle_unity_command, parse_dock_tab_id, scene_leave, set_view_mode, toggle_play, toggle_set,
};

fn open_and_focus_panel(state: &mut EditorState, id: &str, title: &str, siblings: &[&str]) {
    state.open_dock_panel(id, title, siblings);
    crate::controls_ctx::sync_focus_panel_from_tab(state, id);
}

pub(super) fn run_command(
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
    if crate::inspector_pro::actions::is_command(name) && crate::inspector_pro::actions::command(name, state, app) { return true; }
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
    if crate::texture_inspector::command(name, state, app) { return true; }
    if crate::nav_actions::command(name, state, app, renderer.as_deref()) { return true; }
    if crate::inspector_environment_3d::command(name, state, app) || crate::inspector_terrain_3d::command(name, state, app) || crate::inspector_wave12_actions::command(name, state, app) || crate::inspector_wave13::command(name, state, app) || crate::git_vcs_ui::command(name, state) || crate::extensions::v2_host::handle_v2_command(name, state, app) || crate::mesh_import_inspector::command(name, state, app) { return true; }
    if crate::inspector_decal::command(name, state, app) || crate::inspector_reflection_probe::command(name, state, app) || crate::inspector_render_layers_3d::command(name, state, app) || crate::inspector_post_process_volume::command(name, state, app) { return true; }
    if crate::inspector_panel::line_renderer_2d::command(name, state, app) || crate::inspector_panel::trail::command(name, state, app) || crate::inspector_graphic_effects::command(name, state, app) { return true; }
    if crate::sprite_importer::blocks_slice_command(name, state) { return true; }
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
    if name == "ProfMod_Audio" || name.starts_with("ProfRemote") { return crate::gpu_profiler_ui::command(name, state); }
    if crate::font_settings_ui::command(name, state, app) || crate::font_importer::command(name, state, app, renderer.as_deref_mut()) || crate::inspector_font_ui::command(name, state, app) { return true; }
    if crate::localization_table_ui::leave_command(name, state, app, renderer.as_deref_mut()) || crate::localization_actions::command(name, state, app) { return true; }
    if crate::project_panel::pathnav::command(name, state, app) { return true; }
    if crate::project_panel::favorites::command(name, state, app) { return true; }
    if crate::inspector_particle_3d::handle(name, state, app) { return true; }
    if crate::inspector_particle_2d::handle(name, state, app) || crate::tile_palette::command(name, state, app)
        || crate::inspector_tilemap::command(name, state, app)
        || crate::inspector_components::physics_3d::command(name, state, app)
        || crate::physics_2d::handle_command(name, state, app)
        || crate::animator_layers_3d::command(name, state, app)
        || crate::animator_sub_state_machine_3d::command(name, state, app)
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
        "StopKeepPlayChangesBtn" => { state.exit_play_mode_keeping_changes(app); }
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
        crate::viewport_tabs::game_zoom::CMD_CYCLE => crate::viewport_tabs::game_zoom::cycle(state),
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
        "SceneRaycastOverlayBtn" => { state.scene_show_raycasts = !state.scene_show_raycasts; }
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
        "QuickSearchBtn" => crate::quick_search::show(state, app),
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
        "AssetCreate_MaterialSubGraph" => state.create_asset_file("material_subgraph"),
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
        "AssetCreate_MultiTimeline" => state.create_asset_file("mtimeline"),
        "AssetCreate_BehaviorTree" => state.create_asset_file("mbt"),
        "AssetDupBtn" => state.duplicate_selected_asset_live(app),
        "AssetDelBtn" => state.delete_selected_asset(app),
        "AssetRestoreBtn" => crate::asset_db::trash::restore(state, app),
        "AssetRenameBtn" => state.begin_rename_selected_asset(),
        "AssetCopyPathBtn" => state.copy_selected_asset_path(),
        "AssetExportPackage" | "AssetImportPackage" => crate::asset_db::transfer::open(state, app, name == "AssetExportPackage", None),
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
                if let Some(mut registry) = app.world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
                    registry.clear();
                }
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
        crate::inspector_timeline_director::ADD_COMP_BTN => { crate::inspector_timeline_director::command(name, state, app); }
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
