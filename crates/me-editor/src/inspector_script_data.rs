//! Script field binding. A picker freezes GUIDs when opened. Commits recheck the current project.
use super::{script_actions, script_assets};
use crate::state::EditorState;
use me_app::App;
use me_asset::project_data::typed;
use me_base::AssetGuid;
use me_script::{ScriptFieldEntry, ScriptFieldValue as Value, ScriptSlot};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

struct Index {
    root: PathBuf,
    revision: u64,
    entries: Result<HashMap<AssetGuid, (String, String)>, String>,
}

#[derive(Default)]
pub(super) struct Cache(RefCell<Option<Index>>);

impl Cache {
    pub(super) fn invalidate(&mut self) { *self.0.get_mut() = None; }

    fn refresh(&self, state: &EditorState) {
        let entries = typed::catalog(&state.project_root).map(|rows| rows.into_iter()
            .map(|row| (row.guid, (row.path, row.asset.schema))).collect()).map_err(|error| error.to_string());
        self.0.replace(Some(Index { root: state.project_root.clone(), revision: state.asset_index_revision, entries }));
    }

    fn with<T>(&self, state: &EditorState, query: impl FnOnce(&HashMap<AssetGuid, (String, String)>) -> T) -> Result<T, String> {
        if self.0.borrow().as_ref().is_none_or(|index| index.root != state.project_root || index.revision != state.asset_index_revision) {
            self.refresh(state);
        }
        self.0.borrow().as_ref().unwrap().entries.as_ref().map(query).map_err(Clone::clone)
    }
}

pub(super) struct Choices {
    pub schema: String,
    pub rows: Vec<(AssetGuid, String)>,
}

pub(super) fn choices(state: &mut EditorState, schema: String) -> Choices {
    let cache = &state.script_ui.data_catalog;
    cache.refresh(state);
    let mut rows = cache.with(state, |entries| entries.iter().filter(|(_, (_, kind))| *kind == schema)
        .map(|(guid, (path, _))| (*guid, path.clone())).collect::<Vec<_>>()).unwrap_or_else(|error| {
            state.status_message = error;
            Vec::new()
        });
    rows.sort_unstable_by(|a, b| a.1.cmp(&b.1));
    Choices { schema, rows }
}

pub(super) fn resolve(state: &EditorState, schema: Option<&str>, guid: Option<AssetGuid>, hint: &str) -> Option<PathBuf> {
    let Some(expected) = schema else { return script_assets::resolve_asset(state, guid, hint); };
    let guid = guid?;
    state.script_ui.data_catalog.with(state, |entries| {
        let (path, kind) = entries.get(&guid)?;
        (kind == expected).then(|| state.project_root.join(path))
    }).ok().flatten()
}

fn check(state: &EditorState, schema: &str, value: &mut Value, require_path: bool) -> Result<(), String> {
    let Value::AssetRef { guid, path } = value else { return Err(format!("Expected a {schema} data asset.")); };
    if guid.is_none() && path.is_empty() { return Ok(()); }
    let Some(guid) = guid else { return Err(format!("Missing GUID for {schema}.")); };
    state.script_ui.data_catalog.with(state, |entries| {
        let (current, kind) = entries.get(guid).ok_or_else(|| format!("Missing registered {schema} data asset ({guid})."))?;
        if kind != schema { return Err(format!("Expected {schema}, found {kind}.")); }
        if require_path && current != path { return Err(format!("{schema} moved. Select the asset again.")); }
        path.clone_from(current);
        Ok(())
    })?
}

pub(super) fn accept(state: &mut EditorState, schema: &str, value: &mut Value) -> bool {
    if state.is_playing { return false; }
    state.script_ui.data_catalog.refresh(state);
    if let Err(error) = check(state, schema, value, true) {
        state.status_message = error;
        return false;
    }
    true
}

// Validate the whole paste before adding any undo operation.
pub(super) fn prepare_paste(state: &mut EditorState, app: &App, target: &ScriptSlot, fields: &mut [ScriptFieldEntry]) -> bool {
    if state.is_playing { return false; }
    let Some(schema) = script_actions::schema(state, target) else { return true };
    let mut refreshed = false;
    for field in fields {
        let Some(declared) = schema.fields.iter().find(|decl| decl.name == field.name) else { continue };
        if !script_actions::accepts_range(state, declared, &field.value) { return false; }
        if let Some(component) = declared.component_type && !script_actions::require_component_reference(state, app, component, &field.value) { return false; }
        let Some(expected) = declared.data_schema.as_deref() else { continue };
        if !refreshed {
            state.script_ui.data_catalog.refresh(state);
            refreshed = true;
        }
        if let Err(error) = check(state, expected, &mut field.value, false) {
            state.status_message = error;
            return false;
        }
    }
    true
}
