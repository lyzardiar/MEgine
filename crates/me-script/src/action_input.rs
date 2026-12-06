//! Shared action evaluator and frame-end persistence for the script host.

use bevy_ecs::prelude::Resource;
use me_platform::action_eval::ActionEvaluator;
use me_platform::action_model::ActionStorageError;
use std::{path::PathBuf, sync::Arc};

#[derive(Resource)]
pub struct ScriptActionState {
    evaluator: Arc<ActionEvaluator>,
    pub override_path: Option<PathBuf>,
    save_requested: bool,
}

impl ScriptActionState {
    pub fn new(evaluator: ActionEvaluator, override_path: Option<PathBuf>) -> Self {
        Self { evaluator: Arc::new(evaluator), override_path, save_requested: false }
    }

    pub fn evaluator(&self) -> &ActionEvaluator { &self.evaluator }

    pub fn evaluator_mut(&mut self) -> &mut ActionEvaluator { Arc::make_mut(&mut self.evaluator) }

    /// Call after the frame's input routing and script callbacks have finished.
    /// A failed write preserves the request so the host can retry on a later flush.
    pub fn flush_save(&mut self) -> Result<(), ActionStorageError> {
        if self.save_requested && let Some(path) = &self.override_path {
            self.evaluator.bindings().save_overrides(path)?;
            self.evaluator_mut().acknowledge_saved_overrides();
        }
        self.save_requested = false;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn snapshot(&self) -> Arc<ActionEvaluator> { self.evaluator.clone() }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn commit(&mut self, evaluator: Option<Arc<ActionEvaluator>>, save_requested: bool) {
        if let Some(evaluator) = evaluator { self.evaluator = evaluator; }
        self.save_requested |= save_requested;
    }
}
