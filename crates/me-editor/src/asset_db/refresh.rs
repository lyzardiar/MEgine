//! Scans are read-only. Only an explicit Reimport All rebuilds caches and missing metadata.
//! ECS, editor drafts and visible rows change together on the UI thread.

use super::{EditorState, ProjectSpriteSource, labels, multiple_sprite_meta, reimport};
use crate::project_panel::preview_stamp::PageChecks;
use crate::state::audio;
use me_app::App;
use me_asset::project_scan::{self, Catalog, Identities};
use me_base::AssetGuid;
use std::{collections::{HashMap, HashSet}, io, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}};

#[cfg(test)]
mod tests;

/// Read-only relative image paths for background previews. Ambiguous GUIDs
/// deliberately have no winner. Publish with the same revision as the picker.
pub(crate) type PreviewPaths = HashMap<AssetGuid, Option<PathBuf>>;

#[derive(Clone, Copy, PartialEq)]
enum Action { Startup, Refresh, ReimportAll }

#[derive(Clone, PartialEq, Eq)]
struct Revision {
    project: PathBuf,
    mount: PathBuf,
    index: u64,
}

impl Revision {
    fn capture(state: &EditorState) -> Self {
        Self { project: state.project_root.clone(), mount: state.assets_root.clone(), index: state.asset_index_revision }
    }

    fn current(&self, state: &EditorState) -> bool {
        self.index == state.asset_index_revision && self.project == state.project_root && self.mount == state.assets_root
    }

    fn scan(&self, identities: bool, cancel: &AtomicBool) -> io::Result<Snapshot> {
        self.scan_page(if identities { Action::Refresh } else { Action::Startup }, cancel, HashSet::new())
    }

    fn scan_page(&self, action: Action, cancel: &AtomicBool, mut visible: HashSet<PathBuf>) -> io::Result<Snapshot> {
        let excluded = self.project.join(me_platform::action_model::INPUT_ACTIONS_PATH);
        let report = (action == Action::ReimportAll).then(|| reimport::run(&self.project, &self.mount, &excluded, cancel)).transpose()?;
        let catalog = project_scan::scan(&self.project, &self.mount, &excluded, action != Action::Startup, || cancel.load(Ordering::Relaxed))?;
        let mut normals = NormalReferences::default();
        let mut atlases = Vec::new();
        let mut guids = HashMap::new();
        let mut row_guids = HashMap::new();
        let mut preview_paths = PreviewPaths::new();
        let mut images = Vec::with_capacity(visible.len());
        let mut unavailable_sprites = HashSet::new();
        let mut sprites = HashMap::new();
        for (index, entry) in catalog.entries.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
            if !entry.is_dir && me_asset::SpriteAtlas::is_asset_path(&entry.path) { atlases.push(entry.path.clone()); }
            let image = crate::canvas_ops::image_asset(&entry.path);
            let bmp = entry.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bmp"));
            if entry.is_dir || !(image || bmp) { continue; }
            // Never open paths that disappeared from the new mount. One sheet
            // may back hundreds of visible slices, but needs only one check.
            if !visible.is_empty() && let Some(path) = visible.take(&entry.path) {
                images.push(path);
            }
            if !entry.path.parent().is_some_and(|dir| catalog.metadata_dirs.contains(dir)) { continue; }
            let Some(meta) = project_scan::sprite_meta(&entry.path) else {
                if image && !matches!(std::fs::symlink_metadata(me_asset::AssetMeta::sidecar_path(&entry.path)),
                    Err(error) if error.kind() == io::ErrorKind::NotFound) {
                    unavailable_sprites.insert(index);
                }
                continue;
            };
            if !meta.guid.is_zero() {
                preview_paths.entry(meta.guid).and_modify(|path| *path = None)
                    .or_insert_with(|| entry.path.strip_prefix(&self.project).ok().map(Path::to_owned));
            }
            if !bmp { normals.index(index, &meta); }
            if !image { continue; }
            if meta.guid.is_zero() || meta.importer != me_asset::ImporterKind::Sprite {
                unavailable_sprites.insert(index);
            }
            row_guids.insert(index, meta.guid);
            if !meta.guid.is_zero() { guids.entry(meta.guid).and_modify(|index| *index = None).or_insert(Some(index)); }
            if let Some(meta) = multiple_sprite_meta(meta) {
                sprites.insert(entry.path.clone(), ProjectSpriteSource { index, guid: meta.guid, slices: meta.sprite.slices });
            }
        }
        let labels = labels::Index::scan(&self.project, &catalog, &row_guids, cancel)?;
        normals.atlases = atlases.into();
        let page_checks = if images.is_empty() { None } else {
            Some(Arc::new(PageChecks::read(self.index.wrapping_add(1), images, || cancel.load(Ordering::Relaxed))?))
        };
        if cancel.load(Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
        Ok(Snapshot { catalog, labels, report, guids, row_guids, sprites, normals, preview_paths, page_checks, unavailable_sprites })
    }
}

