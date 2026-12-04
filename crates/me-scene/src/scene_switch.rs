use crate::{SceneAsset, animation_2d::{AnimationAssets2D, AnimationRuntime2D}, format::try_restore_scene_snapshot};
use me_app::Time;
use me_ecs::{World, bevy_ecs::system::RunSystemOnce};
use me_project::{ProjectError, RuntimeSceneCatalog, SceneAddress, contained_file, scene_short_name};
use me_script::{ActiveRuntimeScene, SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions};
use std::path::Path;

pub mod verify;

struct RuntimeScenes {
    catalog: RuntimeSceneCatalog,
    scripts: ScriptSessionOptions,
    asset_revision: u64,
}

pub fn begin(world: &mut World, catalog: RuntimeSceneCatalog, path: &str, scripts: ScriptSessionOptions, asset_revision: u64) {
    world.insert_resource(SceneSwitchQueue::new(active_scene(&catalog, path)));
    world.insert_non_send(RuntimeScenes { catalog, scripts, asset_revision });
}

fn active_scene(catalog: &RuntimeSceneCatalog, path: &str) -> ActiveRuntimeScene {
    ActiveRuntimeScene {
        name: scene_short_name(path).into(), path: path.into(),
        build_index: catalog.active_entry(path).and_then(|entry| entry.build_index),
        enabled_count: catalog.enabled().len() as u32,
    }
}

/// Windowed and offscreen hosts advance at their render/input boundary, where
/// they can keep the current GPU resources alive until the target is ready.
#[derive(me_ecs::Resource)]
pub struct RenderDrivenSceneSwitch;

pub fn stop_requests(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<SceneSwitchQueue>() { queue.set_tearing_down(true); }
}

pub fn clear(world: &mut World) {
    world.remove_non_send::<RuntimeScenes>();
    world.remove_resource::<SceneSwitchQueue>();
    world.remove_resource::<RenderDrivenSceneSwitch>();
}

pub fn read_target(project: &Path, relative: &Path) -> me_project::Result<SceneAsset> {
    let absolute = contained_file(project, relative, "SceneFileMissing")?;
    let corrupt = |error: &dyn std::fmt::Display| ProjectError::at("SceneCorruptOrUnsupported", relative, error);
    let scene = if relative.to_string_lossy().ends_with(".mscene.bin") {
        crate::load_scene_bin(&absolute)
    } else if relative.to_string_lossy().ends_with(".mscene.ron") {
        crate::load_scene_ron(&absolute)
    } else {
        return Err(corrupt(&"expected an .mscene.ron or .mscene.bin scene"));
    };
    let mut scene = scene.map_err(|error| corrupt(&error))?;
    if relative.to_string_lossy().ends_with(".mscene.ron") && scene.entities.iter().any(|record| record.prefab_link.is_some()) {
        let mut registry = crate::PrefabSourceRegistry::scan(project).map_err(|error| corrupt(&error))?;
        crate::materialize_scene_variants(&mut scene, &mut registry).map_err(|error| corrupt(&error))?;
    }
    Ok(scene)
}

fn preflight_sprites(world: &mut World, project: &Path, mut references: std::collections::BTreeSet<me_render::sprite_assets::SpriteReference>) -> Result<(), String> {
    use me_render::sprite_assets::{SpriteAssets, SpriteReference};
    references.extend(world.query::<&me_render::SpriteRenderer>().iter(world)
        .map(|sprite| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id })
        .filter(|reference| !reference.is_empty()));
    if references.is_empty() { return Ok(()); }
    let mut assets = SpriteAssets::open(project)?;
    for reference in &references { assets.validate_source(reference)?; }
    Ok(())
}

pub fn preflight_particle_textures(world: &mut World, renderer: &mut me_render::SceneRenderer,
    assets: &mut Option<Result<me_render::sprite_assets::SpriteAssets, String>>, project: &Path) -> Result<(), String> {
    let mut query = world.query::<(me_ecs::Entity, &me_vfx::ParticleSystem2D)>();
    let emitters = query.iter(world);
    me_render::particle_2d_frame::warm_particle_sprites(renderer, assets, project, emitters,
        me_render::particle_2d_assets::ParticleSpritePolicy::Editor).map_err(|error| error.to_string())
}

