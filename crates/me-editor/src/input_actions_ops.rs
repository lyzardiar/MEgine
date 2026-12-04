//! Project Input Actions authoring, independent of the scene and runtime overrides.

use me_platform::action_model::{ActionDef, ActionMapDef, ActionStorageError, INPUT_ACTIONS_PATH, InputActionAsset, SLOTS_PER_ACTION};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod bindings;
pub use bindings::*;

#[cfg(test)]
mod tests;

// Serialize file checks and writes from drafts in this editor process.
static PROJECT_ACTIONS_IO: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DraftAccess {
    Preview,
    Editable,
    Unreadable,
}

/// Name field positions refer to the current model. Pending additions have no row yet.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum NameField {
    Map(usize),
    Action { map: usize, action: usize },
    NewMap,
    NewAction(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NameError {
    pub input: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum InputActionsEdit {
    AddMap(String),
    RenameMap { map: usize, name: String },
    RemoveMap(usize),
    SetMapEnabled { map: usize, enabled: bool },
    AddAction { map: usize, name: String },
    RenameAction { map: usize, action: usize, name: String },
    RemoveAction { map: usize, action: usize },
    Bind { slot: BindingSlot, binding: InputBinding, policy: ConflictPolicy },
    ResetToBuiltin,
}

#[derive(Debug)]
pub enum DraftError {
    NotEditable,
    CannotCreate,
    InvalidNames,
    UnknownMap(usize),
    UnknownAction { map: usize, action: usize },
    Binding(BindingError),
    Storage(ActionStorageError),
    ProjectFileChanged,
}

impl std::fmt::Display for DraftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotEditable => f.write_str("The project input actions are read-only"),
            Self::CannotCreate => f.write_str("Create is only available for a project without an InputActions.ron file"),
            Self::InvalidNames => f.write_str("Correct or revert the invalid names"),
            Self::UnknownMap(map) => write!(f, "Unknown action map at index {map}"),
            Self::UnknownAction { map, action } => write!(f, "Unknown action at index {action} in map index {map}"),
            Self::Binding(error) => write!(f, "{error}"),
            Self::Storage(error) => write!(f, "{error}"),
            Self::ProjectFileChanged => f.write_str("InputActions.ron changed on disk. Reopen the project settings to load it"),
        }
    }
}

impl std::error::Error for DraftError {}

#[derive(Clone, Debug)]
struct DraftState {
    model: InputActionAsset,
    names: BTreeMap<NameField, NameError>,
}

#[derive(Debug, Default)]
pub struct InputActionsHistory {
    undo: Vec<DraftState>,
    redo: Vec<DraftState>,
}

impl InputActionsHistory {
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
}

/// Keep one draft per project and share it between the panel entry points.
#[derive(Debug)]
pub struct InputActionsDraft {
    project_file: PathBuf,
    access: DraftAccess,
    load_error: Option<ActionStorageError>,
    revision: Option<Vec<u8>>,
    saved: InputActionAsset,
    current: DraftState,
    history: InputActionsHistory,
}

impl InputActionsDraft {
    pub fn open(project_root: &Path) -> Self {
        let _guard = PROJECT_ACTIONS_IO.lock();
        let project_file = project_root.join(INPUT_ACTIONS_PATH);
        let loaded = read_project_file(&project_file).and_then(|revision| {
            let model = if revision.is_some() { InputActionAsset::load(&project_file)? } else { InputActionAsset::builtin_default() };
            Ok((revision, model))
        });
        let (access, load_error, revision, saved) = match loaded {
            Ok((None, model)) => (DraftAccess::Preview, None, None, model),
            Ok((revision, model)) => (DraftAccess::Editable, None, revision, model),
            Err(error) => (DraftAccess::Unreadable, Some(error), None, InputActionAsset::builtin_default()),
        };
        let current = DraftState { model: saved.clone(), names: BTreeMap::new() };
        Self { project_file, access, load_error, revision, saved, current, history: InputActionsHistory::default() }
    }

