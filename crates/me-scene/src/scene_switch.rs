use crate::{SceneAsset, animation_2d::{AnimationAssets2D, AnimationRuntime2D}};
use me_app::Time;
use me_ecs::{Entity, World, bevy_ecs::system::RunSystemOnce};
use me_project::{ProjectError, RuntimeSceneCatalog, SceneAddress, SceneEntry, contained_file, scene_short_name};
use me_script::{ActiveRuntimeScene, PreparedPlaySession, SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions};
use std::{collections::HashSet, path::Path};

const MULTIPLE_ADDITIVE_SCENES: bool = cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux"));

mod async_load;
pub use async_load::{advance_async, advance_async_with_loaders};
mod instances;
pub(crate) mod resources;
pub use resources::RuntimePrefabRenderChanges;
mod sprite_preflight;
pub use sprite_preflight::{take_checked_animation_sprites, take_checked_sprite_assets};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
pub use instances::{SceneInstance, target_entities};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneChangeKind { Single, AdditiveLoad, AdditiveUnload }

struct AdditiveScene {
    entry: SceneEntry,
    generation: u64,
}

#[cfg(any(test, feature = "render-evidence"))]
pub mod verify;
#[cfg(any(test, feature = "render-evidence"))]
pub mod verify_additive;

struct RuntimeScenes {
    catalog: RuntimeSceneCatalog,
    scripts: ScriptSessionOptions,
    asset_revision: u64,
    main_generation: u64,
    additive: Vec<AdditiveScene>,
}

pub fn begin(world: &mut World, catalog: RuntimeSceneCatalog, path: &str, scripts: ScriptSessionOptions, asset_revision: u64) {
    let generation = instances::next_generation(world);
    instances::mark_main(world, generation);
    async_load::clear(world);
    world.insert_resource(SceneSwitchQueue::for_play(active_scene(&catalog, path), &scripts));
    world.insert_resource(me_script::AsyncSceneLoadQueue::with_project_root(&scripts.project_root));
    world.insert_non_send(RuntimeScenes { catalog, scripts, asset_revision, main_generation: generation, additive: Vec::new() });
}

pub(crate) fn main_generation(world: &World) -> Option<u64> { world.get_non_send::<RuntimeScenes>().map(|runtime| runtime.main_generation) }

fn active_scene(catalog: &RuntimeSceneCatalog, path: &str) -> ActiveRuntimeScene {
    let path = path.replace('\\', "/");
    ActiveRuntimeScene {
        name: scene_short_name(&path).into(),
        build_index: catalog.active_entry(&path).and_then(|entry| entry.build_index),
        path,
        enabled_count: catalog.enabled().len() as u32,
    }
}

/// Windowed and offscreen hosts advance at their render/input boundary, where
/// they can keep the current GPU resources alive until the target is ready.
#[derive(me_ecs::Resource)]
pub struct RenderDrivenSceneSwitch;

pub fn stop_requests(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<SceneSwitchQueue>() { queue.set_tearing_down(true); }
    if let Some(mut queue) = world.get_resource_mut::<me_script::AsyncSceneLoadQueue>() { queue.set_tearing_down(true); }
}

pub fn clear(world: &mut World) {
    world.remove_non_send::<RuntimeScenes>();
    world.remove_resource::<SceneSwitchQueue>();
    world.remove_resource::<me_script::AsyncSceneLoadQueue>();
    async_load::clear(world);
    world.remove_resource::<RenderDrivenSceneSwitch>();
}

/// Resolve author scenes against the same effective sources used for packaging.
/// Cooked binary scenes already contain their snapshot and must bypass this step.
pub fn prepare_scene_prefabs(project: &Path, scene: &mut SceneAsset) -> Result<(), String> {
    if !scene.entities.iter().any(|record| record.prefab_link.is_some()) { return Ok(()); }
    let mut registry = crate::PrefabSourceRegistry::scan(project).map_err(|error| error.to_string())?;
    crate::materialize_scene_prefabs(scene, &mut registry).map_err(|error| error.to_string())?;
    Ok(())
}

/// Decode a scene from an absolute path checked by the scene switch.
pub type SceneLoader = fn(&Path) -> Result<SceneAsset, crate::format::SceneFormatError>;

