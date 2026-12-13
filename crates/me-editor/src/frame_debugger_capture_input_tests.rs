use super::{App, EditorState, FocusPanel, FocusedInput, KeyCode, PANEL, Status};
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use winit::keyboard::ModifiersState;

#[test]
fn frame_debugger_f5_uses_focused_panel_and_one_press_per_capture() {
    fn edge(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, key: KeyCode, pressed: bool, repeat: bool) {
        input.route_key(EditorKeyInput { code: Some(key), pressed, repeat, text: None }, state, app, None);
    }
    fn tap(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, key: KeyCode, mods: ModifiersState) {
        input.modifiers = mods;
        for pressed in [true, false] { edge(input, state, app, key, pressed, false); }
        input.modifiers = ModifiersState::empty();
    }

    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    state.new_2d_scene(&mut app);
    let mut input = EditorInputController::default();
    let none = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl);
    tap(&mut input, &mut state, &mut app, KeyCode::Digit1, ctrl);
    assert!(state.is_playing && !state.is_paused && state.focus_panel == FocusPanel::Scene);
    tap(&mut input, &mut state, &mut app, KeyCode::F5, none);
    assert!(state.tools.frame_dbg.status == Status::Disabled && !state.is_paused);

    tap(&mut input, &mut state, &mut app, KeyCode::Digit8, ctrl);
    assert!(state.focus_panel == FocusPanel::FrameDebugger && state.dock.is_tab_active(PANEL));
    for mods in [ctrl, ModifiersState::SHIFT, ModifiersState::ALT, ModifiersState::SUPER] {
        tap(&mut input, &mut state, &mut app, KeyCode::F5, mods);
        assert!(state.tools.frame_dbg.status == Status::Disabled && !state.is_paused, "{mods:?}");
    }
    state.focused_input = FocusedInput::FrameDebugSearch;
    tap(&mut input, &mut state, &mut app, KeyCode::F5, none);
    assert!(state.focused_input == FocusedInput::FrameDebugSearch && state.tools.frame_dbg.status == Status::Disabled);
    tap(&mut input, &mut state, &mut app, KeyCode::Enter, none);
    assert!(state.focused_input == FocusedInput::None);

    edge(&mut input, &mut state, &mut app, KeyCode::F5, false, false);
    edge(&mut input, &mut state, &mut app, KeyCode::F5, true, true);
    assert!(state.tools.frame_dbg.status == Status::Disabled && !state.is_paused);
    edge(&mut input, &mut state, &mut app, KeyCode::F5, true, false);
    assert!(state.tools.frame_dbg.status == Status::Armed && state.is_paused && state.tools.frame_dbg.auto_paused);
    for _ in 0..2 { state.frame_debug_missed(); }
    assert!(state.tools.frame_dbg.status == Status::Armed && state.is_paused);
    state.frame_debug_missed();
    assert!(state.tools.frame_dbg.status == Status::Unavailable && !state.is_paused);
    assert!(!state.tools.frame_dbg.auto_paused && state.tools.frame_dbg.session.is_none());
    edge(&mut input, &mut state, &mut app, KeyCode::F5, true, true);
    edge(&mut input, &mut state, &mut app, KeyCode::F5, false, false);
    assert!(state.tools.frame_dbg.status == Status::Unavailable && !state.is_paused);

    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl | ModifiersState::SHIFT);
    assert!(state.is_paused);
    tap(&mut input, &mut state, &mut app, KeyCode::F5, none);
    assert!(state.tools.frame_dbg.status == Status::Armed && state.is_paused && !state.tools.frame_dbg.auto_paused);
    for _ in 0..3 { state.frame_debug_missed(); }
    assert!(state.tools.frame_dbg.status == Status::Unavailable && state.is_paused);
}
