//! Command & slider handlers for Unity Tool Windows (Profiler, Timeline, Lighting,
//! Project Settings, Build Settings, and Undo History modals).

use crate::lighting_panel::find_sun_entity;
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ActiveModal, BuildTarget, ColorTarget, EditorState,
    OpenMenu, SettingsCategory,
};
use me_anim::TimelinePlayer;
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::LocalTransform;
use me_physics::PhysicsWorld3D;
use me_render::DirectionalLight;

/// Handle sliders belonging to Lighting and Project Settings modals. Returns `true` if handled.
pub fn apply_tool_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    match id {
        "Slider_SunIntensity" => {
            if let Some(sun) = find_sun_entity(app)
                && let Some(mut dl) = app.world.get_mut::<DirectionalLight>(sun)
            {
                dl.intensity = t * 10.0;
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_SunPitch" => {
            if let Some(sun) = find_sun_entity(app)
                && let Some(mut tr) = app.world.get_mut::<LocalTransform>(sun)
            {
                let mut deg = quat_to_euler_deg(tr.rotation);
                deg[0] = -85.0 + t * 170.0;
                tr.rotation = euler_deg_to_quat(deg);
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_SunYaw" => {
            if let Some(sun) = find_sun_entity(app)
                && let Some(mut tr) = app.world.get_mut::<LocalTransform>(sun)
            {
                let mut deg = quat_to_euler_deg(tr.rotation);
                deg[1] = -180.0 + t * 360.0;
                tr.rotation = euler_deg_to_quat(deg);
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_PhysGravity" => {
            if let Some(mut phys) = app.world.get_resource_mut::<PhysicsWorld3D>() {
                phys.gravity.y = -25.0 + t * 25.0;
            }
            true
        }
        "Slider_TimeScale" => {
            state.time_scale = t * 2.0;
            true
        }
        "Slider_TlScrub" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.time = t * tl.duration.max(0.5);
                let pos = tl.evaluate_translation();
                let rot = tl.evaluate_rotation();
                if let Some(mut tr) = app.world.get_mut::<LocalTransform>(e) {
                    if let Some(p) = pos { tr.translation = p.to_array(); }
                    if let Some(r) = rot { tr.rotation = r.to_array(); }
                }
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_TlClipDur" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.duration = 0.5 + t * 29.5;
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_SceneFov" => {
            state.scene_cam_fov = 30.0 + t * 70.0;
            true
        }
        _ => false,
    }
}

/// Handle buttons belonging to Profiler, Timeline, Lighting, and Modal windows.
pub fn handle_tool_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    match name {
        // Modal open / close
        "OpenProjectSettingsBtn" => state.active_modal = ActiveModal::ProjectSettings,
        "OpenBuildSettingsBtn" => state.active_modal = ActiveModal::BuildSettings,
        "OpenUndoHistoryBtn" => state.active_modal = ActiveModal::UndoHistory,
        "CloseModalBtn" | "ModalBackdrop" => state.active_modal = ActiveModal::None,
        "ModalDialog" => {}

        // Profiler
        "ProfRecordBtn" => {
            state.profiler_recording = !state.profiler_recording;
            state.log("INFO", if state.profiler_recording { "Profiler recording resumed" } else { "Profiler recording paused" });
        }
        "ProfClearBtn" => {
            state.frame_ms_history.clear();
            state.log("INFO", "Profiler samples cleared");
        }
        "ProfTargetBtn" => {
            state.profiler_target_fps = if (state.profiler_target_fps - 60.0).abs() < 1.0 { 120.0 } else { 60.0 };
        }

        // Timeline authoring
        "TlStepBackBtn" | "TlStepFwdBtn" => {
            let delta = if name == "TlStepBackBtn" { -0.1f32 } else { 0.1f32 };
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                let dur = tl.duration.max(0.5);
                tl.time = (tl.time + delta).clamp(0.0, dur);
                let pos = tl.evaluate_translation();
                let rot = tl.evaluate_rotation();
                if let Some(mut tr) = app.world.get_mut::<LocalTransform>(e) {
                    if let Some(p) = pos { tr.translation = p.to_array(); }
                    if let Some(r) = rot { tr.rotation = r.to_array(); }
                }
                app.tick_edit_only();
            }
        }
        "TlAddKeyBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(tr) = app.world.get::<LocalTransform>(e).copied()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                let t = tl.time;
                let pos = Vec3::from_array(tr.translation);
                let rot = Quat::from_array(tr.rotation);
                upsert_key(&mut tl.translation_keys, t, pos);
                upsert_key(&mut tl.rotation_keys, t, rot);
                state.scene_dirty = true;
                state.log("INFO", format!("Recorded Timeline keyframe at {:.2}s", t));
            }
        }
        "TlClearKeysBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.translation_keys.clear();
                tl.rotation_keys.clear();
                state.scene_dirty = true;
                state.log("INFO", "Cleared Timeline keyframes");
            }
        }

        // Lighting
        "OpenColor_Sun" => {
            state.color_target = Some(ColorTarget::SunColor);
            state.open_menu = OpenMenu::ColorPicker;
        }
        "OpenColor_Sky" => {
            state.color_target = Some(ColorTarget::SkyColor);
            state.open_menu = OpenMenu::ColorPicker;
        }
        "SunShadowsToggle" => {
            if let Some(sun) = find_sun_entity(app)
                && let Some(mut dl) = app.world.get_mut::<DirectionalLight>(sun)
            {
                dl.cast_shadows = !dl.cast_shadows;
                state.scene_dirty = true;
                app.tick_edit_only();
            }
        }

        // Project Settings
        "SettingsCat_Physics" => state.settings_category = SettingsCategory::Physics,
        "SettingsCat_Time" => state.settings_category = SettingsCategory::Time,
        "SettingsCat_Editor" => state.settings_category = SettingsCategory::Editor,
        "SettingsCat_Tags" => state.settings_category = SettingsCategory::TagsLayers,
        "ResetGravityBtn" => set_gravity_y(app, state, -9.81),
        "MoonGravityBtn" => set_gravity_y(app, state, -1.62),
        "ZeroGravityBtn" => set_gravity_y(app, state, 0.0),
        "FixedHz_30" => set_fixed_hz(app, state, 30.0),
        "FixedHz_60" => set_fixed_hz(app, state, 60.0),
        "FixedHz_120" => set_fixed_hz(app, state, 120.0),
        "ResetTimeScaleBtn" => {
            state.time_scale = 1.0;
            state.log("INFO", "Time scale reset -> 1.0x");
        }
        "SnapPreset_025" => { state.snap_increment = 0.25; }
        "SnapPreset_05" => { state.snap_increment = 0.5; }
        "SnapPreset_10" => { state.snap_increment = 1.0; }

        // Build Settings
        "BuildTarget_Win" => state.build_target = BuildTarget::WindowsX64,
        "BuildTarget_Wasm" => state.build_target = BuildTarget::WebWasm,
        "BuildTarget_Android" => state.build_target = BuildTarget::AndroidApk,
        "BuildDevToggle" => state.build_dev = !state.build_dev,
        "RunBuildBtn" => {
            let profile = if state.build_dev { "dev" } else { "release" };
            let target = state.build_target.cli_name();
            let scene = state.active_scene_name.clone();
            state.log("INFO", format!("Build queued: me-cli build --target {target} --profile {profile} --scene {scene}"));
            state.active_modal = ActiveModal::None;
        }
        _ => return false,
    }
    true
}

fn upsert_key<T>(keys: &mut Vec<(f32, T)>, t: f32, val: T) {
    if let Some(existing) = keys.iter_mut().find(|(kt, _)| (*kt - t).abs() < 0.02) {
        existing.1 = val;
    } else {
        keys.push((t, val));
        keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
}

fn set_gravity_y(app: &mut App, state: &mut EditorState, y: f32) {
    if let Some(mut phys) = app.world.get_resource_mut::<PhysicsWorld3D>() {
        phys.gravity.y = y;
    }
    state.log("INFO", format!("Physics 3D gravity.y -> {y:.2} m/s²"));
}

fn set_fixed_hz(app: &mut App, state: &mut EditorState, hz: f32) {
    if let Some(mut time) = app.world.get_resource_mut::<Time>() {
        time.fixed_dt = 1.0 / hz;
    }
    state.log("INFO", format!("Fixed timestep -> {hz:.0} Hz ({:.2} ms)", 1000.0 / hz));
}