pub fn read_target(project: &Path, relative: &Path) -> me_project::Result<SceneAsset> {
    read_target_with_loaders(project, relative, crate::load_scene_bin, crate::load_scene_ron)
}

fn read_target_with_loaders(project: &Path, relative: &Path, load_bin: SceneLoader, load_ron: SceneLoader) -> me_project::Result<SceneAsset> {
    let absolute = contained_file(project, relative, "SceneFileMissing")?;
    let corrupt = |error: &dyn std::fmt::Display| ProjectError::at("SceneCorruptOrUnsupported", relative, error);
    let scene = if relative.to_string_lossy().ends_with(".mscene.bin") {
        load_bin(&absolute)
    } else if relative.to_string_lossy().ends_with(".mscene.ron") {
        load_ron(&absolute)
    } else {
        return Err(corrupt(&"expected an .mscene.ron or .mscene.bin scene"));
    };
    let mut scene = scene.map_err(|error| corrupt(&error))?;
    if relative.to_string_lossy().ends_with(".mscene.ron") {
        prepare_scene_prefabs(project, &mut scene).map_err(|error| corrupt(&error))?;
    }
    Ok(scene)
}

pub fn preflight_particle_textures(world: &mut World, renderer: &mut me_render::SceneRenderer,
    assets: &mut Option<Result<me_render::sprite_assets::SpriteAssets, String>>, project: &Path) -> Result<(), String> {
    #[cfg(feature = "vfx")]
    {
        let mut query = world.query::<(me_ecs::Entity, &me_vfx::ParticleSystem2D)>();
        let emitters = query.iter(world);
        me_render::particle_2d_frame::warm_particle_sprites(renderer, assets, project, emitters,
            me_render::particle_2d_assets::ParticleSpritePolicy::Editor).map_err(|error| error.to_string())
    }
    #[cfg(not(feature = "vfx"))]
    {
        // Scene records retain particle data without a renderer that consumes their textures.
        let _ = (world, renderer, assets, project);
        Ok(())
    }
}

pub fn apply_pending(
    world: &mut World,
    preflight: impl FnOnce(&mut World, &Path, &Path) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, &Path, &SceneAsset),
    ready: impl FnOnce(&mut World, &Path),
) -> bool {
    apply_pending_with(world, |scratch, project, scene, _| preflight(scratch, project, scene),
        |world, _, project, replacement| { if let Some(scene) = replacement { teardown(world, project, scene); } },
        |world, project, kind| { if kind == SceneChangeKind::Single { ready(world, project); } }).is_some()
}

enum Change {
    Single { scene: instances::PreparedScene, animations: AnimationAssets2D, scripts: PreparedPlaySession, active: ActiveRuntimeScene },
    Load { scene: instances::PreparedScene, animations: AnimationAssets2D, entry: SceneEntry, active: ActiveRuntimeScene },
    Unload { generation: u64, entities: HashSet<Entity> },
}

struct PendingChange {
    project: std::path::PathBuf,
    asset_revision: u64,
    change: Change,
    materials: crate::physics_material_2d::RuntimeSource,
}

fn prepare_change(
    world: &mut World, request: SceneSwitchTarget,
    load_target: impl FnOnce(&Path, &Path) -> me_project::Result<SceneAsset>,
    preflight: impl FnOnce(&mut World, &Path, &Path, SceneChangeKind) -> Result<(), String>,
) -> me_project::Result<Option<PendingChange>> {
    let runtime = world.get_non_send::<RuntimeScenes>().expect("scene switch requires an active runtime");
    let (address, kind) = match request {
        SceneSwitchTarget::Index(index) => (SceneAddress::Index(index), SceneChangeKind::Single),
        SceneSwitchTarget::PathOrName(path) => (SceneAddress::PathOrName(path), SceneChangeKind::Single),
        SceneSwitchTarget::Guid(guid) => (SceneAddress::Guid(guid), SceneChangeKind::Single),
        SceneSwitchTarget::AdditivePathOrName(path) => (SceneAddress::PathOrName(path), SceneChangeKind::AdditiveLoad),
        SceneSwitchTarget::AdditiveIndex(index) => (SceneAddress::Index(index), SceneChangeKind::AdditiveLoad),
        SceneSwitchTarget::UnloadAdditive => return prepare_unload(world, None, preflight),
        SceneSwitchTarget::UnloadAdditivePathOrName(path) => return prepare_unload(world, Some(&path), preflight),
    };

    let target = runtime.catalog.resolve(&address)?.clone();
    let relative = Path::new(target.load_path());
    if kind == SceneChangeKind::AdditiveLoad && additive_already_loaded(runtime, &world.resource::<SceneSwitchQueue>().current, &target)? { return Ok(None); }
    let source = load_target(&runtime.scripts.project_root, relative)?;
    prepare_change_from_source(world, target, kind, source, preflight)
}

