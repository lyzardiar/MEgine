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
mod scene_switch;
mod tilemap_capture;
mod remote_profiler;
mod remote_profiler_loop;
mod wave11_runtime;
mod wave12_runtime;
mod wave13_runtime;

use args::{Options, USAGE};
use canvas::PlayerCanvas;
#[cfg(any(test, feature = "qa-harness"))]
use headless_capture::capture;
use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_ecs::bevy_ecs::query::Or;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::{PhysicsPlugin, sync_bodies_and_colliders_2d};
use me_render::{
    Camera3D, DirectionalLight, MeshRenderer, PointLight, RenderPlugin,
};
use me_project::{Project, ProjectError, Role, StartupReporter};
use me_project::frame_pacing::ProjectFramePacing;
use me_platform::redraw_pacer::RedrawPacer;
use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene::animation_2d::AnimationPlugin2D;
use me_scene::camera_follow_2d::{CameraFollow2DPlugin, begin_play_camera_follow_2d};
use me_script::{ScriptPlugin, frame_pacing_api::FramePacingRuntime};
use me_ui_bridge::{CanvasRuntime, GameUiBridgePlugin};
use native_canvas::NativeCanvasInput;
use presentation::Presentation;
use startup_profile::StartupProfile;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

fn new_player_app(headless: bool) -> App {
    new_player_app_with_audio(me_audio::AudioPlugin { headless })
}

fn new_player_app_with_audio(audio: impl me_app::Plugin) -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(PhysicsPlugin).add_plugin(me_scene::tilemap_physics::TilemapPhysicsPlugin).add_plugin(ScriptPlugin).add_plugin(CameraFollow2DPlugin).add_plugin(GameUiBridgePlugin).add_plugin(me_scene::ScenePlugin).add_plugin(AnimationPlugin2D).add_plugin(me_scene::SceneParticlePlugin2D).add_plugin(me_anim::AnimPlugin).add_plugin(audio);
    me_scene::register_ragdoll_3d_systems(&mut app);
    app.add_plugin(me_scene::SceneParticlePlugin3D);
    app.add_systems(me_app::Stage::First, scene_switch::frame_boundary);
    app.add_systems(me_app::Stage::First, wave11_runtime::terrain_collider_sync_system);
    me_render::tilemap::register_tile_animation_clock(&mut app);
    app
}

#[cfg(any(test, feature = "qa-harness"))]
fn load_app(project: &Path, scene_path: Option<&Path>, headless: bool) -> Result<App, String> {
    load_app_scene(new_player_app(headless), project, scene_path)
}

#[cfg(any(test, feature = "qa-harness"))]
fn load_app_scene(app: App, project: &Path, scene_path: Option<&Path>) -> Result<App, String> {
    load_app_scene_profiled(app, project, scene_path, &mut StartupProfile::default())
}

fn load_app_scene_profiled(mut app: App, project: &Path, scene_path: Option<&Path>, profile: &mut StartupProfile) -> Result<App, String> {
    profile.mark("app_plugins");
    if let Some(path) = scene_path.filter(|path| !legacy_scene::is_legacy(path)) {
        let path = project.join(path);
        let mut scene = read_player_scene(&path)?;
        if path.to_string_lossy().ends_with(".mscene.ron") {
            me_scene::scene_switch::prepare_scene_prefabs(project, &mut scene).map_err(|error| format!("load scene {}: {error}", path.display()))?;
        }
        profile.mark("scene_read");
        restore_player_scene_profiled(&mut app, project, &path, &scene, profile)?;
    } else if scene_path.is_none() {
        spawn_demo(&mut app);
        profile.mark("demo");
    }
    Ok(app)
}

fn read_player_scene(path: &Path) -> Result<me_scene::SceneAsset, String> {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let load = match name {
        _ if name.ends_with(".mscene.ron") => load_scene_ron,
        _ if name.ends_with(".mscene.bin") => load_scene_bin,
        _ => return Err(format!("expected a .mscene, .mscene.ron or .mscene.bin scene: {}", path.display())),
    };
    load(path).map_err(|err| format!("load scene {}: {err}", path.display()))
}

#[cfg(any(test, feature = "qa-harness"))]
fn restore_player_scene(app: &mut App, project: &Path, path: &Path, scene: &me_scene::SceneAsset) -> Result<(), String> {
    restore_player_scene_profiled(app, project, path, scene, &mut StartupProfile::default())
}

