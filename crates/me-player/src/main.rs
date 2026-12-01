//! MEngine v2 Desktop Player (`me-player`).
//! Runs a scene in a native window or captures it to PNG in a background process.

mod animation_capture;
mod args;
mod canvas;
mod camera_follow_report;
mod frame_debug_capture;
mod legacy_scene;
mod canvas_events;
mod canvas_input;
mod native_canvas;
mod presentation;
mod platformer_benchmark;
mod platformer_capture;
mod physics_joints_capture;
mod tilemap_capture;

use args::{Options, USAGE};
use canvas::PlayerCanvas;
use canvas_events::{CanvasEvent, ScriptFrame, load_event_script};
use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::{PhysicsPlugin, sync_bodies_and_colliders_2d};
use me_render::{
    Camera3D, DirectionalLight, FrameTarget, MeshRenderer, PointLight, RenderPlugin,
};
use me_project::{Project, ProjectError, Role, StartupReporter};
use me_scene::{load_scene_bin, load_scene_ron};
use me_scene::animation_2d::AnimationPlugin2D;
use me_scene::camera_follow_2d::{CameraFollow2DPlugin, begin_play_camera_follow_2d};
use me_script::ScriptPlugin;
use me_ui_bridge::{CanvasRuntime, GameUiBridgePlugin};
use native_canvas::NativeCanvasInput;
use presentation::{HEADLESS_FORMAT, Presentation};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

fn load_app(project: &Path, scene_path: Option<&Path>) -> Result<App, String> {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(PhysicsPlugin).add_plugin(me_scene::tilemap_physics::TilemapPhysicsPlugin).add_plugin(ScriptPlugin).add_plugin(CameraFollow2DPlugin).add_plugin(GameUiBridgePlugin).add_plugin(AnimationPlugin2D).add_plugin(me_vfx::ParticlePlugin2D).add_plugin(me_anim::AnimPlugin);
    if let Some(path) = scene_path.filter(|path| !legacy_scene::is_legacy(path)) {
        let path = project.join(path);
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
        let load = match name {
            _ if name.ends_with(".mscene.ron") => load_scene_ron,
            _ if name.ends_with(".mscene.bin") => load_scene_bin,
            _ => return Err(format!("expected a .mscene, .mscene.ron or .mscene.bin scene: {}", path.display())),
        };
        let scene = load(&path).map_err(|err| format!("load scene {}: {err}", path.display()))?;
        me_scene::format::try_restore_scene_snapshot(&mut app.world, &scene).map_err(|error| error.to_string())?;
        me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, project, None).map_err(|error| error.to_string())?;
        tilemap_capture::preflight(project, &path, &mut app.world)?;
    } else if scene_path.is_none() {
        spawn_demo(&mut app);
    }
    Ok(app)
}

fn begin_player_session(app: &mut App, project: &Path, script_entry: Option<String>) -> Result<(), String> {
    let scripts = me_script::ScriptSessionOptions::player(project, script_entry).with_adapter(me_scene::SceneScriptHost);
    me_script::begin_play_session(&mut app.world, scripts).map_err(|error| error.to_string())?;
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
    me_scene::tilemap_physics::set_tilemap_physics_project(&mut app.world, project, 0);
    sync_bodies_and_colliders_2d(&mut app.world);
    if app.world.query::<&me_vfx::ParticleSystem2D>().iter(&app.world).next().is_some() {
        app.world.run_system_once(me_ecs::propagate_transforms_system).map_err(|error| error.to_string())?;
    }
    me_vfx::initialize_particle_simulation_2d(&mut app.world).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
fn build_app(project: &Path, scene_path: Option<&Path>, script_entry: Option<String>) -> Result<App, String> {
    let mut app = load_app(project, scene_path)?;
    begin_player_session(&mut app, project, script_entry)?;
    Ok(app)
}

fn sync_camera_follow_viewport(app: &mut App, size: [u32; 2], texture_limit: u32) {
    if let Some(mut viewport) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
        viewport.target_size = size;
        viewport.max_texture_side = texture_limit;
    }
}

