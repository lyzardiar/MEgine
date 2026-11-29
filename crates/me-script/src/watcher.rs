//! Zero-dependency file mtime watcher for deterministic JS script hot-reloading.

use crate::{ScriptError, ScriptHost};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Watches a script entry file on disk and triggers `ScriptHost::reload_module` on change.
#[derive(Debug)]
pub struct ScriptWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
    last_len: u64,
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
