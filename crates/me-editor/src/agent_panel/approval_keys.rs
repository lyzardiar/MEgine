use crate::keyboard::EditorKeyInput;
use crate::state::{ActiveModal, EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_render::SceneRenderer;
use winit::keyboard::{KeyCode::*, ModifiersState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Button { Cancel, Apply }

fn available(state: &EditorState) -> Option<u64> {
    let approval = state.agent.ui.approval.as_ref()?;
    (state.focused_input == FocusedInput::AgentPrompt && state.dock.is_tab_active("copilot")
        && !state.agent.show_sessions_drawer && state.agent.ui.panel.menu.is_none() && state.agent.ui.pending_erase.is_none()
        && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && !crate::modal_windows::blocks_workspace(state)
        && state.ime_preedit.is_empty() && !state.is_playing && !state.game_capture_owned() && !state.external_projects.active()).then_some(approval.id)
}

pub(super) fn focused(state: &EditorState) -> Option<Button> {
    let (id, button) = state.agent.ui.panel.approval_focus?;
    (available(state) == Some(id)).then_some(button)
}

pub(crate) fn clear(state: &mut EditorState) { state.agent.ui.panel.approval_focus = None; }

pub(crate) fn clear_unavailable(state: &mut EditorState) {
    if state.agent.ui.panel.approval_focus.is_some() && focused(state).is_none() { clear(state); }
}

pub(crate) fn route(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, input: EditorKeyInput<'_>, modifiers: ModifiersState) -> bool {
    if !input.pressed || modifiers.intersects(ModifiersState::CONTROL | ModifiersState::ALT | ModifiersState::SUPER) { return false; }
    let Some(id) = available(state) else { return false; };
    let current = focused(state);
    match input.code {
        Some(Tab) => {
            if !input.repeat {
                let button = match current {
                    Some(Button::Apply) => Button::Cancel,
                    Some(Button::Cancel) => Button::Apply,
                    None if modifiers.shift_key() => Button::Apply,
                    None => Button::Cancel,
                };
                state.agent.ui.panel.approval_focus = Some((id, button));
            }
        }
        Some(Enter | NumpadEnter | Space) if modifiers.is_empty() => {
            if current.is_none() && input.code == Some(Space) { return false; }
            if !input.repeat {
                match current {
                    Some(Button::Apply) => state.approve_agent(id, app, renderer),
                    Some(Button::Cancel) => state.cancel_agent("Scene edits cancelled."),
                    None => {}
                }
            }
        }
        Some(Escape) if modifiers.is_empty() => {
            if !input.repeat { state.cancel_agent("Scene edits cancelled."); }
        }
        Some(ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight | SuperLeft | SuperRight) => return false,
        _ => { clear(state); return false; }
    }
    true
}
