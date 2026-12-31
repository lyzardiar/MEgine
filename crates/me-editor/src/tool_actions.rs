//! Command & slider handlers for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: CPU redraw stages and frame selection
//! - `Timeline / Animation`: `🔴` Auto-Keying Record, `Dopesheet | Curves`, `Smooth | Linear | Constant`, `.timeline.ron` export
//! - `Animator`: Parameters (`Float`, `Bool`, `Trigger`, `Int`), State/Transition authoring, `.controller.ron` export
//! - `Lighting`: `Environment | Realtime Lights | Post-Processing` (Fog, IBL, Bloom, SSAO, AgX Exposure), & Modal windows.

use crate::lighting_panel::find_sun_entity;
use crate::legacy_animation as legacy;
use crate::inspector_components::animator;
use crate::inspector_actions::fields;
use crate::state::{
    ActiveModal, BuildTarget, ColorTarget, EditorState,
    FocusPanel, OpenMenu, SettingsCategory,
};
use crate::tool_state::{
    AnimatorSelection, AnimatorSidebarTab, LightingTab, ProfilerViewMode,
    TimelineViewMode,
};
use me_anim::{
    AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition,
    CurveInterpMode,
};
use me_app::{App, Time};
use me_ecs::LocalTransform;

pub fn apply_tool_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if id.starts_with("Slider_Sun") && crate::inspector_actions::light3d::slider(id, t, state, app) { return true; }
    if id == crate::animator_override_layers::SLIDER { crate::animator_override_layers::set_drag_weight(state, t); return true; }
    if crate::preview_lighting::slider(state, app, id, t) || crate::inspector_decal::slider(state, app, id, t) || crate::inspector_post_process_volume::slider(state, app, id, t) {
        return true;
    }
    if let Some(pi) = id.strip_prefix("Slider_AnimParam_").and_then(|s| s.parse::<usize>().ok()) {
        crate::inspector_anim2d::edit_controller(state, app, |state, ctrl| {
            if t.is_finite() { animator::change_param(ctrl, pi, AnimatorParamValue::Float(t.clamp(0.0, 1.0) * 2.0), state.animator2d.active.is_none() && !state.is_playing); }
        });
        return true;
    }

    match id {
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
                if !state.is_playing && t.is_finite() && let AnimatorSelection::State(si) = state.tools.anim_selected && let Some(st) = ctrl.states.get_mut(si) { st.speed = 0.1 + t.clamp(0.0, 1.0) * 2.9; }
            });
            true
        }
        "Slider_AnimTransDur" => {
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                if state.animator2d.active.is_none() && !state.is_playing && t.is_finite() && let AnimatorSelection::Transition(ti) = state.tools.anim_selected && let Some(tr) = ctrl.transitions.get_mut(ti) { tr.duration = 0.02 + t.clamp(0.0, 1.0) * 0.98; }
            });
            true
        }
        "Slider_SceneFov" => {
            state.scene_cam_fov = 30.0 + t * 70.0;
            state.preferred_scene_fov = state.scene_cam_fov;
            true
        }
        _ => false,
    }
}