fn spawn_demo(app: &mut App) {
    // Camera looking at origin from (3.2, 2.2, 5.2)
    let eye = Vec3::new(3.2, 2.2, 5.2);
    let rot = Quat::from_rotation_y(0.55) * Quat::from_rotation_x(-0.35);
    app.world.spawn((
        Camera3D::default(),
        LocalTransform::from_trs(eye, rot, Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight {
            color: [1.0, 0.95, 0.85],
            intensity: 3.5,
            cast_shadows: true,
        },
        LocalTransform::from_trs(
            Vec3::ZERO,
            Quat::from_rotation_y(-0.6) * Quat::from_rotation_x(-0.85),
            Vec3::ONE,
        ),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        PointLight {
            color: [0.3, 0.65, 1.0],
            intensity: 14.0,
            range: 10.0,
        },
        LocalTransform::from_translation(Vec3::new(-2.2, 1.8, 2.0)),
        WorldTransform::IDENTITY,
    ));
    // Ground plane
    app.world.spawn((
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.42, 0.44, 0.48, 1.0],
            metallic: 0.05,
            roughness: 0.75,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    // PBR metallic sphere
    app.world.spawn((
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.92, 0.42, 0.22, 1.0],
            metallic: 0.85,
            roughness: 0.22,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(-1.0, 0.6, 0.0)),
        WorldTransform::IDENTITY,
    ));
    // Stylized Toon cube
    app.world.spawn((
        MeshRenderer {
            mesh_id: 0,
            base_color: [0.25, 0.75, 0.92, 1.0],
            metallic: 0.1,
            roughness: 0.4,
            shading_model: 1,
            ..Default::default()
        },
        LocalTransform::from_trs(
            Vec3::new(1.2, 0.55, 0.2),
            Quat::from_rotation_y(0.45),
            Vec3::ONE,
        ),
        WorldTransform::IDENTITY,
    ));
}

struct PlayerWindowApp {
    app: App,
    project: PathBuf,
    legacy_scene: Option<PathBuf>,
    script_entry: Option<String>,
    width: u32,
    height: u32,
    canvas: Option<PlayerCanvas>,
    canvas_input: NativeCanvasInput,
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    presentation: Option<Presentation>,
    last_frame: Option<Instant>,
    error: Option<String>,
    reporter: StartupReporter,
}

