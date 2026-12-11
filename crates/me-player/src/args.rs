use crate::physics_3d_joints_replay::ReplayCase;
use me_base::Vec2;
use me_scene::particle_subemitter_evidence::{ACTIONS, Budgets, COLLISION_QUERY_BUDGET, SESSION_CAPACITY, STEP_BUDGET};
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N] [--no-gpu-timestamps]]
                 [--animator-step-events JSON]
                 [--nographics --scene FIXTURE --animator-blend-tree-1d-trace DIR]
                 [--nographics --scene FIXTURE --animator-blend-tree-2d-directional-trace DIR]
                 [--nographics --scene FIXTURE --animator-override-layer-trace DIR]
                 [--static-mesh-lod-plan JSON]
                 [--frames N] [--particle-2d-collision-report JSON]
                 [--particles-3d-report JSON]
                 [--particle-2d-subemitters-report JSON --scene PATH]
                 [--particle-2d-subemitter-actions JSON]
                 [--particle-2d-subemitter-step-budget N] [--particle-2d-session-capacity N]
                 [--particle-2d-collision-query-budget N]
                 [[--simulate-click X,Y]... | --canvas-event-script RON]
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
--nav-state-report RON requires --headless-capture and records F0, acceptance steps and the final step.
--nav-query-plan RON adds named start/goal/options queries at F0 to the navigation report.
Frame Debugger writes report.ron and preview.png (default: last step).
Animated Tiles writes F00 through F60 and frames.json from one continuous replay.
Platformer state reports read the live scene after the last fixed step.
BenchmarkRun uses the 2560x1440 offscreen target, with a single PNG after sampling.
Each script entry advances one fixed step. Frame([...]) groups events into that step.
StepMs(N) advances the unscaled Canvas input clock.
Clicks and script pointer events use top-left physical pixels.";