fn restore_player_scene_profiled(app: &mut App, project: &Path, path: &Path, scene: &me_scene::SceneAsset, profile: &mut StartupProfile) -> Result<(), String> {
    let materials = me_scene::physics_material_2d::RuntimeSource::prepare(project, Some(scene))?;
    audio_session::reset_for_scene(&mut app.world, project, scene.audio_startup_snapshot)?;
    profile.mark("materials_audio");
    me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|error| error.to_string())?;
    timeline_assets::load_timeline_directors(&mut app.world, project);
    wave12_runtime::on_scene_loaded(&mut app.world, project);
    wave13_runtime::on_scene_loaded(&mut app.world, project);
    materials.apply(&mut app.world, project);
    me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
    profile.mark("ecs_restore");
    me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, project, None).map_err(|error| error.to_string())?;
    profile.mark("skinning");
    me_scene::particle_modules_3d::sync_project(&mut app.world, project, 0)?;
    presentation::prepare_shared_sprite_parts(&mut app.world, project)?;
    tilemap_capture::preflight(project, path, &mut app.world)?;
    app.world.insert_resource(presentation::InitialReflectionProbeScene(path.to_owned()));
    profile.mark("scene_preflight");
    Ok(())
}

fn begin_player_session(app: &mut App, project: &Path, script_entry: Option<String>) -> Result<(), String> {
    begin_player_session_with_audio(app, project, script_entry, None)
}

fn begin_player_session_with_audio(app: &mut App, project: &Path, script_entry: Option<String>, audio_copy: Option<&Path>) -> Result<(), String> {
    begin_player_session_with_roots(app, project, script_entry, audio_copy, project)
}

fn begin_player_session_with_roots(app: &mut App, project: &Path, script_entry: Option<String>, audio_copy: Option<&Path>, writable: &Path) -> Result<(), String> {
    let physics_layers = me_scene::load_project_physics_layers(project).map_err(|error| error.to_string())?;
    let data = me_script::ScriptAssetSources::from_project(project)?;
    let needs_localization = script_entry.as_deref().is_some_and(|entry| !entry.is_empty())
        || app.world.contains_resource::<me_script::SceneSwitchQueue>()
        || me_ui_bridge::canvas_localization::has_localization_demand(&mut app.world, project);
    if needs_localization {
        me_ui_bridge::canvas_localization::install(&mut app.world, project, Some(writable), false);
    } else {
        me_ui_bridge::canvas_localization::install_empty(&mut app.world, project, Some(writable), false);
    }
    action_input::begin(&mut app.world, project)?;
    me_render::TrailRuntime2D::begin_session(&mut app.world);
    me_render::tilemap::reset_tile_animation_clock(&mut app.world);
    me_scene::tilemap_physics::set_tilemap_physics_project(&mut app.world, project, 0);
    app.world.insert_resource(physics_layers);
    sync_bodies_and_colliders_2d(&mut app.world);
    wave11_runtime::sync_terrain_colliders(&mut app.world);
    me_physics::sync_bodies_and_colliders_3d(&mut app.world);
    audio_session::begin(app, project, audio_copy)?;
    let scripts = me_script::ScriptSessionOptions::player(project, script_entry).with_adapter(me_scene::SceneScriptHost);
    me_vfx::begin_particle_script_emit_session_2d(&mut app.world);
    me_vfx::begin_particle_playback_3d(&mut app.world);
    app.world.insert_resource(data);
    let result = initialize_player_session(app, scripts);
    if result.is_err() {
        app.world.remove_resource::<me_script::ScriptAssetSources>();
        me_vfx::reset_particle_simulation_2d(&mut app.world);
        me_vfx::reset_particle_simulation_3d(&mut app.world);
    }
    result
}

