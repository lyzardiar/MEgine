//! Click / drag action helpers used by `controls.rs` (layout toggles, asset clicks, slider binding).

use crate::project_panel::{LIST_MODE_ZOOM, ZOOM_MAX, ZOOM_MIN};
use crate::state::{BottomTab, ConsoleFilter, EditorState, RightTab};
use me_app::App;
use me_render::{Camera3D, DebugViewMode, ExtractedScene, SceneRenderer};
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

pub fn toggle_filter(state: &mut EditorState, f: ConsoleFilter) {
    state.console_filter = if state.console_filter == f { ConsoleFilter::All } else { f };
    state.console_scroll = 0.0;
}

/// Single click selects (folders also open in the Project panel); double click opens / expands.
pub fn click_asset(state: &mut EditorState, path: PathBuf, is_dir: bool, dbl: bool, app: &mut App, renderer: Option<&mut SceneRenderer>) {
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
    match id {
        "Slider_Metallic" => state.edit_selected_mesh(app, |m| m.metallic = t),
        "Slider_Roughness" => state.edit_selected_mesh(app, |m| m.roughness = 0.05 + t * 0.95),
        "Slider_LightIntensity" => {
            let max = state.selected.map(|e| if app.world.get::<me_render::DirectionalLight>(e).is_some() { 10.0 } else { 40.0 }).unwrap_or(10.0);
            state.edit_selected_light(app, t * max);
        }
        "Slider_CamFov" => {
            if let Some(e) = state.selected
                && let Some(mut cam) = app.world.get_mut::<Camera3D>(e)
            {
                cam.fov_y_degrees = 25.0 + t * 85.0;
                app.tick(0.0);
            }
        }
        "Slider_ProjZoom" => {
            state.project_zoom = ZOOM_MIN + t * (ZOOM_MAX - ZOOM_MIN);
            if state.project_zoom < LIST_MODE_ZOOM {
                state.project_zoom = ZOOM_MIN;
            }
        }
        _ => {}
    }
}