fn additive_already_loaded(runtime: &RuntimeScenes, current: &ActiveRuntimeScene, target: &SceneEntry) -> me_project::Result<bool> {
    let relative = Path::new(target.load_path());
    if runtime.catalog.active_entry(&current.path).is_some_and(|main| main.guid == target.guid) {
        return Err(ProjectError::at("AdditiveTargetIsMain", relative, "target is the main scene"));
    }
    if runtime.additive.iter().any(|scene| scene.entry.guid == target.guid) { return Ok(true); }
    if !MULTIPLE_ADDITIVE_SCENES && !runtime.additive.is_empty() {
        return Err(ProjectError::at("AdditiveSlotOccupied", relative, "unload the current additive scene first"));
    }
    Ok(false)
}

fn additive_to_unload<'a>(runtime: &'a RuntimeScenes, current: &ActiveRuntimeScene, request: Option<&str>) -> me_project::Result<Option<&'a AdditiveScene>> {
    let Some(request) = request else { return Ok(runtime.additive.last()); };
    if !MULTIPLE_ADDITIVE_SCENES { return Err(ProjectError::new("UnsupportedSceneOperation", "named additive unload requires a desktop host")); }
    let path = me_project::relative_path(Path::new(request))?.to_string_lossy().replace('\\', "/");
    let filename = path.rsplit('/').next().unwrap_or_default();
    let has_extension = scene_short_name(filename) != filename;
    let is_short_name = !path.contains('/') && !has_extension;
    let matches_path = |candidate: &str| {
        path == candidate || (!has_extension && path.rsplit_once('/').is_some_and(|(folder, stem)| {
            candidate.rsplit_once('/').is_some_and(|(candidate_folder, _)| folder == candidate_folder && stem == scene_short_name(candidate))
        }))
    };
    let matches_entry = |entry: &SceneEntry| {
        if is_short_name { entry.short_name == path } else { matches_path(&entry.path) || matches_path(entry.load_path()) }
    };
    let mut matches = runtime.additive.iter().filter(|scene| matches_entry(&scene.entry));
    if let Some(scene) = matches.next() {
        if matches.next().is_some() { return Err(ProjectError::new("AmbiguousSceneName", format!("{path:?}; use the full path"))); }
        return Ok(Some(scene));
    }
    if (is_short_name && current.name == path) || (!is_short_name && matches_path(&current.path))
        || runtime.catalog.active_entry(&current.path).is_some_and(matches_entry) {
        return Err(ProjectError::new("UnloadTargetIsMain", path));
    }
    Err(ProjectError::new("AdditiveSceneNotLoaded", path))
}

fn prepare_unload(
    world: &mut World, request: Option<&str>,
    preflight: impl FnOnce(&mut World, &Path, &Path, SceneChangeKind) -> Result<(), String>,
) -> me_project::Result<Option<PendingChange>> {
    let runtime = world.get_non_send::<RuntimeScenes>().expect("scene switch requires an active runtime");
    let Some(additive) = additive_to_unload(runtime, &world.resource::<SceneSwitchQueue>().current, request)? else { return Ok(None); };
    let scene = additive.entry.load_path().to_owned();
    let generation = additive.generation;
    let asset_revision = runtime.asset_revision;
    let project = runtime.scripts.project_root.clone();
    let relative = Path::new(&scene);
    let entities = instances::owned_entities(world, |owner| owner == generation);
    let mut scratch = World::new();
    instances::append_survivors(world, &mut scratch, &entities).and_then(|()| preflight(&mut scratch, &project, relative, SceneChangeKind::AdditiveUnload))
        .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
    let materials = crate::physics_material_2d::RuntimeSource::prepare_switch(world, &project, None)
        .map_err(|error| ProjectError::at("SceneCorruptOrUnsupported", relative, error))?;
    Ok(Some(PendingChange { project, asset_revision, materials, change: Change::Unload { generation, entities } }))
}

