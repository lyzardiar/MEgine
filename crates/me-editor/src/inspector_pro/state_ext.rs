//! EditorState extension for Wave 3A Inspector features:
//! Debug Mode, search/filter query, transform space (Local/World),
//! multi-Inspector secondary tabs (`"inspector#2"`..=`"inspector#4"`),
//! recent components MRU, per-field context menu target, and cache revisions.

use super::field_menu::FieldContextTarget;
use crate::inspector_panel::asset_lock::LockedAsset;
use crate::state::layout_file;
use me_ecs::Entity;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub(crate) const MAX_RECENT_COMPONENTS: usize = 6;
const RECENT_FILE: &str = "Library/EditorLayouts/recent-components.ron";
#[cfg_attr(test, allow(dead_code))]
const MAX_RECENT_BYTES: u64 = 8 * 1024;

/// Per-tab state for secondary Inspector tabs (`"inspector#2"`..=`"inspector#4"`).
pub(crate) struct SecondaryInspectorTab {
    pub locked: bool,
    pub locked_entities: Vec<Entity>,
    pub locked_asset_path: Option<PathBuf>,
    pub locked_asset: Option<LockedAsset>,
    pub scroll: f32,
    pub debug_mode: bool,
    pub search_query: String,
    pub search_match_count: Cell<Option<(usize, usize)>>,
}

impl Default for SecondaryInspectorTab {
    fn default() -> Self {
        Self {
            locked: false,
            locked_entities: Vec::new(),
            locked_asset_path: None,
            locked_asset: None,
            scroll: 0.0,
            debug_mode: false,
            search_query: String::new(),
            search_match_count: Cell::new(None),
        }
    }
}

/// Consolidated Inspector Pro state attached to `EditorState` as a single field.
#[derive(Default)]
pub(crate) struct InspectorProState {
    pub debug_mode: bool,
    pub search_query: String,
    pub search_match_count: Cell<Option<(usize, usize)>>,
    pub transform_world_space: bool,
    pub cache_revision: u64,
    pub fold_revision: u64,
    pub field_context_target: Option<FieldContextTarget>,
    pub secondary_tabs: RefCell<HashMap<String, SecondaryInspectorTab>>,
    pub recent_components: Vec<String>,
    /// Identifies which Inspector tab owns the currently open `InspectorPanelMenu` or search focus.
    pub active_tab: String,
    /// Active numeric `_Val` drag-scrub session `(field_id, base_val, start_x)`.
    pub value_scrub: Option<(String, f32, f32)>,
}

impl InspectorProState {
    pub(crate) fn bump_cache(&mut self) {
        self.cache_revision = self.cache_revision.wrapping_add(1);
    }

    pub(crate) fn bump_fold(&mut self) {
        self.fold_revision = self.fold_revision.wrapping_add(1);
        self.bump_cache();
    }

    /// Prune any secondary Inspector tab state whose tab ID is no longer present in `dock`.
    pub(crate) fn prune_closed(&self, dock: &me_ui::DockWorkspace) {
        self.secondary_tabs.borrow_mut().retain(|id, _| dock.is_tab_present(id));
    }

    /// Prune closed secondary tabs and reset `active_tab` back to primary if it was closed.
    pub(crate) fn prune_closed_mut(&mut self, dock: &me_ui::DockWorkspace) {
        self.secondary_tabs.get_mut().retain(|id, _| dock.is_tab_present(id));
        if !self.active_tab.is_empty()
            && self.active_tab != "inspector"
            && !dock.is_tab_present(&self.active_tab)
        {
            self.active_tab = "inspector".into();
        }
    }

    pub(crate) fn with_secondary<R>(&self, tab_id: &str, f: impl FnOnce(&SecondaryInspectorTab) -> R) -> Option<R> {
        let tabs = self.secondary_tabs.borrow();
        tabs.get(tab_id).map(f)
    }

    pub(crate) fn secondary_locked(&self, tab_id: &str) -> bool {
        self.with_secondary(tab_id, |t| t.locked).unwrap_or(false)
    }

    pub(crate) fn secondary_locked_asset_path(&self, tab_id: &str) -> Option<PathBuf> {
        self.with_secondary(tab_id, |t| t.locked_asset_path.clone()).flatten()
    }

    pub(crate) fn secondary_search_match_count(&self, tab_id: &str) -> Option<(usize, usize)> {
        self.with_secondary(tab_id, |t| t.search_match_count.get()).flatten()
    }

    pub(crate) fn set_secondary_search_match_count(&self, tab_id: &str, count: Option<(usize, usize)>) {
        self.with_secondary(tab_id, |t| t.search_match_count.set(count));
    }

    pub(crate) fn secondary_mut(&mut self, tab_id: &str) -> &mut SecondaryInspectorTab {
        self.secondary_tabs.get_mut().entry(tab_id.to_owned()).or_default()
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn load_recent(&mut self, project_root: &Path) {
        let Ok(text) = layout_file::read(project_root, RECENT_FILE, MAX_RECENT_BYTES) else {
            return;
        };
        if let Ok(mut items) = ron::from_str::<Vec<String>>(&text) {
            items.retain(|s| !s.trim().is_empty());
            items.truncate(MAX_RECENT_COMPONENTS);
            self.recent_components = items;
        }
    }

    pub(crate) fn record_recent(&mut self, project_root: &Path, add_id: &str) {
        if add_id.trim().is_empty() {
            return;
        }
        self.recent_components.retain(|existing| existing != add_id);
        self.recent_components.insert(0, add_id.to_owned());
        self.recent_components.truncate(MAX_RECENT_COMPONENTS);
        self.bump_cache();
        if project_root.is_dir()
            && let Ok(text) = ron::to_string(&self.recent_components)
        {
            #[cfg(test)]
            if let Ok(repo) = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()
                && project_root.canonicalize().ok().as_ref() == Some(&repo)
            {
                return;
            }
            let _ = layout_file::write(project_root, RECENT_FILE, &text);
        }
    }

    pub(crate) fn search_query_for(&self, tab_id: &str) -> String {
        if tab_id == "inspector" || tab_id.is_empty() {
            self.search_query.clone()
        } else {
            self.with_secondary(tab_id, |t| t.search_query.clone()).unwrap_or_default()
        }
    }

    pub(crate) fn search_query_mut(&mut self, tab_id: &str) -> &mut String {
        if tab_id == "inspector" || tab_id.is_empty() {
            &mut self.search_query
        } else {
            &mut self.secondary_mut(tab_id).search_query
        }
    }

    pub(crate) fn debug_mode_for(&self, tab_id: &str) -> bool {
        if tab_id == "inspector" || tab_id.is_empty() {
            self.debug_mode
        } else {
            self.with_secondary(tab_id, |t| t.debug_mode).unwrap_or(false)
        }
    }

    pub(crate) fn toggle_debug_mode(&mut self, tab_id: &str) -> bool {
        let next = if tab_id == "inspector" || tab_id.is_empty() {
            self.debug_mode = !self.debug_mode;
            self.debug_mode
        } else {
            let tab = self.secondary_mut(tab_id);
            tab.debug_mode = !tab.debug_mode;
            tab.debug_mode
        };
        self.bump_cache();
        next
    }
}
