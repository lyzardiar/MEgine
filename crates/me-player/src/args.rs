use crate::physics_3d_joints_replay::ReplayCase;
use me_base::Vec2;
use me_scene::particle_subemitter_evidence::{ACTIONS, Budgets, COLLISION_QUERY_BUDGET, SESSION_CAPACITY, STEP_BUDGET, TRAIL_BUDGET, TRAIL_EVIDENCE};
use std::ffi::OsString;
use std::path::PathBuf;

mod animator_trace;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N]]
                 [--gpu-profile-report JSON [--gpu-profile-sync | --gpu-profile-max-in-flight N | --benchmark-overhead]] [--no-gpu-timestamps]
                 [--profiler-listen ADDR]
                 [--animator-step-events JSON]
                 [--nographics --scene FIXTURE --animator-blend-tree-1d-trace DIR]
                 [--nographics --animator-override-layer-trace DIR (cooked startup)]
                 [--nographics --scene FIXTURE --animator-blend-tree-2d-directional-trace DIR]
                 [--nographics --scene FIXTURE --animator-override-layer-trace DIR]
                 [--static-mesh-lod-plan JSON]
                 [--frames N] [--particle-2d-collision-report JSON]
                 [--particle-2d-gpu SCENE_RECORD_ID (desktop window)]
                 [--particles-3d-report JSON]
                 [--particle-2d-subemitters-report JSON --scene PATH]
                 [--particle-2d-subemitter-actions JSON]
                 [--particle-2d-subemitter-step-budget N] [--particle-2d-session-capacity N]
                 [--particle-2d-collision-query-budget N]
                 [[--simulate-click X,Y]... | --canvas-event-script RON]
                 [--canvas-replay-control JSON]
                 [--canvas-aspect-report JSON]
                 [--canvas-rect-mask-softness-report JSON]
                 [--canvas-text-overflow-report JSON]
                 [--canvas-event-trigger-report JSONL]
                 [--physics-2d-joints-state JSON]
                 [--sprite-skin-report JSON]
                 [--platformer-state-report JSON] [--camera-follow-report JSON [--camera-follow-lifecycle-check | --camera-polygon-replay RON]]
                 [--audio-report JSON]
                 [--warmup-frames N --bench-frames N]
       me-player --project DIR [--scene PATH] --headless-audio-capture WAV [--frames N]
                 [--audio-capture-actions JSON --audio-capture-report JSON]
       me-player --project DIR --nographics --out DIR [--frames N] [--canvas-event-script RON]
       me-player --nographics --verify-line-renderer-2d DIR
       me-player --verify-virtual-camera-2d SCENARIO.json OUTPUT_DIR
       me-player --nographics --verify-canvas-text-links REPORT.ron
       me-player --nographics --project DIR --localization-replay RON --localization-report DIR
       me-player --nographics --project DIR --particle-2d-noise-report REPORT.json
       me-player --nographics --project DIR --canvas-image-alpha-hit-report DIR
       me-player --nographics --verify-inline-sprite-player TRUTH.json INPUT_DIR OUTPUT_DIR [--inline-sprite-package]
       me-player --nographics --verify-polygon-collider-2d DIR [--polygon-collider-scene SAVED.mscene.ron]
       me-player --nographics --verify-edge-collider-2d DIR [--edge-collider-case EC-01] [--edge-collider-fixtures DIR] [--edge-collider-authored-scene SAVED.mscene.ron]
       me-player --nographics --verify-physics-2d-area-force DIR [--area-force-project DIR]
       me-player --nographics --scene PATH --physics-2d-one-way-report JSON [--frames N]
       me-player --nographics --verify-surface-effector-2d JSON --surface-effector-project COOKED_DIR
       me-player --nographics --verify-buoyancy-effector-2d JSON --buoyancy-effector-project COOKED_DIR
       me-player --nographics --verify-physics-2d-box-cast DIR [--box-cast-project DIR]
       me-player --nographics --verify-physics-2d-capsule-overlap DIR --capsule-overlap-project COOKED_DIR
       me-player --nographics --verify-physics-2d-capsule-cast DIR --capsule-cast-project COOKED_DIR
       me-player --nographics --verify-physics-2d-collider-distance DIR --collider-distance-project COOKED_DIR
       me-player --project DIR --scene PATH --physics-3d-joints-replay CASE --physics-3d-joints-report JSON
                 [--frames N] [--headless-capture PNG] [--width PIXELS] [--height PIXELS]
3D joint replay cases: main, broken-ref, invalidate-f30, upper-limit. The replay is always headless.
Sprite Mask proof: me-player --nographics --verify-sprite-mask-evidence DIR [--no-gpu-timestamps]
Omit --frames to replay all checkpoints. An optional PNG captures the final checkpoint.
       me-player --project DIR --nographics --animated-tiles-report DIR [--width PIXELS] [--height PIXELS]
       me-player --nographics --project DIR --script-execution-priority-report DIR
       me-player --nographics --project COOKED_DIR --rigidbody-2d-interpolation-report DIR
       me-player --nographics --project COOKED_DIR --physics-2d-mvp-report JSON
       me-player --verify-additive-scene DIR [--project VERIFICATION_PROJECT]
       me-player --prepare-additive-package-fixture DIR
       me-player --project DIR [--scene PATH] [--nographics] [--width PIXELS] [--height PIXELS]
                 --canvas-screen-reader-script RON --canvas-screen-reader-report JSON [--canvas-screen-reader-evidence]
Relative scene paths start at --project (default: current directory).
Capture and event script paths are relative to the current directory.
--event-script RON is an alias for --canvas-event-script RON.
--input-overrides PATH selects the local action overrides file (default: Save/input_overrides.ron under the project or executable directory).
Capture advances N fixed steps (default: 1, 0 captures the initial state).
--animator-step-events applies JSON parameter events before numbered capture steps and logs the final Animator state.
--particle-2d-prewarm-report JSON records the PPW fixture at F0 through F7 with --headless-capture.
--particles-3d-report requires --headless-capture and records F0 through FN without input replay.
--particle-2d-trail-evidence adds per-frame history, draws and pixel evidence to --particle-2d-subemitters-report.
--nav-state-report RON requires --headless-capture and records F0, acceptance steps and the final step.
--nav-query-plan RON adds named start/goal/options queries at F0 to the navigation report.
Frame Debugger writes report.ron and preview.png (default: last step).
Animated Tiles writes F00 through F60 and frames.json from one continuous replay.
Platformer state reports read the live scene after the last fixed step.
BenchmarkRun uses the 2560x1440 offscreen target, with a single PNG after sampling.
--canvas-replay-control JSON enables post-step gates and optional offscreen screenshots and samples.
Each script entry advances one fixed step. Frame([...]) groups events into that step.
StepMs(N) advances the unscaled Canvas input clock.
Clicks and script pointer events use top-left physical pixels.";