pub struct Options {
    pub project: PathBuf,
    pub explicit_project: bool,
    pub input_overrides: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub capture: Option<PathBuf>,
    pub animator_blend_tree_1d_trace: Option<PathBuf>,
    pub animator_step_events: Option<PathBuf>,
    pub sprite_skin_report: Option<PathBuf>,
    pub canvas_sprite_swap_report: Option<PathBuf>,
    pub frame_debug_capture: Option<PathBuf>,
    pub static_mesh_lod_plan: Option<PathBuf>,
    pub replay_step: Option<u32>,
    pub no_gpu_timestamps: bool,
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
    pub nav_state_report: Option<PathBuf>,
    pub nav_query_plan: Option<PathBuf>,
    pub camera_follow_report: Option<PathBuf>,
    pub camera_polygon_replay: Option<PathBuf>,
    pub particle_2d_collision_report: Option<PathBuf>,
    pub particle_2d_prewarm_report: Option<PathBuf>,
    pub particles_3d_report: Option<PathBuf>,
    pub particle_2d_subemitters_report: Option<PathBuf>,
    pub particle_2d_subemitter_actions: Option<PathBuf>,
    pub particle_2d_budgets: Budgets,
    pub audio_report: Option<PathBuf>,
    pub audio_capture: Option<PathBuf>,
    pub audio_capture_actions: Option<PathBuf>,
    pub audio_capture_report: Option<PathBuf>,
    pub camera_follow_lifecycle_check: bool,
    pub clicks: Vec<Vec2>,
    pub event_script: Option<PathBuf>,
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
            input_overrides: None,
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            animator_blend_tree_1d_trace: None,
            animator_step_events: None,
            sprite_skin_report: None,
            canvas_sprite_swap_report: None,
            frame_debug_capture: None,
            static_mesh_lod_plan: None,
            replay_step: None,
            no_gpu_timestamps: false,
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
            nav_state_report: None,
            nav_query_plan: None,
            camera_follow_report: None,
            camera_polygon_replay: None,
            particle_2d_collision_report: None,
            particle_2d_prewarm_report: None,
            particles_3d_report: None,
            particle_2d_subemitters_report: None,
            particle_2d_subemitter_actions: None,
            particle_2d_budgets: Budgets::default(),
            audio_report,
            audio_capture: None,
            audio_capture_actions: None,
            audio_capture_report: None,
            camera_follow_lifecycle_check: false,
            clicks: Vec::new(),
            event_script: None,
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
                "--nav-state-report" => options.nav_state_report = Some(value()?.into()),
                "--nav-query-plan" => options.nav_query_plan = Some(value()?.into()),
                "--sprite-skin-report" => options.sprite_skin_report = Some(value()?.into()),
                "--animator-step-events" => options.animator_step_events = Some(value()?.into()),
                "--canvas-sprite-swap-report" => options.canvas_sprite_swap_report = Some(value()?.into()),
                "--animator-blend-tree-1d-trace" | "--animator-blend-tree-2d-directional-trace" | "--animator-sub-state-machine-2d-trace" | "--animator-override-layer-trace" => {
                    let dir = value()?;
                    if dir.is_empty() || options.animator_blend_tree_1d_trace.is_some() { return Err(format!("{flag} requires one output directory")); }
                    options.animator_blend_tree_1d_trace = Some(dir.into());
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
                "--particle-2d-subemitters-report" => options.particle_2d_subemitters_report = Some(value()?.into()),
                ACTIONS => {
                    if options.particle_2d_subemitter_actions.is_some() { return Err(format!("duplicate {ACTIONS}")); }
                    options.particle_2d_subemitter_actions = Some(value()?.into());
                }
                STEP_BUDGET | SESSION_CAPACITY | COLLISION_QUERY_BUDGET => options.particle_2d_budgets.set(flag, unsigned_integer(value()?, flag)?)?,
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
                "--no-gpu-timestamps" => options.no_gpu_timestamps = true,
                "--nographics" => options.nographics = true,
                "--out" => output_dir = Some(value()?.into()),
                "--animated-tiles-report" => {
                    let dir = value()?;
                    if dir.is_empty() { return Err("--animated-tiles-report requires an output directory".into()); }
                    options.animated_tiles_report = Some(dir.into());
                }
                "--simulate-click" => options.clicks.push(click_position(value()?)?),
                "--canvas-event-script" | "--event-script" => options.event_script = Some(value()?.into()),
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
            if u64::from(frames.unwrap_or(options.frames)) > me_scene::particle_prewarm_evidence::LAST_FRAME || options.event_script.is_some() || !options.clicks.is_empty() || warmup.is_some() || samples.is_some() {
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
            (true, Some(dir)) if options.capture.is_none() => options.capture = Some(dir.join("player.png")),
            (true, Some(_)) => return Err("--nographics --out conflicts with --headless-capture".into()),
            (true, None) if options.audio_report.is_none() && options.animated_tiles_report.is_none() && options.physics_3d_joints_replay.is_none()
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
            if options.no_gpu_timestamps { return Err("--no-gpu-timestamps requires --frame-debug-capture".into()); }
        }
        if options.event_script.is_some() && !options.clicks.is_empty() {
            return Err("--canvas-event-script conflicts with --simulate-click".into());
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
        if options.animator_blend_tree_1d_trace.is_some() {
            let scene = options.scene.as_deref().ok_or("--animator-blend-tree-1d-trace requires --scene FIXTURE")?;
            me_scene::animation_2d::blend_tree_evidence::Replay::for_scene(scene)?;
            if options.capture.is_some() || options.frame_debug_capture.is_some() || options.static_mesh_lod_plan.is_some()
                || options.audio_report.is_some() || options.cooked_physics_report_flag().is_some() || options.physics_3d_joints_replay.is_some()
                || options.animated_tiles_report.is_some() || options.screen_reader_replay.is_some() || options.camera_follow_report.is_some()
                || options.platformer_state_report.is_some() || options.particle_2d_collision_report.is_some() || options.particle_2d_subemitters_report.is_some()
                || frames.is_some() || options.event_script.is_some() || !options.clicks.is_empty()
            {
                return Err("--animator-blend-tree-1d-trace requires its own fixed-step schedule and output directory".into());
            }
        }
        if let Some(frames) = frames { options.frames = frames; }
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
        Ok(Some(options))
    }

    pub fn cooked_physics_report_flag(&self) -> Option<&'static str> {
        if self.rigidbody_2d_interpolation_report.is_some() { Some("--rigidbody-2d-interpolation-report") }
        else if self.physics_2d_mvp_report.is_some() { Some("--physics-2d-mvp-report") }
        else { None }
    }

