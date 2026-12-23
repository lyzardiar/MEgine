//! Command & slider handlers for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: Frame Freeze (`ProfCpuBar_<frame_no>` / `ProfGpuBar_<frame_no>`), `◄`/`►`/`Current`, Deep Profile, Sortable Call Tree, Scope Fold
//! - `Timeline / Animation`: `🔴` Auto-Keying Record, `Dopesheet | Curves`, `Smooth | Linear | Constant`, `.timeline.ron` export
//! - `Animator`: Parameters (`Float`, `Bool`, `Trigger`, `Int`), State/Transition authoring, `.controller.ron` export
//! - `Lighting`: `Environment | Realtime Lights | Post-Processing` (Fog, IBL, Bloom, SSAO, AgX Exposure), & Modal windows.

use crate::lighting_panel::find_sun_entity;
use crate::inspector_components::animator;
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, ActiveModal, BuildTarget, ColorTarget, EditorState,
    FocusPanel, OpenMenu, SettingsCategory,
};
use crate::tool_state::{
    AnimatorSelection, AnimatorSidebarTab, LightingTab, ProfilerSortCol, ProfilerViewMode,
    SelectedKeyframe, TimelineViewMode,
};
use me_anim::{
    AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    CurveInterpMode, TimelinePlayer,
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
        crate::inspector_anim2d::edit_controller(state, app, |state, ctrl| {
            if t.is_finite() { animator::change_param(ctrl, pi, AnimatorParamValue::Float(t.clamp(0.0, 1.0) * 2.0), state.animator2d.active.is_none() && !state.is_playing); }
        });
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
            if let Some(e) = state.inspected_entity() {
                if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                    tl.time = t * tl.duration.max(0.5);
                }
                if let Some(tl) = app.world.get::<TimelinePlayer>(e).cloned()
                    && let Some(mut tr) = app.world.get_mut::<LocalTransform>(e)
                {
                    tl.apply_to_transform(&mut tr);
                }
                state.scene_dirty = true;
                app.tick_edit_only();
            }
            true
        }
        "Slider_TlClipDur" | "Slider_TlDur" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.duration = 0.5 + t * 29.5;
                state.scene_dirty = true;
            }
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
                if let AnimatorSelection::Transition(ti) = state.tools.anim_selected && let Some(tr) = ctrl.transitions.get_mut(ti) { tr.duration = 0.02 + t * 0.98; }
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
    if crate::build_scenes::command(state, app, name) { return true; }
    // Dynamic prefix handlers for Profiler, Timeline, and Animator
    if crate::gpu_profiler_ui::command(name, state) { return true; }
    if let Some(scope_id) = name.strip_prefix("ProfScope_") {
        if !state.tools.prof_collapsed.remove(scope_id) {
            state.tools.prof_collapsed.insert(scope_id.to_owned());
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
        "OpenUndoHistoryBtn" => state.active_modal = ActiveModal::UndoHistory,
        "CloseModalBtn" | "ModalBackdrop" => {
            if !crate::state::input_actions_editor::close_settings(state, app) { state.active_modal = ActiveModal::None; }
        }
        "ModalDialog" => {}

        // Profiler Window
        "ProfDeepToggle" => state.tools.prof_deep = !state.tools.prof_deep,
        "ProfView_Hier" => state.tools.prof_view = ProfilerViewMode::Hierarchy,
        "ProfView_Bars" => state.tools.prof_view = ProfilerViewMode::TimelineBars,
        "ProfSort_Total" => state.tools.prof_sort = ProfilerSortCol::TotalPct,
        "ProfSort_Self" => state.tools.prof_sort = ProfilerSortCol::SelfMs,
        "ProfSort_Calls" => state.tools.prof_sort = ProfilerSortCol::Calls,
        "ProfMod_Cpu" => state.tools.prof_mod_cpu = !state.tools.prof_mod_cpu,
        "ProfMod_Render" => state.tools.prof_mod_render = !state.tools.prof_mod_render,
        "ProfMod_Mem" => state.tools.prof_mod_mem = !state.tools.prof_mod_mem,
        "ProfMod_Phys" => state.tools.prof_mod_phys = !state.tools.prof_mod_phys,
        "ProfMod_Anim" | "ProfMod_Audio" => {}
        "ProfTargetBtn" => {
            state.profiler_target_fps = if (state.profiler_target_fps - 60.0).abs() < 1.0 { 120.0 } else { 60.0 };
        }

        // Timeline & Animation Window
        "TlRecordToggle" => {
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
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.curve_mode = match name {
                    "TlInterp_Linear" => CurveInterpMode::Linear,
                    "TlInterp_Stepped" => CurveInterpMode::Stepped,
                    _ => CurveInterpMode::Smooth,
                };
            }
        }
        "TlStepBackBtn" | "TlStepFwdBtn" => {
            let delta = if name == "TlStepBackBtn" { -0.1f32 } else { 0.1f32 };
            if let Some(e) = state.inspected_entity() {
                if let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e) {
                    let dur = tl.duration.max(0.5);
                    tl.time = (tl.time + delta).clamp(0.0, dur);
                }
                if let Some(tl) = app.world.get::<TimelinePlayer>(e).cloned()
                    && let Some(mut tr) = app.world.get_mut::<LocalTransform>(e)
                {
                    tl.apply_to_transform(&mut tr);
                }
                app.tick_edit_only();
            }
        }
        "TlAddKeyBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(tr) = app.world.get::<LocalTransform>(e).copied()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.record_transform(&tr);
                let kt = tl.time;
                state.scene_dirty = true;
                state.log("INFO", format!("Recorded Pos/Rot/Scale keyframe @ {kt:.2}s"));
            }
        }
        "TlSaveAssetBtn" => save_timeline_asset(state, app),
        "TlClearKeysBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut tl) = app.world.get_mut::<TimelinePlayer>(e)
            {
                tl.translation_keys.clear();
                tl.rotation_keys.clear();
                tl.scale_keys.clear();
                state.tools.tl_selected_key = None;
                state.scene_dirty = true;
            }
        }

        // Lighting 3-Tab Window
        "LightSec_Env" | "LightSec_Fog" | "LightSec_Sun" | "LightSec_Points" | "PostSec_Ibl" | "PostSec_Bloom" | "PostSec_Ssao" => {
            if !state.tools.light_folded.remove(name) {
                state.tools.light_folded.insert(name.to_owned());
            }
        }
        "LightTab_Env" => { state.tools.light_tab = LightingTab::Environment; state.tools.light_scroll = 0.0; }
        "LightTab_Real" => { state.tools.light_tab = LightingTab::RealtimeLights; state.tools.light_scroll = 0.0; }
        "LightTab_Post" => { state.tools.light_tab = LightingTab::PostProcessing; state.tools.light_scroll = 0.0; }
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
        "OpenColor_Sun" => { state.color_target = Some(ColorTarget::SunColor); state.open_menu = OpenMenu::ColorPicker; }
        "OpenColor_Sky" => { state.color_target = Some(ColorTarget::SkyColor); state.open_menu = OpenMenu::ColorPicker; }
        "OpenColor_Fog" => { state.color_target = Some(ColorTarget::FogColor); state.open_menu = OpenMenu::ColorPicker; }
        "SunShadowsToggle" => {
            if let Some(sun) = find_sun_entity(app)
                && let Some(mut dl) = app.world.get_mut::<DirectionalLight>(sun)
            {
                dl.cast_shadows = !dl.cast_shadows;
                state.scene_dirty = true;
                app.tick_edit_only();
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
        "BuildDevToggle" => state.build_dev = !state.build_dev,
        "RunBuildBtn" | "RunBuildExportBtn" => export_build_manifest(state),
        _ => return false,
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
                if dst == src && !state.animator2d.layer.override_selected || !ctrl.states.iter().any(|node| node.name == src) { return None; }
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
        crate::inspector_anim2d::edit_controller(state, app, |state, ctrl| {
            let Some(param) = ctrl.parameters.get(index) else { return };
            let next = match param.value {
                AnimatorParamValue::Bool(value) if name.starts_with("AnimParamToggle_") => AnimatorParamValue::Bool(!value),
                AnimatorParamValue::Trigger(value) if name.starts_with("AnimParamTrig_") => AnimatorParamValue::Trigger(!value),
                AnimatorParamValue::Int(value) if name.starts_with("AnimParamInc_") => AnimatorParamValue::Int(value.saturating_add(1)),
                AnimatorParamValue::Int(value) if name.starts_with("AnimParamDec_") => AnimatorParamValue::Int(value.saturating_sub(1)),
                _ => return,
            };
            animator::change_param(ctrl, index, next, state.animator2d.active.is_none() && !state.is_playing);
        });
        return true;
    }

    match name {
        "AnimTab_Params" => state.tools.anim_sidebar = AnimatorSidebarTab::Parameters,
        "AnimTab_Layers" => state.tools.anim_sidebar = AnimatorSidebarTab::Layers,
        "AnimLiveLinkBtn" => state.tools.anim_live_link = !state.tools.anim_live_link,
        "AnimResetViewBtn" => state.tools.anim_pan = [16.0, 14.0],
        "AnimSaveAssetBtn" => if !crate::inspector_anim2d::save_controller(state) { save_animator_asset(state, app); },
        "AnimBeginTransBtn" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected {
                state.tools.anim_pending_src = crate::inspector_anim2d::graph(state, app).and_then(|ctrl| ctrl.states.get(si).map(|st| st.name.clone()));
            }
        }
        "AnimDelTransitionBtn" if state.animator2d.active.is_none() => {
            crate::inspector_actions::fields::animator(state, app, |state, ctrl| {
                let AnimatorSelection::Transition(i) = state.tools.anim_selected else { return };
                if i >= ctrl.transitions.len() { return; }
                animator::retain_transitions(ctrl, |index, _| index != i);
                state.tools.anim_selected = AnimatorSelection::None;
            });
        }
        "AnimAddStateBtn" | "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Int" | "AnimAddParam_Trig" |
        "AnimStateLoopToggle" | "AnimTransExitToggle" | "AnimSetDefaultBtn" | "AnimDelStateBtn" => {
            if matches!(name, "AnimAddStateBtn" | "AnimDelStateBtn") { crate::inspector_anim2d::blend::reset(state); }
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                match name {
                    "AnimAddStateBtn" => {
                        let override_layer = state.animator2d.layer.override_selected;
                        let idx = (ctrl.states.len() + 1..).find(|idx| { let name = format!("State_{idx}"); ctrl.states.iter().all(|node| node.name != name) }).unwrap();
                        let name = format!("State_{idx}");
                        if ctrl.states.is_empty() { ctrl.default_state.clone_from(&name); animator::reset_playhead(ctrl); }
                        ctrl.states.push(AnimatorStateNode { name, motion: String::new(), motion_2d: None, blend_tree_1d: None, blend_tree_2d_directional: None,
                            speed: 1.0, duration: 1.0, looping: true, position: crate::animator_panel::next_state_position(ctrl), bob_amp: if override_layer { 0.0 } else { 0.08 }, spin_deg: if override_layer { 0.0 } else { 20.0 } });
                        state.tools.anim_selected = AnimatorSelection::State(ctrl.states.len() - 1);
                    }
                    "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Int" | "AnimAddParam_Trig" => {
                        let (prefix, value) = match name {
                            "AnimAddParam_Bool" => ("Flag", AnimatorParamValue::Bool(false)),
                            "AnimAddParam_Trig" => ("Trigger", AnimatorParamValue::Trigger(false)),
                            "AnimAddParam_Int" => ("Int", AnimatorParamValue::Int(0)),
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
                                animator::reset_playhead(ctrl);
                            }
                            "AnimDelStateBtn" if ctrl.states.len() > 1 || state.animator2d.layer.override_selected => {
                                let removed = ctrl.states.remove(si).name;
                                animator::retain_transitions(ctrl, |_, t| t.from_state != removed && t.to_state != removed);
                                if removed == ctrl.default_state { ctrl.default_state = ctrl.states.first().map_or_else(String::new, |node| node.name.clone()); }
                                if removed == ctrl.current_state { animator::reset_playhead(ctrl); }
                                state.tools.anim_pending_src = None;
                                state.tools.anim_selected = if ctrl.states.is_empty() { AnimatorSelection::None } else { AnimatorSelection::State(0) };
                            }
                            _ => {}
                        },
                        AnimatorSelection::Transition(ti) if name == "AnimTransExitToggle" => {
                            if let Some(tr) = ctrl.transitions.get_mut(ti) { tr.has_exit_time = !tr.has_exit_time; }
                        }
                        _ => {}
                    }
                }
            });
        }
        _ => return false,
    }
    true
}

