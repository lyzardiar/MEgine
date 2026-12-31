use super::{Phase, Session, command};
use crate::{keyboard::EditorKeyInput, kit, state::EditorState};
use me_ui::{UiTree, text_edit::{MAX_TEXT_CHARS, TextEdit, TextMove}};
use std::cell::Cell;
use winit::keyboard::{KeyCode, ModifiersState};

const MAX_PATH_BYTES: usize = 4 * MAX_TEXT_CHARS;

pub(super) struct Field {
    pub path: String,
    pub edit: TextEdit,
    pub scroll: Cell<f32>,
    pub preedit: Option<(usize, usize)>,
}

impl Field {
    pub fn new(path: String) -> Self {
        let mut edit = TextEdit::default();
        edit.select_all(&path);
        Self { path, edit, scroll: Cell::default(), preedit: None }
    }
}

fn editing(state: &mut EditorState) -> Option<&mut Session> {
    state.asset_transfer.session.as_deref_mut().filter(|s| s.editing())
}

pub(crate) fn preedit(state: &mut EditorState, cursor: Option<(usize, usize)>) {
    if let Some(s) = editing(state) { s.field.preedit = cursor; }
}

pub(crate) fn insert(state: &mut EditorState, text: &str) {
    let Some(s) = editing(state) else { return; };
    if text.is_empty() { return; }
    if text.len() > MAX_PATH_BYTES || s.field.path.chars().count().saturating_sub(s.field.edit.selection().len()) + text.chars().count() > MAX_TEXT_CHARS {
        s.set(Phase::Failed(format!("The path exceeds {MAX_TEXT_CHARS} characters.")));
        return;
    }
    if text.chars().any(char::is_control) {
        s.set(Phase::Failed("Use a single file path.".into()));
        return;
    }
    let mut path = s.field.path.clone();
    let mut edit = s.field.edit.clone();
    if !edit.insert(&mut path, text, Default::default()) { return; }
    s.field.path = path;
    s.field.edit = edit;
    s.set(Phase::Input);
}

pub(super) fn paste(state: &mut EditorState) {
    match crate::inspector_panel::script_console::read_clipboard(MAX_PATH_BYTES) {
        Some(text) => insert(state, text.trim()),
        None => state.status_message = "No file path on the clipboard.".into(),
    }
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState) {
    if !input.pressed { return; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return;
    }
    let ctrl = mods.control_key() || mods.super_key();
    match input.code {
        Some(KeyCode::Escape) => command("TransferClose", state),
        Some(KeyCode::PageUp) => command("TransferPrev", state),
        Some(KeyCode::PageDown) => command("TransferNext", state),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat => command(if ctrl { "TransferConfirm" } else { "TransferPreview" }, state),
        Some(KeyCode::KeyA) if ctrl => {
            if let Some(s) = editing(state) { s.field.edit.select_all(&s.field.path); }
        }
        Some(KeyCode::KeyV) if ctrl && !input.repeat => command("TransferPaste", state),
        Some(KeyCode::KeyC) if ctrl && !input.repeat => command("TransferCopy", state),
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if let Some(s) = editing(state)
                && s.field.edit.delete(&mut s.field.path, input.code == Some(KeyCode::Backspace), Default::default())
            { s.set(Phase::Input); }
        }
        Some(code @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
            let direction = match code {
                KeyCode::ArrowLeft => TextMove::Left,
                KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home,
                _ => TextMove::End,
            };
            if let Some(s) = editing(state) { s.field.edit.move_caret(&s.field.path, direction, mods.shift_key()); }
        }
        _ if !ctrl && !mods.alt_key() => {
            if let Some(text) = input.text.filter(|s| !s.chars().any(char::is_control)) { insert(state, text); }
        }
        _ => {}
    }
}

pub(crate) fn place_cursor(state: &mut EditorState, tree: &UiTree, x: f32) {
    if state.ime_preedit.is_empty() && let Some(s) = editing(state)
        && let Some(rect) = crate::workspace::find_rect(tree, "TransferPath::input")
    {
        let offset = kit::text_offset(&s.field.path, x - rect.x + s.field.scroll.get());
        s.field.edit.move_to(&s.field.path, offset, false);
    }
}