    fn has_replay_output(&self) -> bool { self.capture.is_some() || self.animator_blend_tree_1d_trace.is_some() || self.particle_2d_collision_report.is_some() || self.particle_2d_subemitters_report.is_some() || self.frame_debug_capture.is_some() || self.platformer_state_report.is_some() || self.camera_follow_report.is_some() || self.physics_3d_joints_replay.is_some() || self.animated_tiles_report.is_some() || self.audio_report.is_some() || self.screen_reader_replay.is_some() || self.localization_replay.is_some() || self.cooked_physics_report_flag().is_some() }

    pub fn is_headless(&self) -> bool { self.audio_capture.is_some() || self.has_replay_output() }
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
mod tests {
    use super::*;

    #[test]
    fn parses_action_replay_and_explicit_overrides() {
        let options = parse(&["--headless-capture", "frame.png", "--event-script", "reopen-k.ron", "--input-overrides", "local save/f16.ron"]).unwrap().unwrap();
        assert_eq!(options.event_script.as_deref(), Some(std::path::Path::new("reopen-k.ron")));
        assert_eq!(options.input_overrides.as_deref(), Some(std::path::Path::new("local save/f16.ron")));
        assert!(parse(&["--input-overrides", "--nographics"]).is_err());
    }

    fn parse(args: &[&str]) -> Result<Option<Options>, String> {
        Options::parse_with_audio_report(args.iter().map(OsString::from), None)
    }

    #[test]
    fn headless_audio_capture_selects_audio_only_mode() {
        let options = parse(&["--headless-audio-capture", "out/take.WAV", "--frames", "12"]).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frames, 12);
        assert_eq!(options.audio_capture, Some(PathBuf::from("out/take.WAV")));
        assert!(parse(&["--nographics", "--headless-audio-capture", "take.wav"]).is_ok());
        for args in [
            &["--headless-audio-capture", "--frames", "1"][..],
            &["--headless-audio-capture", "take.png"],
            &["--headless-audio-capture", "take.wav", "--frames", "-1"],
            &["--headless-audio-capture", "take.wav", "--headless-capture"],
            &["--headless-audio-capture", "take.wav", "--audio-report", "report.json"],
        ] {
            assert!(parse(args).is_err(), "accepted {args:?}");
        }
    }