fn initialize_player_session(app: &mut App, scripts: me_script::ScriptSessionOptions) -> Result<(), String> {
    me_script::begin_play_session(&mut app.world, scripts).map_err(|error| error.to_string())?;
    #[cfg(any(test, feature = "qa-harness"))]
    if app.world.remove_resource::<physics_read_2d_replay::StartupProbe>().is_some() {
        me_scene::physics_read_2d_replay::apply_awake_request(app);
    }
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
    me_scene::format::start_scene_timelines(&mut app.world);
    // Commit startup script and Canvas writes to the initial physics poses.
    sync_bodies_and_colliders_2d(&mut app.world);
    wave11_runtime::sync_terrain_colliders(&mut app.world);
    me_physics::sync_bodies_and_colliders_3d(&mut app.world);
    if app.world.query_filtered::<me_ecs::Entity, Or<(me_ecs::With<me_vfx::ParticleSystem2D>, me_ecs::With<me_vfx::ParticleSystem3D>)>>().iter(&app.world).next().is_some() {
        app.world.run_system_once(me_ecs::propagate_transforms_system).map_err(|error| error.to_string())?;
    }
    me_vfx::initialize_particle_simulation_2d(&mut app.world).map_err(|error| error.to_string())?;
    me_vfx::initialize_particle_simulation_3d(&mut app.world).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
fn build_app(project: &Path, scene_path: Option<&Path>, script_entry: Option<String>) -> Result<App, String> {
    let mut app = load_app(project, scene_path, true)?;
    begin_player_session(&mut app, project, script_entry)?;
    let assets = me_scene::animation_2d::AnimationAssets2D::load(&mut app.world, project)?;
    me_scene::animation_2d::AnimationRuntime2D::begin(&mut app.world, assets);
    me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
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
        me_audio::AudioListener::default(),
        LocalTransform::from_trs(eye, rot, Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight {
            color: [1.0, 0.95, 0.85],
            intensity: 3.5,
            cast_shadows: true,
            ..Default::default()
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

fn native_present_mode(backend: wgpu::Backend, vendor: u32, available: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    // On Windows/NVIDIA Vulkan the auto-vsync path can retain OS handles
    // after each presentation. Prefer the editor's tear-free mailbox path
    // on affected adapters when it is actually supported by the surface.
    if cfg!(windows) && backend == wgpu::Backend::Vulkan && vendor == 0x10de
        && available.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::AutoVsync
    }
}

#[test]
fn player_present_requires_supported_windows_nvidia_mailbox() {
    use wgpu::{Backend, PresentMode::*};
    assert_eq!(native_present_mode(Backend::Vulkan, 0x10de, &[Fifo]), AutoVsync);
    assert_eq!(native_present_mode(Backend::Dx12, 0x10de, &[Mailbox]), AutoVsync);
    assert_eq!(native_present_mode(Backend::Vulkan, 0x1002, &[Mailbox]), AutoVsync);
    assert_eq!(native_present_mode(Backend::Vulkan, 0x10de, &[Fifo, Mailbox]),
        if cfg!(windows) { Mailbox } else { AutoVsync });
}

struct PlayerWindowApp {
    app: App,
    project: PathBuf,
    legacy_scene: Option<PathBuf>,
    script_entry: Option<String>,
    no_gpu_timestamps: bool,
    profiler_loop: remote_profiler_loop::RemoteProfilerLoop,
    particle_2d_gpu: presentation::ParticleGpu2DSelection,
    launch_window: window_settings::LaunchWindow,
    canvas: Option<PlayerCanvas>,
    canvas_input: NativeCanvasInput,
    #[cfg(windows)]
    screen_reader: Option<native_screen_reader::WindowScreenReader>,
    event_proxy: EventLoopProxy<PlayerUserEvent>,
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    window_capture: Option<me_gpu::NativeWindowCapture>,
    presentation: Option<Presentation>,
    last_frame: Option<Instant>,
    redraw_pacer: RedrawPacer,
    vsync_mode: wgpu::PresentMode,
    error: Option<ProjectError>,
    reporter: StartupReporter,
}

enum PlayerUserEvent {
    StartupFailed,
    #[cfg(windows)]
    ScreenReader(native_screen_reader::Event),
}

impl PlayerWindowApp {
    fn fail_graphics(&mut self, event_loop: &ActiveEventLoop, error: impl Into<String>) {
        self.error.get_or_insert_with(|| ProjectError::new("GraphicsInitFailed", error));
        event_loop.exit();
    }
}

impl ApplicationHandler<PlayerUserEvent> for PlayerWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
            if let Err(error) = self.canvas_input.handle(window, canvas, &mut self.app, WindowEvent::Focused(window.has_focus())) {
                self.fail_graphics(event_loop, error);
            } else {
                window.request_redraw();
            }
            return;
        }
        let attrs = self.launch_window.attributes(|| event_loop.primary_monitor().map(|m| [m.size().width, m.size().height]));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => return self.fail_graphics(event_loop, err.to_string()),
        };
        let size = window.inner_size();
        let environment = presentation::ProjectEnvironment::start(&self.project, self.legacy_scene.is_some());
        let config = GpuDeviceConfig { disable_timestamp_query: self.no_gpu_timestamps, ..Default::default() };
        let (gpu, surface) = match GpuDevice::new_for_surface(config, Arc::clone(&window)) {
            Ok(gpu) => gpu,
            Err(err) => return self.fail_graphics(event_loop, err.to_string()),
        };
        let mut canvas = match PlayerCanvas::new(&mut self.app, size.width, size.height, window.scale_factor() as f32, gpu.device.limits().max_texture_dimension_2d) {
            Ok(canvas) => canvas,
            Err(err) => return self.fail_graphics(event_loop, err),
        };
        let text = Presentation::prepare_canvas_fonts(&mut self.app, &gpu, &self.project);
        if let Err(err) = begin_player_session(&mut self.app, &self.project, self.script_entry.take()) {
            return self.fail_graphics(event_loop, err);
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
        let adapter = gpu.adapter.get_info();
        self.vsync_mode = native_present_mode(adapter.backend, adapter.vendor, &caps.present_modes);
        config.present_mode = if self.app.world.resource::<FramePacingRuntime>().0.vsync { self.vsync_mode } else { wgpu::PresentMode::AutoNoVsync };
        tracing::info!(mode = ?config.present_mode, "Player surface presentation");
        self.window_capture = me_gpu::NativeWindowCapture::configure(&caps, &mut config);
        native_surface::configure(&gpu, &surface, &config);
        let mut presentation = match Presentation::with_startup(&mut self.app, Arc::clone(&gpu), format, &self.project, self.legacy_scene.as_deref(), Some(text), environment) {
            Ok(presentation) => presentation,
            Err(err) => return self.fail_graphics(event_loop, err),
        };

        presentation.begin_window_particle_gpu(&mut self.app, &self.particle_2d_gpu, self.window_capture.is_some());
        presentation.set_splash(presentation::SplashOverlayState::from_settings(self.launch_window.splash(), self.window_capture.is_some()));
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut self.app.world);
        begin_play_camera_follow_2d(&mut self.app.world);
        canvas.refresh(&mut self.app);
        canvas.report_focus(&self.app);
        #[cfg(windows)]
        {
            self.screen_reader = Some(native_screen_reader::WindowScreenReader::new(event_loop, &window, self.event_proxy.clone()));
            window.set_visible(true);
        }
        self.canvas_input.attach(&window);
        self.profiler_loop.bind(&gpu, self.legacy_scene.as_deref());
        window.request_redraw();
        self.canvas = Some(canvas);
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        self.presentation = Some(presentation);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_pacer.reset(event_loop);
        if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
            if let Err(error) = self.canvas_input.handle(window, canvas, &mut self.app, WindowEvent::Focused(false)) {
                self.fail_graphics(event_loop, error);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_pacer.wake(event_loop, self.window.as_deref());
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: PlayerUserEvent) {
        match event {
            PlayerUserEvent::StartupFailed => event_loop.exit(),
            #[cfg(windows)]
            PlayerUserEvent::ScreenReader(event) => {
                if let (Some(window), Some(reader)) = (&self.window, &mut self.screen_reader) {
                    reader.queue(event);
                    window.request_redraw();
                }
            }
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.suspended(event_loop);
        #[cfg(windows)]
        if let Some(mut reader) = self.screen_reader.take() { reader.withdraw(); }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: winit::event::DeviceEvent) {
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event { self.canvas_input.relative_motion(dx, dy); }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.as_ref().filter(|window| window.id() == id) else { return; };
        if let Some(capture) = &mut self.window_capture && capture.request_from_event(&event) {
            window.request_redraw();
        }
        #[cfg(windows)]
        if let Some(reader) = &mut self.screen_reader { reader.process_event(window, &event); }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Destroyed => {
                #[cfg(windows)]
                self.screen_reader.take();
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if self.error.is_some() {
                    self.last_frame = None;
                    return;
                }
                if let (Some(window), Some(gpu), Some(surface), Some(cfg), Some(presentation), Some(canvas)) =
                    (&self.window, &self.gpu, &self.surface, &mut self.surface_config, &mut self.presentation, &mut self.canvas)
                {
                    let now = Instant::now();
                    if !self.redraw_pacer.can_draw(now) { return; }
                    let delta = self.last_frame.replace(now).map_or(0.0, |last| now.duration_since(last).as_secs_f32());
                    match self.profiler_loop.step_redraw(
                        window, gpu, surface, cfg, presentation, canvas, &mut self.canvas_input,
                        #[cfg(windows)] self.screen_reader.as_mut(),
                        &mut self.app, self.vsync_mode, self.window_capture.as_mut(), now, delta,
                    ) {
                        Ok(remote_profiler_loop::RedrawOutcome::Suspended) => {
                            self.last_frame = None;
                            self.redraw_pacer.reset(event_loop);
                            return;
                        }
                        Ok(remote_profiler_loop::RedrawOutcome::Presented) if self.reporter.requested() => {
                            let proxy = self.event_proxy.clone();
                            if let Err(err) = self.reporter.window_ready(move || { let _ = proxy.send_event(PlayerUserEvent::StartupFailed); }) {
                                self.error.get_or_insert(err);
                                event_loop.exit();
                                return;
                            }
                        }
                        Ok(_) => {}
                        Err(err) => return self.fail_graphics(event_loop, err),
                    }
                    self.redraw_pacer.next(event_loop, window, now, self.app.world.resource::<FramePacingRuntime>().0.frame_period());
                }
            }
            event => {
                if let Some(presentation) = self.presentation.as_mut().filter(|p| p.has_splash()) {
                    let skip = matches!(&event,
                        WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, .. }
                        | WindowEvent::KeyboardInput { event: winit::event::KeyEvent { state: winit::event::ElementState::Pressed,
                            logical_key: winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape | winit::keyboard::NamedKey::Space), .. }, .. });
                    if skip {
                        presentation.skip_splash();
                        window.request_redraw();
                        return;
                    }
                }
                if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
                    if matches!(&event, WindowEvent::Resized(size) if size.width == 0 || size.height == 0)
                        || matches!(&event, WindowEvent::Occluded(true)) { self.last_frame = None; self.redraw_pacer.reset(event_loop); }
                    let redraw = matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) | WindowEvent::Occluded(false));
                    #[cfg(windows)]
                    let focus_lost = matches!(event, WindowEvent::Focused(false));
                    if let Err(err) = self.canvas_input.handle(window, canvas, &mut self.app, event) {
                        return self.fail_graphics(event_loop, err);
                    }
                    #[cfg(windows)]
                    if focus_lost && let Some(reader) = &mut self.screen_reader { reader.publish(window, &self.app); }
                    if redraw { window.request_redraw(); }
                }
            }
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
fn create_output_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
    }
    Ok(())
}

