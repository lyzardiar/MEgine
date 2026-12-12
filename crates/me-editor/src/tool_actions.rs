//! Command & slider handlers for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: CPU redraw stages and frame selection
//! - `Timeline / Animation`: `🔴` Auto-Keying Record, `Dopesheet | Curves`, `Smooth | Linear | Constant`, `.timeline.ron` export
//! - `Animator`: Parameters (`Float`, `Bool`, `Trigger`, `Int`), State/Transition authoring, `.controller.ron` export
//! - `Lighting`: `Environment | Realtime Lights | Post-Processing` (Fog, IBL, Bloom, SSAO, AgX Exposure), & Modal windows.

use crate::lighting_panel::find_sun_entity;
use crate::legacy_animation as legacy;
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ActiveModal, BuildTarget, ColorTarget, EditorState,
    FocusPanel, OpenMenu, SettingsCategory,
};
use crate::tool_state::{
    AnimatorSelection, AnimatorSidebarTab, LightingTab, ProfilerViewMode,
    SelectedKeyframe, TimelineViewMode,
};
use me_anim::{
    AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    CurveInterpMode,
};
use me_app::{App, Time};
use me_ecs::LocalTransform;
use me_render::DirectionalLight;

pub fn apply_tool_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if id == crate::animator_override_layers::SLIDER { crate::animator_override_layers::set_drag_weight(state, t); return true; }
    if crate::urp_settings::apply_urp_slider(id, t, app) {
        return true;
    }
    if let Some(pi) = id.strip_prefix("Slider_AnimParam_").and_then(|s| s.parse::<usize>().ok()) {
        let edit = |ctrl: &mut AnimatorController| {
            if let Some(p) = ctrl.parameters.get_mut(pi) && matches!(p.value, AnimatorParamValue::Float(_)) {
                p.value = AnimatorParamValue::Float(t * 2.0);
            }
        };
        if state.is_playing && state.animator2d.active.is_none() {
            if let Some(owner) = state.inspected_entity() && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(owner) { edit(&mut ctrl); }
        } else {
            crate::inspector_anim2d::edit_controller(state, app, |_, ctrl| edit(ctrl));
        }
        return true;
    }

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
        "Slider_LightAmbient" => {
            state.tools.ambient_intensity = t * 3.0;
            true
        }
        "Slider_FogDensity" => {
            state.tools.fog_density = t * 0.15;
            true
        }
        "Slider_IblIntensity" => {
            state.tools.ibl_intensity = t * 2.5;
            true
        }
        "Slider_ExposureEv" => {
            state.tools.exposure_ev = -3.0 + t * 6.0;
            true
        }
        "Slider_BloomIntensity" => {
            state.tools.bloom_intensity = t * 1.5;
            true
        }
        "Slider_BloomThreshold" => {
            state.tools.bloom_threshold = 0.4 + t * 2.6;
            true
        }
        "Slider_SsaoRadius" => {
            state.tools.ssao_radius = 0.05 + t * 1.15;
            true
        }
        "Slider_TimeScale" => {
            state.time_scale = t * 2.0;
            true
        }
        "Slider_TlScrub" | "Slider_TlTime" => {
            if let Some(owner) = state.inspected_entity() && let Some(value) = legacy::timeline(state, app, owner) {
                legacy::scrub(state, app, t * value.duration.max(0.5));
            }
            true
        }
        "Slider_TlClipDur" | "Slider_TlDur" => {
            legacy::edit_timeline(state, app, "Set Timeline duration", |player| player.duration = 0.5 + t * 29.5);
            true
        }
        "Slider_AnimStateSpeed" => {
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                if let AnimatorSelection::State(si) = state.tools.anim_selected && let Some(st) = ctrl.states.get_mut(si) { st.speed = 0.1 + t * 2.9; }
            });
            true
        }
        "Slider_AnimTransDur" => {
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                if let AnimatorSelection::Transition(index) = state.tools.anim_selected && let Some(edge) = ctrl.transitions.get_mut(index) {
                    edge.duration = 0.02 + t * 0.98;
                }
            });
            true
        }
        "Slider_SceneFov" => {
            state.scene_cam_fov = 30.0 + t * 70.0;
            true
        }
        _ => false,
    }
}

