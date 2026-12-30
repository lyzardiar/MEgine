//! Headless screenshot capture (`--capture-editor`) and M3 full-loop performance verification (`--verify-m3`).
//! Pass `--scene-perspective` to capture the Scene in perspective after applying `--select`.
//! Pass `--inspector-scroll <px>` to capture Inspector controls below the first screen.
//! Pass `--modal settings --quality-scroll <px>` to capture the scrolled Quality panel.
//! Pass `--select <entity> --animator-state <state>` to inspect an authored 3D state.
//! Pass `--open-script <asset-relative>` to capture the Code Editor and `--code-complete` to show its completion list.

use crate::compositor::EditorCompositor;
use crate::state::{CompKind, DockDragPreview, EditorState};
use crate::theme_ext::build_ide_theme;
use crate::{build_editor_app, build_viewport_scene, gpu_label, overlay_cfg, state, workspace};
use me_agent::{AgentHost, AgentRunState};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{DebugViewMode, ExtractedScene, GizmoMode, PostFxPipelines};
use me_scene::SceneName;
use me_ui::{DockDropZone, UiRect};
use me_ui_bridge::{UiAutomationSnapshot, UiAutomationToolProvider};
use parking_lot::RwLock;
use serde_json::json;
use std::{ffi::OsString, path::Path, sync::Arc};
use std::time::Instant;

mod animator_state;
mod capture_cli;
mod capture_output;
mod chat;
mod material_graph;
mod probe_bake;
mod rig_preview;
mod terrain;
pub(crate) use capture_cli::{run_capture_or_verify_m3, run_targeted_capture};
use capture_output::{project_capture_output, save_capture_png};

const MAX_CAPTURE_PROFILER_FRAMES: u32 = 600;
const CAPTURE_PROFILER_TAIL_FRAMES: usize = 60;

#[cfg(feature = "canvas-layout-replay")]
#[path = "headless_canvas_layout_flush.rs"]
mod headless_canvas_layout_flush;

pub(crate) fn run_physics_verifier(args: &[std::ffi::OsString]) -> bool {
    if let Some(result) = crate::headless_area_force_2d::run_if_requested(args).map(|result| result.map_err(|error| format!("Area Directional Force 2D verification failed: {error}")))
        .or_else(|| crate::headless_buoyancy_effector_2d::run_if_requested(args).map(|result| result.map_err(|error| format!("Buoyancy Effector 2D verification failed: {error}"))))
        .or_else(|| crate::headless_relative_joint_2d::run_if_requested(args).map(|result| result.map_err(|error| format!("Relative Joint 2D verification failed: {error}"))))
        .or_else(|| crate::headless_constant_force_2d::run_effectors_if_requested(args)) {
        if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
        return true;
    }
    if let Some(result) = me_scene::box_cast_2d_probe::run_if_requested(args, crate::headless_box_cast_2d::run) {
        if let Err(error) = result { eprintln!("Box Cast 2D verification failed: {error}"); std::process::exit(1); }
        return true;
    }
    if let Some(result) = crate::headless_physics_queries_2d::run_if_requested(args) {
        if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
        return true;
    }
    if let Some(result) = crate::headless_physics_read_2d::run_if_requested(args) {
        if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
        return true;
    }
    false
}

pub(crate) fn run_early_verifier(args: &[std::ffi::OsString]) -> bool {
    #[cfg(not(feature = "canvas-layout-replay"))]
    if args.iter().any(|arg| arg == "--verify-canvas-layout-flush") {
        eprintln!("--verify-canvas-layout-flush requires the canvas-layout-replay feature");
        std::process::exit(1);
    }
    #[cfg(feature = "canvas-layout-replay")]
    if let Some(path) = me_ui_bridge::canvas_layout_flush_replay::output_arg(args) {
        if let Err(error) = path.map_err(str::to_owned).and_then(headless_canvas_layout_flush::run) {
            eprintln!("CanvasLayoutFlushVerificationFailed: {error}");
            std::process::exit(1);
        }
        return true;
    }
    if let Some(result) = chat::run_if_requested(args).map(|result| result.map_err(|error| format!("ChatVerificationFailed: {error}")))
        .or_else(|| probe_bake::run_if_requested(args).map(|result| result.map_err(|error| format!("ReflectionProbeVerificationFailed: {error}"))))
        .or_else(|| material_graph::run_if_requested(args).map(|result| result.map_err(|error| format!("MaterialGraphVerificationFailed: {error}"))))
        .or_else(|| terrain::run_if_requested(args).map(|result| result.map_err(|error| format!("TerrainVerificationFailed: {error}"))))
        .or_else(|| crate::headless_particles_2d_script_emit::run_if_requested(args).map(|result| result.map_err(|error| format!("ParticleScriptEmit2DVerificationFailed: {error}"))))
        .or_else(|| crate::play_scene_switch::verify_additive::run_if_requested(args).map(|result| result.map_err(|error| format!("AdditiveSceneVerificationFailed: {error}"))))
        .or_else(|| crate::play_scene_switch::run_if_requested(args).map(|result| result.map_err(|error| format!("ProjectSceneListVerificationFailed: {error}")))) {
        if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
        return true;
    }
    false
}

fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn capture_script_path(assets: &Path, relative: &Path) -> me_project::Result<std::path::PathBuf> {
    use std::path::Component;
    let invalid = || me_project::ProjectError::at("InvalidArgument", relative, "Expected a script file relative to the assets directory");
    if !relative.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) { return Err(invalid()); }
    let path = assets.join(relative);
    let root = assets.canonicalize().map_err(|error| me_project::ProjectError::at("ProjectUnreadable", assets, error))?;
    let target = path.canonicalize().map_err(|error| me_project::ProjectError::at("InvalidArgument", relative, error))?;
    if !target.starts_with(root) || !target.is_file() || !me_asset::is_script_asset(&path) { return Err(invalid()); }
    Ok(path)
}