#[cfg(any(test, feature = "qa-harness"))]
fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    use image::{ExtendedColorType, ImageEncoder, codecs::png::{CompressionType, FilterType, PngEncoder}};
    create_output_parent(path)?;
    let file = std::fs::File::create(path).map_err(|err| format!("save {}: {err}", path.display()))?;
    let writer = std::io::BufWriter::new(file);
    PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::NoFilter)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|err| format!("save {}: {err}", path.display()))
}

fn run(process_started: Instant) -> me_project::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(not(feature = "canvas-layout-replay"))]
    if args.iter().any(|arg| arg == "--verify-canvas-layout-flush") {
        return Err(ProjectError::new("InvalidArgument", "--verify-canvas-layout-flush requires the canvas-layout-replay feature"));
    }
    #[cfg(feature = "canvas-layout-replay")]
    if let Some(path) = me_ui_bridge::canvas_layout_flush_replay::output_arg(&args) {
        return path.map_err(str::to_owned).and_then(headless_canvas_layout_flush::run)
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
    let local_project = options.explicit_project || options.project.join(me_project::PROJECT_FILE).is_file()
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
    let PlayerStartup { mut app, project, #[cfg(any(test, feature = "qa-harness"))] scene, #[cfg(not(any(test, feature = "qa-harness")))] scene: _, legacy, script_entry, canvas_project } = match prepare_player_startup_profiled(&options, &mut reporter, overrides_dir, options.is_headless() || options.nographics, &mut profile) {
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
        if let Err(err) = begin_player_session(&mut app, &project, script_entry) { return publish_failure(&mut reporter, ProjectError::new("SceneCorruptOrUnsupported", err)); }
        app.tick_fixed_once(); end_player_session(&mut app); return reporter.ready();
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
    } else { None };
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
        app, project, legacy_scene: legacy, script_entry, reporter,
        canvas: None, canvas_input: NativeCanvasInput::default(), window: None, gpu: None,
        #[cfg(windows)]
        screen_reader: None,
        event_proxy: event_loop.create_proxy(),
        surface: None, surface_config: None, window_capture: None, presentation: None, last_frame: None, error: None,
        redraw_pacer: RedrawPacer::default(), vsync_mode: wgpu::PresentMode::AutoVsync,
    };
    let result = event_loop.run_app(&mut runner).map_err(|err| ProjectError::new("GraphicsInitFailed", err.to_string()));
    end_player_session(&mut runner.app);
    runner.reporter.finish_window(runner.error.map_or(result, Err))
}

