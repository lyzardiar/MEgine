//! MEngine v2 Desktop Player (`me-player`).
//! Runs a scene in a native window or captures it to PNG in a background process.

#[cfg(any(test, feature = "qa-harness"))]
mod animation_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod animator_step_events;
#[cfg(any(test, feature = "qa-harness"))]
mod animated_tiles_report;
#[cfg(any(test, feature = "qa-harness"))]
mod gpu_profile_runner;
mod startup_profile;
mod args;
#[cfg(any(test, feature = "qa-harness"))]
mod audio_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod audio_report;
mod audio_session;
mod canvas;
#[cfg(any(test, feature = "qa-harness"))]
mod camera_follow_report;
#[cfg(any(test, feature = "qa-harness"))]
mod frame_debug_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod nav_state_report;
#[cfg(any(test, feature = "qa-harness"))]
mod virtual_camera_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas_alpha_hit;
#[cfg(feature = "canvas-layout-replay")]
mod headless_canvas_layout_flush;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_canvas_pixel_snap;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_inline_sprites;
#[cfg(any(test, feature = "qa-harness"))]
mod headless_screen_reader;
#[cfg(any(test, feature = "qa-harness"))]
mod localization_replay;
mod legacy_scene;
mod canvas_events;
mod action_input;
mod canvas_input;
mod native_canvas;
mod native_surface;
mod package_root;
#[cfg(windows)]
mod package_abi;
#[cfg(windows)]
mod native_screen_reader;
mod screen_reader_tree;
mod presentation;
mod timeline_assets;
mod window_settings;
#[cfg(any(test, feature = "qa-harness"))]
mod platformer_benchmark;
#[cfg(any(test, feature = "qa-harness"))]
mod platformer_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_joints_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_one_way_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod area_force_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod buoyancy_effector_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod relative_joint_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod surface_effector_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod constant_force_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod box_cast_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod capsule_cast_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod overlap_point_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod collider_distance_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_3d_capture;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_3d_joints_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_2d_mvp_report;
#[cfg(any(test, feature = "qa-harness"))]
mod rigidbody_2d_interpolation_report;
#[cfg(any(test, feature = "qa-harness"))]
mod composite_collider_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod particle_noise_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod particle_limit_velocity_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod particle_script_emit_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod physics_read_2d_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod particles_3d_report;
#[cfg(any(test, feature = "qa-harness"))]
mod polygon_collider_replay;
#[cfg(any(test, feature = "qa-harness"))]
#[path = "../../me-editor/src/edge_collider_2d_verification_args.rs"]
mod edge_collider_2d_verification_args;
#[cfg(any(test, feature = "qa-harness"))]
mod edge_collider_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod sprite_mask_evidence;
#[cfg(any(test, feature = "qa-harness"))]
mod sprite_swap_replay;
#[cfg(any(test, feature = "qa-harness"))]
mod line_renderer_2d_evidence;
#[cfg(any(test, feature = "qa-harness"))]
mod trail_evidence;
#[cfg(any(test, feature = "qa-harness"))]
mod script_execution_priority;
#[cfg(any(test, feature = "qa-harness"))]
mod qa_cli;
mod scene_switch;
mod session;
mod tilemap_capture;
mod remote_profiler;
mod remote_profiler_loop;
mod wave11_runtime;
mod wave12_runtime;
mod wave13_runtime;
mod window_app;

use args::{Options, USAGE};
#[cfg(any(test, feature = "qa-harness"))]
use headless_capture::capture;
use me_gpu::wgpu;
use me_platform::redraw_pacer::RedrawPacer;
use me_project::frame_pacing::ProjectFramePacing;
use me_project::{ProjectError, Role, StartupReporter};
use me_script::frame_pacing_api::FramePacingRuntime;
use native_canvas::NativeCanvasInput;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use qa_cli::{create_output_parent, dispatch_qa_cli, write_png};
#[cfg(test)]
use me_ecs::LocalTransform;
#[cfg(test)]
use me_project::Project;
#[cfg(test)]
use std::path::Path;
#[cfg(test)]
pub(crate) use session::{build_app, load_app_scene, new_player_app_with_audio};
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use session::{
    begin_player_session_with_audio, begin_player_session_with_roots, load_app, new_player_app,
    prepare_player_startup, read_player_scene, restore_player_scene,
};
pub(crate) use session::{
    PlayerStartup, begin_player_session, end_player_session,
    prepare_player_startup_profiled, sync_camera_follow_viewport,
};
use startup_profile::StartupProfile;
use std::process::ExitCode;
use std::time::Instant;
pub(crate) use window_app::{PlayerUserEvent, PlayerWindowApp, portrait_window_size};