    #[test]
    fn fixed_step_audio_capture_pairs_distinct_json_paths() {
        let capture = ["--headless-audio-capture", "take.wav"];
        let actions = ["--audio-capture-actions", "actions.json"];
        let report = ["--audio-capture-report", "report.json"];
        let options = parse(&[capture, actions, report].concat()).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.audio_capture_actions, Some("actions.json".into()));
        assert_eq!(options.audio_capture_report, Some("report.json".into()));
        assert!(parse(&[actions, report].concat()).is_err());
        assert!(parse(&[capture, actions].concat()).is_err());
        assert!(parse(&[capture, report].concat()).is_err());
        assert!(parse(&[capture, actions, ["--audio-capture-report", "./actions.json"]].concat()).is_err());
    }

    #[test]
    fn particles_3d_report_requires_a_distinct_json_and_normal_headless_schedule() {
        let missing = parse(&["--particles-3d-report", "--headless-capture"]).err().unwrap();
        assert!(missing.contains(".json output file"), "{missing}");
        assert!(parse(&["--particles-3d-report", "frame.txt"]).err().unwrap().contains(".json output file"));
        assert!(parse(&["--particles-3d-report", "frame.json", "--frames", "0"]).err().unwrap().contains("requires --headless-capture"));
        assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "./frame.json"]).err().unwrap().contains("distinct output path"));
        #[cfg(windows)]
        assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "FRAME.JSON"]).err().unwrap().contains("distinct output path"));
        assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "image.png", "--simulate-click", "1,2"])
            .err().unwrap().contains("continuous --frames N"));
        let options = parse(&["--particles-3d-report", "frame.JSON", "--headless-capture", "image.png", "--frames", "0"]).unwrap().unwrap();
        assert_eq!((options.frames, options.particles_3d_report), (0, Some("frame.JSON".into())));
    }

    #[test]
    fn rigidbody_2d_interpolation_report_requires_cooked_project_and_headless_schedule() {
        let replay = ["--rigidbody-2d-interpolation-report", "evidence/player"];
        let args = [&replay[..], &["--nographics", "--project", "cooked"]].concat();
        let options = parse(&args).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.rigidbody_2d_interpolation_report, Some("evidence/player".into()));
        assert_eq!([options.width, options.height], me_scene::rigidbody_2d_interpolation_probe::OUTPUT_SIZE);
        assert!(parse(&[&replay[..], &["--nographics"]].concat()).is_err());
        assert!(parse(&[&replay[..], &["--project", "cooked"]].concat()).is_err());
        assert!(parse(&[&args[..], &["--frames", "1"]].concat()).is_err());
        assert!(parse(&[&args[..], &["--headless-capture", "frame.png"]].concat()).is_err());
    }

    #[test]
    fn physics_2d_mvp_report_uses_only_the_cooked_startup_scene() {
        let args = ["--nographics", "--project", "cooked", "--physics-2d-mvp-report", "evidence/player.json"];
        let options = parse(&args).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.physics_2d_mvp_report, Some("evidence/player.json".into()));
        assert!(parse(&args[1..]).is_err());
        assert!(parse(&[&args[..], &["--scene", "other.mscene.bin"]].concat()).is_err());
        assert!(parse(&[&args[..], &["--rigidbody-2d-interpolation-report", "other"]].concat()).is_err());
    }

    #[test]
    fn aspect_probe_report_requires_capture_script_and_json_path() {
        let probe = ["--headless-capture", "player.png", "--canvas-event-script", "probe.ron", "--canvas-aspect-report"];
        let options = parse(&[&probe[..], &["frame.json"]].concat()).unwrap().unwrap();
        assert_eq!(options.canvas_aspect_report, Some("frame.json".into()));
        assert_eq!(options.frames, 0);
        assert!(parse(&[&probe[..], &["frame.png"]].concat()).is_err());
        assert!(parse(&["--canvas-aspect-report", "frame.json", "--canvas-event-script", "probe.ron"]).is_err());
        assert!(parse(&["--canvas-aspect-report", "frame.json", "--headless-capture", "player.png"]).is_err());
    }

    #[test]
    fn screen_reader_replay_is_headless_and_requires_both_paths() {
        let flags = ["--canvas-screen-reader-script", "replay.ron", "--canvas-screen-reader-report", "report.json"];
        for graphics in [&[][..], &["--nographics"][..]] {
            let options = parse(&[&flags[..], graphics].concat()).unwrap().unwrap();
            assert!(options.is_headless());
            assert_eq!(options.frames, 0);
            let replay = options.screen_reader_replay.unwrap();
            assert_eq!(replay.script, PathBuf::from("replay.ron"));
            assert_eq!(replay.report, PathBuf::from("report.json"));
            assert!(!replay.evidence);
        }
        assert!(parse(&flags[..2]).is_err());
        assert!(parse(&flags[2..]).is_err());
        assert!(parse(&["--canvas-screen-reader-evidence"]).is_err());
        assert!(parse(&[&flags[..], &["--canvas-event-script", "input.ron"]].concat()).is_err());
    }

    #[test]
    fn animated_tiles_report_uses_one_exclusive_sixty_step_replay() {
        let options = parse(&["--animated-tiles-report", "proof", "--nographics", "--width", "320", "--height", "180"]).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.animated_tiles_report, Some(PathBuf::from("proof")));
        assert_eq!((options.frames, options.width, options.height), (60, 320, 180));
        assert!(options.capture.is_none());

        let base = ["--nographics", "--animated-tiles-report", "proof"];
        for extra in [
            &["--out", "cold"][..], &["--headless-capture", "cold.png"], &["--frames", "0"],
            &["--canvas-event-script", "inputs.ron"], &["--frame-debug-capture", "graph"], &["--simulate-click", "1,1"],
            &["--camera-follow-report", "camera.json"],
        ] {
            assert!(parse(&base.into_iter().chain(extra.iter().copied()).collect::<Vec<_>>()).is_err(), "{extra:?}");
        }
        assert!(parse(&["--animated-tiles-report", "proof"]).is_err());
        assert!(parse(&["--nographics", "--animated-tiles-report", ""]).is_err());
        assert!(parse(&["--nographics", "--animated-tiles-report"]).is_err());
        assert!(parse(&["--nographics", "--animated-tiles-report", "proof", "--frames", "60"]).is_ok());
        let with_out = parse(&["--nographics", "--out", "proof", "--animated-tiles-report", "proof"]).unwrap().unwrap();
        assert!(with_out.capture.is_none());
        assert_eq!(with_out.animated_tiles_report, Some(PathBuf::from("proof")));

        let cold = parse(&["--nographics", "--out", "cold", "--frames", "0"]).unwrap().unwrap();
        assert_eq!(cold.capture, Some(PathBuf::from("cold").join("player.png")));
        assert_eq!(cold.frames, 0);
        assert!(cold.animated_tiles_report.is_none());
    }

    #[test]
    fn frame_debug_defaults_to_last_step_and_timestamp_detection() {
        let options = parse(&["--frame-debug-capture", "debug output"]).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frame_debug_capture, Some(PathBuf::from("debug output")));
        assert_eq!(options.replay_step, None);
        assert!(!options.no_gpu_timestamps);
    }

    #[test]
    fn frame_debug_and_normal_capture_can_share_fixed_steps() {
        let options = parse(&["--headless-capture", "normal.png", "--frame-debug-capture", "debug", "--replay-step", "0", "--no-gpu-timestamps", "--frames", "0"]).unwrap().unwrap();
        assert_eq!(options.capture, Some(PathBuf::from("normal.png")));
        assert_eq!(options.replay_step, Some(0));
        assert_eq!(options.frames, 0);
        assert!(options.no_gpu_timestamps);
    }

    #[test]
    fn frame_debug_rejects_missing_and_invalid_values() {
        for (args, expected) in [
            (&["--frame-debug-capture"][..], "--frame-debug-capture requires a value"),
            (&["--frame-debug-capture", ""][..], "requires an output directory"),
            (&["--frame-debug-capture", "--no-gpu-timestamps"][..], "--frame-debug-capture requires a value"),
            (&["--frame-debug-capture", "debug", "--replay-step"][..], "--replay-step requires a value"),
            (&["--frame-debug-capture", "debug", "--replay-step", "-1"][..], "requires a non-negative 32-bit integer"),
            (&["--frame-debug-capture", "debug", "--replay-step", "4294967296"][..], "requires a non-negative 32-bit integer"),
        ] {
            assert!(parse(args).err().unwrap().contains(expected));
        }
    }

    #[test]
    fn frame_debug_modifiers_require_frame_debug_capture() {
        assert_eq!(parse(&["--headless-capture", "--replay-step", "0"]).err().unwrap(), "--replay-step requires --frame-debug-capture");
        assert_eq!(parse(&["--no-gpu-timestamps"]).err().unwrap(), "--no-gpu-timestamps requires --frame-debug-capture");
    }

    #[test]
    fn static_mesh_lod_plan_uses_the_headless_capture_and_replay_flags() {
        let options = parse(&["--static-mesh-lod-plan", "plan.json", "--headless-capture", "frame.png", "--frame-debug-capture", "debug", "--replay-step", "0"]).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.static_mesh_lod_plan.as_deref(), Some(std::path::Path::new("plan.json")));
        assert_eq!(options.replay_step, Some(0));
        assert!(parse(&["--static-mesh-lod-plan", "plan.json"]).is_err());
        assert!(parse(&["--static-mesh-lod-plan", "plan.json", "--headless-capture", "frame.png", "--frames", "0"]).is_err());
    }

    #[test]
    fn platformer_accepts_spec_benchmark_and_zero_step_report() {
        let options = parse(&["--project", "test project", "--scene", "assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron",
            "--width", "2560", "--height", "1440", "--warmup-frames", "120", "--bench-frames", "600", "--headless-capture", "final.png"]).unwrap().unwrap();
        assert_eq!(options.benchmark, Some(BenchmarkFrames { warmup: 120, samples: 600 }));
        assert_eq!(options.capture, Some(PathBuf::from("final.png")));
        let options = parse(&["--platformer-state-report", "f0.json", "--frames", "0", "--canvas-event-script", "input.ron"]).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frames, 0);
        assert_eq!(options.event_script, Some(PathBuf::from("input.ron")));
        assert_eq!(options.platformer_state_report, Some(PathBuf::from("f0.json")));
    }

    #[test]
    fn platformer_rejects_invalid_benchmark_combinations() {
        let base = ["--headless-capture", "final.png", "--width", "2560", "--height", "1440"];
        for (tail, error) in [
            (&["--warmup-frames", "120"][..], "must be supplied together"),
            (&["--warmup-frames", "120", "--bench-frames", "0"][..], "positive integer"),
            (&["--warmup-frames", "4294967295", "--bench-frames", "1"][..], "exceeds a 32-bit integer"),
            (&["--warmup-frames", "120", "--bench-frames", "600", "--frames", "0"][..], "conflicts with --frames"),
            (&["--warmup-frames", "120", "--bench-frames", "600", "--height", "720"][..], "2560x1440 target"),
            (&["--platformer-state-report", "final.png"][..], "distinct output paths"),
        ] {
            assert!(parse(&[&base[..], tail].concat()).err().unwrap().contains(error));
        }
    }

    #[test]
    fn normal_capture_keeps_optional_path_and_animation_steps() {
        let options = parse(&["--headless-capture", "--frames", "7", "--simulate-click", "1,2"]).unwrap().unwrap();
        assert_eq!(options.capture, Some(PathBuf::from("tmp/docs-artifacts/M1/player_pbr.png")));
        assert_eq!(options.frames, 7);
        assert_eq!(options.clicks, [Vec2::new(1.0, 2.0)]);
    }

    #[test]
    fn subemitter_report_accepts_zero_step_and_rejects_other_replay_modes() {
        let base = ["--particle-2d-subemitters-report", "proof.json", "--scene", "case.mscene.ron"];
        let options = parse(&[&base[..], &["--nographics", "--frames", "0", STEP_BUDGET, "2", SESSION_CAPACITY, "0", COLLISION_QUERY_BUDGET, "0"]].concat())
            .unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frames, 0);
        assert!(options.capture.is_none());
        assert!(!options.particle_2d_budgets.is_default());
        for extra in [
            &["--canvas-event-script", "events.ron"][..], &["--simulate-click", "1,1"], &["--particle-2d-collision-report", "proof.json"],
            &["--canvas-screen-reader-script", "events.ron", "--canvas-screen-reader-report", "reader.json"],
            &[STEP_BUDGET, "4097"], &[STEP_BUDGET, "1", STEP_BUDGET, "2"],
        ] {
            assert!(parse(&[&base[..], extra].concat()).is_err(), "{extra:?}");
        }
        assert!(parse(&base[..2]).is_err());
        assert!(parse(&[STEP_BUDGET, "2"]).is_err());
        assert!(parse(&[&base[..], &["--particle-2d-collision-report", "old.json"]].concat()).is_ok());
        let legacy = parse(&["--particle-2d-collision-report", "old.json", "--frames", "0"]).unwrap().unwrap();
        assert!(legacy.is_headless());
        assert!(legacy.particle_2d_subemitters_report.is_none());
    }
}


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