pub fn handle_tool_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if handle_undo_history_command(name, state, app) { return true; }
    if crate::build_scenes::command(state, app, name) { return true; }
    // Dynamic prefix handlers for Profiler, Timeline, and Animator
    if crate::gpu_profiler_ui::command(name, state) { return true; }
    if name == "ProfScope_Redraw" && state.tools.prof_view == ProfilerViewMode::Hierarchy {
        if !state.tools.prof_collapsed.remove("Redraw") {
            state.tools.prof_collapsed.insert("Redraw".to_owned());
        }
        return true;
    }
    if let Some(rest) = name.strip_prefix("TlKey_")
        && let Some((tr_s, idx_s)) = rest.split_once('_')
        && let (Ok(track), Ok(index)) = (tr_s.parse::<u8>(), idx_s.parse::<usize>())
    {
        state.focus_panel = FocusPanel::Timeline;
        state.tools.tl_selected_key = Some(SelectedKeyframe { track, index });
        return true;
    }
    if crate::urp_settings::handle_urp_command(name, state, app)
        || handle_animator_dynamic_command(name, state, app)
    {
        return true;
    }

    match name {
        // Modals
        "OpenProjectSettingsBtn" if state.settings_category == SettingsCategory::Scenes => crate::build_scenes::open(state, ActiveModal::ProjectSettings),
        "OpenProjectSettingsBtn" => state.active_modal = ActiveModal::ProjectSettings,
        "OpenBuildSettingsBtn" => crate::build_scenes::open(state, ActiveModal::BuildSettings),
        "OpenUndoHistoryBtn" => {
            state.undo_history_page = history_rows(app).map_or(0, |(undo, redo)| {
                let position = if undo.is_empty() { redo.len().saturating_sub(1) } else { redo.len() };
                position / crate::modal_windows::UNDO_HISTORY_PAGE_SIZE
            });
            state.active_modal = ActiveModal::UndoHistory;
        }
        "CloseModalBtn" | "ModalBackdrop" => {
            if !crate::state::input_actions_editor::close_settings(state, app) { state.active_modal = ActiveModal::None; }
        }
        "ModalDialog" => {}

        // Profiler Window
        "ProfView_Hier" => state.tools.prof_view = ProfilerViewMode::Hierarchy,
        "ProfView_Bars" => state.tools.prof_view = ProfilerViewMode::Flat,
        "ProfTargetBtn" => {
            state.profiler_target_fps = if (state.profiler_target_fps - 60.0).abs() < 1.0 { 120.0 } else { 60.0 };
        }

        // Timeline & Animation Window
        "TlRecordToggle" => {
            if state.is_playing { return true; }
            state.focus_panel = FocusPanel::Timeline;
            state.tools.tl_auto_key = !state.tools.tl_auto_key;
            state.log("INFO", if state.tools.tl_auto_key { "Timeline Auto-Key Record ON (Gizmo & Inspector edits auto-key!)" } else { "Timeline Auto-Key Record OFF" });
        }
        "TlView_Dopesheet" => state.tools.tl_view = TimelineViewMode::Dopesheet,
        "TlView_Curves" => state.tools.tl_view = TimelineViewMode::Curves,
        "TlExpandPosBtn" => state.tools.tl_expand_pos = !state.tools.tl_expand_pos,
        "TlCurveTrack_0" => state.tools.tl_curve_track = 0,
        "TlCurveTrack_1" => state.tools.tl_curve_track = 1,
        "TlCurveTrack_2" => state.tools.tl_curve_track = 2,
        "TlInterp_Smooth" | "TlInterp_Linear" | "TlInterp_Stepped" => {
            legacy::edit_timeline(state, app, "Set Timeline interpolation", |tl| {
                tl.curve_mode = match name {
                    "TlInterp_Linear" => CurveInterpMode::Linear,
                    "TlInterp_Stepped" => CurveInterpMode::Stepped,
                    _ => CurveInterpMode::Smooth,
                };
            });
        }
        "TlStepBackBtn" | "TlStepFwdBtn" => {
            state.focus_panel = FocusPanel::Timeline;
            let delta = if name == "TlStepBackBtn" { -0.1 } else { 0.1 };
            if let Some(owner) = state.inspected_entity() && let Some(value) = legacy::timeline(state, app, owner) {
                let time = legacy::preview_clock(state, owner, value).0;
                legacy::scrub(state, app, time + delta);
            }
        }
        "TlAddKeyBtn" => {
            if let Some(owner) = state.inspected_entity()
                && let Some(tr) = app.world.get::<LocalTransform>(owner).copied()
                && let Some(value) = legacy::timeline(state, app, owner)
            {
                let time = legacy::preview_clock(state, owner, value).0;
                legacy::edit_timeline(state, app, "Record Timeline keys", |tl| {
                    tl.time = time;
                    tl.record_transform(&tr);
                });
            }
        }
        "TlSaveAssetBtn" => state.save_current_scene(app),
        "TlExportCopyBtn" => legacy::export_timeline(state, app),
        "TlClearKeysBtn" => {
            if legacy::edit_timeline(state, app, "Clear Timeline keys", |tl| {
                tl.translation_keys.clear();
                tl.rotation_keys.clear();
                tl.scale_keys.clear();
            }).is_some() {
                state.tools.tl_selected_key = None;
            }
        }

        // Lighting 3-Tab Window
        "LightSec_Env" | "LightSec_Fog" | "LightSec_Sun" | "LightSec_Directional" | "LightSec_Points" | "LightSec_Spots" | "PostSec_Ibl" | "PostSec_Bloom" | "PostSec_Ssao" => {
            if !state.tools.light_folded.remove(name) {
                state.tools.light_folded.insert(name.to_owned());
            }
        }
        "LightTab_Env" => { state.tools.light_tab = LightingTab::Environment; state.tools.light_scroll.set(0.0); }
        "LightTab_Real" => { state.tools.light_tab = LightingTab::RealtimeLights; state.tools.light_scroll.set(0.0); }
        "LightTab_Post" => { state.tools.light_tab = LightingTab::PostProcessing; state.tools.light_scroll.set(0.0); }
        "LightFogToggle" => state.tools.fog_enabled = !state.tools.fog_enabled,
        "LightBloomToggle" => state.tools.bloom_enabled = !state.tools.bloom_enabled,
        "LightSsaoToggle" => state.tools.ssao_enabled = !state.tools.ssao_enabled,
        "ResetPostFxBtn" => {
            app.world.insert_resource(me_render::RenderPipelineAsset::default());
            let env = me_render::SceneEnvironment::default();
            state.tools.ibl_intensity = env.ibl_intensity;
            state.tools.exposure_ev = env.exposure_ev;
            state.tools.bloom_enabled = env.bloom_enabled;
            state.tools.bloom_intensity = env.bloom_intensity;
            state.tools.bloom_threshold = env.bloom_threshold;
            state.tools.ssao_enabled = env.ssao_enabled;
            state.tools.ssao_radius = env.ssao_radius;
        }
        "OpenColor_Sun" => {
            if let Some(sun) = find_sun_entity(app) {
                state.color_target = Some(ColorTarget::SunColor(sun));
                state.open_menu = OpenMenu::ColorPicker;
            }
        }
        "OpenColor_Sky" => {
            if let Some(camera) = crate::lighting_panel::find_main_camera(app) {
                state.color_target = Some(ColorTarget::SkyColor(camera));
                state.open_menu = OpenMenu::ColorPicker;
            }
        }
        "OpenColor_Fog" => { state.color_target = Some(ColorTarget::FogColor); state.open_menu = OpenMenu::ColorPicker; }
        "SunShadowsToggle" => {
            if let Some(sun) = find_sun_entity(app) {
                if crate::prefab_input::command(state, app, sun, "DirLightShadowsToggle") { return true; }
                if let Some(mut light) = app.world.get_mut::<DirectionalLight>(sun) {
                    light.cast_shadows = !light.cast_shadows;
                    state.scene_dirty = true;
                    app.tick_edit_only();
                }
            }
        }

        // Project Settings & Build Settings Modal actions
        "SettingsCat_Physics" | "SetCat_Physics" => state.settings_category = SettingsCategory::Physics,
        "SettingsCat_Time" | "SetCat_Time" => state.settings_category = SettingsCategory::Time,
        "SettingsCat_Editor" | "SetCat_Editor" => state.settings_category = SettingsCategory::Editor,
        "SettingsCat_Tags" | "SetCat_TagsLayers" => state.settings_category = SettingsCategory::TagsLayers,
        "ResetGravityBtn" | "MoonGravityBtn" | "ZeroGravityBtn" => return crate::inspector_components::physics_3d::command(name, state, app),
        "FixedHz_30" | "FixedHz_50" | "FixedHz_60" | "FixedHz_120" => {
            let dt = match name {
                "FixedHz_30" => 1.0 / 30.0,
                "FixedHz_50" => 1.0 / 50.0,
                "FixedHz_120" => 1.0 / 120.0,
                _ => 1.0 / 60.0,
            };
            if let Some(mut tm) = app.world.get_resource_mut::<Time>() {
                tm.fixed_dt = dt;
            }
        }
        "ResetTimeScaleBtn" => state.time_scale = 1.0,
        "SnapPreset_025" | "SnapPreset_05" | "SnapPreset_10" => {
            state.snap_increment = match name {
                "SnapPreset_025" => 0.25,
                "SnapPreset_10" => 1.0,
                _ => 0.5,
            };
            state.snap_enabled = true;
        }
        "BuildTarget_Win" | "Target_Win64" => state.build_target = BuildTarget::WindowsX64,
        "BuildTarget_Wasm" | "Target_WebWasm" => state.build_target = BuildTarget::WebWasm,
        "BuildTarget_Android" | "Target_Android" => state.build_target = BuildTarget::AndroidApk,
        "BuildDevToggle" if state.build_target.supports_profile() => state.build_dev = !state.build_dev,
        "BuildDevToggle" => {}
        "BuildOutputBrowse" => state.player_build.request_folder(),
        "RunBuildBtn" | "RunBuildExportBtn" => crate::player_build::start(state),
        _ => return false,
    }
    true
}

