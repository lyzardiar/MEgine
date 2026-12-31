//! Asynchronous scene loading driven by `me-jobs` IO tasks and `AsyncSceneLoadQueue`.

use super::{
    RuntimeScenes, SceneChangeKind, SceneLoader, active_scene, commit_pending, prepare_change, read_target_with_loaders,
};
use crate::SceneAsset;
use me_ecs::World;
use me_project::{ProjectError, SceneAddress, SceneEntry};
use me_script::{AsyncSceneLoadQueue, AsyncSceneRequest, SceneSwitchQueue, SceneSwitchTarget};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type ReadOutcome = Arc<Mutex<Option<me_project::Result<SceneAsset>>>>;

enum State {
    Idle,
    Reading {
        req: AsyncSceneRequest,
        target: SceneEntry,
        is_additive: bool,
        outcome: ReadOutcome,
        #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        _task: me_jobs::Task<()>,
    },
    Decoded {
        req: AsyncSceneRequest,
        target: SceneEntry,
        is_additive: bool,
        source: SceneAsset,
    },
}

impl Default for State {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Default)]
struct AsyncSceneRunner {
    state: State,
}

pub(crate) fn clear(world: &mut World) {
    world.remove_non_send::<AsyncSceneRunner>();
}

pub fn advance_async(
    world: &mut World,
    preflight: impl FnOnce(&mut World, &std::path::Path, &std::path::Path, SceneChangeKind) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, SceneChangeKind, &std::path::Path, Option<&SceneAsset>),
    ready: impl FnOnce(&mut World, &std::path::Path, SceneChangeKind),
) -> Option<SceneChangeKind> {
    advance_async_with_loaders(world, crate::load_scene_bin, crate::load_scene_ron, preflight, teardown, ready)
}

pub fn advance_async_with_loaders(
    world: &mut World,
    load_bin: SceneLoader,
    load_ron: SceneLoader,
    preflight: impl FnOnce(&mut World, &std::path::Path, &std::path::Path, SceneChangeKind) -> Result<(), String>,
    teardown: impl FnOnce(&mut World, SceneChangeKind, &std::path::Path, Option<&SceneAsset>),
    ready: impl FnOnce(&mut World, &std::path::Path, SceneChangeKind),
) -> Option<SceneChangeKind> {
    if !world.contains_resource::<AsyncSceneLoadQueue>() || world.get_non_send::<RuntimeScenes>().is_none() {
        return None;
    }
    let state = world
        .remove_non_send::<AsyncSceneRunner>()
        .map_or(State::Idle, |runner| runner.state);

    let (next_state, committed) = match state {
        State::Idle => start_next(world, load_bin, load_ron),
        State::Reading { req, target, is_additive, outcome, #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))] _task } => {
            if is_canceled(world, req.id) {
                finish_canceled(world, req.id);
                (State::Idle, None)
            } else {
                let maybe = outcome.lock().ok().and_then(|mut slot| slot.take());
                match maybe {
                    None => (
                        State::Reading {
                            req,
                            target,
                            is_additive,
                            outcome,
                            #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                            _task,
                        },
                        None,
                    ),
                    Some(Ok(source)) => {
                        let mut queue = world.resource_mut::<AsyncSceneLoadQueue>();
                        queue.push_progress(req.id, 0.5, "decoded");
                        if !req.activate_on_ready && !queue.is_activated(req.id) {
                            queue.push_progress(req.id, 0.8, "ready");
                        }
                        (State::Decoded { req, target, is_additive, source }, None)
                    }
                    Some(Err(error)) => {
                        finish_error(world, req.id, error);
                        (State::Idle, None)
                    }
                }
            }
        }
        State::Decoded { req, target, is_additive, source } => {
            if is_canceled(world, req.id) {
                finish_canceled(world, req.id);
                (State::Idle, None)
            } else if !req.activate_on_ready && !world.resource::<AsyncSceneLoadQueue>().is_activated(req.id) {
                (State::Decoded { req, target, is_additive, source }, None)
            } else {
                let runtime = world.get_non_send::<RuntimeScenes>().expect("scene switch requires an active runtime");
                let active = active_scene(&runtime.catalog, &target.path);
                // The host owns staged GPU and audio resources for this frame only. Recheck
                // additive occupancy after the asynchronous read, then preflight and publish together.
                world.resource_mut::<AsyncSceneLoadQueue>().push_progress(req.id, 0.85, "preflight");
                match prepare_change(world, req.target, |_, _| Ok(source), preflight) {
                    Ok(pending) => {
                        let mut queue = world.resource_mut::<AsyncSceneLoadQueue>();
                        queue.clear_request_flags(req.id);
                        queue.push_progress(req.id, 1.0, "complete");
                        queue.push_complete(req.id, active);
                        if !is_additive && pending.is_some() {
                            super::stop_requests(world);
                            me_script::flush_scene_load_callbacks(world);
                        }
                        (State::Idle, pending.map(|change| commit_pending(world, change, teardown, ready)))
                    }
                    Err(error) => {
                        finish_error(world, req.id, error);
                        (State::Idle, None)
                    }
                }
            }
        }
    };

    if !matches!(next_state, State::Idle) { world.insert_non_send(AsyncSceneRunner { state: next_state }); }
    committed
}