pub fn apply_pending(
    world: &mut World,
    preflight: impl FnOnce(&mut World, &Path, &Path) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, &Path, &SceneAsset),
    ready: impl FnOnce(&mut World, &Path),
) -> bool {
    let Some(request) = world.get_resource_mut::<SceneSwitchQueue>().and_then(|mut queue| queue.take_request()) else { return false; };
    let Some(runtime) = world.get_non_send::<RuntimeScenes>() else { return false; };
    let prepared = (|| {
        let address = match request {
            SceneSwitchTarget::Index(index) => SceneAddress::Index(index),
            SceneSwitchTarget::PathOrName(path) => SceneAddress::PathOrName(path),
            SceneSwitchTarget::Guid(guid) => SceneAddress::Guid(guid),
        };
        let target = runtime.catalog.resolve(&address)?;
        let relative = Path::new(target.load_path());
        let project = &runtime.scripts.project_root;
        let scene = read_target(project, relative)?;
        let mut scratch = World::new();
        try_restore_scene_snapshot(&mut scratch, &scene)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        let animations = AnimationAssets2D::load(&mut scratch, project)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        let sprite_references = animations.scene_sprite_references(&mut scratch);
        preflight_sprites(&mut scratch, project, sprite_references)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        crate::skinning_3d::preflight_skinning_3d(&mut scratch, project, None)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        preflight(&mut scratch, project, relative)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        let scripts = me_script::prepare_play_session(&mut scratch, runtime.scripts.clone(), true)
            .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
        Ok::<_, ProjectError>((scene, animations, target.path.clone(), project.clone(), scripts, runtime.asset_revision))
    })();
    let (scene, animations, path, project, scripts, asset_revision) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            tracing::warn!(%error, "scene switch preflight failed");
            world.resource_mut::<SceneSwitchQueue>().last_error = Some(error);
            return false;
        }
    };
    let old_time = world.get_resource::<Time>().copied();
    stop_requests(world);
    me_script::end_play_session(world);
    teardown(world, &project, &scene);
    crate::camera_follow_2d::end_play_camera_follow_2d(world);
    me_render::tilemap::reset_tile_animation_clock(world);
    me_render::TrailRuntime2D::end_session(world);
    try_restore_scene_snapshot(world, &scene).expect("scene records were validated before teardown");
    if let Some(mut history) = world.get_resource_mut::<crate::TransactionLog>() { history.clear_scene_history(); }
    if let Some(old) = old_time {
        let mut time = world.resource_mut::<Time>();
        time.frame_count = old.frame_count;
        time.elapsed_seconds = old.elapsed_seconds;
        time.delta_seconds = old.delta_seconds;
        time.fixed_steps_this_frame = old.fixed_steps_this_frame;
        time.single_fixed_step = old.single_fixed_step;
        time.fixed_accumulator = 0.0;
    }
    if let Some(mut extracted) = world.get_resource_mut::<me_render::ExtractedScene>() { *extracted = Default::default(); }
    let runtime = world.remove_non_send::<RuntimeScenes>().expect("active scene runtime");
    world.resource_mut::<SceneSwitchQueue>().set_current(active_scene(&runtime.catalog, &path));
    world.resource_mut::<SceneSwitchQueue>().set_tearing_down(false);
    world.insert_non_send(runtime);
    crate::tilemap_physics::set_tilemap_physics_project(world, &project, asset_revision);
    crate::skinning_3d::restart_skinning_3d(world, &project);
    crate::sprite_parts_2d::SpritePartRuntime2D::prepare(world, &project);
    me_render::TrailRuntime2D::begin_session(world);
    AnimationRuntime2D::begin(world, animations);
    if let Err(error) = scripts.install(world) {
        tracing::error!(%error, "could not initialize replacement scene scripts");
    }
    let _ = world.run_system_once(me_ecs::propagate_transforms_system);
    me_physics::sync_bodies_and_colliders_2d(world);
    me_physics::sync_bodies_and_colliders_3d(world);
    if let Err(error) = me_vfx::initialize_particle_simulation_2d(world) { tracing::error!(%error); }
    if let Err(error) = me_vfx::initialize_particle_simulation_3d(world) { tracing::error!(%error); }
    ready(world, &project);
    AnimationRuntime2D::dispatch_initial_events(world);
    crate::camera_follow_2d::begin_play_camera_follow_2d(world);
    true
}
