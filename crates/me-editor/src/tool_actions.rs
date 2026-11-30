//! Command & slider handlers for Phase 2 Unity Pro Tool Windows:
//! - `Profiler`: Frame Freeze (`ProfBar_{i}`), `◄`/`►`/`Current`, Deep Profile, Sortable Call Tree, Scope Fold
//! - `Timeline / Animation`: `🔴` Auto-Keying Record, `Dopesheet | Curves`, `Smooth | Linear | Constant`, `.timeline.ron` export
//! - `Animator`: Parameters (`Float`, `Bool`, `Trigger`, `Int`), State/Transition authoring, `.controller.ron` export
//! - `Lighting`: `Environment | Realtime Lights | Post-Processing` (Fog, IBL, Bloom, SSAO, AgX Exposure), & Modal windows.

use crate::lighting_panel::find_sun_entity;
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
use me_physics::PhysicsWorld3D;
use me_render::DirectionalLight;

pub fn apply_tool_slider(id: &str, t: f32, state: &mut EditorState, app: &mut App) -> bool {
    if crate::urp_settings::apply_urp_slider(id, t, app) {
        return true;
    }
    if let Some(pi) = id.strip_prefix("Slider_AnimParam_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(e) = state.inspected_entity()
            && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
        {
            if let Some(p) = ctrl.parameters.get_mut(pi) {
                p.value = AnimatorParamValue::Float(t * 2.0);
            }
            let _ = ctrl.evaluate_transitions();
            state.scene_dirty = true;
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
            if let AnimatorSelection::State(si) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && let Some(st) = ctrl.states.get_mut(si)
            {
                st.speed = 0.1 + t * 2.9;
            }
            true
        }
        "Slider_AnimTransDur" => {
            if let AnimatorSelection::Transition(ti) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && let Some(tr) = ctrl.transitions.get_mut(ti)
            {
                tr.duration = 0.02 + t * 0.98;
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

pub fn handle_tool_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    // Dynamic prefix handlers for Profiler, Timeline, and Animator
    if let Some(fi) = name.strip_prefix("ProfBar_").and_then(|s| s.parse::<usize>().ok()) {
        if fi < state.tools.prof_frames.len() {
            state.profiler_recording = false;
            state.tools.prof_selected_frame = Some(fi);
            let fno = state.tools.prof_frames[fi].frame_no;
            let ms = state.tools.prof_frames[fi].total_ms;
            state.log("INFO", format!("Profiler frozen at Frame #{fno} ({ms:.2} ms)"));
        }
        return true;
    }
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
        "OpenProjectSettingsBtn" => state.active_modal = ActiveModal::ProjectSettings,
        "OpenBuildSettingsBtn" => state.active_modal = ActiveModal::BuildSettings,
        "OpenUndoHistoryBtn" => state.active_modal = ActiveModal::UndoHistory,
        "CloseModalBtn" | "ModalBackdrop" => state.active_modal = ActiveModal::None,
        "ModalDialog" => {}

        // Profiler Window
        "ProfRecordBtn" => {
            state.profiler_recording = !state.profiler_recording;
            if state.profiler_recording {
                state.tools.prof_selected_frame = None;
            }
        }
        "ProfPrevFrameBtn" => {
            let n = state.tools.prof_frames.len();
            if n > 0 {
                state.profiler_recording = false;
                let cur = state.tools.prof_selected_frame.unwrap_or(n - 1);
                state.tools.prof_selected_frame = Some(cur.saturating_sub(1));
            }
        }
        "ProfNextFrameBtn" => {
            let n = state.tools.prof_frames.len();
            if n > 0 {
                state.profiler_recording = false;
                let cur = state.tools.prof_selected_frame.unwrap_or(n - 1);
                state.tools.prof_selected_frame = Some((cur + 1).min(n - 1));
            }
        }
        "ProfCurrentBtn" => {
            state.tools.prof_selected_frame = None;
            state.profiler_recording = true;
        }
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
        "ProfClearBtn" => {
            state.frame_ms_history.clear();
            state.tools.prof_frames.clear();
            state.tools.prof_selected_frame = None;
        }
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
            state.tools.ibl_intensity = 1.0;
            state.tools.exposure_ev = 0.0;
            state.tools.bloom_enabled = true;
            state.tools.bloom_intensity = 0.18;
            state.tools.bloom_threshold = 1.45;
            state.tools.ssao_enabled = true;
            state.tools.ssao_radius = 0.38;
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
        "ResetGravityBtn" | "MoonGravityBtn" | "ZeroGravityBtn" => {
            let gy = match name { "MoonGravityBtn" => -1.62, "ZeroGravityBtn" => 0.0, _ => -9.81 };
            if let Some(mut phys) = app.world.get_resource_mut::<PhysicsWorld3D>() {
                phys.gravity = me_base::Vec3::new(0.0, gy, 0.0);
            }
        }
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
    if let Some(si) = name.strip_prefix("AnimState_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Animator;
        if let Some(src) = state.tools.anim_pending_src.take()
            && let Some(e) = state.inspected_entity()
            && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
            && let Some(dst) = ctrl.states.get(si).map(|s| s.name.clone())
            && dst != src
        {
            ctrl.transitions.push(AnimatorTransition {
                from_state: src.clone(),
                to_state: dst.clone(),
                duration: 0.20,
                has_exit_time: true,
                exit_time: 0.85,
                condition: None,
            });
            let new_ti = ctrl.transitions.len() - 1;
            state.tools.anim_selected = AnimatorSelection::Transition(new_ti);
            state.log("INFO", format!("Created Animator transition '{src} → {dst}'"));
            return true;
        }
        state.tools.anim_selected = AnimatorSelection::State(si);
        return true;
    }
    if let Some(ti) = name.strip_prefix("AnimTrans_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Animator;
        state.tools.anim_selected = AnimatorSelection::Transition(ti);
        return true;
    }
    if let Some(pi) = name.strip_prefix("AnimParamToggle_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(e) = state.inspected_entity()
            && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
        {
            if let Some(p) = ctrl.parameters.get_mut(pi)
                && let AnimatorParamValue::Bool(b) = &mut p.value
            {
                *b = !*b;
            }
            let _ = ctrl.evaluate_transitions();
        }
        return true;
    }
    if let Some(pi) = name.strip_prefix("AnimParamTrig_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(e) = state.inspected_entity()
            && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
        {
            if let Some(p) = ctrl.parameters.get_mut(pi) {
                p.value = AnimatorParamValue::Trigger(true);
            }
            let _ = ctrl.evaluate_transitions();
        }
        return true;
    }
    if let Some(pi) = name.strip_prefix("AnimParamInc_").or_else(|| name.strip_prefix("AnimParamDec_")).and_then(|s| s.parse::<usize>().ok()) {
        let delta = if name.starts_with("AnimParamInc_") { 1 } else { -1 };
        if let Some(e) = state.inspected_entity()
            && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
            && let Some(p) = ctrl.parameters.get_mut(pi)
            && let AnimatorParamValue::Int(iv) = &mut p.value
        {
            *iv += delta;
        }
        return true;
    }

    match name {
        "AnimTab_Params" => state.tools.anim_sidebar = AnimatorSidebarTab::Parameters,
        "AnimTab_Layers" => state.tools.anim_sidebar = AnimatorSidebarTab::Layers,
        "AnimLiveLinkBtn" => state.tools.anim_live_link = !state.tools.anim_live_link,
        "AnimResetViewBtn" => state.tools.anim_pan = [16.0, 14.0],
        "AnimAddStateBtn" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
            {
                let idx = ctrl.states.len() + 1;
                ctrl.states.push(AnimatorStateNode {
                    name: format!("State_{idx}"),
                    motion: format!("Clips/Motion_{idx}.anim"),
                    motion_2d: None,
                    speed: 1.0,
                    duration: 1.0,
                    looping: true,
                    position: [260.0 + (idx as f32 * 28.0) % 240.0, 220.0],
                    bob_amp: 0.08,
                    spin_deg: 20.0,
                });
                state.tools.anim_selected = AnimatorSelection::State(ctrl.states.len() - 1);
            }
        }
        "AnimAddParam_Float" | "AnimAddParam_Bool" | "AnimAddParam_Trig" => {
            if let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
            {
                let n = ctrl.parameters.len() + 1;
                let (nm, val) = match name {
                    "AnimAddParam_Bool" => (format!("Flag_{n}"), AnimatorParamValue::Bool(false)),
                    "AnimAddParam_Trig" => (format!("Trigger_{n}"), AnimatorParamValue::Trigger(false)),
                    _ => (format!("Param_{n}"), AnimatorParamValue::Float(0.0)),
                };
                ctrl.parameters.push(AnimatorParam { name: nm, value: val });
            }
        }
        "AnimStateLoopToggle" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && let Some(st) = ctrl.states.get_mut(si)
            {
                st.looping = !st.looping;
            }
        }
        "AnimTransExitToggle" => {
            if let AnimatorSelection::Transition(ti) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && let Some(tr) = ctrl.transitions.get_mut(ti)
            {
                tr.has_exit_time = !tr.has_exit_time;
            }
        }
        "AnimBeginTransBtn" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(ctrl) = app.world.get::<AnimatorController>(e)
                && let Some(st) = ctrl.states.get(si)
            {
                state.tools.anim_pending_src = Some(st.name.clone());
            }
        }
        "AnimSetDefaultBtn" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && let Some(nm) = ctrl.states.get(si).map(|s| s.name.clone())
            {
                ctrl.default_state = nm.clone();
                ctrl.current_state = nm;
            }
        }
        "AnimDelStateBtn" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected
                && let Some(e) = state.inspected_entity()
                && let Some(mut ctrl) = app.world.get_mut::<AnimatorController>(e)
                && ctrl.states.len() > 1
                && si < ctrl.states.len()
            {
                let removed = ctrl.states.remove(si).name;
                ctrl.transitions.retain(|t| t.from_state != removed && t.to_state != removed);
                state.tools.anim_selected = AnimatorSelection::State(0);
            }
        }
        "AnimSaveAssetBtn" => save_animator_asset(state, app),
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
        state.active_scene_name
    );
    let _ = std::fs::write(&manifest, body);
    state.active_modal = ActiveModal::None;
    state.log("INFO", format!("Exported {} build -> {}", state.build_target.label(), manifest.display()));
}