fn start_next(world: &mut World, load_bin: SceneLoader, load_ron: SceneLoader) -> (State, Option<SceneChangeKind>) {
    let Some(req) = world.resource_mut::<AsyncSceneLoadQueue>().take_next() else {
        return (State::Idle, None);
    };
    let (catalog, project, existing_additive) = {
        let runtime = world.get_non_send::<RuntimeScenes>().expect("scene switch requires an active runtime");
        (runtime.catalog.clone(), runtime.scripts.project_root.clone(), runtime.additive.as_ref().map(|a| a.entry.guid))
    };
    let (address, is_additive) = match &req.target {
        SceneSwitchTarget::Index(index) => (SceneAddress::Index(*index), false),
        SceneSwitchTarget::PathOrName(path) => (SceneAddress::PathOrName(path.clone()), false),
        SceneSwitchTarget::Guid(guid) => (SceneAddress::Guid(*guid), false),
        SceneSwitchTarget::AdditivePathOrName(path) => (SceneAddress::PathOrName(path.clone()), true),
        SceneSwitchTarget::AdditiveIndex(index) => (SceneAddress::Index(*index), true),
        SceneSwitchTarget::UnloadAdditive => {
            finish_error(world, req.id, ProjectError::new("UnsupportedAsyncTarget", "UnloadAdditive is synchronous"));
            return (State::Idle, None);
        }
    };

    let target = match catalog.resolve(&address) {
        Ok(entry) => entry.clone(),
        Err(error) => {
            finish_error(world, req.id, error);
            return (State::Idle, None);
        }
    };
    let relative = PathBuf::from(target.load_path());
    if is_additive {
        let current = &world.resource::<SceneSwitchQueue>().current;
        if catalog.active_entry(&current.path).is_some_and(|main| main.guid == target.guid) {
            finish_error(world, req.id, ProjectError::at("AdditiveTargetIsMain", &relative, "target is the main scene"));
            return (State::Idle, None);
        }
        if let Some(guid) = existing_additive {
            if guid == target.guid {
                let active = active_scene(&catalog, &target.path);
                world.resource_mut::<AsyncSceneLoadQueue>().push_progress(req.id, 1.0, "complete");
                world.resource_mut::<AsyncSceneLoadQueue>().push_complete(req.id, active);
                return (State::Idle, None);
            }
            finish_error(world, req.id, ProjectError::at("AdditiveSlotOccupied", &relative, "unload the current additive scene first"));
            return (State::Idle, None);
        }
    }

    world.resource_mut::<AsyncSceneLoadQueue>().push_progress(req.id, 0.15, "reading");
    let outcome: ReadOutcome = Arc::new(Mutex::new(None));
    #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let _task = {
        let out = outcome.clone();
        me_jobs::spawn_platform_io(async move {
            let loaded = read_target_with_loaders(&project, &relative, load_bin, load_ron);
            if let Ok(mut slot) = out.lock() {
                *slot = Some(loaded);
            }
        })
    };
    #[cfg(not(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux"))))]
    {
        let loaded = read_target_with_loaders(&project, &relative, load_bin, load_ron);
        if let Ok(mut slot) = outcome.lock() {
            *slot = Some(loaded);
        }
    }

    (
        State::Reading {
            req,
            target,
            is_additive,
            outcome,
            #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
            _task,
        },
        None,
    )
}

fn is_canceled(world: &World, id: u64) -> bool {
    world.resource::<AsyncSceneLoadQueue>().is_canceled(id)
}

fn finish_canceled(world: &mut World, id: u64) {
    let mut queue = world.resource_mut::<AsyncSceneLoadQueue>();
    queue.clear_request_flags(id);
    queue.push_canceled(id);
}

fn finish_error(world: &mut World, id: u64, error: ProjectError) {
    tracing::warn!(%error, "async scene load failed");
    let code = error.code.clone();
    let message = error.to_string();
    world.resource_mut::<SceneSwitchQueue>().last_error = Some(error);
    let mut queue = world.resource_mut::<AsyncSceneLoadQueue>();
    queue.clear_request_flags(id);
    queue.push_error(id, code, message);
}