impl ApplicationHandler for PlayerWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine v2 Player")
            .with_inner_size(winit::dpi::PhysicalSize::new(self.width, self.height));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => { self.error = Some(err.to_string()); event_loop.exit(); return; }
        };
        let size = window.inner_size();
        let (gpu, surface) = match GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window)) {
            Ok(gpu) => gpu,
            Err(err) => { self.error = Some(err.to_string()); event_loop.exit(); return; }
        };
        let mut canvas = match PlayerCanvas::new(&mut self.app, size.width, size.height, window.scale_factor() as f32, gpu.device.limits().max_texture_dimension_2d) {
            Ok(canvas) => canvas,
            Err(err) => {
                self.error = Some(err);
                event_loop.exit();
                return;
            }
        };
        if let Err(err) = begin_player_session(&mut self.app, &self.project, self.script_entry.take()) {
            self.error = Some(err);
            event_loop.exit();
            return;
        }
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .expect("surface supported by adapter");
        config.format = format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let presentation = match Presentation::new(&mut self.app, Arc::clone(&gpu), format, &self.project, self.legacy_scene.as_deref()) {
            Ok(presentation) => presentation,
            Err(err) => {
                self.error = Some(err);
                event_loop.exit();
                return;
            }
        };

        begin_play_camera_follow_2d(&mut self.app.world);
        canvas.refresh(&mut self.app);
        canvas.report_focus(&self.app);
        self.canvas_input.attach(&window);
        window.request_redraw();
        self.canvas = Some(canvas);
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        self.presentation = Some(presentation);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if self.error.is_some() {
                    self.last_frame = None;
                    return;
                }
                if let (Some(window), Some(gpu), Some(surface), Some(cfg), Some(presentation), Some(canvas)) =
                    (&self.window, &self.gpu, &self.surface, &mut self.surface_config, &mut self.presentation, &mut self.canvas)
                {
                    let now = Instant::now();
                    let delta = self.last_frame.replace(now).map_or(0.0, |last| now.duration_since(last).as_secs_f32());
                    if let Err(err) = self.canvas_input.flush_frame(window, canvas, &mut self.app, delta) {
                        self.error = Some(err);
                        event_loop.exit();
                        return;
                    }
                    if window.is_minimized() == Some(true) {
                        self.last_frame = None;
                        return;
                    }
                    let [width, height] = canvas.target_size();
                    if width == 0 || height == 0 { self.last_frame = None; return; }
                    if [cfg.width, cfg.height] != [width, height] {
                        cfg.width = width;
                        cfg.height = height;
                        surface.configure(&gpu.device, cfg);
                    }
                    canvas.tick(&mut self.app, delta);
                    canvas.report_focus(&self.app);
                    self.canvas_input.sync_window(window, &self.app);
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let target = FrameTarget { color: &view, depth: None, size: [cfg.width, cfg.height], format: cfg.format };
                        if let Err(err) = presentation.render(&mut self.app, gpu, target) {
                            self.error = Some(err);
                            event_loop.exit();
                            return;
                        }
                        gpu.queue.present(frame);
                        if let Err(err) = self.reporter.ready() {
                            self.error = Some(err.to_string());
                            event_loop.exit();
                        }
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            event => {
                if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
                    if matches!(&event, WindowEvent::Resized(size) if size.width == 0 || size.height == 0)
                        || matches!(&event, WindowEvent::Occluded(true)) { self.last_frame = None; }
                    let resize = matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. });
                    self.canvas_input.handle(window, canvas, &mut self.app, event);
                    if resize { window.request_redraw(); }
                }
            }
        }
    }
}

