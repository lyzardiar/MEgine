//! Player ECS app construction, scene loading, startup preparation, and session lifecycle.

use crate::args::Options;
#[cfg(any(test, feature = "qa-harness"))]
use crate::audio_capture;
#[cfg(any(test, feature = "qa-harness"))]
use crate::headless_capture;
#[cfg(any(test, feature = "qa-harness"))]
use crate::physics_read_2d_replay;
use crate::{action_input, audio_session, legacy_scene, presentation, scene_switch, startup_profile::StartupProfile, tilemap_capture, timeline_assets, wave11_runtime, wave12_runtime, wave13_runtime};
use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::bevy_ecs;
use me_ecs::bevy_ecs::query::Or;
use me_ecs::bevy_ecs::system::RunSystemOnce;
use me_ecs::{LocalTransform, WorldTransform};
use me_physics::{PhysicsPlugin, sync_bodies_and_colliders_2d};
use me_project::{Project, ProjectError, StartupReporter};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, RenderPlugin};
use me_scene::animation_2d::AnimationPlugin2D;
use me_scene::camera_follow_2d::CameraFollow2DPlugin;
use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_script::ScriptPlugin;
use me_ui_bridge::{CanvasRuntime, GameUiBridgePlugin};
use std::path::{Path, PathBuf};

/// One-shot marker set after `restore_player_scene_profiled` runs wave 12/13 startup hooks so
/// `Presentation::prepare` avoids running them a second time during normal startup.
#[derive(bevy_ecs::prelude::Resource)]
pub(crate) struct StartupWave12Ready;

pub(crate) fn new_player_app(headless: bool) -> App {
    new_player_app_with_audio(me_audio::AudioPlugin { headless })
}

