//! Panel-aware keyboard & IME input routing:
//! - `Shift+Space`: Toggle Maximize on the focused Dock panel (Unity signature shortcut!)
//! - Panel-aware `F2` (Rename asset in Project vs GameObject in Hierarchy), `Delete` (Delete asset vs GameObject),
//!   `Ctrl+D` (Duplicate asset vs GameObject), `Ctrl+X/C/V` & `Ctrl+Shift+V` (Entity clipboard), `Ctrl+Alt+C` (Copy Asset Path).

mod routing;
mod shortcuts;
mod text;

pub(crate) use text::{finish_text_focus, handle_ime_commit};
pub use text::push_text;

use crate::controls::EditorInputController;
use crate::state::EditorState;
use me_app::App;
use me_render::SceneRenderer;
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Clone, Copy)]
pub(crate) struct EditorKeyInput<'a> {
    pub code: Option<KeyCode>,
    pub pressed: bool,
    pub repeat: bool,
    pub text: Option<&'a str>,
}

impl EditorInputController {
    pub fn handle_key_event(
        &mut self,
        event: &KeyEvent,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        let code = match event.physical_key {
            PhysicalKey::Code(c) => Some(c),
            PhysicalKey::Unidentified(_) => None,
        };
        self.route_key(EditorKeyInput { code, pressed: event.state.is_pressed(), repeat: event.repeat, text: event.text.as_deref() }, state, app, renderer);
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn handle_ime_commit(&self, text: &str, state: &mut EditorState) { handle_ime_commit(state, text); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::ActiveDrag;
    use crate::state::{ActiveModal, FocusPanel, FocusedInput, OpenMenu};
    use me_render::GizmoMode;
    use crate::game_input::GameInputState;
    use me_platform::KeyCode as GameKey;
    use me_ui::{UiStyle, UiTree, WidgetKind};
    use winit::event::{ElementState, MouseButton};
    use winit::keyboard::ModifiersState;

    include!("keyboard_focus_tests.rs");

    struct Editor {
        controls: EditorInputController,
        state: EditorState,
        app: App,
        game_view: UiTree,
    }

    impl Editor {
        fn edit() -> Self {
            let mut game_view = UiTree::new();
            let slot = game_view.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle { width: Some(400.0), height: Some(280.0), ..Default::default() });
            game_view.set_root(slot);
            game_view.compute_layout(400.0, 280.0);
            Self { controls: EditorInputController::default(), state: EditorState::default(), app: crate::build_editor_app(true), game_view }
        }

        fn new() -> Self {
            let mut editor = Self::edit();
            editor.state.enter_play_mode(&mut editor.app);
            editor
        }

        fn click_game(&mut self) {
            self.controls.cursor_px = [120.0, 100.0];
            for edge in [ElementState::Pressed, ElementState::Released] {
                self.controls.handle_mouse_button(MouseButton::Left, edge, &self.game_view, &mut self.state, &mut self.app, None);
            }
        }

        fn key(&mut self, code: KeyCode, pressed: bool, repeat: bool) {
            let text = match code { KeyCode::Space => Some(" "), KeyCode::KeyW => Some("w"), _ => None };
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text }, &mut self.state, &mut self.app, None);
        }