pub struct Options {
    pub project: PathBuf,
    pub explicit_project: bool,
    pub explicit_viewport: bool,
    pub input_overrides: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub capture: Option<PathBuf>,
    pub plain_capture: bool,
    pub animator_blend_tree_1d_trace: Option<PathBuf>,
    pub cooked_animator_override_layer: bool,
    pub animator_step_events: Option<PathBuf>,
    pub sprite_skin_report: Option<PathBuf>,
    pub canvas_sprite_swap_report: Option<PathBuf>,
    pub frame_debug_capture: Option<PathBuf>,
    pub gpu_profile_report: Option<PathBuf>,
    pub gpu_profile_sync: bool,
    pub gpu_profile_max_in_flight: Option<usize>,
    pub benchmark_overhead: bool,
    pub static_mesh_lod_plan: Option<PathBuf>,
    pub replay_step: Option<u32>,
    pub dark_room: bool,
    pub no_gpu_timestamps: bool,
    pub profiler_listen: Option<String>,
    pub nographics: bool,
    pub animated_tiles_report: Option<PathBuf>,
    pub rigidbody_2d_interpolation_report: Option<PathBuf>,
    pub physics_2d_mvp_report: Option<PathBuf>,
    pub hub_result: Option<PathBuf>,
    pub frames: u32,
    pub benchmark: Option<BenchmarkFrames>,
    pub physics_2d_joints_state: Option<PathBuf>,
    pub physics_3d_joints_replay: Option<(ReplayCase, PathBuf)>,
    pub platformer_state_report: Option<PathBuf>,
    pub physics_2d_one_way_report: Option<PathBuf>,
    pub nav_state_report: Option<PathBuf>,
    pub nav_query_plan: Option<PathBuf>,
    pub camera_follow_report: Option<PathBuf>,
    pub camera_polygon_replay: Option<PathBuf>,
    pub particle_2d_collision_report: Option<PathBuf>,
    pub particle_2d_gpu: Option<u64>,
    pub particle_2d_prewarm_report: Option<PathBuf>,
    pub particles_3d_report: Option<PathBuf>,
    pub particle_2d_subemitters_report: Option<PathBuf>,
    pub particle_2d_subemitter_actions: Option<PathBuf>,
    pub particle_2d_budgets: Budgets,
    pub particle_2d_trail_evidence: bool,
    pub audio_report: Option<PathBuf>,
    pub audio_capture: Option<PathBuf>,
    pub audio_capture_actions: Option<PathBuf>,
    pub audio_capture_report: Option<PathBuf>,
    pub camera_follow_lifecycle_check: bool,
    pub clicks: Vec<Vec2>,
    pub event_script: Option<PathBuf>,
    pub canvas_replay_control: Option<PathBuf>,
    pub canvas_aspect_report: Option<PathBuf>,
    pub canvas_rect_mask_softness_report: Option<PathBuf>,
    pub canvas_text_overflow_report: Option<PathBuf>,
    pub canvas_event_trigger_report: Option<PathBuf>,
    pub screen_reader_replay: Option<ScreenReaderReplay>,
    pub localization_replay: Option<(PathBuf, PathBuf)>,
}

pub struct ScreenReaderReplay {
    pub script: PathBuf,
    pub report: PathBuf,
    pub evidence: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BenchmarkFrames {
    pub warmup: u32,
    pub samples: u32,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        Self::parse_with_audio_report(args, std::env::var_os("ME_AUDIO_UE_REPORT").map(PathBuf::from))
    }