fn prepare_change_from_source(
    world: &mut World,
    target: SceneEntry,
    kind: SceneChangeKind,
    source: SceneAsset,
    preflight: impl FnOnce(&mut World, &Path, &Path, SceneChangeKind) -> Result<(), String>,
) -> me_project::Result<Option<PendingChange>> {
    let runtime = world.get_non_send::<RuntimeScenes>().expect("scene switch requires an active runtime");
    let catalog = runtime.catalog.clone();
    let options = runtime.scripts.clone();
    let asset_revision = runtime.asset_revision;
    let project = options.project_root.clone();
    let relative = Path::new(target.load_path());
    let is_additive = kind == SceneChangeKind::AdditiveLoad;
    let corrupt = |error: &dyn std::fmt::Display| ProjectError::at("SceneCorruptOrUnsupported", relative, error);
    let materials = crate::physics_material_2d::RuntimeSource::prepare_switch(world, &project, Some(&source)).map_err(|error| corrupt(&error))?;
    let scene = instances::PreparedScene::new(world, source, is_additive).map_err(|error| corrupt(&error))?;
    let mut scratch = World::new();
    scene.spawn(&mut scratch);
    let animations = AnimationAssets2D::load(&mut scratch, &project).map_err(|error| corrupt(&error))?;
    if is_additive { animations.validate_packaged_motions().map_err(|error| corrupt(&error))?; }
    let sprite_references = animations.scene_sprite_references(&mut scratch);
    sprite_preflight::validate(&mut scratch, &project, sprite_references, !is_additive).map_err(|error| corrupt(&error))?;
    crate::skinning_3d::preflight_skinning_3d(&mut scratch, &project, None).map_err(|error| corrupt(&error))?;
    crate::particle_modules_3d::sync_project(&mut scratch, &project, 0).map_err(|error| corrupt(&error))?;
    let active = active_scene(&catalog, &target.path);
    let change = if is_additive {
        let mut slot_options = options;
        slot_options.script_entry = None;
        me_script::preflight(&mut scratch, &slot_options).map_err(|error| corrupt(&error))?;
        instances::append_survivors(world, &mut scratch, &HashSet::new()).map_err(|error| corrupt(&error))?;
        preflight(&mut scratch, &project, relative, kind).map_err(|error| corrupt(&error))?;
        Change::Load { scene, animations, entry: target, active }
    } else {
        let scripts = me_script::prepare_play_session(&mut scratch, options, true).map_err(|error| corrupt(&error))?;
        preflight(&mut scratch, &project, relative, kind).map_err(|error| corrupt(&error))?;
        Change::Single { scene, animations, scripts, active }
    };
    Ok(Some(PendingChange { project, asset_revision, change, materials }))
}

/// Consume the frame's request. The preflight world describes the post-commit entity
/// set, including survivors on additive changes. Publish staged host resources in ready.
pub fn apply_pending_with(
    world: &mut World,
    preflight: impl FnOnce(&mut World, &Path, &Path, SceneChangeKind) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, SceneChangeKind, &Path, Option<&SceneAsset>),
    ready: impl FnOnce(&mut World, &Path, SceneChangeKind),
) -> Option<SceneChangeKind> {
    apply_pending_with_loaders(world, crate::load_scene_bin, crate::load_scene_ron, preflight, teardown, ready)
}

