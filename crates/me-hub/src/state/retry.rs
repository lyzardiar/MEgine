use super::{RetryEngine, State, Update};
use crate::launch_runner::{Attempt, Failure, Request, WAIT};
use me_project::same_directory;
use std::{path::{Path, PathBuf}, thread};

impl State {
    pub(super) fn failed(&mut self, root: PathBuf, error: Failure, generation: u64) {
        self.active.remove(&root);
        self.diagnostics.insert(root.clone(), error);
        if generation < self.verified_generation { self.recheck_retry_engine(&root); }
    }

    fn engine_failure(&self, root: &Path) -> bool {
        self.diagnostics.get(root).is_some_and(|failure| matches!(failure.error.code.as_str(), "EngineUnavailable" | "VersionMismatch" | "EngineIdentityMismatch"))
    }

    pub(super) fn recheck_retry_engine(&mut self, root: &Path) {
        if !self.engine_failure(root) { return; }
        let Some(request) = self.requests.get_mut(root) else { return; };
        let row = self.snapshot.recent.iter().chain(&self.snapshot.discovered).find(|row| row.entry.root == root);
        let Some((row, project)) = row.and_then(|row| row.project.as_ref().ok().map(|project| (row, project))) else {
            self.retry_engines.remove(root);
            return;
        };
        let matching: Vec<_> = self.snapshot.engines(request.role).into_iter().filter(|install| install.matches(project)).collect();
        let usable = |path: &Path| matching.iter().any(|install| same_directory(path, &install.root));
        let selected = row.entry.engine.as_deref();
        if let Some(RetryEngine::Rebound(path)) = self.retry_engines.get(root)
            && selected.is_some_and(|selected| same_directory(selected, path)) && usable(path)
        { return; }
        // Match install::select: automatic selection needs a unique match or an eligible catalog binding.
        let fallback = matching.len() == 1 || selected.is_some_and(usable);
        let explicit = request.engine.as_deref().is_some_and(usable);
        if explicit || fallback {
            if !explicit { request.engine = None; }
            self.retry_engines.insert(root.to_owned(), RetryEngine::Verified);
        } else {
            self.retry_engines.remove(root);
        }
    }

    pub fn retry_hint(&self, root: &Path) -> Option<String> {
        if self.active.contains(root) || !self.diagnostics.contains_key(root) { return None; }
        if let Some(scene) = self.scene_overrides.get(root) { return Some(format!("Scene override set to {} · Click Retry Launch", scene.display())); }
        if self.state_error.is_some() || !self.engine_failure(root) { return None; }
        Some(match self.retry_engines.get(root)? {
            RetryEngine::Rebound(_) => "EngineUpdated · Ready to Retry",
            RetryEngine::Verified => "Matching engine verified · Click Retry Launch",
        }.into())
    }

    pub fn start(&mut self, mut request: Request) {
        if self.cache.is_running(&request.root) || !self.active.insert(request.root.clone()) { return; }
        let root = request.root.clone();
        self.queued_retries.remove(&root);
        self.diagnostics.remove(&root);
        self.retry_engines.remove(&root);
        if let Some(scene) = self.scene_overrides.remove(&root) { request.scene = Some(scene); }
        // The child receives the override once. A later retry without a new override resolves the current manifest.
        self.requests.insert(root.clone(), Request { scene: None, ..request.clone() });
        let (store, tx, generation) = (self.store.clone(), self.tx.clone(), self.verified_generation);
        thread::spawn(move || { let _ = tx.send(Update::Attempt(root, generation, Box::new(Attempt::start(store, request, WAIT)))); });
    }

    pub fn retry(&mut self) {
        if let Some(root) = self.selected_row().map(|row| row.entry.root.clone()) { self.retry_project(&root); }
    }

    pub(super) fn retry_project(&mut self, root: &Path) {
        if self.active.contains(root) || !self.diagnostics.contains_key(root) { return; }
        let Some(request) = self.requests.get(root).cloned() else { return; };
        if self.verifying_engines && self.engine_failure(root) {
            self.queued_retries.insert(root.to_owned());
            return;
        }
        self.start(request);
    }

    pub fn wait_more(&mut self) {
        if let Some(root) = &self.selected && let Some((attempt, _)) = self.attempts.get_mut(root) {
            attempt.extend();
            self.timeouts.remove(root);
            self.diagnostics.remove(root);
        }
    }

    pub fn cancel(&mut self) {
        if let Some(root) = &self.selected && self.timeouts.remove(root) {
            self.attempts.remove(root);
            self.active.remove(root);
            self.diagnostics.remove(root);
            self.requests.remove(root);
            self.retry_engines.remove(root);
        }
    }
}
