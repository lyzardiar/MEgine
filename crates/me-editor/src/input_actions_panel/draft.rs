use std::path::{Path, PathBuf};
use me_platform::action_model::{ActionBindings, BindingError, ConflictPolicy, INPUT_ACTIONS_PATH, InputActionAsset, InputBinding};
use super::{Control, Slot};

pub(super) struct Draft {
    pub(super) asset: InputActionAsset,
    saved: InputActionAsset,
    path: Option<PathBuf>,
    undo: Vec<InputActionAsset>,
    redo: Vec<InputActionAsset>,
    pub(super) legacy: bool,
    pub(super) load_error: Option<String>,
    pub(super) name_error: Option<String>,
}

impl Default for Draft {
    fn default() -> Self {
        let asset = InputActionAsset::builtin_default();
        Self { saved: asset.clone(), asset, path: None, undo: Vec::new(), redo: Vec::new(), legacy: true, load_error: None, name_error: None }
    }
}

impl Draft {
    pub(super) fn open(root: &Path) -> Self {
        let mut draft = Self::default();
        let path = root.join(INPUT_ACTIONS_PATH);
        match path.try_exists().map_err(|err| err.to_string()) {
            Ok(true) => match InputActionAsset::load(&path) {
                Ok(asset) => {
                    draft.saved = asset.clone();
                    draft.asset = asset;
                    draft.legacy = false;
                }
                Err(err) => draft.load_error = Some(err.to_string()),
            },
            Ok(false) => {}
            Err(err) => draft.load_error = Some(err),
        }
        draft.path = Some(path);
        draft
    }

    pub(super) fn editable(&self) -> bool { !self.legacy && self.load_error.is_none() }
    pub(super) fn dirty(&self) -> bool { self.asset != self.saved || self.name_error.is_some() }
    pub(super) fn can_undo(&self) -> bool { !self.undo.is_empty() || self.name_error.is_some() }
    pub(super) fn can_redo(&self) -> bool { !self.redo.is_empty() }

    pub(super) fn save(&mut self) -> Result<(), String> {
        if let Some(error) = &self.name_error { return Err(error.clone()); }
        if let Some(error) = &self.load_error { return Err(error.clone()); }
        let path = self.path.as_ref().ok_or("No project selected")?;
        if self.legacy && path.try_exists().map_err(|err| err.to_string())? { return Err("InputActions.ron already exists. Reopen the project asset.".into()); }
        self.asset.save(path).map_err(|err| err.to_string())?;
        self.legacy = false;
        self.saved = self.asset.clone();
        Ok(())
    }

    pub(super) fn edit(&mut self, apply: impl FnOnce(&mut InputActionAsset)) {
        let before = self.asset.clone();
        apply(&mut self.asset);
        if self.asset == before { return; }
        self.undo.push(before);
        self.redo.clear();
    }

    pub(super) fn bind(&mut self, slot: Slot, binding: InputBinding, policy: ConflictPolicy) -> Result<(), BindingError> {
        let id = slot.action_id(&self.asset).ok_or_else(|| BindingError::InvalidAction(slot.suffix()))?;
        let mut table = ActionBindings::new(self.asset.clone())?;
        table.bind_action(&id, slot.index, binding, policy)?;
        let result = table.effective().clone();
        self.edit(|asset| *asset = result);
        Ok(())
    }

    pub(super) fn undo(&mut self) {
        if self.name_error.take().is_some() { return; }
        if let Some(previous) = self.undo.pop() { self.redo.push(std::mem::replace(&mut self.asset, previous)); }
    }

    pub(super) fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.name_error = None;
            self.undo.push(std::mem::replace(&mut self.asset, next));
        }
    }

    pub(super) fn revert(&mut self) {
        self.name_error = None;
        self.asset = self.saved.clone();
        self.undo.clear();
        self.redo.clear();
    }

    pub(super) fn rename(&mut self, control: &Control, name: &str) {
        let error = if name.is_empty() || name.len() > 64 || !name.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'_' || ch == b'-') {
            Some("Use 1–64 ASCII letters, digits, underscores or hyphens.".into())
        } else {
            match *control {
                Control::MapName(m) => self.asset.maps.iter().enumerate().any(|(i, map)| i != m && map.name == name).then(|| format!("Duplicate map '{name}'")),
                Control::ActionName(m, a) => self.asset.maps[m].actions.iter().enumerate().any(|(i, action)| i != a && action.name == name)
                    .then(|| format!("Duplicate action '{name}' in map '{}'", self.asset.maps[m].name)),
                _ => return,
            }
        };
        self.name_error = error;
        if self.name_error.is_some() { return; }
        self.edit(|asset| match *control {
            Control::MapName(m) => asset.maps[m].name = name.into(),
            Control::ActionName(m, a) => asset.maps[m].actions[a].name = name.into(),
            _ => {}
        });
    }
}