/// Let hosts supply scene decoders while keeping path checks, Prefab preparation and transaction handling here.
pub fn apply_pending_with_loaders(
    world: &mut World, load_bin: SceneLoader, load_ron: SceneLoader,
    preflight: impl FnOnce(&mut World, &Path, &Path, SceneChangeKind) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, SceneChangeKind, &Path, Option<&SceneAsset>),
    ready: impl FnOnce(&mut World, &Path, SceneChangeKind),
) -> Option<SceneChangeKind> {
    let Some(request) = world.get_resource_mut::<SceneSwitchQueue>()?.take_request() else {
        return advance_async_with_loaders(world, load_bin, load_ron, preflight, teardown, ready);
    };
    world.get_non_send::<RuntimeScenes>()?;
    let load_target = |project: &Path, relative: &Path| read_target_with_loaders(project, relative, load_bin, load_ron);
    let pending = match prepare_change(world, request, load_target, preflight) {
        Ok(prepared) => prepared?,
        Err(error) => {
            tracing::warn!(%error, "scene switch preflight failed");
            world.resource_mut::<SceneSwitchQueue>().last_error = Some(error);
            return None;
        }
    };
    Some(commit_pending(world, pending, teardown, ready))
}

fn commit_pending(
    world: &mut World,
    pending: PendingChange,
    teardown: impl FnOnce(&mut World, SceneChangeKind, &Path, Option<&SceneAsset>),
    ready: impl FnOnce(&mut World, &Path, SceneChangeKind),
) -> SceneChangeKind {
    let PendingChange { project, asset_revision, change, materials } = pending;
    stop_requests(world);
    let (kind, added) = match change {
        Change::Single { scene, animations, scripts, active } => {
            me_vfx::reset_particle_simulation_2d(world);
            remove_additive_for_teardown(world);
            me_script::end_play_session(world);
            teardown(world, SceneChangeKind::Single, &project, Some(scene.asset()));
            replace_scene(world, scene, animations, scripts, active, &project, asset_revision, materials);
            (SceneChangeKind::Single, None)
        }
        Change::Load { scene, animations, entry, active } => {
            teardown(world, SceneChangeKind::AdditiveLoad, &project, None);
            me_script::ScriptCanvasCoordinates::invalidate(world);
            let generation = instances::next_generation(world);
            let entities = scene.append(world, generation);
            materials.apply(world, &project);
            for &entity in &entities {
                if let Some(mut timeline) = world.get_mut::<me_anim::TimelinePlayer>(entity) { timeline.playing = true; }
            }
            world.get_non_send_mut::<RuntimeScenes>().expect("scene switch requires an active runtime").additive.push(AdditiveScene { entry, generation });
            let mut queue = world.resource_mut::<SceneSwitchQueue>();
            queue.set_additive(Some(active));
            queue.set_tearing_down(false);
            resources::add_scene(world, &project, animations, &entities);
            me_script::activate_scene_entities(world, &entities);
            resources::synchronize(world);
            (SceneChangeKind::AdditiveLoad, Some(entities))
        }
        Change::Unload { generation, entities } => {
            me_script::destroy_scene_entities(world, &entities);
            teardown(world, SceneChangeKind::AdditiveUnload, &project, None);
            resources::remove_scene(world, &entities);
            let latest = {
                let mut runtime = world.get_non_send_mut::<RuntimeScenes>().expect("scene switch requires an active runtime");
                runtime.additive.retain(|scene| scene.generation != generation);
                runtime.additive.last().map(|scene| active_scene(&runtime.catalog, &scene.entry.path))
            };
            world.resource_mut::<SceneSwitchQueue>().set_additive(latest);
            materials.apply(world, &project);
            me_script::ScriptCanvasCoordinates::invalidate(world);
            (SceneChangeKind::AdditiveUnload, None)
        }
    };
    world.resource_mut::<SceneSwitchQueue>().set_tearing_down(false);
    if let Some(mut queue) = world.get_resource_mut::<me_script::AsyncSceneLoadQueue>() { queue.set_tearing_down(false); }
    ready(world, &project, kind);
    if kind == SceneChangeKind::Single {
        crate::format::start_scene_timelines(world);
        AnimationRuntime2D::dispatch_initial_events(world);
        crate::camera_follow_2d::begin_play_camera_follow_2d(world);
    }
    if let Some(entities) = added { AnimationRuntime2D::dispatch_scene_initial_events(world, &entities); }
    kind
}

/// Stop discards every additive scene before the host stops the main Play session.
pub fn unload_additive_for_stop(world: &mut World) {
    stop_requests(world);
    remove_additive_for_teardown(world);
}