    fn parse_with_audio_report(args: impl IntoIterator<Item = OsString>, audio_report: Option<PathBuf>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: PathBuf::from("."),
            explicit_project: false,
            explicit_viewport: false,
            input_overrides: None,
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            plain_capture: audio_report.is_none(),
            animator_blend_tree_1d_trace: None,
            cooked_animator_override_layer: false,
            animator_step_events: None,
            sprite_skin_report: None,
            canvas_sprite_swap_report: None,
            frame_debug_capture: None,
            gpu_profile_report: None,
            gpu_profile_sync: false,
            gpu_profile_max_in_flight: None,
            benchmark_overhead: false,
            static_mesh_lod_plan: None,
            replay_step: None,
            dark_room: false,
            no_gpu_timestamps: false,
            profiler_listen: None,
            nographics: false,
            animated_tiles_report: None,
            rigidbody_2d_interpolation_report: None,
            physics_2d_mvp_report: None,
            hub_result: None,
            frames: 1,
            benchmark: None,
            physics_2d_joints_state: None,
            physics_3d_joints_replay: None,
            platformer_state_report: None,
            physics_2d_one_way_report: None,
            nav_state_report: None,
            nav_query_plan: None,
            camera_follow_report: None,
            camera_polygon_replay: None,
            particle_2d_collision_report: None,
            particle_2d_gpu: None,
            particle_2d_prewarm_report: None,
            particles_3d_report: None,
            particle_2d_subemitters_report: None,
            particle_2d_subemitter_actions: None,
            particle_2d_budgets: Budgets::default(),
            particle_2d_trail_evidence: false,
            audio_report,
            audio_capture: None,
            audio_capture_actions: None,
            audio_capture_report: None,
            camera_follow_lifecycle_check: false,
            clicks: Vec::new(),
            event_script: None,
            canvas_replay_control: None,
            canvas_aspect_report: None,
            canvas_rect_mask_softness_report: None,
            canvas_text_overflow_report: None,
            canvas_event_trigger_report: None,
            screen_reader_replay: None,
            localization_replay: None,
        };
        let mut frames = None;
        let mut warmup = None;
        let mut samples = None;
        let mut args = args.into_iter().peekable();
        let mut output_dir: Option<PathBuf> = None;
        let mut explicit_viewport = false;
        let mut joint_case = None;
        let mut joint_report = None;
        let mut screen_reader_script = None;
        let mut screen_reader_report = None;
        let mut screen_reader_evidence = false;
        let mut localization_script = None;
        let mut localization_report = None;
        while let Some(flag) = args.next() {
            let flag = flag.to_str().ok_or_else(|| format!("invalid option {flag:?}"))?;
            // New report and replay flags must opt in before they can start GPU work early.
            options.plain_capture &= matches!(flag, "--project" | "--input-overrides" | "--scene" | "--hub-result" | "--width" | "--height" | "--frames" | "--headless-capture");
            let mut value = || {
                args.next_if(|arg| !arg.to_string_lossy().starts_with("--"))
                    .ok_or_else(|| format!("{flag} requires a value"))
            };
            match flag {
                "--help" | "-h" => return Ok(None),
                "--project" => { options.project = value()?.into(); options.explicit_project = true; }
                "--input-overrides" => options.input_overrides = Some(value()?.into()),
                "--scene" => options.scene = Some(value()?.into()),
                "--hub-result" => options.hub_result = Some(value()?.into()),
                "--width" => { options.width = dimension(value()?, flag)?; explicit_viewport = true; }
                "--height" => { options.height = dimension(value()?, flag)?; explicit_viewport = true; }
                "--frames" => frames = Some(unsigned_integer(value()?, flag)?),
                "--particles-3d-report" => {
                    let path = PathBuf::from(value().map_err(|_| format!("{flag} requires a .json output file"))?);
                    if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) {
                        return Err(format!("{flag} requires a .json output file"));
                    }
                    options.particles_3d_report = Some(path);
                }
                "--warmup-frames" => warmup = Some(unsigned_integer(value()?, flag)?),
                "--bench-frames" => samples = Some(dimension(value()?, flag)?),
                "--physics-2d-joints-state" => options.physics_2d_joints_state = Some(value()?.into()),
                "--physics-3d-joints-replay" => joint_case = Some(ReplayCase::parse(&value()?)?),
                "--physics-3d-joints-report" => {
                    let path = value()?;
                    if path.is_empty() { return Err(format!("{flag} requires an output file")); }
                    joint_report = Some(PathBuf::from(path));
                }
                "--platformer-state-report" => options.platformer_state_report = Some(value()?.into()),
                "--physics-2d-one-way-report" => options.physics_2d_one_way_report = Some(value()?.into()),
                "--nav-state-report" => options.nav_state_report = Some(value()?.into()),
                "--nav-query-plan" => options.nav_query_plan = Some(value()?.into()),
                "--sprite-skin-report" => options.sprite_skin_report = Some(value()?.into()),
                "--animator-step-events" => options.animator_step_events = Some(value()?.into()),
                "--canvas-sprite-swap-report" => options.canvas_sprite_swap_report = Some(value()?.into()),
                "--animator-blend-tree-1d-trace" | "--animator-blend-tree-2d-directional-trace" | "--animator-sub-state-machine-2d-trace" | "--animator-override-layer-trace" => {
                    let dir = value()?;
                    if dir.is_empty() || options.animator_blend_tree_1d_trace.is_some() { return Err(format!("{flag} requires one output directory")); }
                    options.animator_blend_tree_1d_trace = Some(dir.into());
                    options.cooked_animator_override_layer = flag == "--animator-override-layer-trace";
                }
                "--audio-report" => options.audio_report = Some(value()?.into()),
                "--audio-capture-actions" | "--audio-capture-report" => {
                    let path = PathBuf::from(value()?);
                    let slot = if flag == "--audio-capture-actions" { &mut options.audio_capture_actions } else { &mut options.audio_capture_report };
                    if slot.is_some() || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
                        return Err(format!("{flag} requires one JSON file"));
                    }
                    *slot = Some(path);
                }
                "--headless-audio-capture" => {
                    let path = PathBuf::from(value()?);
                    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wav")) {
                        return Err(format!("{flag} requires a WAV output file"));
                    }
                    options.audio_capture = Some(path);
                }
                "--particle-2d-prewarm-report" => options.particle_2d_prewarm_report = Some(value()?.into()),
                "--particle-2d-collision-report" => options.particle_2d_collision_report = Some(value()?.into()),
                "--particle-2d-gpu" => {
                    if options.particle_2d_gpu.is_some() { return Err(format!("duplicate {flag}")); }
                    let raw = value()?;
                    options.particle_2d_gpu = Some(raw.to_str().and_then(|raw| raw.parse().ok())
                        .ok_or_else(|| format!("{flag} requires an unsigned 64-bit scene record ID, got {raw:?}"))?);
                }
                "--particle-2d-subemitters-report" => options.particle_2d_subemitters_report = Some(value()?.into()),
                ACTIONS => {
                    if options.particle_2d_subemitter_actions.is_some() { return Err(format!("duplicate {ACTIONS}")); }
                    options.particle_2d_subemitter_actions = Some(value()?.into());
                }
                TRAIL_EVIDENCE => options.particle_2d_trail_evidence = true,
                STEP_BUDGET | SESSION_CAPACITY | COLLISION_QUERY_BUDGET | TRAIL_BUDGET => options.particle_2d_budgets.set(flag, unsigned_integer(value()?, flag)?)?,
                "--camera-follow-report" => options.camera_follow_report = Some(value()?.into()),
                "--camera-polygon-replay" => options.camera_polygon_replay = Some(value()?.into()),
                "--rigidbody-2d-interpolation-report" => {
                    let dir = value()?;
                    if dir.is_empty() { return Err(format!("{flag} requires an output directory")); }
                    options.rigidbody_2d_interpolation_report = Some(dir.into());
                }
                "--physics-2d-mvp-report" => {
                    let path = PathBuf::from(value()?);
                    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
                        return Err(format!("{flag} requires a JSON output file"));
                    }
                    options.physics_2d_mvp_report = Some(path);
                }
                "--camera-follow-lifecycle-check" => options.camera_follow_lifecycle_check = true,
                "--headless-capture" => {
                    let path = value().unwrap_or_else(|_| "tmp/docs-artifacts/M1/player_pbr.png".into());
                    options.capture = Some(path.into());
                }
                "--frame-debug-capture" => {
                    let dir = value()?;
                    if dir.is_empty() { return Err(format!("{flag} requires an output directory")); }
                    options.frame_debug_capture = Some(dir.into());
                }
                "--static-mesh-lod-plan" => {
                    let path = value()?;
                    if path.is_empty() { return Err(format!("{flag} requires a plan file")); }
                    options.static_mesh_lod_plan = Some(path.into());
                }
                "--replay-step" => options.replay_step = Some(unsigned_integer(value()?, flag)?),
                "--gpu-profile-report" => {
                    let path = value()?;
                    if path.is_empty() { return Err(format!("{flag} requires a JSON output path")); }
                    options.gpu_profile_report = Some(path.into());
                }
                "--benchmark-overhead" => options.benchmark_overhead = true,
                "--gpu-profile-sync" => options.gpu_profile_sync = true,
                "--gpu-profile-max-in-flight" => options.gpu_profile_max_in_flight = Some(dimension(value()?, flag)? as usize),
                "--dark-room" => options.dark_room = true,
                "--no-gpu-timestamps" => options.no_gpu_timestamps = true,
                "--profiler-listen" => {
                    if options.profiler_listen.is_some() { return Err(format!("duplicate {flag}")); }
                    let raw = value()?;
                    let addr = raw.to_str().map(str::trim).filter(|addr| !addr.is_empty())
                        .ok_or_else(|| format!("{flag} requires a non-empty bind address, got {raw:?}"))?;
                    options.profiler_listen = Some(addr.to_owned());
                }
                "--nographics" => options.nographics = true,
                "--out" => output_dir = Some(value()?.into()),
                "--animated-tiles-report" => {
                    let dir = value()?;
                    if dir.is_empty() { return Err("--animated-tiles-report requires an output directory".into()); }
                    options.animated_tiles_report = Some(dir.into());
                }
                "--simulate-click" => options.clicks.push(click_position(value()?)?),
                "--canvas-event-script" | "--event-script" => options.event_script = Some(value()?.into()),
                "--canvas-replay-control" => options.canvas_replay_control = Some(value()?.into()),
                "--canvas-aspect-report" => options.canvas_aspect_report = Some(value()?.into()),
                "--canvas-rect-mask-softness-report" => options.canvas_rect_mask_softness_report = Some(value()?.into()),
                "--canvas-text-overflow-report" => options.canvas_text_overflow_report = Some(value()?.into()),
                "--canvas-event-trigger-report" => options.canvas_event_trigger_report = Some(value()?.into()),
                "--canvas-screen-reader-script" => screen_reader_script = Some(PathBuf::from(value()?)),
                "--canvas-screen-reader-report" => screen_reader_report = Some(PathBuf::from(value()?)),
                "--canvas-screen-reader-evidence" => screen_reader_evidence = true,
                "--localization-replay" => localization_script = Some(PathBuf::from(value()?)),
                "--localization-report" => localization_report = Some(PathBuf::from(value()?)),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        match (joint_case, joint_report) {
            (Some(case), Some(report)) => options.physics_3d_joints_replay = Some((case, report)),
            (None, None) => {}
            _ => return Err("--physics-3d-joints-replay and --physics-3d-joints-report must be supplied together".into()),
        }
        match (localization_script, localization_report) {
            (Some(script), Some(report)) if options.nographics && options.explicit_project => {
                if options.is_headless() || output_dir.is_some() || options.event_script.is_some() || !options.clicks.is_empty() || frames.is_some()
                    || warmup.is_some() || samples.is_some() || screen_reader_script.is_some() || screen_reader_report.is_some() {
                    return Err("Localization replay requires its own fixed-step input and output".into());
                }
                options.localization_replay = Some((script, report));
            }
            (None, None) => {}
            _ => return Err("Localization replay requires --nographics --project DIR --localization-replay RON --localization-report DIR".into()),
        }
        match (screen_reader_script, screen_reader_report) {
            (Some(script), Some(report)) => {
                if !script.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ron")) || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
                    return Err("Canvas screen reader replay requires a RON script and a JSON report".into());
                }
                if options.capture.is_some() || output_dir.is_some() || options.frame_debug_capture.is_some()
                    || options.physics_3d_joints_replay.is_some() || options.animated_tiles_report.is_some() || options.audio_report.is_some()
                    || options.particle_2d_collision_report.is_some() || options.particle_2d_subemitters_report.is_some() || options.physics_2d_joints_state.is_some()
                    || options.platformer_state_report.is_some() || options.camera_follow_report.is_some() || options.sprite_skin_report.is_some()
                    || options.event_script.is_some() || !options.clicks.is_empty() || warmup.is_some() || samples.is_some()
                {
                    return Err("Canvas screen reader replay requires its own input and output".into());
                }
                options.screen_reader_replay = Some(ScreenReaderReplay { script, report, evidence: screen_reader_evidence });
                frames = Some(frames.unwrap_or(0));
            }
            (None, None) if screen_reader_evidence => return Err("--canvas-screen-reader-evidence requires a screen reader replay".into()),
            (None, None) => {}
            _ => return Err("--canvas-screen-reader-script and --canvas-screen-reader-report must be supplied together".into()),
        }
        if options.rigidbody_2d_interpolation_report.is_some() && options.physics_2d_mvp_report.is_some() {
            return Err("Cooked physics reports require separate runs".into());
        }
        if let Some(flag) = options.cooked_physics_report_flag() {
            if !options.nographics || !options.explicit_project {
                return Err(format!("{flag} requires --nographics --project COOKED_DIR"));
            }
            if options.scene.is_some() || output_dir.is_some() || explicit_viewport || frames.is_some() || warmup.is_some() || samples.is_some()
                || options.replay_step.is_some() || !options.clicks.is_empty() || options.camera_follow_lifecycle_check
                || options.physics_3d_joints_replay.is_some() || options.screen_reader_replay.is_some()
                || !options.particle_2d_budgets.is_default()
                || [&options.capture, &options.frame_debug_capture, &options.animated_tiles_report, &options.audio_report,
                    &options.sprite_skin_report, &options.physics_2d_joints_state, &options.platformer_state_report,
                    &options.camera_follow_report, &options.particle_2d_collision_report, &options.particle_2d_subemitters_report,
                    &options.event_script, &options.canvas_aspect_report, &options.canvas_text_overflow_report].into_iter().any(Option::is_some)
            {
                return Err(format!("{flag} uses the cooked startup scene and its own frame schedule and outputs"));
            }
        }
        if options.rigidbody_2d_interpolation_report.is_some() {
            [options.width, options.height] = me_scene::rigidbody_2d_interpolation_probe::OUTPUT_SIZE;
        }
        if let Some(report) = &options.animated_tiles_report {
            if !options.nographics { return Err("--animated-tiles-report requires --nographics".into()); }
            if output_dir.as_ref().is_some_and(|out| out != report) {
                return Err("--out must match --animated-tiles-report when both are given".into());
            }
            if options.capture.is_some() || options.frame_debug_capture.is_some() || options.audio_report.is_some() || options.physics_3d_joints_replay.is_some()
                || options.sprite_skin_report.is_some() || options.physics_2d_joints_state.is_some()
                || options.platformer_state_report.is_some() || options.camera_follow_report.is_some()
                || warmup.is_some() || samples.is_some() || options.event_script.is_some() || !options.clicks.is_empty()
            {
                return Err("--animated-tiles-report requires an exclusive fixed-step capture without input replay".into());
            }
            if frames.is_some_and(|count| count != crate::animated_tiles_report::LAST_STEP) {
                return Err("--animated-tiles-report uses --frames 60".into());
            }
            frames = Some(crate::animated_tiles_report::LAST_STEP);
            output_dir = None;
        }
        if options.audio_capture_actions.is_some() || options.audio_capture_report.is_some() {
            let (Some(wav), Some(actions), Some(report)) = (&options.audio_capture, &options.audio_capture_actions, &options.audio_capture_report) else {
                return Err("--audio-capture-actions and --audio-capture-report must be used together with --headless-audio-capture".into());
            };
            if [(wav, actions), (wav, report), (actions, report)].into_iter().any(|(a, b)| me_project::same_absolute_path(a, b)) {
                return Err("audio capture WAV, actions and report must use distinct paths".into());
            }
        }
        if options.audio_capture.is_some() && (options.has_replay_output() || output_dir.is_some() || explicit_viewport
            || warmup.is_some() || samples.is_some() || options.replay_step.is_some() || options.no_gpu_timestamps
            || options.event_script.is_some() || !options.clicks.is_empty() || options.camera_follow_lifecycle_check
            || options.static_mesh_lod_plan.is_some() || options.particle_2d_subemitter_actions.is_some() || !options.particle_2d_budgets.is_default()
            || [&options.sprite_skin_report, &options.physics_2d_joints_state, &options.canvas_aspect_report,
                &options.canvas_rect_mask_softness_report, &options.canvas_text_overflow_report].into_iter().any(Option::is_some)) {
            return Err("--headless-audio-capture requires its own fixed-step run without graphics or input replay".into());
        }
        if let Some(report) = &options.particle_2d_prewarm_report {
            let png = options.capture.as_ref().ok_or("--particle-2d-prewarm-report requires --headless-capture")?;
            if me_project::same_absolute_path(report, png) { return Err("PPW report and capture need distinct output paths".into()); }
            if u64::from(frames.unwrap_or(options.frames)) > me_scene_importer::particle_prewarm_evidence::LAST_FRAME || options.event_script.is_some() || !options.clicks.is_empty() || warmup.is_some() || samples.is_some() {
                return Err("--particle-2d-prewarm-report requires --frames 0 through 7 without input replay or benchmarking".into());
            }
        }
        if let Some(report) = &options.particles_3d_report {
            if options.capture.is_none() { return Err("--particles-3d-report requires --headless-capture".into()); }
            if options.event_script.is_some() || !options.clicks.is_empty() || warmup.is_some() || samples.is_some()
                || options.static_mesh_lod_plan.is_some() || options.animated_tiles_report.is_some() || options.audio_report.is_some()
                || options.physics_3d_joints_replay.is_some() || options.cooked_physics_report_flag().is_some()
                || options.screen_reader_replay.is_some() || options.particle_2d_subemitter_actions.is_some()
            {
                return Err("--particles-3d-report requires the continuous --frames N capture schedule without other replay inputs".into());
            }
            let output = std::path::absolute(report).map_err(|error| format!("--particles-3d-report output {}: {error}", report.display()))?;
            let existing_output = output.canonicalize().ok();
            for path in [&options.capture, &options.physics_2d_joints_state, &options.camera_follow_report, &options.platformer_state_report,
                &options.sprite_skin_report, &options.particle_2d_collision_report, &options.particle_2d_subemitters_report, &options.hub_result].into_iter().flatten()
            {
                if std::path::absolute(path).is_ok_and(|path| path == output || (cfg!(windows) && path.as_os_str().eq_ignore_ascii_case(output.as_os_str())))
                    || existing_output.as_ref().is_some_and(|output| path.canonicalize().is_ok_and(|path| path == *output))
                {
                    return Err("--particles-3d-report requires a distinct output path".into());
                }
            }
        }
        match (options.nographics, output_dir) {
            (true, None) if options.gpu_profile_report.is_some() => {}
            (true, Some(_)) if options.capture.is_none() && options.camera_polygon_replay.is_some() => {}
            (true, Some(dir)) if options.capture.is_none() => options.capture = Some(dir.join("player.png")),
            (true, Some(_)) => return Err("--nographics --out conflicts with --headless-capture".into()),
            (true, None) if options.physics_2d_one_way_report.is_none() && options.audio_report.is_none() && options.animated_tiles_report.is_none() && options.physics_3d_joints_replay.is_none()
                && options.particle_2d_subemitters_report.is_none() && options.screen_reader_replay.is_none() && options.localization_replay.is_none() && options.static_mesh_lod_plan.is_none()
                && options.cooked_physics_report_flag().is_none() && options.animator_blend_tree_1d_trace.is_none() && options.audio_capture.is_none() => return Err("--nographics requires --out DIR".into()),
            (true, None) => {}
            (false, Some(_)) => return Err("--out requires --nographics".into()),
            (false, None) => {}
        }
        match (warmup, samples) {
            (Some(warmup), Some(samples)) => {
                if options.capture.is_none() || [options.width, options.height] != [2560, 1440] {
                    return Err("benchmark requires --headless-capture and a 2560x1440 target".into());
                }
                if frames.is_some() || options.frame_debug_capture.is_some() || options.camera_follow_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                    return Err("benchmark uses scene auto-replay and conflicts with --frames, --frame-debug-capture and external input".into());
                }
                if warmup.checked_add(samples).is_none() { return Err("benchmark frame count exceeds a 32-bit integer".into()); }
                options.benchmark = Some(BenchmarkFrames { warmup, samples });
            }
            (None, None) => {}
            _ => return Err("--warmup-frames and --bench-frames must be supplied together".into()),
        }
        if options.frame_debug_capture.is_none() {
            if options.replay_step.is_some() { return Err("--replay-step requires --frame-debug-capture".into()); }
            if options.dark_room && options.capture.is_none() { return Err("--dark-room requires --headless-capture".into()); }
            if options.no_gpu_timestamps && options.gpu_profile_report.is_none() && options.is_headless() { return Err("--no-gpu-timestamps requires --frame-debug-capture or --gpu-profile-report".into()); }
        }
        if options.event_script.is_some() && !options.clicks.is_empty() {
            return Err("--canvas-event-script conflicts with --simulate-click".into());
        }
        if let Some(control) = &options.canvas_replay_control {
            let (Some(capture), Some(script)) = (&options.capture, &options.event_script) else {
                return Err("--canvas-replay-control requires --headless-capture and --canvas-event-script".into());
            };
            if frames.is_some_and(|count| count != 0) || !options.clicks.is_empty() {
                return Err("--canvas-replay-control requires no additional --frames or --simulate-click".into());
            }
            if options.canvas_aspect_report.is_some() || options.canvas_rect_mask_softness_report.is_some() || options.canvas_text_overflow_report.is_some()
                || options.canvas_event_trigger_report.is_some() || options.camera_polygon_replay.is_some() || options.static_mesh_lod_plan.is_some()
                || options.animator_step_events.is_some() || options.animator_blend_tree_1d_trace.is_some() || options.physics_3d_joints_replay.is_some()
            {
                return Err("--canvas-replay-control requires the standard Canvas script replay".into());
            }
            if [capture, script].into_iter().any(|file| me_project::same_absolute_path(file, control)) {
                return Err("--canvas-replay-control requires a path distinct from capture and input".into());
            }
            frames = Some(0);
        }
        if let Some(report) = &options.canvas_event_trigger_report {
            let (Some(capture), Some(script)) = (&options.capture, &options.event_script) else {
                return Err("--canvas-event-trigger-report requires --headless-capture and --canvas-event-script".into());
            };
            if frames.is_some_and(|count| count != 0) || [options.width, options.height] != me_ui_bridge::canvas_event_trigger_replay::SIZE {
                return Err("EventTrigger replay uses --width 320 --height 180 and no additional --frames".into());
            }
            if me_project::same_absolute_path(capture, script) { return Err("EventTrigger capture requires a path distinct from the input script".into()); }
            for path in me_ui_bridge::canvas_event_trigger_replay::Trace::paths(report)? {
                if [Some(capture), Some(script), options.scene.as_ref()].into_iter().flatten().any(|input| me_project::same_absolute_path(input, &path)) {
                    return Err("EventTrigger reports require paths distinct from input and capture".into());
                }
            }
            frames = Some(0);
        }
        if let Some(report) = &options.canvas_aspect_report {
            if options.capture.is_none() || options.event_script.is_none() || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
                return Err("--canvas-aspect-report requires a JSON file, --headless-capture and --canvas-event-script".into());
            }
            if [&options.capture, &options.event_script, &options.platformer_state_report, &options.camera_follow_report, &options.sprite_skin_report, &options.physics_2d_joints_state]
                .into_iter().any(|path| path.as_ref() == Some(report)) {
                return Err("--canvas-aspect-report requires a distinct output path".into());
            }
            frames = Some(frames.unwrap_or(0));
        }
        if let Some(report) = &options.canvas_text_overflow_report {
            if options.capture.is_none() || options.event_script.is_none() || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
                return Err("--canvas-text-overflow-report requires a JSON file, --headless-capture and --canvas-event-script".into());
            }
            if options.canvas_aspect_report.is_some() || frames.is_some_and(|frames| frames != 0) {
                return Err("Canvas text overflow replay uses --frames 0 and a single Canvas report".into());
            }
            if [&options.capture, &options.event_script, &options.platformer_state_report, &options.camera_follow_report,
                &options.sprite_skin_report, &options.physics_2d_joints_state, &options.particle_2d_collision_report,
                &options.particle_2d_subemitters_report, &options.audio_report].into_iter().any(|path| path.as_ref() == Some(report)) {
                return Err("--canvas-text-overflow-report requires a distinct output path".into());
            }
            frames = Some(0);
        }
        if let Some(report) = &options.canvas_rect_mask_softness_report
            && (options.capture.is_none() || options.event_script.is_none() || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")))
        {
            return Err("--canvas-rect-mask-softness-report requires a JSON file, --headless-capture and --canvas-event-script".into());
        }
        options.validate_gpu_profile(frames)?;
        if let Some(report) = &options.physics_2d_one_way_report {
            if options.scene.is_none() { return Err("--physics-2d-one-way-report requires --scene".into()); }
            if options.benchmark.is_some() || options.event_script.is_some() || !options.clicks.is_empty() || options.audio_capture.is_some() || options.gpu_profile_report.is_some() || options.audio_report.is_some() {
                return Err("--physics-2d-one-way-report requires fixed scene input".into());
            }
            if [&options.capture, &options.platformer_state_report, &options.camera_follow_report, &options.sprite_skin_report, &options.physics_2d_joints_state].into_iter().any(|path| path.as_ref() == Some(report)) {
                return Err("--physics-2d-one-way-report requires a distinct output path".into());
            }
        }
        if !options.is_headless() {
            for (used, flag) in [(options.event_script.is_some(), "--canvas-event-script"), (!options.clicks.is_empty(), "--simulate-click"), (frames.is_some(), "--frames")] {
                if used { return Err(format!("{flag} requires --headless-capture or --frame-debug-capture")); }
            }
        }
        if let (Some(report), Some(png)) = (&options.platformer_state_report, &options.capture) && report == png {
            return Err("--platformer-state-report and --headless-capture require distinct output paths".into());
        }
        if let Some(report) = &options.physics_2d_joints_state {
            let capture = options.capture.as_ref().ok_or("--physics-2d-joints-state requires --headless-capture")?;
            if report == capture || options.platformer_state_report.as_ref() == Some(report) {
                return Err("--physics-2d-joints-state requires a distinct output path".into());
            }
            if options.benchmark.is_some() {
                return Err("--physics-2d-joints-state conflicts with benchmark mode".into());
            }
        }
        if let Some(report) = &options.canvas_sprite_swap_report {
            if options.capture.is_none() || options.event_script.is_none() || frames.is_some_and(|count| count != 0) {
                return Err("--canvas-sprite-swap-report requires --headless-capture, --canvas-event-script and --frames 0".into());
            }
            if options.capture.as_ref() == Some(report) {
                return Err("--canvas-sprite-swap-report requires a directory distinct from --headless-capture".into());
            }
            frames = Some(0);
        }
        if let Some(report) = &options.sprite_skin_report {
            let png = options.capture.as_ref().ok_or("--sprite-skin-report requires --headless-capture")?;
            if report == png || options.platformer_state_report.as_ref() == Some(report) || options.physics_2d_joints_state.as_ref() == Some(report) {
                return Err("--sprite-skin-report requires a distinct output path".into());
            }
            if options.benchmark.is_some() { return Err("--sprite-skin-report conflicts with benchmark mode".into()); }
        }
        if let Some(path) = &options.camera_follow_report
            && (options.capture.as_ref() == Some(path) || options.platformer_state_report.is_some()
                || options.physics_2d_joints_state.as_ref() == Some(path) || options.sprite_skin_report.as_ref() == Some(path))
        {
            return Err("--camera-follow-report requires its own output and cannot share --platformer-state-report".into());
        }
        if options.camera_follow_lifecycle_check && (options.camera_follow_report.is_none() || options.event_script.is_some() || !options.clicks.is_empty()) {
            return Err("--camera-follow-lifecycle-check requires --camera-follow-report with fixed steps and no input replay".into());
        }
        if let Some(plan) = &options.camera_polygon_replay {
            crate::camera_follow_report::validate_polygon_replay(&options, plan, frames)?;
            frames = Some(0);
        }
        if let Some((case, report)) = &options.physics_3d_joints_replay {
            if options.scene.is_none() { return Err("--physics-3d-joints-replay requires an explicit --scene".into()); }
            if options.capture.as_ref() == Some(report) { return Err("3D joint replay requires distinct JSON and PNG paths".into()); }
            if options.benchmark.is_some() || options.event_script.is_some() || !options.clicks.is_empty() || options.frame_debug_capture.is_some()
                || options.physics_2d_joints_state.is_some() || options.platformer_state_report.is_some()
                || options.camera_follow_report.is_some() || options.sprite_skin_report.is_some() || options.audio_report.is_some()
            {
                return Err("3D joint replay conflicts with other reports, benchmarks and external input".into());
            }
            let checkpoints = case.checkpoints();
            if let Some(frame) = frames {
                if !checkpoints.contains(&frame) { return Err(format!("3D joint replay {} accepts --frames {checkpoints:?}", case.name())); }
            } else {
                frames = checkpoints.last().copied();
            }
        }
        if let Some(report) = &options.audio_report {
            if !report.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) { return Err("--audio-report requires a JSON output file".into()); }
            if options.capture.as_ref() == Some(report) || options.frame_debug_capture.is_some() || options.benchmark.is_some()
                || options.physics_2d_joints_state.is_some() || options.platformer_state_report.is_some() || options.sprite_skin_report.is_some()
                || options.camera_follow_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                return Err("--audio-report runs a fixed audio replay and requires its own output".into());
            }
        }
        if let Some(report) = &options.particle_2d_collision_report {
            if !report.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) {
                return Err("--particle-2d-collision-report requires a JSON output file".into());
            }
            if options.physics_3d_joints_replay.is_some() || options.animated_tiles_report.is_some() || options.benchmark.is_some()
                || options.audio_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                return Err("--particle-2d-collision-report requires a continuous fixed-step replay without input".into());
            }
            if [&options.capture, &options.physics_2d_joints_state, &options.camera_follow_report, &options.platformer_state_report, &options.sprite_skin_report]
                .into_iter().any(|path| path.as_ref() == Some(report)) {
                return Err("--particle-2d-collision-report requires a distinct output path".into());
            }
        }
        if let Some(report) = &options.particle_2d_subemitters_report {
            if options.scene.is_none() || !report.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) {
                return Err("--particle-2d-subemitters-report requires --scene and a JSON output file".into());
            }
            if options.physics_3d_joints_replay.is_some() || options.animated_tiles_report.is_some() || options.benchmark.is_some()
                || options.audio_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                return Err("--particle-2d-subemitters-report requires a continuous fixed-step replay without input".into());
            }
            if [&options.capture, &options.physics_2d_joints_state, &options.camera_follow_report, &options.platformer_state_report,
                &options.sprite_skin_report, &options.particle_2d_collision_report].into_iter().any(|path| path.as_ref() == Some(report)) {
                return Err("--particle-2d-subemitters-report requires a distinct output path".into());
            }
        } else {
            if !options.particle_2d_budgets.is_default() { return Err("particle budget flags require --particle-2d-subemitters-report".into()); }
            if options.particle_2d_subemitter_actions.is_some() { return Err(format!("{ACTIONS} requires --particle-2d-subemitters-report")); }
            if options.particle_2d_trail_evidence { return Err(format!("{TRAIL_EVIDENCE} requires --particle-2d-subemitters-report")); }
        }
        if options.static_mesh_lod_plan.is_some() {
            if options.capture.is_none() && options.frame_debug_capture.is_none() {
                return Err("--static-mesh-lod-plan requires --headless-capture or --frame-debug-capture".into());
            }
            if frames.is_some() || options.benchmark.is_some() || options.event_script.is_some() || !options.clicks.is_empty()
                || options.audio_report.is_some() || options.physics_3d_joints_replay.is_some() || options.animated_tiles_report.is_some()
                || options.screen_reader_replay.is_some() || options.camera_follow_report.is_some() || options.platformer_state_report.is_some()
                || options.sprite_skin_report.is_some() || options.physics_2d_joints_state.is_some() || options.particle_2d_collision_report.is_some()
                || options.particle_2d_subemitters_report.is_some() || options.canvas_aspect_report.is_some() || options.canvas_text_overflow_report.is_some()
            {
                return Err("--static-mesh-lod-plan owns the frame schedule and requires its own capture outputs".into());
            }
        }
        animator_trace::validate(&mut options, frames.is_some())?;
        if let Some(frames) = frames { options.frames = frames; } else if options.gpu_profile_report.is_some() { options.frames = 180; }
        if let Some(report) = &options.nav_state_report {
            if options.capture.is_none() || options.width == 0 || options.height == 0 || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ron")) {
                return Err("--nav-state-report requires a RON output and a nonzero --headless-capture viewport".into());
            }
            if options.benchmark.is_some() || options.static_mesh_lod_plan.is_some() || options.audio_report.is_some()
                || options.audio_capture.is_some() || options.physics_3d_joints_replay.is_some() || options.cooked_physics_report_flag().is_some()
                || options.animated_tiles_report.is_some() || options.screen_reader_replay.is_some() || options.localization_replay.is_some()
                || options.animator_blend_tree_1d_trace.is_some() || options.event_script.is_some() || !options.clicks.is_empty()
                || options.particle_2d_subemitter_actions.is_some()
            {
                return Err("--nav-state-report requires the standard fixed-step capture without external replay inputs".into());
            }
            if [&options.capture, &options.nav_query_plan, &options.hub_result, &options.physics_2d_joints_state, &options.camera_follow_report,
                &options.platformer_state_report, &options.sprite_skin_report, &options.particle_2d_collision_report, &options.particle_2d_subemitters_report,
                &options.particles_3d_report].into_iter().flatten().any(|path| me_project::same_absolute_path(path, report))
            {
                return Err("--nav-state-report requires a distinct output path".into());
            }
        } else if options.nav_query_plan.is_some() {
            return Err("--nav-query-plan requires --nav-state-report".into());
        }
        if options.animator_step_events.is_some() {
            if options.capture.is_none() || options.benchmark.is_some() || options.audio_report.is_some()
                || options.physics_3d_joints_replay.is_some() || options.static_mesh_lod_plan.is_some()
            {
                return Err("--animator-step-events requires a standard fixed-step headless capture".into());
            }
            if options.event_script.is_some() || !options.clicks.is_empty() {
                return Err("--animator-step-events numbers --frames only and conflicts with Canvas replay".into());
            }
        }
        options.plain_capture &= options.capture.is_some();
        if options.particle_2d_gpu.is_some() && (options.nographics || options.is_headless()) {
            return Err("--particle-2d-gpu requires a desktop window".into());
        }
        if options.profiler_listen.is_some() && (options.nographics || options.is_headless()) {
            return Err("--profiler-listen requires a desktop window".into());
        }
        options.explicit_viewport = explicit_viewport;
        Ok(Some(options))
    }

    pub fn cooked_physics_report_flag(&self) -> Option<&'static str> {
        if self.rigidbody_2d_interpolation_report.is_some() { Some("--rigidbody-2d-interpolation-report") }
        else if self.physics_2d_mvp_report.is_some() { Some("--physics-2d-mvp-report") }
        else { None }
    }

    fn has_replay_output(&self) -> bool { self.physics_2d_one_way_report.is_some() || self.capture.is_some() || self.animator_blend_tree_1d_trace.is_some() || self.particle_2d_collision_report.is_some() || self.particle_2d_subemitters_report.is_some() || self.frame_debug_capture.is_some() || self.platformer_state_report.is_some() || self.camera_follow_report.is_some() || self.physics_3d_joints_replay.is_some() || self.animated_tiles_report.is_some() || self.audio_report.is_some() || self.screen_reader_replay.is_some() || self.localization_replay.is_some() || self.cooked_physics_report_flag().is_some() }

    fn validate_gpu_profile(&self, frames: Option<u32>) -> Result<(), String> {
        if let Some(depth) = self.gpu_profile_max_in_flight {
            if self.gpu_profile_report.is_none() || self.gpu_profile_sync || self.benchmark_overhead {
                return Err("--gpu-profile-max-in-flight requires --gpu-profile-report without --gpu-profile-sync or --benchmark-overhead".into());
            }
            if depth > me_render::gpu_profiler::GPU_PROFILER_HISTORY {
                return Err("--gpu-profile-max-in-flight exceeds the profiler history capacity".into());
            }
        }
        if self.gpu_profile_sync && (self.gpu_profile_report.is_none() || self.benchmark_overhead) {
            return Err("--gpu-profile-sync requires --gpu-profile-report without --benchmark-overhead".into());
        }
        if self.gpu_profile_report.is_none() {
            return if self.benchmark_overhead { Err("--benchmark-overhead requires --gpu-profile-report".into()) } else { Ok(()) };
        }
        if self.has_replay_output() || self.audio_capture.is_some() || self.static_mesh_lod_plan.is_some()
            || self.camera_follow_report.is_some() || self.physics_2d_joints_state.is_some() || self.sprite_skin_report.is_some()
            || self.event_script.is_some() || !self.clicks.is_empty() || self.benchmark.is_some()
        {
            return Err("--gpu-profile-report requires a standalone fixed-frame run without capture or input replay options".into());
        }
        if frames == Some(0) { return Err("--gpu-profile-report requires at least one frame".into()); }
        if self.benchmark_overhead && (frames.is_some() || self.no_gpu_timestamps || [self.width, self.height] != [1280, 720]) {
            return Err("--benchmark-overhead uses a fixed 1280x720 three-mode schedule; omit --frames and --no-gpu-timestamps".into());
        }
        Ok(())
    }

    pub fn is_headless(&self) -> bool { self.gpu_profile_report.is_some() || self.audio_capture.is_some() || self.has_replay_output() }
}