fn save_timeline_asset(state: &mut EditorState, app: &App) {
    let Some(e) = state.inspected_entity() else { return };
    let Some(tl) = app.world.get::<TimelinePlayer>(e) else { return };
    let dir = state.assets_root.join("Animations");
    let _ = std::fs::create_dir_all(&dir);
    let out = dir.join("HeroClip.timeline.ron");
    if let Ok(txt) = ron::ser::to_string_pretty(tl, ron::ser::PrettyConfig::default())
        && std::fs::write(&out, txt).is_ok()
    {
        state.refresh_assets();
        state.log("INFO", format!("Saved Timeline clip -> '{}'", state.asset_rel(&out)));
    }
}

fn save_animator_asset(state: &mut EditorState, app: &App) {
    let Some(e) = state.inspected_entity() else { return };
    let Some(ctrl) = app.world.get::<AnimatorController>(e) else { return };
    let dir = state.assets_root.join("Animations");
    let _ = std::fs::create_dir_all(&dir);
    let out = dir.join(format!("{}.controller.ron", ctrl.controller_name));
    if let Ok(txt) = ron::ser::to_string_pretty(ctrl, ron::ser::PrettyConfig::default())
        && std::fs::write(&out, txt).is_ok()
    {
        state.refresh_assets();
        state.log("INFO", format!("Saved AnimatorController -> '{}'", state.asset_rel(&out)));
    }
}

fn export_build_manifest(state: &mut EditorState) {
    let out_dir = state.project_root.join("tmp/docs-artifacts/builds").join(state.build_target.cli_name());
    let _ = std::fs::create_dir_all(&out_dir);
    let manifest = out_dir.join("build-manifest.txt");
    let body = format!(
        "target = \"{}\"\ndevelopment_build = {}\nscene = \"{}\"\n",
        state.build_target.cli_name(),
        state.build_dev,
        state.build_scenes.first().map_or(state.active_scene_name.as_str(), |scene| scene.path.as_str())
    );
    if let Err(error) = std::fs::write(&manifest, body) { state.log("ERROR", error.to_string()); return; }
    state.active_modal = ActiveModal::None;
    state.log("INFO", format!("Exported {} build -> {}", state.build_target.label(), manifest.display()));
}