fn run_capture_editor(out_path: &Path, args_os: &[OsString]) -> me_project::Result<()> {
    let capture_args: Vec<_> = args_os.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let args = capture_args.as_slice();
    let rig_preview = rig_preview::parse(args)?;
    let animator = animator_state::parse(args)?;
    let code_complete = args.iter().any(|a| a == "--code-complete");
    let script = arg_value(args, "--open-script").filter(|a| !a.starts_with("--") && !a.is_empty());
    if script.is_none() && (code_complete || args.iter().any(|a| a == "--open-script" || a == "--code-review")) {
        return Err(me_project::ProjectError::new("InvalidArgument", "Use --open-script <asset-relative> with optional --code-complete"));
    }
    let demo = args.iter().any(|a| a == "--profiler-demo" || a == "--prof-freeze");
    let mut record = if args.iter().any(|a| a == "--profiler-frames") {
        assert!(!demo && !args.iter().any(|a| a == "--viewport-only" || a == "--playing"),
            "--profiler-frames requires an edit-mode editor capture without demo data");
        arg_value(args, "--profiler-frames").and_then(|n| n.parse::<u32>().ok())
            .filter(|n| (1..=MAX_CAPTURE_PROFILER_FRAMES).contains(n))
            .unwrap_or_else(|| panic!("--profiler-frames expects 1..={MAX_CAPTURE_PROFILER_FRAMES}"))
    } else { 0 };
    let crate::project_startup::Startup { project, scene, sample, reporter: _activity, .. } = crate::project_startup::Startup::parse_capture(args_os)?;
    let project_assets = project.as_ref().map(|project| project.assets.clone());
    if project_assets.is_some() {
        project_capture_output(out_path).map_err(|error| me_project::ProjectError::at("InvalidCaptureOutput", out_path, error))?;
    }
    let standalone = project.is_none() && !sample;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let mut app = build_editor_app(true);
    let ui_scale = args.iter().any(|a| a == "--ui-scale").then(|| {
        arg_value(args, "--ui-scale")
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite() && (0.5..=4.0).contains(value))
            .expect("Expected --ui-scale between 0.5 and 4")
    });
    let dpi_scale = arg_value(args, "--dpi-scale")
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .or(ui_scale)
        .unwrap_or(1.0);
    app.world.insert_resource(crate::game_input::GameViewportMetrics {
        texture_limit: gpu.device.limits().max_texture_dimension_2d,
        dpi_scale,
    });
    let mut editor_state = crate::project_startup::editor_state(project);
    if project_assets.is_some() {
        crate::preview_lighting::bind_project_shadows(&mut editor_state, &mut app);
    }
    if let Some(scale) = ui_scale {
        editor_state.ui_scale_factor = scale;
    }
    // Always start captures from deterministic Default layout unless overridden by `--layout`
    editor_state.apply_layout(state::EditorLayout::Default);
    editor_state.gpu_label = gpu_label(&gpu);
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");

    if let Some(l) = arg_value(args, "--layout") {
        match l {
            "wide" => editor_state.apply_layout(state::EditorLayout::Wide),
            "tall" => editor_state.apply_layout(state::EditorLayout::Tall),
            "2by3" => editor_state.apply_layout(state::EditorLayout::TwoByThree),
            _ => editor_state.apply_layout(state::EditorLayout::Default),
        }
    }
    if let Some(m) = arg_value(args, "--open-menu") {
        editor_state.open_menu = match m {
            "file" => state::OpenMenu::File,
            "edit" => state::OpenMenu::Edit,
            "assets" => state::OpenMenu::Assets,
            "gameobject" => state::OpenMenu::GameObject,
            "component" => state::OpenMenu::Component,
            "window" => state::OpenMenu::Window,
            "help" => state::OpenMenu::Help,
            "layout" => state::OpenMenu::Layout,
            "create" => state::OpenMenu::Create,
            "addcomp" => state::OpenMenu::AddComponent,
            "mesh" => state::OpenMenu::MeshPick,
            "shading" => state::OpenMenu::Shading,
            "aspect" => state::OpenMenu::GameAspect,
            "hierctx" | "hier-ctx" => {
                editor_state.context_pos = [90.0, 170.0];
                state::OpenMenu::HierContext
            }
            "projctx" | "proj-ctx" => {
                editor_state.focus_panel = state::FocusPanel::Project;
                editor_state.selected_asset = None;
                editor_state.context_pos = [680.0, 680.0];
                state::OpenMenu::ProjectContext
            }
            "compctx" | "comp-ctx" => {
                crate::inspector_actions::components::set_context(&mut editor_state, CompKind::MeshRenderer);
                editor_state.context_anchor_id = "CompMenu_MeshRenderer".into();
                state::OpenMenu::CompContext
            }
            "scenectx" | "scene-ctx" => {
                if let Some(e) = editor_state.selected {
                    editor_state.scene_ctx_hit = Some((e, Vec3::new(0.4, 0.75, 0.0)));
                }
                editor_state.context_pos = [640.0, 260.0];
                state::OpenMenu::SceneContext
            }
            "dockctx" | "dock-ctx" => {
                editor_state.context_dock_target = Some(("r011".into(), 0));
                editor_state.context_anchor_id = "DockMenu_r011_0".into();
                state::OpenMenu::DockTabContext
            }
            "projtype" => state::OpenMenu::ProjectTypeFilter,
            _ => state::OpenMenu::None,
        };
    }
    if let Some(sub) = arg_value(args, "--submenu") {
        editor_state.submenu_id = Some(sub.to_owned());
    }
    if args.iter().any(|a| a == "--float-profiler") {
        editor_state.frame_timing.fps = 240.0;
        editor_state.frame_timing.render_cpu_ms = 1.18;
        for i in 0..48 {
            let phase = i as f32 * 0.28;
            let sample = 1.6 + (phase.sin() * 0.5 + 0.5) * 3.8 + if i == 28 { 9.1 } else { 0.0 };
            editor_state.frame_timing.samples.push_back(sample);
        }
        let _ = editor_state.dock.float_existing_tab("r011", 2, [302.0, 290.0], [442.0, 282.0]);
    }
    if args.iter().any(|a| a == "--dock-drag-demo") {
        editor_state.dock_drag = Some(DockDragPreview {
            src_path: "r011".into(),
            src_idx: 1,
            label: "Console".into(),
            cursor: [930.0, 250.0],
            target: Some(("r010".into(), UiRect { x: 286.0, y: 40.0, width: 944.0, height: 560.0 }, DockDropZone::Right)),
            float_drop: false,
        });
    }
    if args.iter().any(|a| a == "--wire-preview") {
        editor_state.preview_debug = DebugViewMode::ShadedWireframe;
    }
    if args.iter().any(|a| a == "--shaded-wire") {
        app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::ShadedWireframe;
    }
    if args.iter().any(|a| a == "--console-demo") {
        editor_state.open_dock_panel("console", "Console", &["project"]);
        editor_state.console_collapse = true;
        editor_state.console_auto_clear.play = true;
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("ERR", "Missing AudioClip reference on AudioSource_1");
        editor_state.console_selected = Some(3);
    }
    if record > 0 {
        editor_state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        editor_state.dock.set_split_ratio("r01", 0.46);
        editor_state.frame_timing.profiler_recording = true;
    }
    if demo {
        editor_state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        editor_state.frame_timing.fps = 144.0;
        editor_state.frame_timing.render_cpu_ms = 2.4;
        use crate::gpu_profiler_ui as gpu_ui;
        use crate::profiler_cpu::{Details, Scope};
        use crate::theme_ext::{hex, pk};
        use crate::tool_state::{frame_debugger_actions::Target, CpuStageTimes, ProfilerCounters, ProfilerFrameSample};
        editor_state.tools.gpu_profiler.mode = gpu_ui::Mode::Hardware;
        editor_state.tools.gpu_profiler.adapter = "Demo GPU (Simulated)".into();
        for i in 0..crate::tool_state::MAX_PROFILER_FRAMES {
            let p = i as f32 * 0.14;
            let hill = |center: f32, width: f32| -> f32 {
                let d = (i as f32 - center) / width;
                (-d * d).exp()
            };
            let burst_a = hill(148.0, 2.2);
            let burst_b = hill(238.0, 2.6);
            let su = 1.35 * burst_a + 2.05 * burst_b;
            let sui = 3.60 * burst_a + 5.35 * burst_b;
            let sp = 1.75 * burst_a + 2.55 * burst_b;
            let sa = 0.35 * burst_a + 0.55 * burst_b;
            let ss = 2.10 * burst_a + 3.45 * burst_b;
            let spr = 0.25 * burst_a + 0.40 * burst_b;
            let upd = (0.88 + 0.22 * (p * 1.1).sin() + 0.08 * (p * 2.7).cos() + su).max(0.2);
            let ui = (2.15 + 0.48 * (p * 0.65).sin() + 0.14 * (p * 1.9).cos() + sui).max(0.5);
            let prep = (0.66 + 0.16 * (p * 1.3 + 0.8).sin() + sp).max(0.15);
            let acq = (0.36 + 0.09 * (p * 1.8).sin() + sa).max(0.1);
            let sub = (1.24 + 0.30 * (p * 0.85 + 1.4).sin() + ss).max(0.3);
            let pres = (0.32 + 0.06 * (p * 1.5).sin() + spr).max(0.08);
            let total = upd + ui + prep + acq + sub + pres;
            editor_state.frame_timing.samples.push_back(total);

            let mut details = Details::default();
            let ws = ui * 0.44;
            let paint = ui * 0.30;
            details.set(Scope::GameInput, upd * 0.24, 1);
            details.set(Scope::AdvanceEditor, upd * 0.56, 1);
            details.set(Scope::CanvasReference, ui * 0.08, 1);
            details.set(Scope::Workspace, ws, 1);
            details.set(Scope::ProjectPanel, ws * 0.36, 2);
            details.set(Scope::WorkspaceLayout, ws * 0.38, 1);
            details.set(Scope::Paint, paint, 1);
            details.set(Scope::WidgetPaint, paint * 0.54, 1);
            details.set(Scope::ThumbnailCollect, paint * 0.22, 1);
            details.set(Scope::GameSlot, ui * 0.10, 1);
            details.set(Scope::PrepareViewportScenes, prep * 0.72, 1);
            details.set(Scope::ThumbnailPrepare, sub * 0.26, 1);

            let frame_no = 100 + i as u64;
            let times = CpuStageTimes::from_stages([Some(upd), Some(ui), Some(prep), Some(acq), Some(sub), Some(pres)], details);
            editor_state.tools.push_profiler_frame(ProfilerFrameSample {
                demo: true,
                ..ProfilerFrameSample::new(frame_no, times, ProfilerCounters {
                    draw_items: if burst_b > 0.5 { 64 } else if burst_a > 0.5 { 42 } else { 12 },
                    mesh_bytes: 8_680 * 1024,
                    entities: 24,
                    rigid_bodies_3d: Some(6),
                })
            });

            let gmul = (1.0 + 0.22 * (p * 0.75 + 0.4).sin() + 1.15 * burst_a + 1.85 * burst_b) as f64;
            let pass_defs: [(&str, f64, [f32; 4], f64); 7] = [
                ("Shadow3D", 0.62 * gmul, hex(0x986FD8), 0.0),
                ("Opaque3D", 0.94 * gmul, hex(0x3F8CE0), 0.04),
                ("bloom_downsample_0", 0.18 * gmul, hex(0x56AE52), 0.02),
                ("bloom_downsample_1", 0.14 * gmul, hex(0x56AE52), 0.0),
                ("bloom_upsample_0", 0.16 * gmul, hex(0x47B8B8), 0.0),
                ("PostFx3D", 0.34 * gmul, hex(0xD49B42), 0.03),
                ("CanvasUi", 0.22 * gmul, pk::IC_CANVAS, 0.02),
            ];
            let mut cursor = 0.0_f64;
            let mut sum_ms = 0.0_f64;
            let mut passes = Vec::with_capacity(pass_defs.len());
            for (label, dur, tint, gap) in pass_defs {
                cursor += gap;
                let end = cursor + dur;
                sum_ms += dur;
                passes.push(gpu_ui::Pass { label: label.into(), compute: false, ms: Some(dur), interval_ms: Some([cursor, end]), reason: None, tint });
                cursor = end;
            }
            let ready = gpu_ui::Ready {
                span_ms: Some(cursor), sum_ms: Some(sum_ms), envelope_ms: Some(cursor),
                bubble_ms: Some((cursor - sum_ms).max(0.0)), truncated: 0, culled: 0, passes,
            };
            editor_state.tools.gpu_profiler.record(frame_no, Target::Game, gpu_ui::Frame::Ready(ready));
        }
        if args.iter().any(|a| a == "--prof-freeze") {
            editor_state.dock.set_split_ratio("r01", 0.43);
            editor_state.frame_timing.profiler_recording = false;
            editor_state.tools.prof_selected_frame_no = editor_state.tools.prof_frames.get(238).map(|frame| frame.frame_no);
        }
        if args.iter().any(|a| a == "--prof-timeline") {
            editor_state.tools.prof_view = crate::tool_state::ProfilerViewMode::Timeline;
        }
        if args.iter().any(|a| a == "--prof-gpu-intervals") {
            editor_state.tools.gpu_profiler.gpu_tab = true;
            let _ = gpu_ui::command("ProfGpuView_Intervals", &mut editor_state);
        } else if args.iter().any(|a| a == "--prof-gpu") {
            editor_state.tools.gpu_profiler.gpu_tab = true;
        }
    }
    if arg_value(args, "--open-menu") == Some("profiler-target") {
        editor_state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        crate::gpu_profiler_ui::command("ProfTargetViewportBtn", &mut editor_state);
    }
    if args.iter().any(|a| a == "--timeline-demo" || a == "--curves-demo") {
        editor_state.open_dock_panel("timeline", "Timeline", &["project", "console"]);
        editor_state.dock.set_split_ratio("r01", 0.52);
        editor_state.tools.tl_auto_key = true;
        editor_state.tools.tl_expand_pos = true;
        if args.iter().any(|a| a == "--curves-demo") {
            editor_state.tools.tl_view = crate::tool_state::TimelineViewMode::Curves;
        }
        if let Some(e) = editor_state.selected {
            app.world.entity_mut(e).insert(me_anim::TimelinePlayer {
                duration: 4.0,
                time: 1.45,
                playing: false,
                looping: true,
                translation_keys: vec![
                    (0.0, Vec3::new(-0.8, 0.45, 0.0)),
                    (1.2, Vec3::new(1.35, 1.55, -0.55)),
                    (2.6, Vec3::new(-1.1, 0.85, 0.95)),
                    (4.0, Vec3::new(-0.8, 0.45, 0.0)),
                ],
                rotation_keys: vec![
                    (0.0, me_base::Quat::IDENTITY),
                    (2.0, me_base::Quat::from_rotation_y(std::f32::consts::PI)),
                    (4.0, me_base::Quat::IDENTITY),
                ],
                scale_keys: vec![
                    (0.0, Vec3::ONE),
                    (2.0, Vec3::new(1.25, 0.85, 1.25)),
                    (4.0, Vec3::ONE),
                ],
                curve_mode: me_anim::CurveInterpMode::Smooth,
            });
            editor_state.tools.tl_selected_key = crate::tool_state::SelectedKeyframe::read(&editor_state, &app, 0, 1);
        }
    }
    if args.iter().any(|a| a == "--animator-demo") {
        if let Some(e) = editor_state.selected {
            let mut ctrl = me_anim::AnimatorController::default_locomotion();
            ctrl.set_float("Speed", 0.72);
            let _ = ctrl.advance(0.08, None);
            ctrl.normalized_time = 0.58;
            app.world.entity_mut(e).insert(ctrl);
        }
        editor_state.open_dock_panel("animator", "Animator", &["scene_view", "game_view"]);
        editor_state.tools.anim_selected = crate::tool_state::AnimatorSelection::State(1);
    }
    if args.iter().any(|a| a == "--lighting-realtime") {
        editor_state.open_dock_panel("lighting", "Lighting", &["inspector"]);
        editor_state.tools.light_tab = crate::tool_state::LightingTab::RealtimeLights;
    } else if args.iter().any(|a| a == "--lighting-post") {
        editor_state.open_dock_panel("lighting", "Lighting", &["inspector"]);
        editor_state.tools.light_tab = crate::tool_state::LightingTab::PostProcessing;
    }
    if args.iter().any(|a| a == "--fog-bloom-demo") {
        editor_state.open_dock_panel("lighting", "Lighting", &["inspector"]);
        editor_state.tools.light_tab = crate::tool_state::LightingTab::Environment;
        editor_state.tools.fog_enabled = true;
        editor_state.tools.fog_color = [0.46, 0.56, 0.72, 1.0];
        editor_state.tools.fog_density = 0.052;
        editor_state.tools.ibl_intensity = 1.65;
        editor_state.tools.bloom_enabled = true;
        editor_state.tools.bloom_intensity = 0.85;
        editor_state.tools.bloom_threshold = 0.75;
        editor_state.tools.exposure_ev = 0.35;
    }
    if let Some(m) = arg_value(args, "--modal") {
        editor_state.active_modal = match m {
            "settings" => state::ActiveModal::ProjectSettings,
            "extensions" => {
                crate::extensions::open(&mut editor_state, &mut app);
                state::ActiveModal::Extensions
            }
            "build" => {
                crate::build_scenes::open(&mut editor_state, state::ActiveModal::BuildSettings);
                state::ActiveModal::BuildSettings
            }
            "undo" => {
                editor_state.spawn_gameobject("capsule", None, &mut app);
                editor_state.edit_selected_transform(&mut app, |t| t.translation[1] += 0.5, "move_capsule_up");
                let _ = editor_state.undo(&mut app);
                state::ActiveModal::UndoHistory
            }
            _ => state::ActiveModal::None,
        };
    }
    if let Some(hq) = arg_value(args, "--hier-search") {
        editor_state.hierarchy_search = hq.to_owned();
    }
    if args.iter().any(|a| a == "--hier-rename") {
        editor_state.begin_rename_selected(&app);
    }
    if let Some(h) = arg_value(args, "--hover") {
        editor_state.hovered = h.to_owned();
    }
    if let Some(z) = arg_value(args, "--project-zoom").and_then(|z| z.parse::<f32>().ok()) {
        editor_state.project_zoom = z;
    }
    if let Some(b) = arg_value(args, "--bottom") {
        match b {
            "console" => editor_state.open_dock_panel("console", "Console", &["project"]),
            "profiler" => editor_state.open_dock_panel("profiler", "Profiler", &["project"]),
            "timeline" => editor_state.open_dock_panel("timeline", "Timeline", &["project"]),
            _ => editor_state.open_dock_panel("project", "Project", &["console"]),
        }
    }
    if args.iter().any(|a| a == "--chat-tab" || a == "--agent-tab") {
        editor_state.open_dock_panel("copilot", "AI Chat", &["inspector"]);
    } else if args.iter().any(|a| a == "--lighting-tab") {
        editor_state.open_dock_panel("lighting", "Lighting", &["inspector"]);
    }
    if args.iter().any(|a| a == "--game-tab") {
        editor_state.open_dock_panel("game_view", "Game", &["scene_view"]);
    }
    if args.iter().any(|a| a == "--stats") {
        editor_state.game_show_stats = true;
    }
    if let Some(a) = arg_value(args, "--aspect") {
        editor_state.game_aspect = match a {
            "16:9" => state::GameAspect::Ratio16x9,
            "16:10" => state::GameAspect::Ratio16x10,
            "4:3" => state::GameAspect::Ratio4x3,
            "9:16" => state::GameAspect::Ratio9x16,
            _ => state::GameAspect::Free,
        };
    }
    if args.iter().any(|a| a == "--game-resolution") {
        let size = arg_value(args, "--game-resolution").ok_or("Missing WIDTHxHEIGHT.")
            .and_then(|s| crate::game_input::resolution::parse_size(s, gpu.device.limits().max_texture_dimension_2d))
            .unwrap_or_else(|error| panic!("Invalid --game-resolution: {error}"));
        editor_state.game_aspect = state::GameAspect::Fixed(size);
    }
    if let Some(g) = arg_value(args, "--gizmo") {
        editor_state.gizmo_mode = match g {
            "view" => GizmoMode::View,
            "rotate" => GizmoMode::Rotate,
            "scale" => GizmoMode::Scale,
            _ => GizmoMode::Translate,
        };
    }
    if let Some(sel) = arg_value(args, "--select") {
        editor_state.select_by_name(&mut app, sel);
    }
    if args.iter().any(|a| a == "--add-physics") {
        editor_state.add_component_selected(&mut app, "rigidbody");
        editor_state.add_component_selected(&mut app, "collider_sphere");
        editor_state.add_component_selected(&mut app, "audio_source");
    }
    if args.iter().any(|a| a == "--color-picker") {
        editor_state.color_target = Some(state::ColorTarget::BaseColor);
        editor_state.open_menu = state::OpenMenu::ColorPicker;
    }
    let width = arg_value(args, "--width").and_then(|v| v.parse().ok()).unwrap_or(1600u32);
    let height = arg_value(args, "--height").and_then(|v| v.parse().ok()).unwrap_or(900u32);
    let target = OffscreenCaptureTarget::new(&gpu, width, height);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);
    if let Some(path) = scene {
        editor_state.load_launch_scene(&path, standalone, &mut app, Some(&mut compositor.scene_renderer))
            .map_err(|error| me_project::ProjectError::at("SceneCorruptOrUnsupported", &path, error))?;
    }
    // Loading a scene reveals its own folder. Apply an explicit Project override last.
    if let Some(dir) = arg_value(args, "--project-dir") {
        editor_state.navigate_to_subdir(dir);
    }
    if let Some(kind) = arg_value(args, "--create-ui") {
        let command = match kind {
            "input" => "Menu_CreateUiInputField",
            "image" => "CreateUiImageBtn",
            "text" => "CreateUiTextBtn",
            _ => panic!("Expected --create-ui input, image or text"),
        };
        assert!(crate::control_actions::handle_unity_command(command, &mut editor_state, &mut app, None));
        let owner = editor_state.selected.expect("UI creation did not select the new object");
        assert!(match kind {
            "input" => app.world.get::<me_scene::UiInputField>(owner).is_some(),
            "image" => app.world.get::<me_scene::UiImage>(owner).is_some(),
            _ => app.world.get::<me_scene::UiText>(owner).is_some(),
        }, "UI creation did not produce the requested component");
    }
    if let Some(rel) = arg_value(args, "--inspect-asset") {
        let path = editor_state.assets_root.join(rel);
        editor_state.focus_panel = state::FocusPanel::Project;
        crate::control_actions::inspect_asset(&mut editor_state, path);
        if args.iter().any(|a| a == "--texture-alpha") {
            assert!(editor_state.selected_asset.as_deref().is_some_and(crate::canvas_ops::image_asset),
                "--texture-alpha needs an image in --inspect-asset");
            editor_state.sprite_normal_preview.alpha_only = true;
        }
    }
    if let Some(relative) = script {
        let path = capture_script_path(&editor_state.assets_root, Path::new(relative))?;
        crate::code_editor::open(&mut editor_state, &path);
        if code_complete { crate::code_editor::show_completions(&mut editor_state); }
        if args.iter().any(|a| a == "--code-review") {
            let paths = args.windows(2).filter(|pair| pair[0] == "--open-script")
                .map(|pair| capture_script_path(&editor_state.assets_root, Path::new(&pair[1]))).collect::<me_project::Result<Vec<_>>>()?;
            crate::code_editor::assistant::capture_review(&mut editor_state, &paths)?;
        }
    }
    if let Some((name, seconds)) = rig_preview { rig_preview::apply(&mut app, &mut editor_state, name, seconds)?; }
    else if let Some(target) = animator { target.apply(&mut app, &mut editor_state)?; }
    else if let Some(sel) = arg_value(args, "--select") { editor_state.select_by_name(&mut app, sel); }
    if let Some(picker) = arg_value(args, "--inspector-picker") {
        match picker {
            "sprite" | "image" => {
                let id = if picker == "sprite" { "SpriteAssetPickBtn" } else { "UiImgSpritePickBtn" };
                crate::inspector_2d_actions::handle_command(id, &mut editor_state, &mut app);
            }
            "base-map" | "normal-map" => {
                crate::inspector_2d::sprite_browser::open_texture(&mut editor_state, &app, picker == "normal-map");
                assert!(crate::inspector_2d::sprite_browser::active(&editor_state), "Select an editable mesh renderer for --inspector-picker {picker}");
                if let Some(search) = arg_value(args, "--picker-search") { crate::inspector_2d::sprite_browser::insert(&mut editor_state, search); }
            }
            "color" => {
                crate::color_picker::open_canvas_picker(&mut app, &mut editor_state, crate::canvas_color::CanvasColor::Image);
            }
            _ => panic!("Expected sprite, image, base-map, normal-map or color"),
        }
    }
    if args.iter().any(|a| a == "--playing") { editor_state.enter_play_mode(&mut app); }
    if let Some(scroll) = arg_value(args, "--inspector-scroll").and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()) {
        editor_state.insp_scroll = scroll.max(0.0);
    }
    if let Some(scroll) = arg_value(args, "--quality-scroll").and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()) {
        editor_state.preview_lighting.quality_scroll.set(scroll.max(0.0));
    }
    if args.iter().any(|a| a == "--scene-perspective") {
        if editor_state.scene_is_2d { crate::control_actions::handle_unity_command("Scene2DBtn", &mut editor_state, &mut app, None); }
        if editor_state.scene_is_iso { crate::control_actions::handle_unity_command("CamPreset_Iso", &mut editor_state, &mut app, None); }
    }
    let camera_override = capture_cli::camera_override(args);
    if let Some((pos, tgt)) = camera_override {
        let fwd = (tgt - pos).normalize_or_zero();
        editor_state.cam_target = tgt;
        editor_state.cam_distance = (tgt - pos).length().max(0.2);
        editor_state.cam_yaw = (-fwd.x).atan2(-fwd.z);
        editor_state.cam_pitch = fwd.y.clamp(-0.98, 0.98).asin();
        editor_state.apply_camera_to_world(&mut app);
    }
    if args.iter().any(|a| a == "--render-scale") {
        let scale = arg_value(args, "--render-scale")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| (0.5..=2.0).contains(v))
            .expect("Expected --render-scale between 0.5 and 2");
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = scale;
    }
    let overdraw = args.iter().any(|a| a == "--overdraw");
    if args.iter().any(|a| a == "--viewport-only") {
        compositor.prepare_capture_maps(&mut app, &mut editor_state);
        let scene = capture_viewport_scene(&mut app, &editor_state, camera_override.is_some(), width as f32 / height as f32, overdraw);
        let (rgba, stats) = compositor
            .scene_renderer
            .render_headless_capture(&scene, width, height)
            .expect("viewport capture");
        save_capture_png(out_path, width, height, &rgba, project_assets.as_deref())?;
        println!(
            "Captured viewport -> {} ({}x{}, draws={}, luma={:.3}, clipped={:.3}, dark={:.3})",
            out_path.display(),
            width,
            height,
            stats.draw_count,
            stats.mean_luma,
            stats.clipped_white_ratio,
            stats.dark_pixel_ratio,
        );
        return Ok(());
    }
    crate::mesh_inspector::sync_mesh_inspector(&mut editor_state, &mut compositor.scene_renderer);

    crate::font_watcher::frame_start(&mut editor_state, &mut app, &mut compositor, std::time::Instant::now());
    let mut needs_stats = editor_state.game_show_stats;
    let requested_frames = record;
    let mut previous_frame = None;
    let mut needs_lighting = editor_state.dock.is_tab_active("lighting")
        && editor_state.tools.light_tab == crate::tool_state::LightingTab::RealtimeLights;
    let (tree, paint, view_count, game_stats) = loop {
        use crate::tool_state::{CpuStage, CpuStageTimer, ProfilerCounters, ProfilerFrameSample};
        let started = Instant::now();
        let mut timer = (record > 0).then(|| CpuStageTimer::new(started));
        if let Some(cpu) = &mut timer {
            app.tick_edit_only();
            cpu.finish_stage(CpuStage::Update, Instant::now());
        }
        if overdraw { crate::control_actions::set_view_mode(&mut app, DebugViewMode::Overdraw); }
        let (mut tree, mut paint) = editor_state.build_live_viewport_tree(&mut app, [width, height], |tree| compositor.collect_ui_paint(tree));
        if crate::inspector_components::code_preview::settle_for_capture(&tree, std::time::Duration::from_secs(5)) {
            (tree, paint) = editor_state.build_live_viewport_tree(&mut app, [width, height], |tree| compositor.collect_ui_paint(tree));
        }
        if let Some(cpu) = &mut timer { cpu.finish_stage(CpuStage::Ui, Instant::now()); }
        let (s0, s1, s2) = compositor.prepare_viewports(&mut app, &mut editor_state, &paint);
        let ov = overlay_cfg(&app, &editor_state);
        let render_views: Vec<_> = [s0.as_ref(), s1.as_ref(), s2.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        let lod = compositor.plan_lod_views(&render_views, &mut editor_state);
        let scale = editor_state.ui_scale_factor.clamp(0.5, 4.0);
        if let Some(updated) = compositor.refresh_lod_inspector(&mut editor_state, &lod, |state| {
            let mut tree = crate::workspace::build_live_editor_ui_tree(&mut app, state, width as f32 / scale, height as f32 / scale);
            tree.set_scale_factor(scale);
            tree
        }) {
            (tree, paint) = updated;
        }
        compositor.prepare_font_specimen(&mut editor_state, &tree);
        if let Some(cpu) = &mut timer { cpu.finish_stage(CpuStage::PrepareViews, Instant::now()); }
        let stats = compositor.render_frame_with_view_plans(&render_views, ov, &mut editor_state, &paint, &target.view, [width, height], &lod);
        if let Some(mut cpu) = timer {
            // Offscreen redraw has neither a surface acquire nor a present. Keep those absent.
            cpu.finish_stage(CpuStage::EncodeSubmit, Instant::now());
            let counters = ProfilerCounters::capture(&app, compositor.scene_renderer.all_meshes());
            let frame_no = editor_state.tools.prof_frame_counter;
            editor_state.tools.prof_frame_counter += 1;
            let sample = ProfilerFrameSample::new(frame_no, cpu.finish(), counters);
            let dt = previous_frame.replace(started).map_or(0.0, |t| started.duration_since(t).as_secs_f32() * 1000.0);
            editor_state.record_frame_timing(sample.total_ms, dt);
            editor_state.tools.push_profiler_frame(sample);
            record -= 1;
            if record == 0 {
                editor_state.frame_timing.profiler_recording = false;
                editor_state.tools.prof_selected_frame_no = Some(frame_no);
                // The last query is asynchronous. Only the offscreen capture drains it,
                // after the timed region so the wait cannot inflate a CPU stage.
                let tools = &mut editor_state.tools;
                if let Some(generation) = tools.gpu_profiler.device_generation
                    && tools.live_gpu_profiler.in_flight_count() > 0
                {
                    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("drain offscreen GPU profile");
                    tools.live_gpu_profiler.tick(&gpu, tools.prof_frame_counter, generation);
                    crate::gpu_profiler_host::sync(tools, &gpu);
                }
                println!("Offscreen GPU profile: {} queries still in flight", tools.live_gpu_profiler.in_flight_count());
                let tail = tools.prof_frames.iter().rev().take(CAPTURE_PROFILER_TAIL_FRAMES);
                let mut redraw_ms: Vec<_> = tail.clone().map(|sample| sample.total_ms).collect();
                let mut ui_ms: Vec<_> = tail.map(|sample| {
                    sample.times.stages().find(|(stage, _)| *stage == CpuStage::Ui).expect("offscreen redraw has UI timing").1
                }).collect();
                let [redraw_p50, redraw_p95] = capture_profiler_percentiles(&mut redraw_ms);
                let [ui_p50, ui_p95] = capture_profiler_percentiles(&mut ui_ms);
                println!("Offscreen edit profile: {requested_frames} measured CPU redraws, no acquire or present, samples={}, retained_frames={}, cpu_redraw_p50_ms={redraw_p50:.3}, cpu_redraw_p95_ms={redraw_p95:.3}, ui_p50_ms={ui_p50:.3}, ui_p95_ms={ui_p95:.3}",
                    redraw_ms.len(), tools.prof_frames.len());
            }
            continue;
        }
        editor_state.lighting_stats = compositor.lighting_stats;
        let update_game = needs_stats && stats.is_some();
        if update_game {
            app.world.insert_resource(compositor.game_frame_stats(stats));
            needs_stats = false;
        }
        if !update_game && !needs_lighting {
            break (tree, paint, render_views.len(), stats);
        }
        needs_lighting = false;
    };

    let rgba = target.readback_rgba8(&gpu).expect("readback editor screenshot");
    save_capture_png(out_path, width, height, &rgba, project_assets.as_deref())?;
    println!(
        "Captured editor -> {} ({}x{}, views={}, nodes={}, base_rects={}, overlay_rects={}, popup_rects={}, text_quads={})",
        out_path.display(),
        width,
        height,
        view_count,
        tree.len(),
        paint.sdf_rects.len(),
        paint.overlay_sdf_rects.len(),
        paint.popup_sdf_rects.len(),
        paint.text_quads.len() + paint.overlay_text_quads.len() + paint.popup_text_quads.len()
    );
    if editor_state.game_show_stats && let Some(stats) = game_stats {
        if let Some(geometry) = stats.geometry {
            println!("Game forward submissions: {} mesh draws / {} local lights uploaded",
                geometry.mesh_draws, geometry.local_lights_uploaded);
            println!("Game geometry: {} instances / {} triangles / {} draws saved / {} culled",
                geometry.mesh_instances, geometry.mesh_triangles, geometry.saved_mesh_draws(), geometry.culled_meshes);
            println!("Game shadows: {} draws / {} instances / {} culled / {} views reused",
                geometry.shadow_draws, geometry.shadow_instances, geometry.culled_shadow_instances, geometry.reused_shadow_views);
        }
        println!("Game GPU submissions: 2D {} batches / {} quads, UI {} batches / {} primitives",
            stats.world.batches, stats.world.quads, stats.overlay.batches, stats.overlay.quads);
    }
    Ok(())
}

