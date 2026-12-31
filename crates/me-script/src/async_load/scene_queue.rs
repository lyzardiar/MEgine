//! ECS resource coordinating asynchronous scene load requests between scripts and the host.

use crate::{ActiveRuntimeScene, SceneSwitchTarget};
use me_ecs::Resource;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_QUEUED_REQUESTS: usize = 8;

#[derive(Clone, Debug)]
pub struct AsyncSceneRequest {
    pub id: u64,
    pub target: SceneSwitchTarget,
    pub additive: bool,
    pub activate_on_ready: bool,
}

#[derive(Clone, Debug)]
pub struct AsyncSceneProgressEvent {
    pub id: u64,
    pub progress: f32,
    pub phase: &'static str,
    pub scene: Option<ActiveRuntimeScene>,
    pub error: Option<(String, String)>,
    pub canceled: bool,
    pub done: bool,
}

#[derive(Default)]
struct SharedState {
    next_id: u64,
    tearing_down: bool,
    requests: VecDeque<AsyncSceneRequest>,
    events: VecDeque<AsyncSceneProgressEvent>,
    canceled: BTreeSet<u64>,
    activated: BTreeSet<u64>,
}

#[derive(Clone, Default, Resource)]
pub struct AsyncSceneLoadQueue {
    project_root: Option<PathBuf>,
    shared: Arc<Mutex<SharedState>>,
}

impl AsyncSceneLoadQueue {
    pub fn with_project_root(project_root: impl Into<PathBuf>) -> Self {
        let root = project_root.into();
        Self {
            project_root: (!root.as_os_str().is_empty()).then_some(root),
            shared: Arc::new(Mutex::new(SharedState::default())),
        }
    }

    pub fn project_root(&self) -> Option<&std::path::Path> {
        self.project_root.as_deref()
    }

    pub fn set_tearing_down(&mut self, active: bool) {
        if let Ok(mut state) = self.shared.lock() {
            state.tearing_down = active;
        }
    }

    pub fn is_tearing_down(&self) -> bool {
        self.shared.lock().map_or(false, |s| s.tearing_down)
    }

    pub(crate) fn enqueue_shared(&self, target: SceneSwitchTarget, additive: bool, activate_on_ready: bool) -> Result<u64, &'static str> {
        let mut state = self.shared.lock().map_err(|_| "Async scene load queue is poisoned")?;
        if state.tearing_down {
            return Err("Scene load cannot start during teardown");
        }
        if state.requests.len() >= MAX_QUEUED_REQUESTS {
            return Err("Too many queued async scene loads");
        }
        let id = state.next_id.checked_add(1).ok_or("Async scene load ID exhausted")?;
        state.next_id = id;
        state.requests.push_back(AsyncSceneRequest { id, target, additive, activate_on_ready });
        Ok(id)
    }

    pub fn enqueue(&mut self, target: SceneSwitchTarget, additive: bool, activate_on_ready: bool) -> Result<u64, &'static str> {
        self.enqueue_shared(target, additive, activate_on_ready)
    }

    pub fn take_next(&mut self) -> Option<AsyncSceneRequest> {
        let mut state = self.shared.lock().ok()?;
        while let Some(request) = state.requests.pop_front() {
            if !state.canceled.remove(&request.id) {
                return Some(request);
            }
        }
        None
    }

    pub fn has_pending(&self) -> bool {
        self.shared.lock().is_ok_and(|s| !s.requests.is_empty() || !s.events.is_empty())
    }

    pub(crate) fn cancel_shared(&self, id: u64) -> bool {
        let Ok(mut state) = self.shared.lock() else { return false; };
        if let Some(pos) = state.requests.iter().position(|req| req.id == id) {
            state.requests.remove(pos);
            state.activated.remove(&id);
            return true;
        }
        state.canceled.insert(id)
    }

    pub fn cancel(&mut self, id: u64) -> bool {
        self.cancel_shared(id)
    }

    pub fn is_canceled(&self, id: u64) -> bool {
        self.shared.lock().is_ok_and(|s| s.canceled.contains(&id))
    }

    pub fn clear_request_flags(&mut self, id: u64) {
        if let Ok(mut state) = self.shared.lock() {
            state.canceled.remove(&id);
            state.activated.remove(&id);
        }
    }

    pub(crate) fn activate_shared(&self, id: u64) -> bool {
        let Ok(mut state) = self.shared.lock() else { return false; };
        if state.canceled.contains(&id) {
            return false;
        }
        state.activated.insert(id)
    }

    pub fn activate(&mut self, id: u64) -> bool {
        self.activate_shared(id)
    }

    pub fn is_activated(&self, id: u64) -> bool {
        self.shared.lock().is_ok_and(|s| s.activated.contains(&id))
    }

    pub fn push_progress(&mut self, id: u64, progress: f32, phase: &'static str) {
        if let Ok(mut state) = self.shared.lock() {
            state.events.push_back(AsyncSceneProgressEvent {
                id,
                progress: progress.clamp(0.0, 1.0),
                phase,
                scene: None,
                error: None,
                canceled: false,
                done: false,
            });
        }
    }

    pub fn push_complete(&mut self, id: u64, scene: ActiveRuntimeScene) {
        if let Ok(mut state) = self.shared.lock() {
            state.events.push_back(AsyncSceneProgressEvent {
                id,
                progress: 1.0,
                phase: "complete",
                scene: Some(scene),
                error: None,
                canceled: false,
                done: true,
            });
        }
    }

    pub fn push_error(&mut self, id: u64, code: impl Into<String>, message: impl Into<String>) {
        if let Ok(mut state) = self.shared.lock() {
            state.events.push_back(AsyncSceneProgressEvent {
                id,
                progress: 0.0,
                phase: "failed",
                scene: None,
                error: Some((code.into(), message.into())),
                canceled: false,
                done: true,
            });
        }
    }

    pub fn push_canceled(&mut self, id: u64) {
        if let Ok(mut state) = self.shared.lock() {
            state.events.push_back(AsyncSceneProgressEvent {
                id,
                progress: 0.0,
                phase: "canceled",
                scene: None,
                error: None,
                canceled: true,
                done: true,
            });
        }
    }

    pub fn drain_events(&mut self) -> Vec<AsyncSceneProgressEvent> {
        self.shared.lock().map(|mut s| s.events.drain(..).collect()).unwrap_or_default()
    }
}