    pub fn project_file(&self) -> &Path { &self.project_file }
    pub fn access(&self) -> DraftAccess { self.access }
    pub fn load_error(&self) -> Option<&ActionStorageError> { self.load_error.as_ref() }
    pub fn model(&self) -> &InputActionAsset { &self.current.model }
    pub fn validation_errors(&self) -> &BTreeMap<NameField, NameError> { &self.current.names }
    pub fn history(&self) -> &InputActionsHistory { &self.history }
    pub fn is_dirty(&self) -> bool { self.current.model != self.saved || !self.current.names.is_empty() }
    pub fn can_save(&self) -> bool { self.access == DraftAccess::Editable && self.current.model != self.saved && self.current.names.is_empty() }

    pub fn create(&mut self) -> Result<(), DraftError> {
        if self.access != DraftAccess::Preview { return Err(DraftError::CannotCreate); }
        self.write()?;
        self.access = DraftAccess::Editable;
        Ok(())
    }

    pub fn save(&mut self) -> Result<(), DraftError> {
        if self.access != DraftAccess::Editable { return Err(DraftError::NotEditable); }
        if !self.current.names.is_empty() { return Err(DraftError::InvalidNames); }
        if self.current.model == self.saved { return Ok(()); }
        self.write()
    }

    fn write(&mut self) -> Result<(), DraftError> {
        let _guard = PROJECT_ACTIONS_IO.lock();
        if read_project_file(&self.project_file).map_err(DraftError::Storage)? != self.revision {
            return Err(DraftError::ProjectFileChanged);
        }
        self.current.model.save(&self.project_file).map_err(DraftError::Storage)?;
        self.revision = read_project_file(&self.project_file).map_err(DraftError::Storage)?;
        self.saved.clone_from(&self.current.model);
        Ok(())
    }

    /// Reports whether the model changed. Invalid names are retained for the originating field.
    pub fn edit(&mut self, command: InputActionsEdit) -> Result<bool, DraftError> {
        if self.access != DraftAccess::Editable { return Err(DraftError::NotEditable); }
        let before = self.current.clone();
        self.current.apply(command)?;
        if before.model == self.current.model { return Ok(false); }
        self.history.undo.push(before);
        self.history.redo.clear();
        Ok(true)
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.undo.pop() else { return false; };
        self.history.redo.push(std::mem::replace(&mut self.current, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.history.redo.pop() else { return false; };
        self.history.undo.push(std::mem::replace(&mut self.current, next));
        true
    }

    pub fn revert_name_input(&mut self, field: NameField) { self.current.names.remove(&field); }

    /// Revert unsaved edits and clear authoring history. Closing with Cancel leaves the draft alone.
    pub fn discard(&mut self) {
        self.current.model.clone_from(&self.saved);
        self.current.names.clear();
        self.history = InputActionsHistory::default();
    }
}

fn read_project_file(path: &Path) -> Result<Option<Vec<u8>>, ActionStorageError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ActionStorageError::Io { path: path.into(), source }),
    }
}

