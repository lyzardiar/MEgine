use super::{CONTEXT_LIMIT, EditorState, FocusedInput, script_console};
use crate::code_editor::buffer::Buffer;
use winit::keyboard::{KeyCode::{self, *}, ModifiersState};

pub(crate) fn prompt_selection(state: &EditorState) -> (usize, usize) {
    let chat = &state.agent.ui.code;
    let draft = &state.agent.draft;
    if let Some(b) = &chat.prompt && &b.text == draft && (!chat.select_draft || b.selection().len() == draft.len()) {
        return (b.caret, b.anchor);
    }
    (draft.len(), if chat.select_draft { 0 } else { draft.len() })
}

// Command chips and history can replace the draft without a keyboard event.
// Never carry a selection or undo history across such a replacement.
fn edit(state: &mut EditorState, change: impl FnOnce(&mut Buffer)) {
    let chat = &mut state.agent.ui.code;
    let draft = &mut state.agent.draft;
    let buffer = chat.prompt.get_or_insert_with(|| Buffer::new(String::new()));
    if buffer.text != *draft {
        *buffer = Buffer::new(draft.clone());
        buffer.set(draft.len(), false);
    }
    if chat.select_draft && buffer.selection().len() != draft.len() { buffer.select_all(); }
    let before = buffer.revision;
    change(buffer);
    if buffer.revision != before { draft.clone_from(&buffer.text); }
    chat.select_draft = !draft.is_empty() && buffer.selection().len() == draft.len();
}

pub(crate) fn place_prompt(state: &mut EditorState, byte: usize, extend: bool, word: bool) {
    edit(state, |b| {
        b.set(byte, extend);
        if word { b.select_word(); }
    });
}

pub(crate) fn insert_prompt(state: &mut EditorState, text: &str) {
    let (caret, anchor) = prompt_selection(state);
    if text.len() > CONTEXT_LIMIT || state.agent.draft.len() - caret.abs_diff(anchor) + text.len() > CONTEXT_LIMIT {
        state.agent.ui.status = "Keep the prompt under 64 KiB.".into();
        return;
    }
    let mut pasted = text.replace("\r\n", "\n").replace('\r', "\n");
    pasted.retain(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'));
    if !pasted.is_empty() {
        crate::agent_panel::approval_keys::clear(state);
        edit(state, |b| b.insert(&pasted));
    }
}

pub(in crate::code_editor) fn prompt_key(state: &mut EditorState, key: Option<KeyCode>, modifiers: ModifiersState, repeat: bool) -> bool {
    if state.focused_input != FocusedInput::AgentPrompt { return false; }
    if !state.dock.is_tab_active("copilot") {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
        return false;
    }
    if !state.ime_preedit.is_empty() { return true; }
    let ctrl = modifiers.control_key() || modifiers.super_key();
    let shift = modifiers.shift_key();
    if modifiers.alt_key() { return false; }
    match key {
        Some(Enter | NumpadEnter) if shift && !ctrl => { if !repeat { insert_prompt(state, "\n"); } }
        Some(KeyA) if ctrl => edit(state, Buffer::select_all),
        Some(KeyV) if ctrl => {
            if let Some(value) = script_console::read_clipboard(CONTEXT_LIMIT) { insert_prompt(state, &value); }
            else { state.agent.ui.status = "Paste failed or clipboard exceeds 64 KiB.".into(); }
        }
        Some(KeyC | KeyX) if ctrl => {
            let (a, b) = prompt_selection(state);
            if a == b { return true; }
            if !script_console::copy_clipboard(&state.agent.draft[a.min(b)..a.max(b)]) { state.agent.ui.status = "Copy failed.".into(); }
            else if key == Some(KeyX) { edit(state, |b| b.insert("")); }
        }
        Some(KeyZ | KeyY) if ctrl => edit(state, if key == Some(KeyY) || shift { Buffer::redo } else { Buffer::undo }),
        Some(Delete | Backspace) => edit(state, |b| b.delete(key == Some(Backspace), ctrl)),
        Some(ArrowLeft | ArrowRight) => edit(state, |b| b.horizontal(key == Some(ArrowRight), ctrl, shift)),
        Some(ArrowUp | ArrowDown) => {
            let text = &state.agent.draft;
            let caret = text[..prompt_selection(state).0].chars().count();
            let layout = crate::agent_panel::prompt_layout(state);
            let down = key == Some(ArrowDown);
            if let Some(next) = layout.caret_on_adjacent_line(caret, down) {
                let byte = text.char_indices().nth(next).map_or(text.len(), |(offset, _)| offset);
                place_prompt(state, byte, shift, false);
            } else { edit(state, |b| b.vertical(if down { 1 } else { -1 }, shift)); }
        }
        Some(Home | End) => edit(state, |b| b.home_end(key == Some(End), ctrl, shift)),
        Some(Escape) => {
            let (a, b) = prompt_selection(state);
            if a == b { return false; }
            edit(state, |b| b.set(a, false));
        }
        _ => return false,
    }
    true
}