#[derive(Default)]
struct NormalReferences {
    atlases: Arc<[PathBuf]>,
    // A single referrer must be distinguished from a self-reference. None denotes several.
    guids: HashMap<AssetGuid, Option<usize>>,
    paths: HashMap<String, Option<usize>>,
}

impl NormalReferences {
    fn index(&mut self, i: usize, meta: &me_asset::AssetMeta) {
        if meta.importer != me_asset::ImporterKind::Sprite { return; }
        if let Some(guid) = meta.sprite.normal_map_guid {
            self.guids.entry(guid).and_modify(|source| *source = None).or_insert(Some(i));
        } else if !meta.sprite.normal_map_path.is_empty() {
            self.paths.entry(meta.sprite.normal_map_path.clone()).and_modify(|source| *source = None).or_insert(Some(i));
        }
    }
}

struct Snapshot {
    labels: labels::Index,
    report: Option<reimport::Report>,
    page_checks: Option<Arc<PageChecks>>,
    unavailable_sprites: HashSet<usize>,
    preview_paths: PreviewPaths,
    normals: NormalReferences,
    catalog: Catalog,
    row_guids: HashMap<usize, AssetGuid>,
    guids: HashMap<AssetGuid, Option<usize>>,
    sprites: HashMap<PathBuf, ProjectSpriteSource>,
}

struct Job {
    revision: Revision,
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<io::Result<Snapshot>>,
}

impl Job {
    fn spawn(revision: Revision, action: Action, visible: HashSet<PathBuf>) -> io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let request = revision.clone();
        let (send, result) = mpsc::channel();
        let _ = std::thread::Builder::new().name("project-index".into()).spawn(move || {
            let _ = send.send(request.scan_page(action, &stop, visible));
        })?;
        Ok(Self { revision, cancel, result })
    }
}

impl Drop for Job {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

enum StartupScan {
    Background(Job),
    Synchronous,
}

#[derive(Default)]
pub(crate) struct Refresh {
    pub(super) labels: labels::Index,
    pub(crate) page_checks: Option<Arc<PageChecks>>,
    unavailable_sprites: HashSet<usize>,
    pub(crate) preview_paths: Arc<PreviewPaths>,
    row_guids: HashMap<usize, AssetGuid>,
    normals: NormalReferences,
    pub(crate) native: bool,
    job: Option<Job>,
    startup: Option<StartupScan>,
    mounted: Option<(PathBuf, PathBuf)>,
}

impl Refresh {
    /// Unimported images remain available for the first Sprite assignment.
    pub(crate) fn sprite_picker_eligible(&self, index: usize) -> bool {
        !self.unavailable_sprites.contains(&index)
    }

    pub(crate) fn sprite_guid(&self, index: usize) -> Option<AssetGuid> { self.row_guids.get(&index).copied() }

    pub(crate) fn running(&self) -> bool { self.job.is_some() }
}

impl EditorState {
    pub(crate) fn project_asset_index_is_current(&self) -> bool {
        self.asset_refresh.mounted.as_ref().is_some_and(|(project, mount)| project == &self.project_root && mount == &self.assets_root)
    }

    /// Use the published index, never a scan from the Inspector paint or selection path.
    pub(crate) fn project_map_path(&self, source: &me_scene::MeshTextureRef) -> Option<String> {
        if let Some(guid) = source.guid {
            let index = self.sprite_picker_guid_indices.get(&guid).copied().flatten()?;
            let entry = self.asset_index.get(index)?;
            if entry.is_dir || !crate::canvas_ops::mesh_texture_asset(&entry.path) || self.asset_refresh.sprite_guid(index) != Some(guid) { return None; }
            Some(self.rel_path(&entry.path))
        } else {
            crate::canvas_ops::mesh_texture_asset(Path::new(&source.path)).then(|| source.path.clone())
        }
    }

    pub(crate) fn remember_map(&mut self, path: String, layer: u32, normal: bool) {
        self.custom_textures.retain(|(name, _, kind)| *kind != normal || *name != path);
        self.custom_textures.push((path, layer, normal));
    }

    pub(crate) fn inspector_atlas_paths(&self) -> Arc<[PathBuf]> { self.asset_refresh.normals.atlases.clone() }

    pub(crate) fn selected_normal_referenced(&self, path: &std::path::Path, guid: AssetGuid) -> bool {
        let normals = &self.asset_refresh.normals;
        let other = |index: &Option<usize>| index.is_none_or(|i| self.asset_index.get(i).is_some_and(|entry| entry.path != path));
        normals.guids.get(&guid).is_some_and(other) || normals.paths.get(&self.rel_path(path)).is_some_and(other)
    }