fn capture(app: &mut App, project: &Path, scene: Option<&Path>, legacy: Option<&Path>, script_entry: Option<String>, options: &Options) -> Result<(), String> {
    let benchmark_scene = scene.is_some_and(|path| path.ends_with(platformer_capture::BENCHMARK_SCENE));
    if options.benchmark.is_some() && !benchmark_scene {
        return Err("benchmark requires assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron".into());
    }
    let report_platformer = options.platformer_state_report.is_some() || (options.capture.is_some()
        && (benchmark_scene || scene.is_some_and(|path| path.ends_with(platformer_capture::MAIN_SCENE))));
    let mut script_exceptions = Vec::new();
    let frames = if let Some(script) = &options.event_script {
        load_event_script(script)?
    } else {
        options.clicks.iter().flat_map(|click| {
            let position = Some(click.to_array());
            [true, false].map(|pressed| ScriptFrame { events: vec![CanvasEvent::left(position, pressed)], ..Default::default() })
        }).collect()
    };
    let config = GpuDeviceConfig { disable_timestamp_query: options.no_gpu_timestamps, ..Default::default() };
    let gpu = GpuDevice::new_headless(config).map_err(|err| format!("initialize headless GPU: {err}"))?;
    let setup = |app: &mut App, script_entry| -> Result<_, String> {
        let canvas = PlayerCanvas::new(app, options.width, options.height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        begin_player_session(app, project, script_entry)?;
        let presentation = Presentation::new(app, Arc::clone(&gpu), HEADLESS_FORMAT, project, legacy)?;
        begin_play_camera_follow_2d(&mut app.world);
        if options.frames == 0 || options.camera_follow_report.is_some() { canvas.refresh(app); }
        Ok((canvas, presentation))
    };
    let (mut canvas, mut presentation) = setup(app, script_entry.clone())?;
    if report_platformer && options.benchmark.is_none() { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    if let Some(bench) = options.benchmark {
        return platformer_benchmark::run(app, &canvas, &mut presentation, &gpu, options, bench, || {
            let mut replay = load_app(project, scene)?;
            let (canvas, presentation) = setup(&mut replay, script_entry)?;
            Ok((replay, canvas, presentation))
        });
    }
    let mut follow_samples = Vec::new();
    let mut sample_follow = |app: &mut App, canvas: &PlayerCanvas| -> Result<(), String> {
        if options.camera_follow_report.is_some() {
            camera_follow_report::check_scripts(app)?;
            follow_samples.push(camera_follow_report::sample(app, canvas.target_size(), gpu.device.limits().max_texture_dimension_2d)?);
        }
        Ok(())
    };
    sample_follow(app, &canvas)?;
    let mut fixed_steps = 0u64;
    let mut follow_lifecycle = options.camera_follow_lifecycle_check.then(camera_follow_report::LifecycleCheck::default);
    for step in 1..=options.frames {
        if let Some(lifecycle) = follow_lifecycle.as_mut() { lifecycle.before_step(app, step)?; }
        fixed_steps += u64::from(canvas.tick_fixed(app));
        sample_follow(app, &canvas)?;
        if report_platformer { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    }
    let scripted = options.event_script.is_some();
    if scripted { canvas.report_step(app, 0); } else { canvas.report_focus(app); }
    for (index, frame) in frames.into_iter().enumerate() {
        let old_size = canvas.target_size();
        canvas.apply_frame(app, frame.events, 0.0, &[], None)?;
        for check in frame.checks { check.verify(app, &canvas, &mut presentation, &gpu, options.capture.as_deref())?; }
        let [width, height] = canvas.target_size();
        if [width, height] != old_size {
            let [old_width, old_height] = old_size;
            println!("Canvas resize: {old_width}x{old_height} -> {width}x{height}");
        }
        fixed_steps += u64::from(canvas.tick_fixed(app));
        sample_follow(app, &canvas)?;
        if scripted { canvas.report_step(app, index + 1); } else { canvas.report_focus(app); }
        if report_platformer { platformer_capture::take_script_exceptions(app, &mut script_exceptions); }
    }
    let [width, height] = canvas.target_size();
    if let Some(dir) = &options.frame_debug_capture {
        presentation.capture_frame_debug(app, &gpu, [width, height], options.replay_step, dir)?;
    }
    let mut render_evidence = None;
    if let Some(path) = &options.capture {
        if width == 0 || height == 0 {
            println!("me-player headless capture suspended ({width}x{height})");
        } else {
            let (rgba, stats) = presentation.capture(app, &gpu, width, height)?;
            write_png(path, &rgba, width, height)?;
            let scene = app.world.resource::<me_render::ExtractedScene>();
            tilemap_capture::report_adapter(scene, &gpu);
            tilemap_capture::report_frame(scene, &gpu, &stats);
            animation_capture::report(app, &presentation);
            if let Some(report) = &options.sprite_skin_report {
                animation_capture::report_skin(app, &presentation, &gpu, report)?;
            }
            presentation::report_particles(app, fixed_steps);
            println!("me-player headless capture OK -> {} ({width}x{height}, draws={}, mean_luma={:.3})", path.display(), stats.draw_count, stats.mean_luma);
            if report_platformer {
                let probes = platformer_capture::pixel_probes(app, &rgba, [width, height], gpu.device.limits().max_texture_dimension_2d);
                render_evidence = Some((stats, probes));
            }
        }
    }
    if let Some(path) = &options.physics_2d_joints_state {
        physics_joints_capture::write(app, path, fixed_steps, [width, height])?;
    }
    if let Some(path) = &options.camera_follow_report {
        platformer_capture::write_json(path, &serde_json::json!({"samples": follow_samples}))?;
    }
    if report_platformer {
        let mut state = platformer_capture::snapshot(app)?;
        state["script_exceptions"] = serde_json::json!(script_exceptions);
        if let Some((stats, probes)) = render_evidence {
            platformer_capture::add_render_evidence(&mut state, stats.frame_2d, width, height, f64::from(stats.mean_luma) * 255.0);
            state["render"]["pixel_probes"] = probes;
        }
        if let Some(path) = &options.platformer_state_report { platformer_capture::write_json(path, &state)?; }
        println!("Platformer Player state: {state}");
    }
    Ok(())
}

fn create_output_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
    }
    Ok(())
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    create_output_parent(path)?;
    image::save_buffer_with_format(path, rgba, width, height, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|err| format!("save {}: {err}", path.display()))
}

fn run() -> me_project::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["--engine-info"] {
        me_project::print_engine_info(Role::Player);
        return Ok(());
    }
    let Some(options) = Options::parse(args).map_err(|err| ProjectError::new("InvalidArgument", err))? else {
        println!("{USAGE}");
        return Ok(());
    };
    me_base::init_telemetry(false);
    let mut reporter = StartupReporter::new(options.hub_result.clone(), Role::Player, &options.project, options.scene.as_deref())?;
    let prepared = (|| {
        let project = options.project.canonicalize().map_err(|err| ProjectError::at("ProjectMissing", &options.project, err))?;
        if !project.is_dir() {
            return Err(ProjectError::at("ProjectUnreadable", &project, "expected a directory"));
        }
        let manifest = std::fs::symlink_metadata(project.join(me_project::PROJECT_FILE));
        let (scene, script_entry) = if reporter.requested() || !matches!(manifest, Err(err) if err.kind() == std::io::ErrorKind::NotFound) {
            let project = Project::open(&project)?;
            let selected = options.scene.as_deref().unwrap_or(Path::new(&project.manifest.startup_scene));
            // Project::scene validates path containment for both scene formats. Its legacy format is currently marked Editor-only.
            let role = if legacy_scene::is_legacy(selected) { Role::Editor } else { Role::Player };
            let scene = project.scene(options.scene.as_deref(), role, false)?;
            reporter.resolved(&project, &scene)?;
            (Some(scene.absolute), Some(project.manifest.script_entry))
        } else {
            let scene = options.scene.clone().or_else(|| {
                let default = PathBuf::from("scenes/Main.mscene.ron");
                (options.nographics && project.join(&default).is_file()).then_some(default)
            });
            (scene, me_project::conventional_script_entry(&project))
        };
        let app = load_app(&project, scene.as_deref()).map_err(|err| ProjectError::new("SceneLoadFailed", err))?;
        let legacy = scene.as_deref().filter(|path| legacy_scene::is_legacy(path)).map(|path| project.join(path));
        Ok((app, project, scene, legacy, script_entry))
    })();
    let (mut app, project, scene, legacy, script_entry) = match prepared {
        Ok(prepared) => prepared,
        Err(err) => return publish_failure(&mut reporter, err),
    };
    if options.is_headless() {
        let result = capture(&mut app, &project, scene.as_deref(), legacy.as_deref(), script_entry, &options);
        me_script::end_play_session(&mut app.world);
        if let Err(err) = result {
            return publish_failure(&mut reporter, ProjectError::new("CaptureFailed", err));
        }
        if reporter.requested() && let Some(path) = &options.capture && !path.is_file() {
            return publish_failure(&mut reporter, ProjectError::at("CaptureFailed", path, "no frame written"));
        }
        return reporter.ready();
    }
    let event_loop = match EventLoop::new() {
        Ok(loop_) => loop_,
        Err(err) => return publish_failure(&mut reporter, ProjectError::new("GraphicsInitFailed", err.to_string())),
    };
    let mut runner = PlayerWindowApp {
        app, project, legacy_scene: legacy, script_entry, width: options.width, height: options.height, reporter,
        canvas: None, canvas_input: NativeCanvasInput::default(), window: None, gpu: None,
        surface: None, surface_config: None, presentation: None, last_frame: None, error: None,
    };
    let result = event_loop.run_app(&mut runner).map_err(|err| err.to_string());
    me_script::end_play_session(&mut runner.app.world);
    match result.err().or(runner.error) {
        Some(err) => publish_failure(&mut runner.reporter, ProjectError::new("GraphicsInitFailed", err)),
        None => Ok(()),
    }
}