// Keep the title bar and taskbar accessible on laptop displays. An explicit
// --width or --height always takes precedence, as do headless capture options.
fn portrait_window_size([w, h]: [u32; 2], monitor: Option<[u32; 2]>) -> [u32; 2] {
    let [mw, mh] = monitor.unwrap_or([1280, 900]);
    let scale = 1.0f64.min(0.90 * f64::from(mw) / f64::from(w))
        .min(0.86 * f64::from(mh) / f64::from(h));
    [w, h].map(|side| (f64::from(side) * scale).round().max(1.0) as u32)
}

#[test]
fn portrait_window_defaults_fit_the_monitor_and_keep_authored_ratio() {
    assert_eq!(portrait_window_size([750, 1334], Some([1920, 1080])), [522, 929]);
    assert_eq!(portrait_window_size([750, 1334], Some([3840, 2160])), [750, 1334]);
    let options = Options::parse(["--width", "480"].into_iter().map(Into::into)).unwrap().unwrap();
    assert!(options.explicit_viewport);
}

struct PlayerStartup {
    canvas_project: bool,
    app: App,
    project: PathBuf,
    #[cfg_attr(not(any(test, feature = "qa-harness")), allow(dead_code))]
    scene: Option<PathBuf>,
    legacy: Option<PathBuf>,
    script_entry: Option<String>,
}