fn remove_additive_for_teardown(world: &mut World) {
    let Some(runtime) = world.get_non_send::<RuntimeScenes>() else { return; };
    if runtime.additive.is_empty() { return; }
    let generations: HashSet<_> = runtime.additive.iter().map(|scene| scene.generation).collect();
    let entities = instances::owned_entities(world, |owner| generations.contains(&owner));
    me_script::destroy_scene_entities(world, &entities);
    resources::remove_scene(world, &entities);
    world.get_non_send_mut::<RuntimeScenes>().expect("scene switch requires an active runtime").additive.clear();
    world.resource_mut::<SceneSwitchQueue>().set_additive(None);
}

fn replace_scene(world: &mut World, scene: instances::PreparedScene, animations: AnimationAssets2D, scripts: PreparedPlaySession,
    active: ActiveRuntimeScene, project: &Path, asset_revision: u64, materials: crate::physics_material_2d::RuntimeSource) {
    let old_time = world.get_resource::<Time>().copied();
    crate::camera_follow_2d::end_play_camera_follow_2d(world);
    me_render::tilemap::reset_tile_animation_clock(world);
    me_render::TrailRuntime2D::end_session(world);
    scene.replace(world);
    materials.apply(world, project);
    let generation = instances::next_generation(world);
    instances::mark_main(world, generation);
    world.get_non_send_mut::<RuntimeScenes>().expect("scene switch requires an active runtime").main_generation = generation;
    if let Some(mut history) = world.get_resource_mut::<crate::TransactionLog>() { history.clear_scene_history(); }
    if let Some(old) = old_time {
        let mut time = world.resource_mut::<Time>();
        time.frame_count = old.frame_count;
        time.elapsed_seconds = old.elapsed_seconds;
        time.delta_seconds = old.delta_seconds;
        time.unscaled_delta_seconds = old.unscaled_delta_seconds;
        time.unscaled_elapsed_seconds = old.unscaled_elapsed_seconds;
        time.time_scale = old.time_scale();
        time.fixed_steps_this_frame = old.fixed_steps_this_frame;
        time.single_fixed_step = old.single_fixed_step;
        time.fixed_accumulator = 0.0;
    }
    if let Some(mut extracted) = world.get_resource_mut::<me_render::ExtractedScene>() { *extracted = Default::default(); }
    let mut queue = world.resource_mut::<SceneSwitchQueue>();
    queue.set_current(active);
    queue.set_tearing_down(false);
    // The old VM no longer owns a listener. Discard its pending reads before new onAwake requests.
    async_load::clear(world);
    world.insert_resource(me_script::AsyncSceneLoadQueue::with_project_root(project));
    crate::tilemap_physics::set_tilemap_physics_project(world, project, asset_revision);
    crate::skinning_3d::restart_skinning_3d(world, project);
    if let Err(error) = crate::particle_modules_3d::sync_project(world, project, 0) { tracing::error!(%error); }
    crate::sprite_parts_2d::SpritePartRuntime2D::prepare(world, project);
    me_render::TrailRuntime2D::begin_session(world);
    AnimationRuntime2D::begin(world, animations);
    if world.contains_resource::<Time>() {
        me_vfx::begin_particle_script_emit_session_2d(world);
        me_vfx::begin_particle_playback_3d(world);
    }
    if let Err(error) = scripts.install(world) {
        me_vfx::reset_particle_simulation_2d(world);
        me_vfx::reset_particle_simulation_3d(world);
        tracing::error!(%error, "could not initialize replacement scene scripts");
    }
    let _ = world.run_system_once(me_ecs::propagate_transforms_system);
    if world.contains_resource::<me_physics::PhysicsWorld2D>() { me_physics::sync_bodies_and_colliders_2d(world); }
    if world.contains_resource::<me_physics::PhysicsWorld3D>() { me_physics::sync_bodies_and_colliders_3d(world); }
    if world.contains_resource::<Time>() {
        if let Err(error) = me_vfx::initialize_particle_simulation_2d(world) { tracing::error!(%error); }
        if let Err(error) = me_vfx::initialize_particle_simulation_3d(world) { tracing::error!(%error); }
    }
}