fn publish_failure(reporter: &mut StartupReporter, error: ProjectError) -> me_project::Result<()> {
    if let Err(err) = reporter.failed(&error) { eprintln!("{err}"); }
    Err(error)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("me-player: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_app::Time;
    use me_base::Vec2;
    use me_physics::{PhysicsWorld2D, QueryFilter2D};
    use me_scene::SceneName;

    #[test]
    fn skinning_3d_build_app_rejects_active_missing_model_before_scripts() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let mut world = me_ecs::World::new();
        world.spawn((LocalTransform::IDENTITY, me_render::SkinnedMesh3D { model_path: "assets/Missing.glb".into(), ..Default::default() }));
        let scene = me_scene::capture_scene_document(&mut world, "Missing");
        let path = stage.path().join("Missing.mscene.bin");
        me_scene::save_scene_bin(&path, &scene).unwrap();
        let error = build_app(stage.path(), Some(&path), Some("unreachable.js".into())).err().unwrap();
        assert!(error.contains("ModelMissing") && error.contains("Missing.glb"), "{error}");
    }

    #[test]
    fn typescript_fixture_runs_four_uninstrumented_player_frames() {
        const SCENE: &str = "assets/script-debugger-mvp/scenes/Main.mscene.ron";
        const MOVER: &str = "assets/script-debugger-mvp/Scripts/DebugMover.ts";
        const HELPER: &str = "assets/script-debugger-mvp/Scripts/MathHelper.js";
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let project = stage.path();
        for asset in [SCENE, MOVER, HELPER] {
            let relative = Path::new(asset);
            std::fs::create_dir_all(project.join(relative.parent().unwrap())).unwrap();
            std::fs::copy(source.join(asset), project.join(asset)).unwrap();
            std::fs::copy(source.join(format!("{asset}.meta")), project.join(format!("{asset}.meta"))).unwrap();
        }
        std::fs::copy(source.join("assets/script-debugger-mvp/meproject.ron"), project.join(me_project::PROJECT_FILE)).unwrap();
        let manifest = Project::open(project).unwrap();
        let scene = manifest.scene(None, Role::Player, false).unwrap();
        let mut app = build_app(&manifest.root, Some(&scene.absolute), Some(manifest.manifest.script_entry)).unwrap();
        let actor = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "DebugActor").unwrap().0;
        let hud = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "HudStatusText").unwrap().0;
        assert_eq!(app.world.get::<me_scene::UiText>(hud).unwrap().text, "TS:Edit");
        assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [-2.0, 0.0, 0.0]);
        for frame in 1..=4 {
            app.tick_fixed_once();
            assert_eq!(app.world.get::<me_scene::UiText>(hud).unwrap().text, format!("TS:F{frame}:D0.25"));
            assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [-2.0 + 0.25 * frame as f32, 0.0, 0.0]);
        }
        assert!(app.world.non_send_mut::<me_script::ScriptHost>().drain_logs().is_empty());
        let cache = std::fs::read_dir(project.join("Library/Cache/scripts")).unwrap();
        let js = cache.map(|entry| entry.unwrap().path()).find(|path| path.extension().is_some_and(|ext| ext == "mjs")).unwrap();
        assert!(!std::fs::read_to_string(js).unwrap().contains("__me_hit"));
        me_script::end_play_session(&mut app.world);
    }

    #[test]
    fn loaded_scene_is_queryable_before_first_tick() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scene = Path::new("assets/physics-2d-mvp/scenes/Main.mscene.ron");
        let app = build_app(&project, Some(scene), None).unwrap();
        let time = app.world.resource::<Time>();
        assert_eq!((time.frame_count, time.fixed_steps_this_frame, time.fixed_accumulator), (0, 0, 0.0));
        let hits = app.world.resource::<PhysicsWorld2D>().raycast_all(Vec2::new(-3.0, 4.5), Vec2::NEG_Y, 10.0, true, QueryFilter2D::default());
        let names: Vec<_> = hits.iter().map(|hit| app.world.get::<SceneName>(hit.entity).unwrap().0.as_str()).collect();
        assert_eq!(names, ["Dynamic_Crate", "Static_Floor"]);
        assert!((hits[0].toi - 1.0).abs() < 1e-5);
    }
}
