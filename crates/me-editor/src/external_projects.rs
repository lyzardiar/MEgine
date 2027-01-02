pub(crate) mod cocos;
pub(crate) mod inspect;
#[cfg(any(test, feature = "qa-harness"))]
mod replay;
mod registry;
mod report;
mod source;
#[cfg(test)]
mod tests;

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

use cocos::{AssetIndex, Reference, Scene};
#[cfg(any(test, feature = "qa-harness"))]
use cocos::Asset;
pub(crate) use registry::{JobResult, Registry, default_export_dir};
#[cfg(not(test))]
pub(crate) use registry::settings_dir as user_settings_dir;
pub(crate) use report::{Issue, Report};
pub(crate) fn run_if_requested(args: &[std::ffi::OsString]) -> bool {
    if inspect::run_if_requested(args) {
        return true;
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if replay::run_if_requested(args) {
        return true;
    }
    false
}
use source::{ReadError, Source};

const SCHEMA_VERSION: u32 = 1;
const PAGE_SIZE: usize = 256;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Declaration {
    #[serde(rename = "adapterId")]
    pub id: &'static str,
    pub name: &'static str,
    pub api_major: u32,
    pub versions: &'static [&'static str],
    pub markers: &'static [&'static str],
    pub capabilities: &'static [&'static str],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Probe {
    pub status: &'static str,
    pub name: String,
    pub version: Option<Value>,
    pub issues: Vec<Issue>,
    pub(super) root: Option<PathBuf>,
    pub(super) declaration: Option<Declaration>,
    pub(super) request_id: u64,
    pub(super) stage: &'static str,
    pub(super) source_fingerprint: Option<String>,
    pub(super) source_reads: u64,
    creator_engine: Option<PathBuf>,
}

impl Probe {
    fn rejected(status: &'static str, issue: Issue) -> Self { Self { status, issues: vec![issue], ..Self::default() } }

    pub fn report(&self) -> Report {
        Report::new(self, self.stage, 0, 0, self.source_fingerprint.clone(), self.issues.clone())
    }

    pub fn export_report(&self, path: &Path) -> Result<(), String> { report::export(&self.report(), self.root.as_deref(), self.creator_engine.as_deref(), path) }
}

pub(crate) struct Dataset {
    pub assets: std::sync::Arc<AssetIndex>,
    pub scenes: Vec<Scene>,
    pub issues: Vec<Issue>,
}

trait Adapter: Sync {
    fn declaration(&self) -> Declaration;
    fn retain_file(&self, path: &str) -> bool;
    fn probe(&self, source: &Source) -> Probe;
    fn open(&self, source: &Source, probe: &Probe) -> Result<Dataset, Issue>;
}

pub(crate) struct Session {
    pub root: PathBuf,
    pub id: u64,
    pub generation: u64,
    pub stale: bool,
    pub data: Dataset,
    viewport: Option<(String, cocos::Preview)>,
    probe: Probe,
    fingerprint: String,
    source: Source,
    base_issues: usize,
}

impl Session {
    pub fn probe(&self) -> &Probe { &self.probe }

    pub fn report(&self) -> Report {
        Report::new(&self.probe, "Session", self.id, self.generation, Some(self.fingerprint.clone()), self.data.issues.clone())
    }

    pub fn export_report(&self, path: &Path) -> Result<(), String> { report::export(&self.report(), Some(&self.root), self.probe.creator_engine.as_deref(), path) }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn list_tree(&self, directory: &str, cursor: usize) -> Page<&Asset> {
        let assets = self.data.assets.entries();
        let folder = assets.iter().find(|asset| asset.directory && asset.id == directory).map_or(directory, |asset| &asset.path);
        let mut rows: Vec<_> = assets.iter()
            .filter(|asset| asset.path.rsplit_once('/').is_some_and(|(parent, _)| parent == folder))
            .collect();
        rows.sort_unstable_by(|left, right| right.directory.cmp(&left.directory).then(left.path.cmp(&right.path)));
        page(self, cursor, rows.into_iter())
    }

    pub fn list_references(&self, owner: &str, cursor: usize) -> Page<&Reference> {
        let scene_refs = self.data.scenes.iter().flat_map(|scene| {
            let components: std::collections::BTreeSet<_> = scene.nodes.iter().find(|node| node.id == owner).into_iter()
                .flat_map(|node| &node.components).filter_map(|index| scene.component(*index)).map(|component| component.id.as_str()).collect();
            scene.references.iter().filter(move |reference| reference.owner_id == owner || scene.id == owner || components.contains(reference.owner_id.as_str()))
        });
        page(self, cursor, scene_refs.chain(self.data.assets.references(owner)))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn read_hierarchy(&self, scene_id: &str, parent_id: Option<&str>, cursor: usize) -> Page<&cocos::Node> {
        let scene = self.data.scenes.iter().find(|scene| scene.id == scene_id);
        let rows = scene.into_iter().flat_map(|scene| match parent_id {
            Some(id) => scene.nodes.iter().find(|node| node.id == id).into_iter()
                .flat_map(|parent| parent.children.iter()).filter_map(|index| scene.node(*index)).collect(),
            None => scene.node(scene.root).into_iter().collect::<Vec<_>>(),
        });
        page(self, cursor, rows)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page<T> {
    pub schema_version: u32,
    pub request_id: u64,
    pub session_id: u64,
    pub generation: u64,
    pub items: Vec<T>,
    pub next_cursor: Option<usize>,
}

fn page<T>(session: &Session, cursor: usize, items: impl Iterator<Item = T>) -> Page<T> {
    let mut items: Vec<_> = items.skip(cursor).take(PAGE_SIZE + 1).collect();
    let next_cursor = (items.len() > PAGE_SIZE).then(|| cursor + PAGE_SIZE);
    items.truncate(PAGE_SIZE);
    Page { schema_version: SCHEMA_VERSION, request_id: session.probe.request_id, session_id: session.id, generation: session.generation, items, next_cursor }
}
