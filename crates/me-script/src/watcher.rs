//! Zero-dependency file mtime watcher for deterministic JS script hot-reloading.

use crate::{ScriptError, ScriptHost};
use crate::source_revision::{ScriptDependencyGraph, ScriptReloadEntry, ScriptSourceSnapshot};
use std::{collections::HashSet, path::{Path, PathBuf}, sync::Arc};
use std::time::SystemTime;

/// Watches a script entry file on disk and triggers `ScriptHost::reload_module` on change.
#[derive(Debug)]
pub struct ScriptWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
    last_len: u64,
}

/// Content-based notification coalescing for Editor Play. Poll on the source
/// worker in response to file notifications, a focus recheck, or explicit retry.
pub struct ScriptRevisionWatcher {
    root: PathBuf,
    observed: Option<Arc<ScriptSourceSnapshot>>,
    reported: HashSet<[u8; 32]>,
}

impl ScriptRevisionWatcher {
    pub fn new(root: impl Into<PathBuf>) -> Self { Self { root: root.into(), observed: None, reported: HashSet::new() } }

    /// The first poll supplies a baseline. Keep the last committed sources separately
    /// so pending and failed observations do not replace the active revision.
    pub fn poll(&mut self, entries: &[ScriptReloadEntry], global: Option<&str>, active: &ScriptDependencyGraph, retry: bool) -> Result<Option<Arc<ScriptSourceSnapshot>>, ScriptError> {
        let snapshot = match &self.observed {
            Some(source) => source.refresh(entries, global, active, retry)?,
            None => Some(ScriptSourceSnapshot::capture(&self.root, entries, global, active)?),
        };
        let Some(snapshot) = snapshot.map(Arc::new) else { return Ok(None); };
        if !retry && self.observed.as_ref().is_some_and(|source| source.same_content(&snapshot)) {
            self.observed = Some(snapshot);
            return Ok(None);
        }
        self.observed = Some(snapshot.clone());
        Ok(Some(snapshot))
    }

    /// Requeue an invalidated candidate, including when its bytes return to the last observation.
    pub fn invalidate(&mut self) { self.observed = None; }

    pub fn should_report_failure(&mut self, fingerprint: [u8; 32], retry: bool) -> bool {
        self.reported.insert(fingerprint) || retry
    }
}

impl ScriptWatcher {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            last_modified: None,
            last_len: 0,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Poll file metadata and reload the script if created or modified. Returns `Ok(true)` if reloaded.
    pub fn poll_and_reload(&mut self, host: &mut ScriptHost) -> Result<bool, ScriptError> {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return Ok(false);
        };
        let mtime = meta.modified().ok();
        let len = meta.len();
        if self.last_modified == mtime && self.last_len == len && self.last_modified.is_some() {
            return Ok(false);
        }
        let source = std::fs::read_to_string(&self.path)
            .map_err(|e| ScriptError::Js(format!("failed reading {}: {e}", self.path.display())))?;
        if self.last_modified.is_none() {
            host.load_module(&source)?;
        } else {
            host.reload_module(&source)?;
        }
        self.last_modified = mtime;
        self.last_len = len;
        Ok(true)
    }
}