pub(crate) fn new_player_app_with_audio(audio: impl me_app::Plugin) -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(PhysicsPlugin)
        .add_plugin(me_scene::tilemap_physics::TilemapPhysicsPlugin)
        .add_plugin(ScriptPlugin)
        .add_plugin(CameraFollow2DPlugin)
        .add_plugin(GameUiBridgePlugin)
        .add_plugin(me_scene::ScenePlugin)
        .add_plugin(AnimationPlugin2D)
        .add_plugin(me_scene::SceneParticlePlugin2D)
        .add_plugin(me_anim::AnimPlugin)
        .add_plugin(audio);
    me_scene::register_ragdoll_3d_systems(&mut app);
    app.add_plugin(me_scene::SceneParticlePlugin3D);
    app.add_systems(me_app::Stage::First, scene_switch::frame_boundary);
    app.add_systems(me_app::Stage::First, wave11_runtime::terrain_collider_sync_system);
    me_render::tilemap::register_tile_animation_clock(&mut app);
    app
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn load_app(project: &Path, scene_path: Option<&Path>, headless: bool) -> Result<App, String> {
    load_app_scene(new_player_app(headless), project, scene_path)
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn load_app_scene(app: App, project: &Path, scene_path: Option<&Path>) -> Result<App, String> {
    load_app_scene_profiled(app, project, scene_path, &mut StartupProfile::default())
}

pub(crate) fn load_app_scene_profiled(
    mut app: App,
    project: &Path,
    scene_path: Option<&Path>,
    profile: &mut StartupProfile,
) -> Result<App, String> {
    profile.mark("app_plugins");
    if let Some(path) = scene_path.filter(|path| !legacy_scene::is_legacy(path)) {
        let path = project.join(path);
        let mut scene = read_player_scene(&path)?;
        if path.to_string_lossy().ends_with(".mscene.ron") {
            me_scene::scene_switch::prepare_scene_prefabs(project, &mut scene)
                .map_err(|error| format!("load scene {}: {error}", path.display()))?;
        }
        profile.mark("scene_read");
        restore_player_scene_profiled(&mut app, project, &path, &scene, profile)?;
    } else if scene_path.is_none() {
        spawn_demo(&mut app);
        profile.mark("demo");
    }
    Ok(app)
}

pub(crate) fn read_player_scene(path: &Path) -> Result<me_scene::SceneAsset, String> {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let load = match name {
        _ if name.ends_with(".mscene.ron") => load_scene_ron,
        _ if name.ends_with(".mscene.bin") => load_scene_bin,
        _ => return Err(format!("expected a .mscene, .mscene.ron or .mscene.bin scene: {}", path.display())),
    };
    load(path).map_err(|err| format!("load scene {}: {err}", path.display()))
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn restore_player_scene(
    app: &mut App,
    project: &Path,
    path: &Path,
    scene: &me_scene::SceneAsset,
) -> Result<(), String> {
    restore_player_scene_profiled(app, project, path, scene, &mut StartupProfile::default())
}

pub(crate) fn restore_player_scene_profiled(
    app: &mut App,
    project: &Path,
    path: &Path,
    scene: &me_scene::SceneAsset,
    profile: &mut StartupProfile,
) -> Result<(), String> {
    let materials = me_scene::physics_material_2d::RuntimeSource::prepare(project, Some(scene))?;
    audio_session::reset_for_scene(&mut app.world, project, scene.audio_startup_snapshot)?;
    profile.mark("materials_audio");
    me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|error| error.to_string())?;
    timeline_assets::load_timeline_directors(&mut app.world, project);
    wave12_runtime::on_scene_loaded(&mut app.world, project);
    wave13_runtime::on_scene_loaded(&mut app.world, project);
    app.world.insert_resource(StartupWave12Ready);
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

pub(crate) fn begin_player_session(
    app: &mut App,
    project: &Path,
    script_entry: Option<String>,
) -> Result<(), String> {
    begin_player_session_with_audio(app, project, script_entry, None)
}

pub(crate) fn begin_player_session_with_audio(
    app: &mut App,
    project: &Path,
    script_entry: Option<String>,
    audio_copy: Option<&Path>,
) -> Result<(), String> {
    begin_player_session_with_roots(app, project, script_entry, audio_copy, project)
}

pub(crate) fn begin_player_session_with_roots(
    app: &mut App,
    project: &Path,
    script_entry: Option<String>,
    audio_copy: Option<&Path>,
    writable: &Path,
) -> Result<(), String> {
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

fn initialize_player_session(
    app: &mut App,
    scripts: me_script::ScriptSessionOptions,
) -> Result<(), String> {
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
    if app
        .world
        .query_filtered::<me_ecs::Entity, Or<(me_ecs::With<me_vfx::ParticleSystem2D>, me_ecs::With<me_vfx::ParticleSystem3D>)>>()
        .iter(&app.world)
        .next()
        .is_some()
    {
        app.world
            .run_system_once(me_ecs::propagate_transforms_system)
            .map_err(|error| error.to_string())?;
    }
    me_vfx::initialize_particle_simulation_2d(&mut app.world).map_err(|error| error.to_string())?;
    me_vfx::initialize_particle_simulation_3d(&mut app.world).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn build_app(
    project: &Path,
    scene_path: Option<&Path>,
    script_entry: Option<String>,
) -> Result<App, String> {
    let mut app = load_app(project, scene_path, true)?;
    begin_player_session(&mut app, project, script_entry)?;
    let assets = me_scene::animation_2d::AnimationAssets2D::load(&mut app.world, project)?;
    me_scene::animation_2d::AnimationRuntime2D::begin(&mut app.world, assets);
    me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
    Ok(app)
}

pub(crate) fn sync_camera_follow_viewport(app: &mut App, size: [u32; 2], texture_limit: u32) {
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

pub(crate) struct PlayerStartup {
    pub(crate) canvas_project: bool,
    pub(crate) app: App,
    pub(crate) project: PathBuf,
    #[cfg_attr(not(any(test, feature = "qa-harness")), allow(dead_code))]
    pub(crate) scene: Option<PathBuf>,
    pub(crate) legacy: Option<PathBuf>,
    pub(crate) script_entry: Option<String>,
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn prepare_player_startup(
    options: &Options,
    reporter: &mut StartupReporter,
    overrides_dir: Option<&Path>,
    headless: bool,
) -> me_project::Result<PlayerStartup> {
    prepare_player_startup_profiled(options, reporter, overrides_dir, headless, &mut StartupProfile::default())
}

pub(crate) fn prepare_player_startup_profiled(
    options: &Options,
    reporter: &mut StartupReporter,
    overrides_dir: Option<&Path>,
    headless: bool,
    profile: &mut StartupProfile,
) -> me_project::Result<PlayerStartup> {
    let project = options
        .project
        .canonicalize()
        .map_err(|err| ProjectError::at("ProjectMissing", &options.project, err))?;
    if !project.is_dir() {
        return Err(ProjectError::at("ProjectUnreadable", &project, "expected a directory"));
    }
    let manifest = std::fs::symlink_metadata(project.join(me_project::PROJECT_FILE));
    #[cfg(any(test, feature = "qa-harness"))]
    let cooked_report = options
        .cooked_physics_report_flag()
        .or(options.cooked_animator_override_layer.then_some("--animator-override-layer-trace"));
    #[cfg(not(any(test, feature = "qa-harness")))]
    let cooked_report: Option<&'static str> = None;
    let mut canvas_project = false;
    let (scene, script_entry, runtime) = if cooked_report.is_some()
        || reporter.requested()
        || !matches!(manifest, Err(err) if err.kind() == std::io::ErrorKind::NotFound)
    {
        let project = Project::open(&project)?;
        canvas_project = project.manifest.template.is_some_and(me_project::ProjectTemplate::is_canvas);
        let built = me_project::RuntimeSceneCatalog::from_build(&project)?;
        let bundled = if options.scene.is_none() {
            built.as_ref().map(|catalog| catalog.startup().map(|entry| Path::new(entry.load_path()))).transpose()?
        } else {
            None
        };
        let selected = options.scene.as_deref().or(bundled);
        #[cfg(any(test, feature = "qa-harness"))]
        let scene = if options.audio_capture.is_some() {
            audio_capture::resolve_scene(&project, selected)?
        } else {
            project.player_scene(selected)?
        };
        #[cfg(not(any(test, feature = "qa-harness")))]
        let scene = project.player_scene(selected)?;
        if let Some(flag) = cooked_report
            && !scene.relative.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.bin"))
        {
            return Err(ProjectError::at(
                "CookedSceneRequired",
                &scene.absolute,
                format!("{flag} uses a cooked .mscene.bin startup scene"),
            ));
        }
        reporter.resolved(&project, &scene)?;
        let catalog = match built {
            Some(catalog) => catalog,
            None => project.scene_list()?.catalog,
        };
        let relative = scene.relative.to_string_lossy().replace('\\', "/");
        let active = catalog.active_entry(&relative).map_or_else(|| relative.clone(), |entry| entry.path.clone());
        (Some(legacy_scene::project_scene_path(scene)), Some(project.manifest.script_entry), Some((catalog, active)))
    } else {
        #[cfg(any(test, feature = "qa-harness"))]
        let scene = options.scene.clone().or_else(|| {
            let default = PathBuf::from("scenes/Main.mscene.ron");
            if (options.nographics || options.audio_report.is_some() || options.audio_capture.is_some() || options.gpu_profile_report.is_some())
                && project.join(&default).is_file()
            {
                Some(default)
            } else if options.benchmark_overhead {
                let fixture = PathBuf::from("assets/lighting-2d-mvp/scenes/Main.mscene.ron");
                project.join(&fixture).is_file().then_some(fixture)
            } else {
                None
            }
        });
        #[cfg(not(any(test, feature = "qa-harness")))]
        let scene = options.scene.clone();
        (scene, me_project::conventional_script_entry(&project), None)
    };
    #[cfg(any(test, feature = "qa-harness"))]
    if options.audio_capture.is_some() && scene.as_deref().is_none_or(legacy_scene::is_legacy) {
        return Err(ProjectError::new(
            "AudioCaptureSceneRequired",
            "audio capture requires a startup .mscene.ron or .mscene.bin scene",
        ));
    }
    profile.mark("project");
    reporter.acquire_project_activity(&project)?;
    profile.mark("activity_lock");
    me_project::creator_scripts::compile_development_player(&project)?;
    profile.mark("script_compile");
    profile.launch(&project, scene.as_deref().is_some_and(legacy_scene::is_legacy), options.no_gpu_timestamps);
    #[cfg(any(test, feature = "qa-harness"))]
    let app = if options.audio_capture.is_some() {
        load_app_scene(new_player_app_with_audio(audio_capture::CaptureAudioPlugin), &project, scene.as_deref())
    } else if options.cooked_animator_override_layer {
        headless_capture::load_cooked_animator_scene(&project, scene.as_deref())
    } else {
        load_app_scene_profiled(new_player_app(headless), &project, scene.as_deref(), profile)
    };
    #[cfg(not(any(test, feature = "qa-harness")))]
    let app = load_app_scene_profiled(new_player_app(headless), &project, scene.as_deref(), profile);
    let mut app = app.map_err(|err| ProjectError::new("SceneCorruptOrUnsupported", err))?;
    presentation::ProjectEnvironment::load_and_apply_quality(&mut app.world, &project)?;
    let overrides = options
        .input_overrides
        .clone()
        .unwrap_or_else(|| overrides_dir.unwrap_or(&project).join(me_platform::action_model::INPUT_OVERRIDES_PATH));
    app.world.insert_resource(action_input::OverridePath(overrides));
    // A catalog scene keeps its project-relative name. An explicit pack keeps
    // the absolute path and is resolved from its own scene directory.
    let legacy = scene
        .as_deref()
        .filter(|path| legacy_scene::is_legacy(path))
        .map(|path| if runtime.is_some() { path.to_owned() } else { project.join(path) });
    if let Some((catalog, path)) = runtime {
        let scripts = me_script::ScriptSessionOptions::player(&project, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut app.world, catalog, &path, scripts, 0);
    }
    profile.mark("scene_bindings");
    Ok(PlayerStartup { app, project, scene, legacy, script_entry, canvas_project })
}

pub(crate) fn end_player_session(app: &mut App) {
    me_vfx::reset_particle_simulation_2d(&mut app.world);
    me_scene::scene_switch::unload_additive_for_stop(&mut app.world);
    me_render::TrailRuntime2D::end_session(&mut app.world);
    me_vfx::reset_particle_simulation_3d(&mut app.world);
    me_scene::animation_2d::AnimationRuntime2D::report_event_summary(&app.world);
    me_script::end_play_session(&mut app.world);
    app.world.remove_resource::<me_script::ScriptAssetSources>();
    if let Err(error) = action_input::flush(&mut app.world) {
        tracing::warn!("{error}");
    }
    app.world.remove_resource::<me_script::ScriptActionState>();
    me_scene::scene_switch::clear(&mut app.world);
    me_scene::camera_follow_2d::end_play_camera_follow_2d(&mut app.world);
    audio_session::end(&mut app.world);
}