#[cfg(any(test, feature = "qa-harness"))]
fn prepare_player_startup(options: &Options, reporter: &mut StartupReporter, overrides_dir: Option<&Path>, headless: bool) -> me_project::Result<PlayerStartup> {
    prepare_player_startup_profiled(options, reporter, overrides_dir, headless, &mut StartupProfile::default())
}

fn prepare_player_startup_profiled(options: &Options, reporter: &mut StartupReporter, overrides_dir: Option<&Path>, headless: bool, profile: &mut StartupProfile) -> me_project::Result<PlayerStartup> {
    let project = options.project.canonicalize().map_err(|err| ProjectError::at("ProjectMissing", &options.project, err))?;
    if !project.is_dir() {
        return Err(ProjectError::at("ProjectUnreadable", &project, "expected a directory"));
    }
    let manifest = std::fs::symlink_metadata(project.join(me_project::PROJECT_FILE));
    #[cfg(any(test, feature = "qa-harness"))]
    let cooked_report = options.cooked_physics_report_flag().or(options.cooked_animator_override_layer.then_some("--animator-override-layer-trace"));
    #[cfg(not(any(test, feature = "qa-harness")))]
    let cooked_report: Option<&'static str> = None;
    let mut canvas_project = false;
    let (scene, script_entry, runtime) = if cooked_report.is_some() || reporter.requested() || !matches!(manifest, Err(err) if err.kind() == std::io::ErrorKind::NotFound) {
        let project = Project::open(&project)?;
        canvas_project = project.manifest.template.is_some_and(me_project::ProjectTemplate::is_canvas);
        let built = me_project::RuntimeSceneCatalog::from_build(&project)?;
        let bundled = if options.scene.is_none() { built.as_ref().map(|catalog| catalog.startup().map(|entry| Path::new(entry.load_path()))).transpose()? } else { None };
        let selected = options.scene.as_deref().or(bundled);
        #[cfg(any(test, feature = "qa-harness"))]
        let scene = if options.audio_capture.is_some() { audio_capture::resolve_scene(&project, selected)? }
            else { project.player_scene(selected)? };
        #[cfg(not(any(test, feature = "qa-harness")))]
        let scene = project.player_scene(selected)?;
        if let Some(flag) = cooked_report && !scene.relative.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.bin")) {
            return Err(ProjectError::at("CookedSceneRequired", &scene.absolute, format!("{flag} uses a cooked .mscene.bin startup scene")));
        }
        reporter.resolved(&project, &scene)?;
        let catalog = match built { Some(catalog) => catalog, None => project.scene_list()?.catalog };
        let relative = scene.relative.to_string_lossy().replace('\\', "/");
        let active = catalog.active_entry(&relative).map_or_else(|| relative.clone(), |entry| entry.path.clone());
        (Some(legacy_scene::project_scene_path(scene)), Some(project.manifest.script_entry), Some((catalog, active)))
    } else {
        #[cfg(any(test, feature = "qa-harness"))]
        let scene = options.scene.clone().or_else(|| {
            let default = PathBuf::from("scenes/Main.mscene.ron");
            if (options.nographics || options.audio_report.is_some() || options.audio_capture.is_some() || options.gpu_profile_report.is_some()) && project.join(&default).is_file() {
                Some(default)
            } else if options.benchmark_overhead {
                let fixture = PathBuf::from("assets/lighting-2d-mvp/scenes/Main.mscene.ron");
                project.join(&fixture).is_file().then_some(fixture)
            } else { None }
        });
        #[cfg(not(any(test, feature = "qa-harness")))]
        let scene = options.scene.clone();
        (scene, me_project::conventional_script_entry(&project), None)
    };
    #[cfg(any(test, feature = "qa-harness"))]
    if options.audio_capture.is_some() && scene.as_deref().is_none_or(legacy_scene::is_legacy) {
        return Err(ProjectError::new("AudioCaptureSceneRequired", "audio capture requires a startup .mscene.ron or .mscene.bin scene"));
    }
    profile.mark("project");
    reporter.acquire_project_activity(&project)?;
    profile.mark("activity_lock");
    me_project::creator_scripts::compile_development_player(&project)?;
    profile.mark("script_compile");
    profile.launch(&project, scene.as_deref().is_some_and(legacy_scene::is_legacy), options.no_gpu_timestamps);
    #[cfg(any(test, feature = "qa-harness"))]
    let app = if options.audio_capture.is_some() { load_app_scene(new_player_app_with_audio(audio_capture::CaptureAudioPlugin), &project, scene.as_deref()) }
        else if options.cooked_animator_override_layer { headless_capture::load_cooked_animator_scene(&project, scene.as_deref()) }
        else { load_app_scene_profiled(new_player_app(headless), &project, scene.as_deref(), profile) };
    #[cfg(not(any(test, feature = "qa-harness")))]
    let app = load_app_scene_profiled(new_player_app(headless), &project, scene.as_deref(), profile);
    let mut app = app.map_err(|err| ProjectError::new("SceneCorruptOrUnsupported", err))?;
    presentation::ProjectEnvironment::load_and_apply_quality(&mut app.world, &project)?;
    let overrides = options.input_overrides.clone().unwrap_or_else(|| overrides_dir.unwrap_or(&project).join(me_platform::action_model::INPUT_OVERRIDES_PATH));
    app.world.insert_resource(action_input::OverridePath(overrides));
    // A catalog scene keeps its project-relative name. An explicit pack keeps
    // the absolute path and is resolved from its own scene directory.
    let legacy = scene.as_deref().filter(|path| legacy_scene::is_legacy(path))
        .map(|path| if runtime.is_some() { path.to_owned() } else { project.join(path) });
    if let Some((catalog, path)) = runtime {
        let scripts = me_script::ScriptSessionOptions::player(&project, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut app.world, catalog, &path, scripts, 0);
    }
    profile.mark("scene_bindings");
    Ok(PlayerStartup { app, project, scene, legacy, script_entry, canvas_project })
}