fn history_rows(app: &App) -> Option<(Vec<(u64, String)>, Vec<(u64, String)>)> {
    app.world.get_resource::<me_scene::TransactionLog>().map(|log| (log.undo_labels(), log.redo_labels()))
}

fn handle_undo_history_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name.starts_with("UndoHist") && state.active_modal != ActiveModal::UndoHistory { return true; }
    if name == "UndoHistPagePrev" {
        state.undo_history_page = state.undo_history_page.saturating_sub(1);
        return true;
    }
    if name == "UndoHistPageNext" {
        let pages = history_rows(app).map_or(1, |(undo, redo)| (undo.len() + redo.len()).max(1).div_ceil(crate::modal_windows::UNDO_HISTORY_PAGE_SIZE));
        state.undo_history_page = (state.undo_history_page + 1).min(pages.saturating_sub(1));
        return true;
    }
    let Some(payload) = name.strip_prefix("UndoHistJump_") else { return false; };
    if state.active_modal != ActiveModal::UndoHistory || state.is_playing || state.script_debug.paused.is_some() { return true; }
    let mut parts = payload.split('_');
    let (Some(direction), Some(id), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return true; };
    let (Ok(target), Ok(version)) = (id.parse::<u64>(), u64::from_str_radix(version, 16)) else { return true; };
    let Some((mut undo, mut redo)) = history_rows(app) else { return true; };
    if crate::modal_windows::history_fingerprint(&undo, &redo) != version { return true; }
    match direction {
        "undo" if undo.iter().any(|(id, _)| *id == target) => {
            while undo.last().is_some_and(|(id, _)| *id != target) {
                if state.is_playing || state.script_debug.paused.is_some() { return true; }
                let Some(moved) = undo.pop() else { return true; };
                if state.undo(app).is_none() { return true; }
                redo.push(moved);
                if history_rows(app).is_none_or(|(u, r)| u != undo || r != redo) { return true; }
            }
        }
        "redo" if redo.iter().any(|(id, _)| *id == target) => {
            while !redo.is_empty() {
                if state.is_playing || state.script_debug.paused.is_some() { return true; }
                let Some(moved) = redo.pop() else { return true; };
                if state.redo(app).is_none() { return true; }
                let reached = moved.0 == target;
                undo.push(moved);
                if history_rows(app).is_none_or(|(u, r)| u != undo || r != redo) { return true; }
                if reached { break; }
            }
        }
        _ => return true,
    }
    true
}