fn run(process_started: Instant) -> me_project::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(not(feature = "canvas-layout-replay"))]
    if args.iter().any(|arg| arg == "--verify-canvas-layout-flush") {
        return Err(ProjectError::new("InvalidArgument", "--verify-canvas-layout-flush requires the canvas-layout-replay feature"));
    }
    #[cfg(feature = "canvas-layout-replay")]
    if let Some(path) = me_ui_bridge::canvas_layout_flush_replay::output_arg(&args) {
        return path
            .map_err(str::to_owned)
            .and_then(headless_canvas_layout_flush::run)
            .map_err(|error| ProjectError::new("CanvasLayoutFlushVerificationFailed", error));
    }
    if args == ["--engine-info"] {
        me_project::print_engine_info(Role::Player);
        return Ok(());
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if let Some(result) = dispatch_qa_cli(&args) {
        return result;
    }
    let Some(mut options) = Options::parse(args).map_err(|err| ProjectError::new("InvalidArgument", err))? else {
        println!("{USAGE}");
        return Ok(());
    };
    let executable_dir = std::env::current_exe().ok().and_then(|path| path.parent().map(package_root::resolve));
    let local_project = options.explicit_project
        || options.project.join(me_project::PROJECT_FILE).is_file()
        || options.project.join(me_platform::action_model::INPUT_ACTIONS_PATH).is_file();
    if !local_project && let Some(directory) = &executable_dir && directory.join("build-manifest.ron").is_file() {
        options.project = directory.clone();
    }
    me_base::telemetry::init_application_log(false, me_base::telemetry::player_log_path(), std::io::stdout);
    let mut reporter = StartupReporter::new(options.hub_result.clone(), Role::Player, &options.project, options.scene.as_deref())?;
    let overrides_dir = executable_dir.as_deref().filter(|_| !local_project);
    let mut profile = match StartupProfile::start(&options, process_started) {
        Ok(profile) => profile,
        Err(error) => return publish_failure(&mut reporter, ProjectError::new("InvalidArgument", error)),
    };
    profile.mark("arguments");
    let PlayerStartup {
        mut app,
        project,
        #[cfg(any(test, feature = "qa-harness"))]
        scene,
        #[cfg(not(any(test, feature = "qa-harness")))]
        scene: _,
        legacy,
        script_entry,
        canvas_project,
    } = match prepare_player_startup_profiled(
        &options,
        &mut reporter,
        overrides_dir,
        options.is_headless() || options.nographics,
        &mut profile,
    ) {
        Ok(prepared) => prepared,
        Err(err) => {
            drop(profile);
            return publish_failure(&mut reporter, err);
        }
    };
    #[cfg(any(test, feature = "qa-harness"))]
    if let Some(output) = &options.audio_capture {
        let trace = options.audio_capture_actions.as_deref().zip(options.audio_capture_report.as_deref());
        let result = audio_capture::run(&mut app, &project, script_entry, output, options.frames, trace);
        end_player_session(&mut app);
        return match result {
            Ok(()) => reporter.ready(),
            Err(error) => publish_failure(&mut reporter, ProjectError::new("AudioCaptureFailed", error)),
        };
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if let Some(output) = &options.audio_report {
        let result = audio_report::run(&mut app, &project, scene.as_deref(), script_entry, output, [options.width, options.height]);
        end_player_session(&mut app);
        return match result {
            Ok(()) => reporter.ready(),
            Err(error) => publish_failure(&mut reporter, ProjectError::new("AudioReportFailed", error)),
        };
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if options.gpu_profile_report.is_some() {
        if let Err(err) = gpu_profile_runner::run(app, &project, scene.as_deref(), legacy.as_deref(), script_entry, &options, profile) {
            return publish_failure(&mut reporter, ProjectError::new("CaptureFailed", err));
        }
        return reporter.ready();
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if options.is_headless() {
        let result = if let Some(output) = &options.rigidbody_2d_interpolation_report {
            rigidbody_2d_interpolation_report::run(&mut app, &project, scene.as_deref(), script_entry, &options, output)
        } else if let Some(output) = &options.physics_2d_mvp_report {
            physics_2d_mvp_report::run(&mut app, &project, scene.as_deref(), script_entry, output)
        } else if let Some((case, report)) = &options.physics_3d_joints_replay {
            physics_3d_joints_replay::run(&mut app, &project, legacy.as_deref(), script_entry, &options, *case, report)
        } else {
            capture(&mut app, &project, scene.as_deref(), legacy.as_deref(), script_entry, &options, profile)
        };
        end_player_session(&mut app);
        if let Err(err) = result.and_then(|()| headless_capture::finish_replay_exit(&mut app.world)) {
            return publish_failure(&mut reporter, ProjectError::new("CaptureFailed", err));
        }
        if reporter.requested() && let Some(path) = &options.capture && !path.is_file() {
            return publish_failure(&mut reporter, ProjectError::at("CaptureFailed", path, "no frame written"));
        }
        return reporter.ready();
    }
    if options.nographics {
        if let Err(err) = begin_player_session(&mut app, &project, script_entry) {
            return publish_failure(&mut reporter, ProjectError::new("SceneCorruptOrUnsupported", err));
        }
        app.tick_fixed_once();
        end_player_session(&mut app);
        return reporter.ready();
    }
    let frame_pacing = match ProjectFramePacing::load(&project) {
        Ok(settings) => settings,
        Err(error) => return publish_failure(&mut reporter, error),
    };
    app.world.insert_resource(FramePacingRuntime(frame_pacing));
    let portrait_reference = if canvas_project && !options.explicit_viewport {
        me_ui_bridge::first_active_overlay(&mut app.world)
            .and_then(|root| app.world.get::<me_scene::CanvasScaler>(root))
            .filter(|s| s.scale_mode != me_scene::CanvasScaleMode::ConstantPixelSize)
            .map(|s| s.reference_resolution.map(|side| side.round() as u32))
            .filter(|[w, h]| *w >= 64 && *h > *w && *h <= 16384)
    } else {
        None
    };
    let launch_window = match window_settings::LaunchWindow::load(&project, &options, portrait_reference) {
        Ok(window) => window,
        Err(error) => return publish_failure(&mut reporter, error),
    };
    let event_loop = match me_platform::input::build_touch_event_loop::<PlayerUserEvent>() {
        Ok(loop_) => loop_,
        Err(err) => return publish_failure(&mut reporter, ProjectError::new("GraphicsInitFailed", err.to_string())),
    };
    let mut runner = PlayerWindowApp {
        launch_window,
        no_gpu_timestamps: options.no_gpu_timestamps,
        profiler_loop: remote_profiler_loop::RemoteProfilerLoop::new(options.profiler_listen),
        particle_2d_gpu: options.particle_2d_gpu,
        app,
        project,
        legacy_scene: legacy,
        script_entry,
        reporter,
        canvas: None,
        canvas_input: NativeCanvasInput::default(),
        window: None,
        gpu: None,
        #[cfg(windows)]
        screen_reader: None,
        event_proxy: event_loop.create_proxy(),
        surface: None,
        surface_config: None,
        window_capture: None,
        presentation: None,
        last_frame: None,
        error: None,
        redraw_pacer: RedrawPacer::default(),
        vsync_mode: wgpu::PresentMode::AutoVsync,
    };
    let result = event_loop.run_app(&mut runner).map_err(|err| ProjectError::new("GraphicsInitFailed", err.to_string()));
    end_player_session(&mut runner.app);
    runner.reporter.finish_window(runner.error.map_or(result, Err))
}

fn publish_failure(reporter: &mut StartupReporter, error: ProjectError) -> me_project::Result<()> {
    if let Err(err) = reporter.failed(&error) {
        eprintln!("{err}");
    }
    Err(error)
}

fn main() -> ExitCode {
    match run(Instant::now()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("me-player: {err}");
            ExitCode::from(if err.is_activity_conflict() {
                5
            } else if err.code == "NoEnabledStartupScene" {
                3
            } else {
                1
            })
        }
    }
}

#[cfg(test)]
mod tests;
