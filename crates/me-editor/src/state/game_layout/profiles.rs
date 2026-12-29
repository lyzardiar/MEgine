//! Named project layouts are separate from the quick save that opens at startup.
use super::{CustomLayout, EditorState, layout_file};
use crate::state::ActiveModal;
use me_app::App;
use me_ui::text_edit::TextEdit;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, io, path::Path};

mod ui;
pub(crate) use ui::{build, insert, key, place_cursor};
#[cfg(test)]
mod tests;

const FILE: &str = "Library/EditorLayouts/profiles.ron";
const LIMIT: usize = 24;
const PAGE: usize = 3;
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const CHANGED: &str = "Layouts changed on disk. Close and reopen this window.";

#[derive(Clone, Deserialize, Serialize)]
struct Profile {
    name: String,
    layout: CustomLayout,
}

#[derive(Deserialize, Serialize)]
struct Library {
    version: u32,
    profiles: Vec<Profile>,
}

#[derive(Clone, Copy, PartialEq)]
enum Confirm { Replace, Delete }

pub(crate) struct Manager {
    library: Library,
    original: Option<String>,
    page: usize,
    selection: Option<usize>,
    name: String,
    edit: TextEdit,
    scroll: Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
    confirm: Option<Confirm>,
    error: Option<&'static str>,
}

fn snapshot(root: &Path) -> io::Result<Option<String>> {
    match layout_file::read(root, FILE, MAX_BYTES) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn valid(name: &str) -> bool {
    !name.is_empty() && name == name.trim() && name.chars().count() <= 40 && !name.chars().any(char::is_control)
}

impl Manager {
    fn read(root: &Path) -> io::Result<Self> {
        let original = snapshot(root)?;
        let library: Library = match original.as_deref() {
            Some(s) => ron::from_str(s).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
            None => Library { version: 1, profiles: Vec::new() },
        };
        let mut names = std::collections::HashSet::new();
        if library.version != 1 || library.profiles.len() > LIMIT || library.profiles.iter().any(|p| {
            !valid(&p.name) || !names.insert(p.name.to_lowercase()) || super::validate(&p.layout).is_err()
        }) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid or unsupported layout library"));
        }
        Ok(Self {
            library, original, page: 0, selection: None, name: String::new(), edit: TextEdit::default(),
            scroll: Cell::new(0.0), preedit_cursor: None, confirm: None, error: None,
        })
    }

    fn select(&mut self, index: Option<usize>) {
        self.selection = index;
        self.name = index.map(|i| self.library.profiles[i].name.clone()).unwrap_or_default();
        self.edit.select_all(&self.name);
        self.scroll.set(0.0);
        self.confirm = None;
        self.error = None;
    }

    fn check_snapshot(&self, root: &Path) -> Result<(), &'static str> {
        if snapshot(root).map_err(|_| "Cannot read saved layouts.")? != self.original { return Err(CHANGED); }
        Ok(())
    }

    fn update(&mut self, id: &str, state: &EditorState) -> Result<(), &'static str> {
        let mut next = Library { version: 1, profiles: self.library.profiles.clone() };
        let capture = || state.capture_layout().map_err(|_| "Invalid layout. Check dock windows and duplicate views.");
        let selected = self.selection;
        let mut focus = selected;
        if matches!(id, "LayoutAdd" | "LayoutRename") {
            if !valid(&self.name) { return Err("Use 1–40 characters without leading or trailing spaces."); }
            if next.profiles.iter().enumerate().any(|(i, p)| {
                (id == "LayoutAdd" || Some(i) != selected) && p.name.to_lowercase() == self.name.to_lowercase()
            }) { return Err("A layout already has this name."); }
        }
        if id == "LayoutAdd" {
            if next.profiles.len() == LIMIT { return Err("Delete a layout to free a slot."); }
            focus = Some(next.profiles.len());
            next.profiles.push(Profile { name: self.name.clone(), layout: capture()? });
        } else {
            let i = selected.ok_or("Select a saved layout.")?;
            match id {
                "LayoutRename" => next.profiles[i].name = self.name.clone(),
                "LayoutConfirm" => {
                    let Some(action) = self.confirm.take() else { return Ok(()); };
                    if action == Confirm::Delete {
                        next.profiles.remove(i);
                        focus = None;
                    } else {
                        next.profiles[i].layout = capture()?;
                    }
                }
                _ => return Ok(()),
            }
        }
        let text = ron::to_string(&next).map_err(|_| "Could not serialize the layout.")?;
        if text.len() as u64 > MAX_BYTES { return Err("Saved layouts exceed 4 MiB."); }
        self.check_snapshot(&state.project_root)?;
        layout_file::write(&state.project_root, FILE, &text).map_err(|_| "Cannot save layouts. Check folder permissions.")?;
        self.original = Some(text);
        self.library = next;
        self.page = focus.unwrap_or(self.page).min(self.library.profiles.len().saturating_sub(1)) / PAGE * PAGE;
        self.select(focus);
        Ok(())
    }
}

pub(crate) fn open(state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::None { return; }
    let manager = match Manager::read(&state.project_root) {
        Ok(manager) => manager,
        Err(e) => { state.log("ERR", format!("Cannot open saved layouts: {e}")); return; }
    };
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();
    state.tools.layout_profiles = Some(Box::new(manager));
    state.active_modal = ActiveModal::LayoutProfiles;
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::LayoutProfiles { return; }
    let Some(mut draft) = state.tools.layout_profiles.take() else { return; };
    let mut close = matches!(id, "CloseModalBtn" | "LayoutClose" | "ModalBackdrop");
    if !close && state.ime_preedit.is_empty() {
        match id {
            "LayoutReplace" | "LayoutDelete" if draft.selection.is_some() => {
                draft.confirm = Some(if id == "LayoutDelete" { Confirm::Delete } else { Confirm::Replace });
                draft.error = None;
            }
            "LayoutCancelAction" => draft.confirm = None,
            "LayoutAdd" | "LayoutRename" | "LayoutConfirm" => {
                if let Err(e) = draft.update(id, state) { draft.error = Some(e); draft.confirm = None; }
            }
            "LayoutUse" => {
                if let Err(e) = draft.check_snapshot(&state.project_root) { draft.error = Some(e); }
                else if let Some(i) = draft.selection {
                    let saved = draft.library.profiles.remove(i);
                    state.install_layout(app, saved.layout);
                    state.log("INFO", format!("Loaded layout: {}", saved.name));
                    close = true;
                }
            }
            "LayoutPrev" | "LayoutNext" => {
                if id == "LayoutPrev" { draft.page = draft.page.saturating_sub(PAGE); }
                else if draft.page + PAGE < draft.library.profiles.len() { draft.page += PAGE; }
                draft.select(None);
            }
            "LayoutProfileName" => draft.edit.select_all(&draft.name),
            _ => {
                if let Some(row) = id.strip_prefix("LayoutPick_").and_then(|s| s.parse::<usize>().ok())
                    && row < PAGE && draft.page + row < draft.library.profiles.len()
                { draft.select(Some(draft.page + row)); }
            }
        }
    }
    if close {
        state.active_modal = ActiveModal::None;
        state.ime_preedit.clear();
    } else {
        state.tools.layout_profiles = Some(draft);
    }
}