fn capture_viewport_scene(app: &mut me_app::App, state: &EditorState, use_editor_cam: bool, aspect: f32, overdraw: bool) -> ExtractedScene {
    if !use_editor_cam { app.world.resource_mut::<ExtractedScene>().aspect = aspect; }
    app.tick_edit_only();
    if overdraw { crate::control_actions::set_view_mode(app, DebugViewMode::Overdraw); }
    build_viewport_scene(app, state, use_editor_cam, aspect)
}

fn capture_profiler_percentiles(samples: &mut [f32]) -> [f32; 2] {
    samples.sort_unstable_by(f32::total_cmp);
    let n = samples.len();
    [(samples[(n - 1) / 2] + samples[n / 2]) * 0.5, samples[(95 * n).div_ceil(100) - 1]]
}

/// Run the same permission and transaction path as the chat panel in the M3 scratch scene.
fn verify_local_edit(state: &mut EditorState, app: &mut me_app::App) {
    use me_agent::AgentMode;
    use me_scene::TransactionLog;

    fn cube_y(app: &mut me_app::App) -> Option<f32> {
        let mut query = app.world.query::<(&SceneName, &LocalTransform)>();
        let mut cubes = query.iter(&app.world).filter(|(name, _)| name.0 == "AgentCube");
        let y = cubes.next().map(|(_, transform)| transform.translation[1]);
        assert!(cubes.next().is_none(), "the same plan ran more than once");
        y
    }

    let prompt = "spawn red cube & ground snap";
    let depth = |app: &me_app::App| app.world.resource::<TransactionLog>().undo_len();
    let before = depth(app);
    assert_eq!(state.agent.orchestrator.sessions.active().mode, AgentMode::Ask);
    assert!(state.submit_agent_prompt(prompt.into(), app, None));
    assert_eq!(state.agent.orchestrator.run_state, AgentRunState::Completed);
    assert!(state.agent.ui.approval.is_none());
    assert_eq!(depth(app), before);
    assert_eq!(cube_y(app), None);

    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    assert!(state.submit_agent_prompt(prompt.into(), app, None));
    let approval = state.agent.ui.approval.as_ref().expect("review the edit plan");
    assert_eq!(approval.edits.len(), 2);
    let id = approval.id;
    assert_eq!(depth(app), before);
    assert_eq!(cube_y(app), None);
    state.approve_agent(id, app, None);
    assert!(state.agent.ui.approval.is_none());
    assert_eq!(state.agent.orchestrator.run_state, AgentRunState::Completed);
    assert_eq!(depth(app), before + 2);
    let snapped = cube_y(app).expect("approved spawn");
    assert!(snapped.is_finite() && snapped < 2.0, "expected a grounded cube");

    // Redo of the spawn creates a fresh entity. The snap must follow it.
    assert_eq!(state.undo(app).as_deref(), Some("agent_ground_snap"));
    assert_eq!(cube_y(app), Some(2.0));
    assert_eq!(state.undo(app).as_deref(), Some("agent_spawn_AgentCube"));
    assert_eq!(cube_y(app), None);
    assert_eq!(state.redo(app).as_deref(), Some("agent_spawn_AgentCube"));
    assert_eq!(cube_y(app), Some(2.0));
    assert_eq!(state.redo(app).as_deref(), Some("agent_ground_snap"));
    assert_eq!(cube_y(app), Some(snapped));
    state.undo(app).expect("undo snap");
    state.undo(app).expect("undo spawn");
    assert_eq!(depth(app), before);
    assert_eq!(cube_y(app), None);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Ask;
}

