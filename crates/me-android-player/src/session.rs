use std::sync::Arc;

use me_app::App;
use me_ecs::World;
use me_platform::Vfs;
use me_scene::{SceneScriptHost, animation_2d::{AnimationAssets2D, AnimationPlugin2D, AnimationRuntime2D}};
use me_script::{ScriptHost, ScriptPlugin, ScriptSessionOptions, VfsScriptSourceLoader};

use crate::{BootError, BootStage, ErrorCode};

pub(crate) fn add_plugins(app: &mut App) {
    app.add_plugin(ScriptPlugin).add_plugin(AnimationPlugin2D);
}

pub(crate) fn restore(world: &mut World, vfs: &Vfs, startup: &str) -> Result<(), BootError> {
    me_scene::restore_scene_from_vfs(world, vfs, startup).map(|_| ())
        .map_err(|error| BootError::new(BootStage::SceneRestore, ErrorCode::SceneLoadFailed, error).at(startup))
}

pub(crate) fn begin(world: &mut World, vfs: Arc<Vfs>, paths: &[String], startup: &str, entry: Option<String>) -> Result<(), BootError> {
    let scene_error = |message: String| BootError::new(BootStage::SceneRestore, ErrorCode::SceneLoadFailed, message).at(startup);
    let assets = AnimationAssets2D::load_from_vfs(world, &vfs, paths).map_err(&scene_error)?;
    assets.validate_packaged_motions().map_err(scene_error)?;
    let script_error = |message: String| {
        let error = BootError::new(BootStage::SceneRestore, ErrorCode::ScriptInitFailed, message);
        match entry.as_deref() { Some(path) => error.at(path), None => error }
    };
    let loader = VfsScriptSourceLoader::from_vfs(vfs, paths).map_err(|error| script_error(error.to_string()))?;
    let mut options = ScriptSessionOptions::player("", entry.clone()).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(loader));
    AnimationRuntime2D::begin(world, assets);
    me_script::begin_play_session(world, options).map_err(|error| script_error(error.to_string()))?;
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
    AnimationRuntime2D::dispatch_initial_events(world);
    Ok(())
}

// Main integrates 58cc7e0 separately. Its inherent method takes precedence over this
// compatibility trait on the integrated branch. The pre-event runtime already publishes F0
// pose in begin(), and has no event data to dispatch.
#[allow(dead_code)]
trait PreEventRuntime {
    fn dispatch_initial_events(_: &mut World) {}
}
impl PreEventRuntime for AnimationRuntime2D {}

#[cfg(test)]
mod tests;