    /// Filesystem commands rely on immediate visibility. Detaching the previous
    /// receiver invalidates even a result already queued by the native refresh.
    pub fn refresh_assets(&mut self) {
        self.refresh_asset_index_now();
    }

    pub(super) fn refresh_asset_index_now(&mut self) -> bool {
        self.asset_refresh.job = None;
        let result = Revision::capture(self).scan(false, &AtomicBool::new(false));
        self.publish_asset_index(result)
    }

    pub(crate) fn start_initial_asset_scan(&mut self) {
        self.asset_refresh.startup = Some(Job::spawn(Revision::capture(self), Action::Startup, HashSet::new()).map_or(StartupScan::Synchronous, StartupScan::Background));
    }

    pub(crate) fn finish_initial_asset_scan(&mut self) -> bool {
        let Some(scan) = self.asset_refresh.startup.take() else { return false };
        if let StartupScan::Background(job) = scan && job.revision.current(self) {
            let result = job.result.recv().unwrap_or_else(|_| Err(io::Error::other("project index worker stopped")));
            self.publish_asset_index(result);
        } else if self.asset_refresh.mounted.as_ref().is_none_or(|(project, mount)| project != &self.project_root || mount != &self.assets_root) {
            self.refresh_assets();
        }
        true
    }

    fn publish_asset_index(&mut self, result: io::Result<Snapshot>) -> bool {
        match result {
            Ok(snapshot) => { self.install_catalog(snapshot); true }
            Err(error) => { self.asset_refresh_failed(error); false }
        }
    }

    pub(crate) fn request_asset_refresh(&mut self, app: &mut App) {
        self.start_refresh(app, Action::Refresh);
    }

    pub(crate) fn can_reimport_all(&self) -> bool {
        !self.is_playing && !self.is_paused && self.code.debugger.paused.is_none() && !self.asset_refresh.running()
            && !crate::inspector_panel::prefab::apply::writing(self) && !super::trash::dirty_under(self, &self.assets_root)
            && !self.render_texture.draft.as_ref().is_some_and(|d| d.candidate(self).0 != d.applied)
    }

    pub(crate) fn request_reimport_all(&mut self, app: &mut App) {
        if !self.can_reimport_all() {
            self.log("WARN", "Finish refreshing, stop Play mode and apply or revert asset edits before Reimport All");
            return;
        }
        self.start_refresh(app, Action::ReimportAll);
    }

    fn start_refresh(&mut self, app: &mut App, action: Action) {
        if self.asset_refresh.job.as_ref().is_some_and(|job| job.revision.current(self)) { return; }
        self.asset_refresh.job = None;
        let revision = Revision::capture(self);
        if !self.asset_refresh.native {
            self.complete_asset_refresh(app, revision.scan_page(action, &AtomicBool::new(false), HashSet::new()));
            return;
        }
        let visible = crate::project_panel::rows::visible_image_paths(self);
        match Job::spawn(revision, action, visible) {
            Ok(job) => {
                self.asset_refresh.job = Some(job);
                self.log("INFO", if action == Action::ReimportAll { "Reimporting all Project assets…" } else { "Refreshing Project assets…" });
            }
            Err(error) => self.asset_refresh_failed(error),
        }
    }

    pub(crate) fn cancel_asset_refresh(&mut self) {
        if self.asset_refresh.job.take().is_some() { self.log("INFO", "Project refresh cancelled"); }
    }

    pub(crate) fn poll_asset_refresh(&mut self, app: &mut App) {
        crate::physics_material_2d::refresh_pending(self, app);
        let Some(job) = &self.asset_refresh.job else { return };
        if !job.revision.current(self) { self.asset_refresh.job = None; return; }
        if crate::inspector_panel::prefab::apply::writing(self) { return; }
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(io::Error::other("project index worker stopped")),
        };
        self.asset_refresh.job = None;
        self.complete_asset_refresh(app, result);
    }