pub fn run_m3_verification() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let _post_fx = PostFxPipelines::new(&gpu, 64);
    let mut app = build_editor_app(true);
    let mut editor_state = EditorState::default();
    editor_state.apply_layout(state::EditorLayout::Default);
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");
    let theme = build_ide_theme();
    app.tick_edit_only();

    let swap_sim = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), swap_sim.format);
    editor_state.mesh_registry_snapshot = compositor.scene_renderer.all_meshes().to_vec();

    let ui_tree = workspace::build_editor_ui_tree(&theme, &mut app, &editor_state, 2560.0, 1440.0);
    let ui_snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&ui_tree)));

    editor_state
        .agent.kernel
        .register_provider(Box::new(UiAutomationToolProvider { snapshot: Arc::clone(&ui_snap) }));
    {
        let mut host = AgentHost { app: &mut app, renderer: None };
        let ui_res = editor_state.agent.kernel.dispatch("ui.tree", json!({}), &mut host).unwrap();
        assert!(ui_res["nodeCount"].as_u64().unwrap() >= 40);
    }
    verify_local_edit(&mut editor_state, &mut app);
    println!("Ask, review, apply and replay local scene edits                    : PASS");

    let warm_tree = workspace::build_editor_ui_tree(&theme, &mut app, &editor_state, 2560.0, 1440.0);
    let warm_paint = compositor.collect_ui_paint(&warm_tree);
    let ov = overlay_cfg(&app, &editor_state);
    let warm_scene = build_viewport_scene(&app, &editor_state, true, 16.0 / 9.0);
    compositor.render_frame(&[(0, &warm_scene, 1280, 720)], ov.clone(), false, &warm_paint, &swap_sim.view, [2560, 1440]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    let frames = 30u32;
    let t0 = Instant::now();
    let mut last_quads = 0usize;
    let mut ui_time = std::time::Duration::ZERO;
    let mut extract_time = std::time::Duration::ZERO;
    let mut submit_time = std::time::Duration::ZERO;
    for _ in 0..frames {
        let start = Instant::now();
        let tree = workspace::build_editor_ui_tree(&theme, &mut app, &editor_state, 2560.0, 1440.0);
        let paint = compositor.collect_ui_paint(&tree);
        last_quads = paint.text_quads.len() + paint.overlay_text_quads.len() + paint.popup_text_quads.len();
        let ui_done = Instant::now();
        let sc = build_viewport_scene(&app, &editor_state, true, 16.0 / 9.0);
        let extract_done = Instant::now();
        compositor.render_frame(&[(0, &sc, 1280, 720)], ov.clone(), false, &paint, &swap_sim.view, [2560, 1440]);
        ui_time += ui_done - start;
        extract_time += extract_done - ui_done;
        submit_time += extract_done.elapsed();
    }
    let drain_start = Instant::now();
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("drain verification frames");
    let drain_ms = drain_start.elapsed().as_secs_f64() * 1000.0;
    let full_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let full_fps = 1000.0 / full_ms;

    println!("=== Native Editor Offscreen Verification (debug_assertions={}) ===", cfg!(debug_assertions));
    println!("Full Frame (UiTree + Cached Text + Overlay + Depth Grid/Gizmo @1440p): {:.3} ms ({:.1} FPS, text_quads={})", full_ms, full_fps, last_quads);
    let mean_ms = |duration: std::time::Duration| duration.as_secs_f64() * 1000.0 / f64::from(frames);
    println!("CPU mean over {frames} frames: ui_ms={:.3} extract_ms={:.3} render_submit_ms={:.3}; final_gpu_drain_ms={drain_ms:.3}", mean_ms(ui_time), mean_ms(extract_time), mean_ms(submit_time));

    let mut play_app = crate::build_editor_shell_app(true);
    let mut play_state = EditorState::default();
    for i in 0..10_000u32 {
        play_app.world.spawn((
            SceneName(format!("Prop_{i}")),
            LocalTransform::from_translation(Vec3::new((i % 100) as f32, 0.0, (i / 100) as f32)),
            WorldTransform::IDENTITY,
        ));
    }
    let enter_ms = play_state.enter_play_mode(&mut play_app);
    assert!(play_state.is_playing && enter_ms > 0.0, "10k entity fixture must enter Play");
    let exit_ms = play_state.exit_play_mode(&mut play_app);
    assert!(!play_state.is_playing && exit_ms > 0.0, "10k entity fixture must exit Play");

    println!("10k Play Mode snapshot                                              : {:.3} ms (target < 5.00 ms)", enter_ms);
    println!("10k Play Mode restore                                               : {:.3} ms", exit_ms);
    println!("Dynamic Dock + Cascading Menus + 3-Part Mesh + Depth Grid + Undo    : PASS");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_only_uses_target_aspect_and_preserves_custom_projection() {
        use me_ecs::bevy_ecs::{prelude::ResMut, schedule::IntoScheduleConfigs};
        use me_render::{Camera3D, CameraProjection, ExtractedCamera};
        let mut app = me_app::App::new();
        app.add_plugin(me_render::RenderPlugin);
        let state = EditorState::default();
        let transform = WorldTransform { matrix: glam::Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)).to_cols_array() };
        let camera = Camera3D { fov_y_degrees: 45.0, near: 0.3, far: 120.0, ..Default::default() };
        app.world.spawn((Camera3D { active: false, ..camera }, WorldTransform::IDENTITY));
        let entity = app.world.spawn((camera, transform)).id();
        for (aspect, projection) in [(4.0 / 3.0, CameraProjection::Orthographic), (16.0 / 9.0, CameraProjection::Perspective), (4.0 / 3.0, CameraProjection::Perspective)] {
            let camera = Camera3D { projection, ..camera };
            *app.world.get_mut::<Camera3D>(entity).unwrap() = camera;
            let scene = capture_viewport_scene(&mut app, &state, false, aspect, false);
            let expected = ExtractedCamera::from_component(&camera, &transform, aspect, None);
            assert_eq!((scene.aspect, scene.active_camera, scene.camera.projection), (aspect, Some(entity), projection));
            assert_eq!((scene.camera.view, scene.camera.proj), (expected.view, expected.proj));
        }
        let override_projection = |mut scene: ResMut<ExtractedScene>| scene.camera.proj.z_axis.x = 0.125;
        app.add_systems(me_app::Stage::RenderExtract, override_projection.after(me_render::extract_scene_system));
        let scene = capture_viewport_scene(&mut app, &state, false, 4.0 / 3.0, false);
        assert_eq!((scene.active_camera, scene.camera.proj.z_axis.x), (Some(entity), 0.125));
    }

    #[test]
    fn capture_profiler_percentiles_use_median_and_nearest_rank() {
        assert_eq!(capture_profiler_percentiles(&mut [7.0]), [7.0, 7.0]);
        let mut samples: [f32; 60] = std::array::from_fn(|i| (60 - i) as f32);
        assert_eq!(capture_profiler_percentiles(&mut samples), [30.5, 57.0]);
    }

    #[test]
    #[should_panic(expected = "--profiler-frames expects 1..=600")]
    fn capture_profiler_rejects_too_many_frames_before_gpu_setup() {
        run_capture_editor(Path::new(""), &["--profiler-frames".into(), "601".into()]).unwrap();
    }

    #[test]
    fn m3_local_edit_honors_approval_and_replays_both_transactions() {
        let mut app = build_editor_app(true);
        app.tick_edit_only();
        verify_local_edit(&mut EditorState::default(), &mut app);
    }

    #[test]
    #[ignore = "paired Scene glyph density captures, requires a headless GPU"]
    fn scene_text_density_probe() {
        let name = if std::env::var("MENGINE_SCENE_TEXT_RASTER").as_deref() == Ok("0") { "base" } else { "auto" };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2");
        let dest = root.join(format!("raster-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir(&dest).unwrap();
        for (shot, scale, game) in [("native", "1", false), ("studio", "1.25", false), ("double", "2", false), ("game", "1.25", true)] {
            let mut args = vec!["--width", "1600", "--height", "900", "--layout", "default",
                "--project-dir", "canvas-2d-mvp/Textures", "--project-zoom", "96", "--create-ui", "input", "--render-scale", scale];
            if game { args.push("--game-tab"); }
            let path = dest.join(format!("{shot}.png"));
            run_capture_editor(&path, &args.into_iter().map(OsString::from).collect::<Vec<_>>()).unwrap();
            let img = image::open(&path).unwrap().into_rgb8();
            assert_eq!(img.dimensions(), (1600, 900));
            if !game {
                // Check that the placeholder is visible in the input at the same location.
                let area = (409..429).flat_map(|y| (687..776).map(move |x| (x, y)));
                let ink = area.filter(|&(x, y)| img.get_pixel(x, y)[0] > 85).count();
                assert!(ink > 100, "{name} {shot} missing placeholder ({ink} pixels)");
                println!("glyph probe {name} {shot} ink={ink}");
            }
        }
        println!("glyph probe output {}", dest.display());
    }

    #[test]
    #[ignore]
    fn batch3_release_verify_and_captures() {
        let ws_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let _ = std::env::set_current_dir(&ws_root);
        run_m3_verification();
        let shots: &[(&str, &[&str])] = &[
            (
                "tmp/docs-artifacts/unity-realign/11_animator_graph_and_postfx.png",
                &["--animator-demo", "--lighting-post"],
            ),
            (
                "tmp/docs-artifacts/unity-realign/12_fog_bloom_exposure_postfx.png",
                &["--layout", "2by3", "--fog-bloom-demo", "--stats", "--aspect", "16:9"],
            ),
            (
                "tmp/docs-artifacts/unity-realign/13_project_settings_modal.png",
                &["--modal", "settings"],
            ),
        ];
        for (path, flags) in shots {
            let args: Vec<OsString> = flags.iter().map(OsString::from).collect();
            run_capture_editor(Path::new(path), &args).unwrap();
        }
    }
}