fn handle_animator_dynamic_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::animator_sub_state_machine::command(name, state, app) { return true; }
    if let Some(si) = name.strip_prefix("AnimState_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Animator;
        if crate::animator_sub_state_machine::select_leaf(state, app, si) { return true; }
        if let Some(src) = state.tools.anim_pending_src.take() {
            crate::inspector_anim2d::blend::reset(state);
            let transition = crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                let dst = ctrl.states.get(si)?.name.clone();
                if dst == src && !state.animator2d.layer.override_selected { return None; }
                let index = ctrl.transitions.len();
                ctrl.transitions.push(AnimatorTransition { from_state: src.clone(), to_state: dst.clone(), duration: 0.20, blend_2d: Default::default(), has_exit_time: true, exit_time: 0.85, condition: None });
                Some((index, dst))
            }).flatten();
            if let Some((index, dst)) = transition {
                state.tools.anim_selected = AnimatorSelection::Transition(index);
                state.log("INFO", format!("Created Animator transition '{src} → {dst}'"));
                return true;
            }
        }
        if state.tools.anim_selected != AnimatorSelection::State(si) { crate::inspector_anim2d::blend::reset(state); }
        state.tools.anim_selected = AnimatorSelection::State(si);
        return true;
    }
    if let Some(ti) = name.strip_prefix("AnimTrans_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Animator;
        if state.tools.anim_selected != AnimatorSelection::Transition(ti) { crate::inspector_anim2d::blend::reset(state); }
        state.tools.anim_selected = AnimatorSelection::Transition(ti);
        return true;
    }
    let route = |prefix: &str| name.strip_prefix(prefix).and_then(|s| s.parse::<usize>().ok());
    if let Some(index) = ["AnimParamToggle_", "AnimParamTrig_", "AnimParamInc_", "AnimParamDec_"].into_iter().find_map(route) {
        let playing = state.is_playing;
        let edit = |ctrl: &mut AnimatorController| {
            if let Some(param) = ctrl.parameters.get_mut(index) {
                match (&mut param.value, name) {
                    (AnimatorParamValue::Bool(value), name) if name.starts_with("AnimParamToggle_") => *value = !*value,
                    (AnimatorParamValue::Trigger(value), name) if name.starts_with("AnimParamTrig_") && playing => *value = true,
                    (AnimatorParamValue::Int(value), name) if name.starts_with("AnimParamInc_") => *value = value.saturating_add(1),
                    (AnimatorParamValue::Int(value), name) if name.starts_with("AnimParamDec_") => *value = value.saturating_sub(1),
                    _ => {}
                }
            }
        };
        if state.is_playing && state.animator2d.active.is_none() {
            if let Some(owner) = state.inspected_entity() && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(owner) { edit(&mut ctrl); }
        } else {
            crate::inspector_anim2d::edit_controller(state, app, |_, ctrl| edit(ctrl));
        }
        return true;
    }

    match name {
        "AnimTab_Params" => state.tools.anim_sidebar = AnimatorSidebarTab::Parameters,
        "AnimTab_Layers" => state.tools.anim_sidebar = AnimatorSidebarTab::Layers,
        "AnimLiveLinkBtn" => state.tools.anim_live_link = !state.tools.anim_live_link,
        "AnimResetViewBtn" => state.tools.anim_pan = [16.0, 14.0],
        "AnimSaveAssetBtn" => if !crate::inspector_anim2d::save_controller(state) { state.save_current_scene(app); },
        "AnimExportCopyBtn" if state.animator2d.active.is_none() => legacy::export_controller(state, app),
        "AnimBeginTransBtn" => {
            if state.is_playing { return true; }
            if let AnimatorSelection::State(si) = state.tools.anim_selected {
                state.tools.anim_pending_src = crate::inspector_anim2d::graph(state, app).and_then(|ctrl| ctrl.states.get(si).map(|st| st.name.clone()));
            }
        }
        "AnimAddStateBtn" | "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Trig" |
        "AnimStateLoopToggle" | "AnimTransExitToggle" | "AnimSetDefaultBtn" | "AnimDelStateBtn" => {
            if matches!(name, "AnimAddStateBtn" | "AnimDelStateBtn") { crate::inspector_anim2d::blend::reset(state); }
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                match name {
                    "AnimAddStateBtn" => {
                        let override_layer = state.animator2d.layer.override_selected;
                        let idx = (ctrl.states.len() + 1..).find(|idx| ctrl.states.iter().all(|node| node.name != format!("State_{idx}"))).unwrap();
                        let name = format!("State_{idx}");
                        if override_layer && ctrl.states.is_empty() { ctrl.default_state.clone_from(&name); }
                        ctrl.states.push(AnimatorStateNode { name, motion: if override_layer { String::new() } else { format!("Clips/Motion_{idx}.anim") }, motion_2d: None, blend_tree_1d: None, blend_tree_2d_directional: None,
                            speed: 1.0, duration: 1.0, looping: true, position: [260.0 + (idx as f32 * 28.0) % 240.0, 220.0], bob_amp: if override_layer { 0.0 } else { 0.08 }, spin_deg: if override_layer { 0.0 } else { 20.0 } });
                        state.tools.anim_selected = AnimatorSelection::State(ctrl.states.len() - 1);
                    }
                    "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Trig" => {
                        let (prefix, value) = match name {
                            "AnimAddParam_Bool" => ("Flag", AnimatorParamValue::Bool(false)),
                            "AnimAddParam_Trig" => ("Trigger", AnimatorParamValue::Trigger(false)),
                            _ => ("Param", AnimatorParamValue::Float(0.0)),
                        };
                        let name = (ctrl.parameters.len() + 1..).map(|n| format!("{prefix}_{n}"))
                            .find(|name| ctrl.parameters.iter().all(|param| &param.name != name)).unwrap();
                        ctrl.parameters.push(AnimatorParam { name, value });
                    }
                    _ => match state.tools.anim_selected {
                        AnimatorSelection::State(si) if si < ctrl.states.len() => match name {
                            "AnimStateLoopToggle" => ctrl.states[si].looping = !ctrl.states[si].looping,
                            "AnimSetDefaultBtn" => {
                                ctrl.default_state.clone_from(&ctrl.states[si].name);
                                ctrl.current_state.clone_from(&ctrl.default_state);
                            }
                            "AnimDelStateBtn" if ctrl.states.len() > 1 || state.animator2d.layer.override_selected => {
                                let removed = ctrl.states.remove(si).name;
                                ctrl.transitions.retain(|t| t.from_state != removed && t.to_state != removed);
                                if removed == ctrl.default_state {
                                    ctrl.default_state = ctrl.states.first().map_or_else(String::new, |node| node.name.clone());
                                    ctrl.current_state.clone_from(&ctrl.default_state);
                                }
                                state.tools.anim_selected = if ctrl.states.is_empty() { AnimatorSelection::None } else { AnimatorSelection::State(0) };
                            }
                            _ => {}
                        },
                        AnimatorSelection::Transition(ti) if ti < ctrl.transitions.len() => match name {
                            "AnimTransExitToggle" => ctrl.transitions[ti].has_exit_time = !ctrl.transitions[ti].has_exit_time,
                            "AnimDelStateBtn" if state.animator2d.active.is_none() => {
                                ctrl.transitions.remove(ti);
                                state.tools.anim_selected = AnimatorSelection::None;
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            });
        }
        _ => return false,
    }
    true
}
