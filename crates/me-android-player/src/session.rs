use std::sync::Arc;

use me_app::App;
use me_ecs::World;
use me_platform::Vfs;
use me_scene::{SceneScriptHost, animation_2d::{AnimationAssets2D, AnimationPlugin2D, AnimationRuntime2D}};
use me_script::{ScriptAssetSources, ScriptHost, ScriptPlugin, ScriptSessionOptions, VfsScriptSourceLoader};

use crate::{BootError, BootStage, ErrorCode};

pub(crate) fn add_plugins(app: &mut App) {
    app.add_plugin(me_physics::PhysicsPlugin).add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D).add_plugin(me_scene::NavigationPlugin3D);
    me_scene::register_ragdoll_3d_systems(app);
}

pub(crate) fn restore(world: &mut World, vfs: &Vfs, startup: &str) -> Result<(), BootError> {
    me_scene::restore_scene_from_vfs(world, vfs, startup)
        .map_err(|error| BootError::new(BootStage::SceneRestore, ErrorCode::SceneLoadFailed, error).at(startup))?;
    me_scene::ragdoll_3d::clear_ragdoll_3d_runtime(world);
    Ok(())
}

pub(crate) fn install_storage(world: &mut World, startup: &str, home: Option<&std::path::Path>) {
    let name = startup.rsplit('/').next().unwrap_or(startup).trim_end_matches(".mscene.bin");
    let current = me_script::ActiveRuntimeScene { name: name.into(), path: startup.into(), build_index: None, enabled_count: 1 };
    world.insert_resource(me_script::SceneSwitchQueue::for_packaged_scene(current, home));
}

pub(crate) fn begin(world: &mut World, vfs: Arc<Vfs>, paths: &[String], startup: &str, entry: Option<String>) -> Result<(), BootError> {
    let scene_error = |message: String| BootError::new(BootStage::SceneRestore, ErrorCode::SceneLoadFailed, message).at(startup);
    me_scene::skinning_3d::install_mounted_skinning_3d(world, Arc::clone(&vfs), paths).map_err(&scene_error)?;
    me_scene::skinning_3d::preflight_mounted_skinning_3d(world, None).map_err(|issue| scene_error(issue.to_string()))?;
    let assets = AnimationAssets2D::load_from_vfs(world, &vfs, paths).map_err(&scene_error)?;
    assets.validate_packaged_motions().map_err(scene_error)?;
    let script_error = |message: String| {
        let error = BootError::new(BootStage::SceneRestore, ErrorCode::ScriptInitFailed, message);
        match entry.as_deref() { Some(path) => error.at(path), None => error }
    };
    let sources = ScriptAssetSources::packaged(Arc::clone(&vfs), paths).map_err(&script_error)?;
    let loader = VfsScriptSourceLoader::from_vfs(Arc::clone(&vfs), paths).map_err(|error| script_error(error.to_string()))?;
    let mut options = ScriptSessionOptions::player("", entry.clone()).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(loader));
    let scripts = me_script::prepare_play_session(world, options, false).map_err(|error| script_error(error.to_string()))?;
    SceneScriptHost::prepare_mounted_prefabs(world, &vfs, paths).map_err(scene_error)?;
    world.insert_resource(sources);
    AnimationRuntime2D::begin(world, assets);
    // Awake can query or apply impulses before the first fixed step.
    me_physics::sync_bodies_and_colliders_2d(world);
    scripts.install(world).map_err(|error| script_error(error.to_string()))?;
    let mut host = world.non_send_mut::<ScriptHost>();
    let init = host.initialization_fault().map(|fault| {
        script_error(me_script::ScriptError::Fault(fault.clone()).to_string()).at(&fault.script_path)
    });
    let logs = host.drain_logs();
    let global = logs.iter().find(|log| log.origin.hook == "script_entry" && log.fault_kind.is_some())
        .map(|log| script_error(format!("{}\n{}", log.formatted_message(), log.origin.stack_trace)).at(&log.origin.script_path));
    if let Some(error) = init.or(global) {
        me_script::end_play_session(world);
        return Err(error);
    }
    me_scene::format::start_scene_timelines(world);
    AnimationRuntime2D::dispatch_initial_events(world);
    // Publish poses edited during startup to the first rendered physics snapshot.
    me_physics::sync_bodies_and_colliders_3d(world);
    Ok(())
}

#[cfg(test)]
mod tests;