        fn tap(&mut self, code: KeyCode, mods: ModifiersState) {
            self.controls.modifiers = mods;
            self.key(code, true, false);
            self.controls.modifiers = ModifiersState::empty();
            self.key(code, false, false);
        }
    }

    #[test]
    fn game_capture_maximize_consumes_shortcut_edges_but_preserves_game_input() {
        let mut editor = Editor::new();
        editor.state.focused_input = FocusedInput::ProjectSearch;
        editor.click_game();
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert!(editor.state.game_input.captured);
        let mode = editor.state.gizmo_mode;

        editor.key(KeyCode::KeyW, true, false);
        editor.controls.modifiers = ModifiersState::SHIFT;
        editor.key(KeyCode::Space, true, false);
        editor.controls.modifiers = ModifiersState::empty();
        editor.key(KeyCode::Space, true, true);
        editor.key(KeyCode::Space, false, false);
        assert_eq!(editor.state.dock.maximized.as_ref().map(|tab| tab.id.as_str()), Some("game_view"));
        assert!(!editor.controls.space_held);
        assert!(editor.state.game_input.captured);
        editor.state.flush_game_input(&mut editor.app);
        let game = &editor.app.world.resource::<GameInputState>().0;
        assert!(game.is_key_down(GameKey::W));
        assert!(!game.is_key_down(GameKey::Space));
        assert!(!game.is_key_just_pressed(GameKey::Space));
        assert_eq!(game.typed_chars, "w");
        assert_eq!(editor.state.gizmo_mode, mode);

        editor.key(KeyCode::KeyW, false, false);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::W));
        editor.tap(KeyCode::Space, ModifiersState::SHIFT);
        assert!(editor.state.dock.maximized.is_none());
        editor.key(KeyCode::Space, true, false);
        assert!(editor.state.game_input.platform.is_key_down(GameKey::Space));
        editor.key(KeyCode::Space, false, false);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::Space));
    }

    #[test]
    fn game_capture_panel_shortcuts_focus_each_tab_and_reset_when_leaving_game() {
        let mut editor = Editor::new();
        for (code, game_key, panel, id) in [
            (KeyCode::Digit1, GameKey::Digit1, FocusPanel::Scene, "scene_view"),
            (KeyCode::Digit2, GameKey::Digit2, FocusPanel::Game, "game_view"),
            (KeyCode::Digit3, GameKey::Digit3, FocusPanel::Inspector, "inspector"),
            (KeyCode::Digit4, GameKey::Digit4, FocusPanel::Hierarchy, "hierarchy"),
            (KeyCode::Digit5, GameKey::Digit5, FocusPanel::Project, "project"),
            (KeyCode::Digit8, GameKey::Digit8, FocusPanel::FrameDebugger, "frame_debugger"),
        ] {
            if !editor.state.dock.is_tab_active("game_view") { editor.tap(KeyCode::Digit2, ModifiersState::CONTROL); }
            editor.click_game();
            assert!(editor.state.game_input.captured);
            editor.key(KeyCode::KeyW, true, false);
            editor.controls.modifiers = ModifiersState::CONTROL;
            editor.key(code, true, false);
            editor.controls.modifiers = ModifiersState::empty();
            editor.key(code, true, true);
            editor.key(code, false, false);
            assert_eq!(editor.state.focus_panel, panel);
            assert!(editor.state.dock.is_tab_active(id));
            assert_eq!(editor.state.game_input.captured, panel == FocusPanel::Game);
            assert_eq!(editor.state.game_input.platform.is_key_down(GameKey::W), panel == FocusPanel::Game);
            assert!(!editor.state.game_input.platform.is_key_just_pressed(game_key));
        }
        editor.tap(KeyCode::Digit2, ModifiersState::CONTROL);
        assert_eq!(editor.state.focus_panel, FocusPanel::Game);
        assert!(!editor.state.game_input.captured, "focusing the tab is not a click in the Game image");
    }

    #[test]
    fn game_capture_escape_pause_and_stop_discard_pending_input_and_hold_repeats() {
        let mut editor = Editor::new();
        editor.click_game();
        editor.state.open_menu = OpenMenu::File;
        editor.state.focused_input = FocusedInput::ProjectSearch;
        editor.key(KeyCode::Escape, true, false);
        editor.key(KeyCode::Escape, true, true);
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert_eq!(editor.state.open_menu, OpenMenu::File);
        assert!(editor.state.game_input.captured);
        editor.key(KeyCode::Escape, false, false);
        editor.tap(KeyCode::Escape, ModifiersState::empty());
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        assert!(editor.state.game_input.captured);
        editor.tap(KeyCode::Escape, ModifiersState::empty());
        editor.state.flush_game_input(&mut editor.app);
        assert!(!editor.state.game_input.captured);
        assert!(editor.state.is_playing);
        assert!(editor.state.game_input.pointer.is_empty());

        editor.click_game();
        editor.key(KeyCode::KeyW, true, false);
        editor.tap(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert!(editor.state.is_paused);
        editor.state.flush_game_input(&mut editor.app);
        assert!(!editor.state.game_captured());
        assert!(editor.state.game_input.captured);
        editor.key(KeyCode::KeyW, false, false);
        editor.tap(KeyCode::KeyP, ModifiersState::CONTROL | ModifiersState::SHIFT);
        editor.click_game();
        editor.key(KeyCode::KeyW, true, true);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::W));
        editor.key(KeyCode::KeyW, false, false);
        editor.controls.modifiers = ModifiersState::CONTROL;
        editor.key(KeyCode::KeyP, true, false);
        editor.key(KeyCode::KeyP, true, true);
        editor.controls.modifiers = ModifiersState::empty();
        editor.key(KeyCode::KeyP, false, false);
        assert!(!editor.state.is_playing);
        assert!(!editor.state.game_input.captured);
        assert!(!editor.state.game_input.platform.is_key_down(GameKey::P));
    }
}
