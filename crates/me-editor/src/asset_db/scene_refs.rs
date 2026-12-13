//! Project > Find References In Scene. A search is an explicit, read-only snapshot.
//! Keep both the generation-aware handles and the matching fields for Hierarchy rows.
//! Recheck reruns the query against live objects without reading files during layout.

mod collect;
pub(crate) use collect::visit_sprites;
#[cfg(test)]
mod tests;
mod unresolved;
mod view;

use crate::{
    inspector_panel::script_assets,
    state::{EditorState, FocusPanel, FocusedInput},
};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::Entity;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
pub(crate) use view::{command, fields, toolbar};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub entity: Entity,
    pub fields: Vec<String>,
}

struct Target {
    path: String,
    guid: Option<AssetGuid>,
    slice: u32,
}

impl Target {
    fn read(state: &EditorState, path: &Path, slice: u32) -> Self {
        let guid = target_meta(state, path).map(|meta| meta.guid).filter(|g| !g.is_zero());
        Self { path: state.rel_path(path), guid, slice }
    }

    fn matches(&self, guid: Option<AssetGuid>, path: &str, slice: u32) -> bool {
        if self.slice != 0 && slice != self.slice {
            return false;
        }
        // A hint can be stale after a move. A replacement at that path must not inherit
        // the original's GUID references, even if its own sidecar is missing.
        match guid {
            Some(guid) => self.guid == Some(guid),
            None => !path.is_empty() && path == self.path,
        }
    }

    fn label(&self) -> String {
        if self.slice == 0 { format!("ref:{}", self.path) } else { format!("ref:{} #{}", self.path, self.slice) }
    }
}

/// Read the selected asset's identity across importer types. The canvas preview helper
/// intentionally reads sprite metadata only; using it here drops identities for font
/// sidecars that use the importer's JSON compatibility format.
fn target_meta(state: &EditorState, path: &Path) -> Option<AssetMeta> {
    let relative = state.rel_path(path);
    let source = script_assets::safe_asset(state, &relative)?;
    let sidecar = script_assets::safe_asset(state, &format!("{relative}.meta"))?.canonicalize().ok()?;
    let canonical_source = source.canonicalize().ok()?;
    if sidecar != AssetMeta::sidecar_path(&canonical_source) { return None; }
    AssetMeta::read(&source, &relative, ImporterKind::Raw)
        .or_else(|_| AssetMeta::read(&source, &relative, ImporterKind::Font))
        .ok()
}

pub(crate) struct Results {
    query: String,
    target: Option<Target>,
    order: Vec<Entity>,
    fields: HashMap<Entity, Vec<String>>,
    scene_path: Option<PathBuf>,
    project: PathBuf,
}

fn active(state: &EditorState) -> Option<&Results> {
    state
        .scene_references
        .as_ref()
        .filter(|r| r.query == state.hierarchy_search && r.project == state.project_root && r.scene_path == state.active_scene_path)
}

pub(crate) fn clear(state: &mut EditorState) {
    if state.scene_references.take().is_some_and(|r| r.query == state.hierarchy_search) {
        state.hierarchy_search.clear();
        state.hier_scroll = 0.0;
    }
}

pub(crate) fn entities(app: &App, state: &EditorState) -> Option<Vec<Entity>> {
    Some(active(state)?.order.iter().copied().filter(|&e| collect::visible_owner(app, e)).collect())
}

fn scan(state: &EditorState, app: &App, mut field_match: impl FnMut(&str, Option<AssetGuid>, &str, u32) -> Option<String>) -> Vec<Hit> {
    let mut hits = Vec::new();
    for entity in app.world.archetypes().iter().flat_map(|arch| arch.entities()).map(|row| row.id()) {
        if !collect::visible_owner(app, entity) {
            continue;
        }
        let mut fields = Vec::new();
        collect::visit(state, app, entity, |label, guid, hint, slice| {
            let guid = guid.filter(|g| !g.is_zero());
            if guid.is_none() && hint.is_empty() {
                return;
            }
            let path = state.rel_path(Path::new(hint));
            let path = path.strip_prefix("./").unwrap_or(&path);
            if let Some(description) = field_match(label, guid, path, slice) {
                fields.push(description);
            }
        });
        if !fields.is_empty() {
            fields.sort_unstable();
            fields.dedup();
            hits.push(Hit { entity, fields });
        }
    }
    hits.sort_unstable_by_key(|hit| hit.entity.index());
    hits
}

fn matches(state: &EditorState, app: &App, target: &Target) -> Vec<Hit> {
    scan(state, app, |label, guid, path, slice| {
        target.matches(guid, path, slice).then(|| if slice == 0 { label.to_owned() } else { format!("{label} #{slice}") })
    })
}

/// Whole-file reference query, independent of the currently highlighted sprite slice.
pub(super) fn search(state: &EditorState, app: &App, path: &Path) -> Vec<Hit> {
    matches(state, app, &Target::read(state, path, 0))
}

/// For a folder, avoid rescanning all sidecars on the UI thread. Prefer the
/// existing image index after moves and clearly mark the remaining path hints.
pub(super) fn deletion_impact(state: &EditorState, app: &App, path: &Path, folder: bool) -> Vec<Hit> {
    if !folder { return search(state, app, path); }
    let root = state.rel_path(path);
    scan(state, app, |label, guid, hint, slice| {
        let current = guid.and_then(|guid| state.asset_refresh.preview_paths.get(&guid))
            .and_then(Option::as_deref).unwrap_or_else(|| Path::new(hint));
        current.starts_with(&root).then(|| format!("{label} · {} #{slice}", current.display()))
    })
}

impl EditorState {
    pub fn find_references_in_scene(&mut self, app: &mut App) {
        let Some(path) = self.selected_asset.as_deref().filter(|path| path.is_file()) else {
            self.log("WARN", "Select an existing asset file to find references");
            return;
        };
        let target = Target::read(self, path, self.project_sprite_slice);
        self.show_scene_references(app, Some(target));
    }

    pub(crate) fn find_unresolved_in_scene(&mut self, app: &mut App) {
        self.show_scene_references(app, None);
    }

    fn show_scene_references(&mut self, app: &mut App, target: Option<Target>) {
        let (query, hits) = match &target {
            Some(target) => (target.label(), matches(self, app, target)),
            None => ("ref:unresolved".to_owned(), unresolved::find(self, app)),
        };
        let count = hits.len();
        let first = hits.first().map(|hit| hit.entity);
        self.scene_references = Some(Results {
            query: query.clone(),
            target,
            order: hits.iter().map(|hit| hit.entity).collect(),
            fields: hits.into_iter().map(|hit| (hit.entity, hit.fields)).collect(),
            scene_path: self.active_scene_path.clone(),
            project: self.project_root.clone(),
        });
        self.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
        self.fold_hierarchy = false;
        self.focused_input = FocusedInput::None;
        self.focus_panel = FocusPanel::Hierarchy;
        self.hierarchy_search.clone_from(&query);
        self.hier_scroll = 0.0;
        self.script_ui.hierarchy_scroll.set(None);
        self.script_ui.reveal_hierarchy.set(first);
        if first.is_some() {
            crate::state::audio::actions::select(self, app, first, FocusPanel::Hierarchy);
        }
        let note = match active(self).and_then(|r| r.target.as_ref()) {
            Some(target) if target.guid.is_none() => " · No valid sidecar GUID, path-only fields searched",
            None => " · Checked indexed paths, GUIDs and slices",
            _ => "",
        };
        self.log("INFO", format!("{count} matching object(s) · {query}{note}"));
    }
}