fn unsigned_integer(value: OsString, flag: &str) -> Result<u32, String> {
    value.to_str().and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{flag} requires a non-negative 32-bit integer, got {value:?}"))
}

fn dimension(value: OsString, flag: &str) -> Result<u32, String> {
    value.to_str().and_then(|value| value.parse().ok()).filter(|&size| size > 0)
        .ok_or_else(|| format!("{flag} requires a positive integer, got {value:?}"))
}

fn click_position(value: OsString) -> Result<Vec2, String> {
    let position = value.to_str().and_then(|value| {
        let (x, y) = value.split_once(',')?;
        let point = Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?);
        point.is_finite().then_some(point)
    });
    position.ok_or_else(|| format!("--simulate-click requires finite coordinates X,Y, got {value:?}"))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod audio_report_args_tests {
    use super::*;

    #[test]
    fn audio_report_works_with_cli_and_fixed_host_environment() {
        let cli = Options::parse_with_audio_report(["--nographics", "--audio-report", "audio.json"].map(OsString::from), None).unwrap().unwrap();
        assert!(cli.is_headless());
        assert!(cli.capture.is_none());
        assert_eq!(cli.audio_report.as_deref(), Some(std::path::Path::new("audio.json")));
        let legacy = Options::parse_with_audio_report(
            ["--nographics", "--out", "proof", "--frames", "600"].map(OsString::from), Some("proof/audio-ue.json".into()),
        ).unwrap().unwrap();
        assert!(legacy.is_headless());
        assert_eq!(legacy.audio_report.as_deref(), Some(std::path::Path::new("proof/audio-ue.json")));
        assert_eq!(legacy.frames, 600);
    }

    #[test]
    fn audio_report_rejects_incompatible_modes_and_non_report_destinations() {
        for args in [["--audio-report", "scene.mscene.ron", "--project", "."], ["--audio-report", "audio.json", "--frame-debug-capture", "debug"]] {
            assert!(Options::parse_with_audio_report(args.map(OsString::from), None).is_err());
        }
    }
}