impl DraftState {
    fn apply(&mut self, command: InputActionsEdit) -> Result<(), DraftError> {
        use InputActionsEdit::*;
        match command {
            AddMap(name) => {
                if self.check_name(NameField::NewMap, &name)? {
                    self.model.maps.push(ActionMapDef { name, default_enabled: true, actions: Vec::new() });
                }
            }
            RenameMap { map, name } => {
                if self.check_name(NameField::Map(map), &name)? { self.model.maps[map].name = name; }
            }
            RemoveMap(map) => {
                self.map(map)?;
                self.model.maps.remove(map);
                self.remap_names(|field| after_map_removal(field, map));
            }
            SetMapEnabled { map, enabled } => {
                self.map(map)?;
                self.model.maps[map].default_enabled = enabled;
            }
            AddAction { map, name } => {
                if self.check_name(NameField::NewAction(map), &name)? {
                    self.model.maps[map].actions.push(ActionDef { name, bindings: [InputBinding::UNBOUND; SLOTS_PER_ACTION] });
                }
            }
            RenameAction { map, action, name } => {
                if self.check_name(NameField::Action { map, action }, &name)? { self.model.maps[map].actions[action].name = name; }
            }
            RemoveAction { map, action } => {
                self.action(map, action)?;
                self.model.maps[map].actions.remove(action);
                self.remap_names(|field| match field {
                    NameField::Action { map: m, action: a } if m == map => after_removal(a, action).map(|action| NameField::Action { map, action }),
                    _ => Some(field),
                });
            }
            Bind { slot, binding, policy } => {
                let mut bindings = ActionBindings::new(self.model.clone()).map_err(DraftError::Binding)?;
                bindings.bind_action(&slot.action_id(), slot.index, binding, policy).map_err(DraftError::Binding)?;
                self.model.clone_from(bindings.effective());
            }
            ResetToBuiltin => {
                self.model = InputActionAsset::builtin_default();
                self.names.clear();
            }
        }
        Ok(())
    }

    fn map(&self, map: usize) -> Result<&ActionMapDef, DraftError> {
        self.model.maps.get(map).ok_or(DraftError::UnknownMap(map))
    }

    fn action(&self, map: usize, action: usize) -> Result<&ActionDef, DraftError> {
        self.map(map)?.actions.get(action).ok_or(DraftError::UnknownAction { map, action })
    }

    fn check_name(&mut self, field: NameField, name: &str) -> Result<bool, DraftError> {
        let (kind, location, duplicates) = match field {
            NameField::Map(map) => {
                self.map(map)?;
                ("Map", String::new(), duplicate_name(self.model.maps.iter().map(|m| m.name.as_str()), name, Some(map)))
            }
            NameField::NewMap => ("Map", String::new(), duplicate_name(self.model.maps.iter().map(|m| m.name.as_str()), name, None)),
            NameField::Action { map, action } => {
                self.action(map, action)?;
                let map = self.map(map)?;
                ("Action", format!(" in map '{}'", map.name), duplicate_name(map.actions.iter().map(|a| a.name.as_str()), name, Some(action)))
            }
            NameField::NewAction(map) => {
                let map = self.map(map)?;
                ("Action", format!(" in map '{}'", map.name), duplicate_name(map.actions.iter().map(|a| a.name.as_str()), name, None))
            }
        };
        let message = if !(1..=64).contains(&name.len()) || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
            format!("{kind} name must contain 1–64 ASCII letters, digits, underscores or hyphens")
        } else if duplicates {
            format!("Duplicate {} '{name}'{location}", kind.to_ascii_lowercase())
        } else {
            self.names.remove(&field);
            return Ok(true);
        };
        self.names.insert(field, NameError { input: name.into(), message });
        Ok(false)
    }

    fn remap_names(&mut self, mut remap: impl FnMut(NameField) -> Option<NameField>) {
        self.names = std::mem::take(&mut self.names).into_iter().filter_map(|(field, error)| Some((remap(field)?, error))).collect();
    }
}

fn duplicate_name<'a>(existing: impl Iterator<Item = &'a str>, name: &str, except: Option<usize>) -> bool {
    existing.enumerate().any(|(index, current)| Some(index) != except && current == name)
}

fn after_removal(index: usize, removed: usize) -> Option<usize> {
    (index != removed).then(|| index - usize::from(index > removed))
}

fn after_map_removal(field: NameField, removed: usize) -> Option<NameField> {
    Some(match field {
        NameField::Map(map) => NameField::Map(after_removal(map, removed)?),
        NameField::Action { map, action } => NameField::Action { map: after_removal(map, removed)?, action },
        NameField::NewAction(map) => NameField::NewAction(after_removal(map, removed)?),
        NameField::NewMap => NameField::NewMap,
    })
}