pub fn handle_tool_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if crate::lighting_panel::probe::command(state, app, name) { return true; }
    if crate::state::tag_layers::command(state, name) { return true; }
    if crate::state::player_settings::command(state, name) { return true; }
    if crate::inspector_components::physics_3d::layers::command(name, state) { return true; }
    if crate::timeline_curves::command(name, state, app) { return true; }
    if handle_undo_history_command(name, state, app) { return true; }
    if crate::build_scenes::command(state, app, name) { return true; }
    if crate::player_build::windows::action(state, name) { return true; }
    // Dynamic prefix handlers for Profiler, Timeline, and Animator
    if crate::gpu_profiler_ui::command(name, state) { return true; }
    if state.tools.prof_view == ProfilerViewMode::Hierarchy
        && let Some(scope) = name.strip_prefix("ProfScope_")
        && (scope == "Redraw" || crate::profiler_cpu::Scope::ALL.into_iter().any(|row| row.info().parent_id() == scope))
    {
        if !state.tools.prof_collapsed.remove(scope) {
            state.tools.prof_collapsed.insert(scope.to_owned());
        }
        return true;
    }
    if crate::timeline_curves::select_handle(name, state, app, false).is_some() { return true; }
    if crate::preview_lighting::command(state, app, name)
        || crate::urp_settings::handle_urp_command(name, state, app)
        || handle_animator_dynamic_command(name, state, app)
    {
        return true;
    }

    match name {
        // Modals
        "OpenProjectSettingsBtn" | "Toolbar_SettingsBtn" if state.settings_category == SettingsCategory::TagsLayers => crate::state::tag_layers::open(state),
        "OpenProjectSettingsBtn" | "Toolbar_SettingsBtn" if state.settings_category == SettingsCategory::Player => crate::state::player_settings::open(state),
        "OpenProjectSettingsBtn" | "Toolbar_SettingsBtn" if state.settings_category == SettingsCategory::Physics => crate::inspector_components::physics_3d::layers::open(state),
        "OpenProjectSettingsBtn" | "Toolbar_SettingsBtn" if state.settings_category == SettingsCategory::Scenes => crate::build_scenes::open(state, ActiveModal::ProjectSettings),
        "OpenProjectSettingsBtn" | "Toolbar_SettingsBtn" => {
            state.preview_lighting.quality_scroll.set(0.0);
            state.active_modal = ActiveModal::ProjectSettings;
        }
        crate::inspector_panel::point_shadow::SETTINGS => {
            state.preview_lighting.quality_scroll.set(0.0);
            state.settings_category = SettingsCategory::QualityUrp;
            state.active_modal = ActiveModal::ProjectSettings;
        }
        "OpenBuildSettingsBtn" => crate::player_build::open(state),
        "OpenUndoHistoryBtn" | "Toolbar_UndoHistoryBtn" => {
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
        "ProfView_Timeline" => state.tools.prof_view = ProfilerViewMode::Timeline,
        "ProfView_Bars" => state.tools.prof_view = ProfilerViewMode::Flat,
        "ProfTargetBtn" => {
            state.frame_timing.profiler_target_fps = if (state.frame_timing.profiler_target_fps - 60.0).abs() < 1.0 { 120.0 } else { 60.0 };
        }

        // Timeline & Animation Window
        "TlTransportPlay" => crate::timeline_panel::preview::toggle(state, app),
        "TlTransportStop" => {
            if state.is_playing { fields::timeline(state, app, |tl| { tl.playing = false; tl.time = 0.0; }); }
            state.tools.tl_preview = None;
            legacy::clear_preview(state);
        }
        "TlRecordToggle" => {
            if state.is_playing { return true; }
            state.focus_panel = FocusPanel::Timeline;
            state.tools.tl_auto_key = !state.tools.tl_auto_key;
            state.log("INFO", if state.tools.tl_auto_key { "Timeline Auto-Key Record ON (Gizmo & Inspector edits auto-key!)" } else { "Timeline Auto-Key Record OFF" });
        }
        "TlView_Dopesheet" => state.tools.tl_view = TimelineViewMode::Dopesheet,
        "TlView_Curves" => state.tools.tl_view = TimelineViewMode::Curves,
        "TlExpandPosBtn" => {
            state.tools.tl_expand_pos = !state.tools.tl_expand_pos;
            state.tools.tl_scroll = 0.0;
        }
        "TlCurveTrack_0" => state.tools.tl_curve_track = 0,
        "TlCurveTrack_1" => state.tools.tl_curve_track = 1,
        "TlCurveTrack_2" => state.tools.tl_curve_track = 2,
        "TlInterp_Smooth" | "TlInterp_Linear" | "TlInterp_Stepped" => {
            let preview = crate::timeline_panel::preview::current(state);
            if legacy::edit_timeline(state, app, "Set Timeline interpolation", |tl| {
                tl.curve_mode = match name {
                    "TlInterp_Linear" => CurveInterpMode::Linear,
                    "TlInterp_Stepped" => CurveInterpMode::Stepped,
                    _ => CurveInterpMode::Smooth,
                };
            }).is_some() { state.tools.tl_preview = preview; }
        }
        "TlStepBackBtn" | "TlStepFwdBtn" => {
            state.focus_panel = FocusPanel::Timeline;
            let frame = if name == "TlStepBackBtn" { -1.0 } else { 1.0 };
            crate::timeline_panel::preview::seek(state, app, |time, _| ((time * 60.0).round() + frame) / 60.0);
        }
        "TlAddKeyBtn" => {
            if let Some(owner) = state.inspected_entity()
                && let Some(tr) = app.world.get::<LocalTransform>(owner).copied()
                && let Some(value) = legacy::timeline(state, app, owner)
            {
                let (time, pose) = crate::timeline_panel::preview::pose(state, app)
                    .map_or_else(|| {
                        let time = legacy::preview_clock(state, owner, value).0;
                        let mut pose = tr;
                        if legacy::has_sampled_pose(state, app) { value.apply_at(time, &mut pose); }
                        (time, pose)
                    }, |(preview, pose)| (preview.time, pose));
                legacy::edit_timeline(state, app, "Record Timeline keys", |tl| legacy::record_at(tl, time, &pose));
            }
        }
        "TlSaveAssetBtn" => state.save_animation(app, crate::state::CompKind::Timeline),
        "TlExportCopyBtn" => legacy::export_timeline(state, app),
        "TlClearKeysBtn" => {
            if legacy::edit_timeline(state, app, "Clear Timeline keys", |tl| tl.clear_keys()).is_some() {
                state.tools.clear_timeline_selection();
            }
        }

        // Lighting 3-Tab Window
        "LightSec_Env" | "LightSec_Fog" | "LightSec_Sun" | "LightSec_Directional" | "LightSec_Points" | "LightSec_Spots" | "PostSec_Ibl" | "PostSec_Bloom" | "PostSec_Ssao" => {
            if !state.tools.light_folded.remove(name) {
                state.tools.light_folded.insert(name.to_owned());
            }
        }
        "LightTab_Env" => { state.tools.light_tab = LightingTab::Environment; state.tools.light_scroll.set(0.0); state.tools.reflection_probe.advance(); }
        "LightTab_Real" => { state.tools.light_tab = LightingTab::RealtimeLights; state.tools.light_scroll.set(0.0); state.tools.reflection_probe.advance(); }
        "LightTab_Post" => { state.tools.light_tab = LightingTab::PostProcessing; state.tools.light_scroll.set(0.0); state.tools.reflection_probe.advance(); }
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
                crate::inspector_actions::light3d::toggle_shadows(state, app, sun);
            }
        }

        // Project Settings & Build Settings Modal actions
        "SettingsCat_Physics" | "SetCat_Physics" => crate::inspector_components::physics_3d::layers::open(state),
        "SettingsCat_Time" | "SetCat_Time" => state.settings_category = SettingsCategory::Time,
        "SettingsCat_Editor" | "SetCat_Editor" => state.settings_category = SettingsCategory::Editor,
        "SettingsCat_Tags" | "SetCat_TagsLayers" => crate::state::tag_layers::open(state),
        "SettingsCat_Player" | "SetCat_Player" => crate::state::player_settings::open(state),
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
        crate::state::snap_step::EDIT_SETTINGS => crate::state::snap_step::begin_settings(state),
        crate::state::snap_step::EDIT_ROTATION => crate::state::snap_step::begin_rotation(state),
        crate::state::snap_step::TOGGLE_VERTICES => crate::state::snap_step::toggle_vertices(state),
        "SnapPreset_025" | "SnapPreset_05" | "SnapPreset_10" => {
            let step = match name {
                "SnapPreset_025" => 0.25,
                "SnapPreset_10" => 1.0,
                _ => 0.5,
            };
            crate::state::snap_step::set(state, step, true);
        }
        "BuildTarget_Win" | "Target_Win64" => crate::player_build::select_target(state, BuildTarget::WindowsX64),
        "BuildTarget_Linux" => crate::player_build::select_target(state, BuildTarget::Linux),
        "BuildTarget_MacOs" => crate::player_build::select_target(state, BuildTarget::MacOs),
        "BuildTarget_Wasm" | "Target_WebWasm" => crate::player_build::select_target(state, BuildTarget::WebWasm),
        "BuildTarget_Android" | "Target_Android" => crate::player_build::select_target(state, BuildTarget::AndroidApk),
        "BuildDevToggle" if state.build_target.supports_profile() => state.build_dev = !state.build_dev,
        "BuildDevToggle" => {}
        "BuildWebSingleJsToggle" => crate::player_build::toggle_web_single_js(state),
        "BuildWebPresetButton" => crate::player_build::cycle_web_preset(state),
        "BuildOutputBrowse" => state.player_build.request_folder(),
        "BuildCopyLogPath" => crate::player_build::copy_log_path(state),
        "BuildRevealPlayer" => crate::player_build::reveal_player(state),
        "BuildLaunchPlayer" => crate::player_build::launch_player(state),
        "BuildCopyPlayerPath" => crate::player_build::copy_player_path(state),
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
    if state.active_modal != ActiveModal::UndoHistory || state.is_playing || state.code.debugger.paused.is_some() { return true; }
    let mut parts = payload.split('_');
    let (Some(direction), Some(id), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return true; };
    let (Ok(target), Ok(version)) = (id.parse::<u64>(), u64::from_str_radix(version, 16)) else { return true; };
    let Some((mut undo, mut redo)) = history_rows(app) else { return true; };
    if crate::modal_windows::history_fingerprint(&undo, &redo) != version { return true; }
    match direction {
        "undo" if undo.iter().any(|(id, _)| *id == target) => {
            while undo.last().is_some_and(|(id, _)| *id != target) {
                if state.is_playing || state.code.debugger.paused.is_some() { return true; }
                let Some(moved) = undo.pop() else { return true; };
                if state.undo(app).is_none() { return true; }
                redo.push(moved);
                if history_rows(app).is_none_or(|(u, r)| u != undo || r != redo) { return true; }
            }
        }
        "redo" if redo.iter().any(|(id, _)| *id == target) => {
            while !redo.is_empty() {
                if state.is_playing || state.code.debugger.paused.is_some() { return true; }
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
        if let Some(src) = state.tools.anim_pending_src.take() && !state.is_playing {
            crate::inspector_anim2d::blend::reset(state);
            let transition = crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                let dst = ctrl.states.get(si)?.name.clone();
                let any = src == "Any State" && (state.animator2d.active.is_none() || state.animator2d.layer.override_selected);
                if dst == src && !state.animator2d.layer.override_selected || !any && !ctrl.states.iter().any(|node| node.name == src) { return None; }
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
        "AnimSaveAssetBtn" => if !state.is_playing && !crate::inspector_anim2d::save_controller(state) { state.save_animation(app, crate::state::CompKind::Animator); },
        "AnimExportCopyBtn" if state.animator2d.active.is_none() => legacy::export_controller(state, app),
        "AnimBeginTransBtn" => {
            if !state.is_playing && let AnimatorSelection::State(si) = state.tools.anim_selected {
                state.focus_panel = FocusPanel::Animator;
                state.tools.anim_pending_src = crate::inspector_anim2d::graph(state, app).and_then(|ctrl| ctrl.states.get(si).map(|st| st.name.clone()));
            }
        }
        "AnimDelTransitionBtn" if state.animator2d.active.is_none() => {
            if state.is_playing { return true; }
            crate::inspector_anim2d::blend::reset(state);
            crate::inspector_actions::fields::animator(state, app, |state, ctrl| {
                let AnimatorSelection::Transition(i) = state.tools.anim_selected else { return };
                if i >= ctrl.transitions.len() { return; }
                animator::retain_transitions(ctrl, |index, _| index != i);
                state.tools.anim_selected = AnimatorSelection::None;
            });
        }
        "AnimAddStateBtn" | "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Int" | "AnimAddParam_Trig" |
        "AnimStateLoopToggle" | "AnimTransExitToggle" | "AnimSetDefaultBtn" | "AnimDelStateBtn" => {
            if state.is_playing { return true; }
            let is_2d = state.animator2d.active.is_some();
            if !is_2d
                && matches!(name, "AnimAddStateBtn" | "AnimDelStateBtn" | "AnimSetDefaultBtn")
                && let Some(owner) = state.inspected_entity()
                && let Some(ctrl) = app.world.get::<me_anim::AnimatorController>(owner)
                && ctrl.sub_state_machine_3d.is_some()
            {
                if name == "AnimAddStateBtn" {
                    return crate::animator_sub_state_machine_3d::command("AnimSSM3dAddLeaf", state, app);
                }
                if let AnimatorSelection::State(si) = state.tools.anim_selected {
                    let mut next = ctrl.clone();
                    let found = next.states.get(si).and_then(|st| {
                        next.sub_state_machine_3d.as_ref()?.leaves.iter().find(|l| l.state == st.name).map(|l| (l.id, l.scope))
                    });
                    if let Some((leaf_id, leaf_scope)) = found {
                        use me_anim::controller::{GraphEntry3D, GraphScope3D};
                        let res = if name == "AnimDelStateBtn" {
                            next.remove_graph_node_3d(GraphEntry3D::Leaf(leaf_id))
                        } else {
                            let r = next.set_graph_entry_3d(leaf_scope, GraphEntry3D::Leaf(leaf_id));
                            if r.is_ok() && leaf_scope == GraphScope3D::Root { animator::reset_playhead(&mut next); }
                            r
                        };
                        match res {
                            Ok(()) => {
                                let label = if name == "AnimDelStateBtn" { "Delete Animator State" } else { "Set Default Animator State" };
                                if crate::legacy_animation::set_controller(state, app, owner, Some(&next), label) && name == "AnimDelStateBtn" {
                                    state.tools.anim_pending_src = None;
                                    state.tools.anim_selected = if next.states.is_empty() { AnimatorSelection::None } else { AnimatorSelection::State(0) };
                                }
                            }
                            Err(err) => state.log("WARN", format!("SubStateMachine3D: {err}")),
                        }
                        return true;
                    }
                }
            }
            if matches!(name, "AnimAddStateBtn" | "AnimDelStateBtn") {
                if state.animator2d.active.is_none() && crate::inspector_anim2d::controller(state, app).is_some_and(|ctrl| ctrl.sub_state_machine_2d.is_some()) {
                    state.log("WARN", "Edit hierarchical states in the 2D controller.");
                    return true;
                }
                crate::inspector_anim2d::blend::reset(state);
            }
            crate::inspector_anim2d::edit_graph(state, app, |state, ctrl| {
                match name {
                    "AnimAddStateBtn" => {
                        let idx = (ctrl.states.len() + 1..).find(|idx| { let name = format!("State_{idx}"); ctrl.states.iter().all(|node| node.name != name) }).unwrap();
                        let name = format!("State_{idx}");
                        if ctrl.states.is_empty() { ctrl.default_state.clone_from(&name); animator::reset_playhead(ctrl); }
                        ctrl.states.push(AnimatorStateNode::empty(name, crate::animator_panel::next_state_position(ctrl)));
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
                        AnimatorSelection::Transition(ti) if ti < ctrl.transitions.len() => match name {
                            "AnimTransExitToggle" => ctrl.transitions[ti].has_exit_time = !ctrl.transitions[ti].has_exit_time,
                            "AnimDelStateBtn" if state.animator2d.active.is_none() => {
                                animator::retain_transitions(ctrl, |index, _| index != ti);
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