    fn complete_asset_refresh(&mut self, app: &mut App, result: io::Result<Snapshot>) {
        let mut snapshot = match result {
            Ok(snapshot) => snapshot,
            Err(error) => { self.asset_refresh_failed(error); return; }
        };
        let identities = snapshot.catalog.identities.take();
        let report = snapshot.report.take();
        if report.is_some() {
            if self.tools.frame_dbg.session.is_some() { self.close_frame_debugger(Some("Assets reimported")); }
            self.inspected_glb_meta.borrow_mut().take();
            audio::importer::invalidate_preview(self, app);
        }
        self.install_catalog(snapshot);
        if let Some(Identities { prefabs, audio: sources, clips }) = identities {
            self.reload_indexed_prefabs(app, Some(prefabs));
            let paths = clips.iter().map(|(path, _)| path.clone()).collect();
            if audio::production::install_index(app, &self.project_root, clips, sources) {
                self.project_results.get_mut().take();
                self.audio.indexed_paths = Some(paths);
            } else {
                audio::input::index_project(self, app);
            }
        } else {
            self.reload_prefab_sources(app);
            audio::input::index_project(self, app);
        }
        crate::physics_material_2d::refresh_pending(self, app);
        if let Some(mut registry) = app.world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
            registry.clear();
        }
        self.queue_environment_hdr_refresh();
        self.git_vcs.request_refresh(self.project_root.clone());
        let imported_paths: Vec<String> = self.asset_index.iter().filter(|e| !e.is_dir).take(64).map(|e| self.rel_path(&e.path)).collect();
        if report.is_some() {
            crate::extensions::v2_host::notify_asset_postprocess(self, &imported_paths);
            report.unwrap().publish(self);
        }
        else { self.log("INFO", format!("Asset database refreshed ({} entries)", self.asset_index.len())); }
    }

    fn asset_refresh_failed(&mut self, error: io::Error) {
        // A failed remount must never expose paths belonging to the last project.
        if self.asset_refresh.mounted.as_ref().is_some_and(|(project, mount)| project != &self.project_root || mount != &self.assets_root) {
            self.asset_index.clear();
            self.asset_children.clear();
            self.disk_entries.clear();
            self.project_results.get_mut().take();
            self.project_sprite_sources.clear();
            self.sprite_picker_guid_indices.clear();
            self.asset_refresh.row_guids.clear();
            self.asset_refresh.labels = Default::default();
            self.asset_refresh.preview_paths = Arc::default();
            crate::physics_material_2d::invalidate_index(self);
            self.asset_refresh.page_checks = None;
            self.asset_refresh.unavailable_sprites.clear();
            self.asset_refresh.normals = Default::default();
            self.render_texture.index = Default::default();
            self.asset_index_revision = self.asset_index_revision.wrapping_add(1);
            self.asset_refresh.mounted = None;
        }
        self.log("ERR", format!("Project refresh failed: {error}"));
    }

    fn install_catalog(&mut self, snapshot: Snapshot) {
        if let Some(error) = snapshot.labels.error() { self.log("WARN", format!("Cannot read asset labels: {error}")); }
        self.asset_refresh.labels = snapshot.labels;
        self.asset_refresh.mounted = Some((self.project_root.clone(), self.assets_root.clone()));
        self.render_texture.index = snapshot.catalog.textures;
        self.asset_index = snapshot.catalog.entries;
        self.asset_children = snapshot.catalog.children;
        self.sprite_picker_guid_indices = snapshot.guids;
        self.asset_refresh.row_guids = snapshot.row_guids;
        self.asset_refresh.preview_paths = Arc::new(snapshot.preview_paths);
        self.asset_refresh.page_checks = snapshot.page_checks;
        self.asset_refresh.unavailable_sprites = snapshot.unavailable_sprites;
        self.asset_refresh.normals = snapshot.normals;
        // A slice ID is local to one sheet. Neither a replacement sheet nor
        // its parent file is a safe fallback target for a pending command.
        if self.project_sprite_slice != 0 && let Some(path) = &self.selected_asset {
            let previous = self.project_sprite_sources.get(path);
            let valid = snapshot.sprites.get(path).is_some_and(|source| {
                // A native folder move remaps the selected path before this refresh.
                previous.is_none_or(|old| old.guid == source.guid)
                    && source.key(self.project_sprite_slice).is_some()
            });
            if !valid {
                self.selected_asset = None;
                self.project_sprite_slice = 0;
                self.project_keyboard_cursor = None;
            }
        }
        self.project_sprite_sources = snapshot.sprites;
        self.script_ui.invalidate_assets();
        self.project_textures.invalidate();
        self.sprite_normal_runtime.clear();
        self.asset_index_revision = self.asset_index_revision.wrapping_add(1);
        crate::physics_material_2d::install(self, snapshot.catalog.physics_materials_2d);
        self.project_results.get_mut().take();
        if !self.expanded_project_sprites.is_empty() {
            let guids: std::collections::HashSet<_> = self.project_sprite_sources.values().map(|source| source.guid).collect();
            self.expanded_project_sprites.retain(|guid| guids.contains(guid));
        }
        self.refresh_disk_entries();
        crate::tile_palette::refresh_selected(self);
        crate::rule_tile_actions::refresh(self);
        crate::inspector_panel::tile_inspector_actions::refresh(self);
        crate::asset_db::material_inspector::refresh(self);
        if crate::component_search::active(self.open_menu) { self.close_menus(); }
    }

}
