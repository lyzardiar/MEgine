//! Check a single sheet against all removed IDs in one pass. The inspector graph
//! groups by owner and includes indirect dependencies, neither of which can be
//! used to authorize a destructive edit.
use super::{EditorState, Job, Ordering, Request, launch};
use me_base::AssetGuid;
use std::{collections::HashSet, path::Path, sync::Arc, time::Duration};

pub(super) struct Query {
    pub guid: AssetGuid,
    pub removed: HashSet<u32>,
}

pub(crate) fn matches_sheet(sheet: AssetGuid, relative: &str, guid: Option<AssetGuid>, hint: &str) -> bool {
    if let Some(id) = guid.filter(|id| !id.is_zero()) { return id == sheet; }
    let normalized = hint.replace('\\', "/");
    Path::new(normalized.strip_prefix("./").unwrap_or(&normalized)) == Path::new(relative)
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub(crate) struct SavedUse {
    pub path: String,
    pub slice: u32,
    // A different field in the same file can start using the same removed ID.
    pub digest: blake3::Hash,
}

pub(crate) struct Scan(Arc<Job>);

impl Drop for Scan {
    fn drop(&mut self) { self.0.progress.cancelled.store(true, Ordering::Relaxed); }
}

impl Scan {
    pub(crate) fn start(state: &EditorState, path: &Path, guid: AssetGuid, removed: HashSet<u32>) -> Self {
        Self(launch(Request {
            project: state.project_root.clone(), assets: state.assets_root.clone(),
            target: state.rel_path(path), slice: 0, folder: false, slices: Some(Query { guid, removed }),
        }))
    }

    pub(crate) fn ready(&self) -> bool { self.0.output.get().is_some() }

    pub(crate) fn result(&self) -> Result<&[SavedUse], String> {
        let report = self.0.output.get().ok_or("Reference check still running")?.as_ref().map_err(Clone::clone)?;
        if let Some(issue) = report.issues.first() {
            return Err(format!("{} · {} ({} issues)", issue.path, issue.detail, report.problem_count));
        }
        // A minimized/suspended editor can leave completed work unconsumed.
        if report.checked.is_none_or(|time| time.elapsed() > Duration::from_secs(1)) {
            return Err("Reference check expired".into());
        }
        Ok(&report.slice_uses)
    }
}