#[cfg(test)]
mod remote_profiler_args_tests {
    use super::*;

    #[test]
    fn profiler_listen_parses_address_and_rejects_headless_modes() {
        let cli = Options::parse_with_audio_report(["--profiler-listen", "127.0.0.1:19870"].map(OsString::from), None).unwrap().unwrap();
        assert_eq!(cli.profiler_listen.as_deref(), Some("127.0.0.1:19870"));
        assert!(!cli.is_headless());
        assert!(!cli.plain_capture);

        for args in [
            ["--headless-capture", "out.png", "--profiler-listen", "127.0.0.1:19870"].as_slice(),
            ["--nographics", "--out", "tmp", "--profiler-listen", "127.0.0.1:19870"].as_slice(),
        ] {
            let Err(err) = Options::parse_with_audio_report(args.iter().copied().map(OsString::from), None) else {
                panic!("expected error for {args:?}");
            };
            assert_eq!(err, "--profiler-listen requires a desktop window", "unexpected error for {args:?}: {err}");
        }
    }

    #[test]
    fn profiler_listen_rejects_missing_empty_and_duplicate_values() {
        for args in [
            &["--profiler-listen"][..],
            &["--profiler-listen", "   "][..],
            &["--profiler-listen", "127.0.0.1:19870", "--profiler-listen", "127.0.0.1:19871"][..],
            &["--profiler-listen", "--nographics"][..],
        ] {
            assert!(Options::parse_with_audio_report(args.iter().copied().map(OsString::from), None).is_err(), "accepted {args:?}");
        }
    }
}
