//! Click / drag action helpers and Unity menu/toolbar command routing used by `controls.rs`.

use crate::inspector_actions::{apply_inspector_slider, handle_inspector_command};
use crate::project_panel::{LIST_MODE_ZOOM, ZOOM_MAX, ZOOM_MIN};
use crate::state::{
    AssetTypeFilter, BottomTab, EditorLayout, EditorState, FocusPanel, GameAspect, HandlePivot,
    HandleSpace, RightTab, ViewportTab,
};
use crate::tool_actions::{apply_tool_slider, handle_tool_command};
use me_app::App;
use me_ecs::Entity;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode, SceneRenderer};
use std::path::PathBuf;

pub fn zoom_camera(state: &mut EditorState, app: &mut App, lines: f32) {
    state.cam_distance = (state.cam_distance * (1.0 - lines * 0.12)).clamp(1.2, 220.0);
    state.apply_camera_to_world(app);
}

pub fn toggle_play(state: &mut EditorState, app: &mut App) {
    if state.is_playing {
        state.exit_play_mode(app);
    } else {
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
    if !state.expanded_dirs.remove(&dir) {
        state.expanded_dirs.insert(dir);
    }
}

pub fn toggle_bottom(state: &mut EditorState, tab: BottomTab, from_activity: bool) {
    if from_activity && state.show_bottom && state.bottom_tab == tab {
        state.show_bottom = false;
    } else {
        state.show_bottom = true;
        state.bottom_tab = tab;
    }
}

pub fn toggle_right(state: &mut EditorState, tab: RightTab, from_activity: bool) {
    if from_activity && state.show_right && state.right_tab == tab {
        state.right_tab = RightTab::Inspector;
    } else {
        state.show_right = true;
        state.right_tab = tab;
    }
}

/// Single click selects (folders also open in the Project panel); double click opens / expands.
pub fn click_asset(
    state: &mut EditorState,
    path: PathBuf,
    is_dir: bool,
    dbl: bool,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    if is_dir {
        state.selected_asset = None;
        state.open_folder(path.clone());
        if dbl {
            toggle_dir(state, path);
        }
    } else if dbl {
        state.open_asset(&path, app, renderer);
    } else {
        if let Some(parent) = path.parent()
            && state.current_dir != parent
        {
            state.open_folder(parent.to_path_buf());
        }
        state.selected_asset = Some(path);
    }
}

pub fn apply_slider_value(id: &str, t: f32, state: &mut EditorState, app: &mut App) {
    if apply_inspector_slider(id, t, state, app) || apply_tool_slider(id, t, state, app) {
        return;
    }
    if id == "Slider_ProjZoom" {
        state.project_zoom = ZOOM_MIN + t * (ZOOM_MAX - ZOOM_MIN);
        if state.project_zoom < LIST_MODE_ZOOM {
            state.project_zoom = ZOOM_MIN;
        }
    }
}

/// Dispatch Unity menu, layout, GameObject, Component, Inspector, and viewport-tab commands.
/// Returns `true` when `name` was handled.
pub fn handle_unity_command(
    name: &str,
    state: &mut EditorState,
    app: &mut App,
    mut renderer: Option<&mut SceneRenderer>,
) -> bool {
    if handle_inspector_command(name, state, app, renderer.as_deref_mut())
        || handle_tool_command(name, state, app)
    {
        return true;
    }
    match name {
        // Play / Pause / Step
        "PlayButton" => toggle_play(state, app),
        "PauseButton" => state.toggle_pause(),
        "StepButton" => state.step_play_frame(app),
        "StopButton" => {
            if state.is_playing {
                state.exit_play_mode(app);
            }
        }

        // Viewport Tabs & Game Toolbar
        "VpTab_Scene" => state.viewport_tab = ViewportTab::Scene,
        "VpTab_Game" => state.viewport_tab = ViewportTab::Game,
        "Aspect_Free" => state.game_aspect = GameAspect::Free,
        "Aspect_16x9" => state.game_aspect = GameAspect::Ratio16x9,
        "Aspect_16x10" => state.game_aspect = GameAspect::Ratio16x10,
        "Aspect_4x3" => state.game_aspect = GameAspect::Ratio4x3,
        "Aspect_9x16" => state.game_aspect = GameAspect::Ratio9x16,
        "GameStatsBtn" => state.game_show_stats = !state.game_show_stats,
        "GameMaxOnPlayBtn" => state.game_maximize_on_play = !state.game_maximize_on_play,
        "GameMuteBtn" => state.game_mute_audio = !state.game_mute_audio,
        "GameGizmosBtn" => state.game_show_gizmos = !state.game_show_gizmos,

        // Scene View Tools / Handle Space / Pivot / Snap / 2D / Iso / Gizmos
        "GizmoViewBtn" => state.gizmo_mode = GizmoMode::View,
        "HandlePivotBtn" => {
            state.handle_pivot = match state.handle_pivot {
                HandlePivot::Pivot => HandlePivot::Center,
                HandlePivot::Center => HandlePivot::Pivot,
            };
        }
        "HandleSpaceBtn" => {
            state.handle_space = match state.handle_space {
                HandleSpace::Global => HandleSpace::Local,
                HandleSpace::Local => HandleSpace::Global,
            };
        }
        "SnapToggleBtn" => state.snap_enabled = !state.snap_enabled,
        "SnapStepBtn" => {
            state.snap_increment = if (state.snap_increment - 0.25).abs() < 0.01 {
                0.5
            } else if (state.snap_increment - 0.5).abs() < 0.01 {
                1.0
            } else {
                0.25
            };
            state.log("INFO", format!("Grid snap step -> {}", state.snap_increment));
        }
        "Scene2DBtn" => {
            state.scene_is_2d = !state.scene_is_2d;
            state.log("INFO", if state.scene_is_2d { "Scene View -> 2D mode" } else { "Scene View -> 3D mode" });
        }
        "ToggleGizmosBtn" => state.show_gizmos = !state.show_gizmos,
        "CamPreset_Iso" => {
            if state.scene_is_2d {
                state.scene_is_2d = false;
            } else {
                state.scene_is_iso = !state.scene_is_iso;
            }
            state.log("INFO", if state.scene_is_iso { "Scene camera -> Isometric" } else { "Scene camera -> Perspective" });
        }

        // Layouts & Window toggles
        "Layout_Default" => state.apply_layout(EditorLayout::Default),
        "Layout_TwoByThree" => state.apply_layout(EditorLayout::TwoByThree),
        "Layout_Tall" => state.apply_layout(EditorLayout::Tall),
        "Layout_Wide" => state.apply_layout(EditorLayout::Wide),
        "ToggleSidebarAssetsBtn" => state.show_sidebar_assets = !state.show_sidebar_assets,
        "Act_Profiler" | "Win_Profiler" => toggle_bottom(state, BottomTab::Profiler, name == "Act_Profiler"),
        "Win_Timeline" => toggle_bottom(state, BottomTab::Timeline, false),
        "Tab_Profiler" => state.bottom_tab = BottomTab::Profiler,
        "Tab_Timeline" => state.bottom_tab = BottomTab::Timeline,
        "Act_Lighting" | "Win_Lighting" => toggle_right(state, RightTab::Lighting, name == "Act_Lighting"),
        "RightTab_Lighting" => state.right_tab = RightTab::Lighting,

        // File / Assets
        "SaveSceneBtn" => state.save_current_scene(app),
        "ResetDefaultSceneBtn" => state.reset_default_scene(app),
        "LoadSunTempleBtn" => state.load_suntemple_into_viewport(app, renderer),
        "AssetCreate_Folder" => state.create_asset_file("folder"),
        "AssetCreate_Scene" => state.create_asset_file("scene"),
        "AssetCreate_Material" => state.create_asset_file("material"),
        "AssetCreate_Script" => state.create_asset_file("script"),
        "AssetDupBtn" => state.duplicate_selected_asset(),
        "AssetDelBtn" => state.delete_selected_asset(),
        "AssetRevealBtn" => state.show_in_explorer(),
        "ProjColumnsToggle" => state.project_two_column = !state.project_two_column,
        "ProjType_All" => state.project_type_filter = AssetTypeFilter::All,
        "ProjType_Models" => state.project_type_filter = AssetTypeFilter::Models,
        "ProjType_Textures" => state.project_type_filter = AssetTypeFilter::Textures,
        "ProjType_Scenes" => state.project_type_filter = AssetTypeFilter::Scenes,
        "ProjType_Materials" => state.project_type_filter = AssetTypeFilter::Materials,
        "ProjType_Scripts" => state.project_type_filter = AssetTypeFilter::Scripts,
        "ProjType_Audio" => state.project_type_filter = AssetTypeFilter::Audio,

        // Console toggles
        "ConsoleCollapseBtn" => state.console_collapse = !state.console_collapse,
        "ConsoleClearOnPlayBtn" => state.console_clear_on_play = !state.console_clear_on_play,
        "ConsoleErrorPauseBtn" => state.console_error_pause = !state.console_error_pause,
        "ConsoleFilter_Info" => { state.console_show_info = !state.console_show_info; state.console_scroll = 0.0; }
        "ConsoleFilter_Warn" => { state.console_show_warn = !state.console_show_warn; state.console_scroll = 0.0; }
        "ConsoleFilter_Err" => { state.console_show_err = !state.console_show_err; state.console_scroll = 0.0; }

        // GameObject menu
        "CreateEmptyBtn" => state.spawn_gameobject("empty", None, app),
        "CreateChildBtn" => state.spawn_gameobject("child", state.selected, app),
        "CreateCubeBtn" => state.spawn_gameobject("cube", None, app),
        "CreateSphereBtn" => state.spawn_gameobject("sphere", None, app),
        "CreatePlaneBtn" => state.spawn_gameobject("plane", None, app),
        "CreatePhysicsBoxBtn" => state.spawn_gameobject("physics_box", None, app),
        "CreateDirLightBtn" => state.spawn_gameobject("dir_light", None, app),
        "CreateLightBtn" => state.spawn_gameobject("point_light", None, app),
        "CreateCameraBtn" => state.spawn_gameobject("camera", None, app),
        "CreateAudioBtn" => state.spawn_gameobject("audio_source", None, app),
        "AlignWithViewBtn" => state.align_selected_with_view(app),
        "MoveToViewBtn" => state.move_selected_to_view(app),
        "ToggleActiveBtn" => state.toggle_active_selected(app),
        "HierRenameBtn" => state.begin_rename_selected(app),
        "UnparentBtn" => state.unparent_selected(app),

        // Component menu & Add Component
        "AddComp_Mesh" => state.add_component_selected(app, "mesh"),
        "AddComp_Camera" => state.add_component_selected(app, "camera"),
        "AddComp_DirLight" => state.add_component_selected(app, "dir_light"),
        "AddComp_Light" => state.add_component_selected(app, "point_light"),
        "AddComp_RigidBody" => state.add_component_selected(app, "rigidbody"),
        "AddComp_BoxCol" => state.add_component_selected(app, "collider_box"),
        "AddComp_SphereCol" => state.add_component_selected(app, "collider_sphere"),
        "AddComp_CapsuleCol" => state.add_component_selected(app, "collider_capsule"),
        "AddComp_AudioSrc" => state.add_component_selected(app, "audio_source"),
        "AddComp_AudioLst" => state.add_component_selected(app, "audio_listener"),
        "AddComp_Timeline" => state.add_component_selected(app, "timeline"),

        // Shading modes (all 6 DebugViewModes)
        "ViewMode_Lit" => set_view_mode(app, DebugViewMode::Lit),
        "ViewMode_Normal" => set_view_mode(app, DebugViewMode::Normal),
        "ViewMode_Albedo" => set_view_mode(app, DebugViewMode::Albedo),
        "ViewMode_Depth" => set_view_mode(app, DebugViewMode::Depth),
        "ViewMode_Wireframe" => set_view_mode(app, DebugViewMode::Wireframe),
        "ViewMode_Overdraw" => set_view_mode(app, DebugViewMode::Overdraw),

        // Help
        "HelpAboutBtn" => state.log("INFO", format!("MEngine v{} · Unity-aligned Native Editor", env!("CARGO_PKG_VERSION"))),
        "HelpShortcutsBtn" => state.log("INFO", "Shortcuts: Q/W/E/R tools · F frame · Ctrl+P Play · Ctrl+Shift+P Pause · Ctrl+Alt+P Step · Ctrl+Z/Y Undo/Redo · Ctrl+D Dup · Ctrl+Shift+N Empty · 1-6 Shading"),
        _ => return false,
    }
    true
}

pub fn route_dynamic_click(
    other: &str,
    dbl: bool,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    if let Some(bits) = other.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
        state.focus_panel = FocusPanel::Hierarchy;
        state.select_entity(Some(Entity::from_bits(bits)), app);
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
        if let Some(e) = state.asset_index.get(i).cloned() {
            state.selected_asset = None;
            state.open_folder(e.path);
            if dbl {
                let p = state.current_dir.clone();
                toggle_dir(state, p);
            }
        }
    } else if let Some(i) = other.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Project;
        if let Some(e) = state.project_items().get(i).cloned() {
            if dbl {
                state.open_asset(&e.path, app, renderer);
            } else {
                state.selected_asset = Some(e.path);
            }
        }
    } else if let Some(i) = other.strip_prefix("Crumb_").and_then(|s| s.parse::<usize>().ok()) {
        let rel = state.current_dir.strip_prefix(&state.assets_root).map(|p| p.to_path_buf()).unwrap_or_default();
        let mut dir = state.assets_root.clone();
        for comp in rel.components().take(i) {
            dir.push(comp);
        }
        state.selected_asset = None;
        state.open_folder(dir);
    } else if let Some(mid) = other.strip_prefix("MatMesh_").and_then(|s| s.parse::<u32>().ok()) {
        state.edit_selected_mesh(app, |m| m.mesh_id = mid);
    } else if let Some(sm) = other.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()) {
        state.edit_selected_mesh(app, |m| m.shading_model = sm);
    } else if let Some(idx) = other.strip_prefix("ConsoleRow_").and_then(|s| s.parse::<usize>().ok()) {
        state.console_selected = Some(idx);
    } else if let Some(idx) = other.strip_prefix("AgentChip_").and_then(|s| s.parse::<usize>().ok()) {
        state.agent.sessions.active_mut().detach(idx);
    } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
        state.agent.sessions.switch_to(sid);
        state.show_sessions_drawer = false;
    }
}