fn end_player_session(app: &mut App) {
    me_vfx::reset_particle_simulation_2d(&mut app.world);
    me_scene::scene_switch::unload_additive_for_stop(&mut app.world);
    me_render::TrailRuntime2D::end_session(&mut app.world);
    me_vfx::reset_particle_simulation_3d(&mut app.world);
    me_scene::animation_2d::AnimationRuntime2D::report_event_summary(&app.world);
    me_script::end_play_session(&mut app.world);
    app.world.remove_resource::<me_script::ScriptAssetSources>();
    if let Err(error) = action_input::flush(&mut app.world) { tracing::warn!("{error}"); }
    app.world.remove_resource::<me_script::ScriptActionState>();
    me_scene::scene_switch::clear(&mut app.world);
    me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
    audio_session::end(&mut app.world);
}

fn publish_failure(reporter: &mut StartupReporter, error: ProjectError) -> me_project::Result<()> {
    if let Err(err) = reporter.failed(&error) { eprintln!("{err}"); }
    Err(error)
}

fn main() -> ExitCode {
    match run(Instant::now()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("me-player: {err}");
            ExitCode::from(if err.is_activity_conflict() { 5 } else if err.code == "NoEnabledStartupScene" { 3 } else { 1 })
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
fn dispatch_qa_cli(args: &[std::ffi::OsString]) -> Option<me_project::Result<()>> {
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-multi-touch") {
        let Some([fixture, report]) = args.get(index + 1..index + 3).filter(|args| !args.iter().any(|arg| arg.to_string_lossy().starts_with("--"))) else {
            return Some(Err(ProjectError::new("InvalidArgument", "expected --verify-canvas-multi-touch <fixture.json> <report-dir>")));
        };
        return Some(me_ui_bridge::canvas_multi_touch_replay::write_canvas_multi_touch_report(Path::new(fixture), Path::new(report))
            .map_err(|error| ProjectError::new("CanvasMultiTouchVerificationFailed", error)));
    }
    macro_rules! dispatch {
        ($code:literal, $expr:expr) => {
            if let Some(result) = $expr {
                return Some(result.map_err(|error| ProjectError::new($code, error.to_string())));
            }
        };
    }
    dispatch!("PhysicsReadReplayFailed", physics_read_2d_replay::run_if_requested(args));
    dispatch!("ParticleScriptEmit2DVerificationFailed", particle_script_emit_replay::run_if_requested(args));
    dispatch!("AdditiveSceneVerificationFailed", scene_switch::additive_verification::run_if_requested(args));
    dispatch!("ProjectSceneListVerificationFailed", scene_switch::run_if_requested(args));
    dispatch!("VirtualCamera2DVerificationFailed", virtual_camera_2d_replay::run_if_requested(args));
    dispatch!("SpritePartReplayFailed", sprite_swap_replay::run_if_requested(args));
    dispatch!("LineRenderer2DVerificationFailed", line_renderer_2d_evidence::run_if_requested(args));
    dispatch!("TrailRenderer2DVerificationFailed", trail_evidence::run_if_requested(args));
    if args.iter().any(|arg| arg == "--verify-canvas-raycast-all") {
        me_ui_bridge::verify_canvas_raycast_all(1, canvas::layout_canvas, |_, _, _, _| {});
        println!("Native Player CRA-01..10 passed");
        return Some(Ok(()));
    }
    dispatch!("CanvasPixelSnapVerificationFailed", headless_canvas_pixel_snap::run_if_requested(args));
    dispatch!("CanvasImageAlphaVerificationFailed", headless_canvas_alpha_hit::run_if_requested(args));
    dispatch!("ScriptExecutionPriorityVerificationFailed", script_execution_priority::run_if_requested(args));
    dispatch!("CanvasInlineSpriteVerificationFailed", headless_inline_sprites::run_if_requested(args));
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-text-links") {
        let output = args.get(index + 1).filter(|output| !output.to_string_lossy().starts_with("--"));
        if !args.iter().any(|arg| arg == "--nographics") || output.is_none() {
            return Some(Err(ProjectError::new("InvalidArgument", "--verify-canvas-text-links requires --nographics and an output path")));
        }
        return Some(me_ui_bridge::verify_canvas_text_links(Path::new(output.unwrap())).map_err(|error| ProjectError::new("CanvasTextLinkVerificationFailed", error)));
    }
    dispatch!("Physics3DVerificationFailed", physics_3d_capture::run_if_requested(args));
    dispatch!("CompositeColliderVerificationFailed", composite_collider_replay::run_if_requested(args));
    dispatch!("AreaForce2DVerificationFailed", area_force_2d_replay::run_if_requested(args));
    dispatch!("BuoyancyEffector2DVerificationFailed", buoyancy_effector_2d_replay::run_if_requested(args));
    dispatch!("RelativeJoint2DVerificationFailed", relative_joint_2d_replay::run_if_requested(args));
    dispatch!("SurfaceEffector2DVerificationFailed", surface_effector_2d_replay::run_if_requested(args));
    dispatch!("ConstantForce2DVerificationFailed", constant_force_2d_replay::run_if_requested(args));
    dispatch!("BoxCast2DVerificationFailed", me_scene::box_cast_2d_probe::run_if_requested(args, box_cast_2d_replay::run));
    use me_scene::capsule_overlap_2d_probe as overlap;
    dispatch!("CapsuleOverlap2DVerificationFailed", overlap::run_if_requested(args, |project, output| capsule_cast_2d_replay::run_fixture(project, output, overlap::SCENE, overlap::LAST_STEP, overlap::Report::collect)));
    dispatch!("CapsuleCast2DVerificationFailed", me_scene::capsule_cast_2d_probe::run_if_requested(args, capsule_cast_2d_replay::run));
    dispatch!("OverlapPoint2DVerificationFailed", me_scene::overlap_point_2d_probe::run_if_requested(args, "cooked-player", overlap_point_2d_replay::run));
    dispatch!("ColliderDistance2DVerificationFailed", me_scene::collider_distance_2d_probe::run_if_requested(args, "cooked-player", collider_distance_2d_replay::run));
    dispatch!("ParticleNoiseVerificationFailed", particle_noise_replay::run_if_requested(args));
    dispatch!("ParticleLimitVelocityVerificationFailed", particle_limit_velocity_replay::run_if_requested(args));
    dispatch!("PolygonColliderVerificationFailed", polygon_collider_replay::run_if_requested(args));
    dispatch!("EdgeColliderVerificationFailed", edge_collider_replay::run_if_requested(args));
    dispatch!("SpriteMaskEvidenceFailed", sprite_mask_evidence::run_if_requested(args));
    None
}

#[cfg(test)]
mod tests;
