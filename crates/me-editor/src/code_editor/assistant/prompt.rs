use super::{CONTEXT_LIMIT, EditorState, FocusedInput, script_console};
use winit::keyboard::KeyCode::{self, *};

pub(crate) fn insert_prompt(state: &mut EditorState, text: &str) {
    let previous = if state.agent.ui.code.select_draft { 0 } else { state.agent.draft.len() };
    if previous + text.len() > CONTEXT_LIMIT {
        state.agent.ui.status = "Keep the prompt under 64 KiB.".into();
        return;
    }
    if std::mem::take(&mut state.agent.ui.code.select_draft) { state.agent.draft.clear(); }
    state.agent.draft.extend(text.chars().map(|ch| if ch.is_control() { ' ' } else { ch }));
}

pub(in crate::code_editor) fn prompt_key(state: &mut EditorState, key: Option<KeyCode>, ctrl: bool) -> bool {
    if state.focused_input != FocusedInput::AgentPrompt || !state.dock.is_tab_active("copilot") || !state.ime_preedit.is_empty() { return false; }
    match key {
        Some(KeyA) if ctrl => state.agent.ui.code.select_draft = !state.agent.draft.is_empty(),
        Some(KeyV) if ctrl => {
            if let Some(value) = script_console::read_clipboard(CONTEXT_LIMIT) { insert_prompt(state, &value); }
            else { state.agent.ui.status = "Paste failed or clipboard exceeds 64 KiB.".into(); }
        }
        Some(KeyC | KeyX) if ctrl && state.agent.ui.code.select_draft => {
            if !script_console::copy_clipboard(&state.agent.draft) { state.agent.ui.status = "Copy failed.".into(); }
            else if key == Some(KeyX) { state.agent.draft.clear(); state.agent.ui.code.select_draft = false; }
        }
        Some(Delete | Backspace) if state.agent.ui.code.select_draft => { state.agent.draft.clear(); state.agent.ui.code.select_draft = false; }
        Some(Escape | ArrowLeft | ArrowRight) if state.agent.ui.code.select_draft => state.agent.ui.code.select_draft = false,
        _ => return false,
    }
    true
}
