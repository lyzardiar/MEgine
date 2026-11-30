//! Native text ownership in the shared Editor window.

use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_ecs::{Entity, Mut};
use me_platform::text_input::{ImeSession, logical_candidate_area, set_ime_cursor_area};
use me_platform::{KeyCode, Modifiers, clipboard};
use me_scene::UiInputField;
use me_ui_bridge::{CanvasImeEvent, CanvasKeySample, CanvasRuntime};
use std::collections::HashSet;
use winit::event::Ime;
use winit::keyboard::KeyCode as NativeKey;
use winit::window::Window;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextOwner {
    Editor(FocusedInput),
    Game(Entity),
}

enum TextEvent {
    Key(KeyCode, Modifiers),
    Text(String),
}

#[derive(Default)]
pub(super) struct GameTextInput {
    window_focused: bool,
    owner: Option<TextOwner>,
    ime: ImeSession<TextOwner>,
    caret: Option<([f64; 2], [f64; 2])>,
    ime_time: Option<u64>,
    pending: Vec<TextEvent>,
    held: HashSet<NativeKey>,
}

impl GameTextInput {
    pub(super) fn clear_pending(&mut self) {
        self.ime_time = None;
        self.pending.clear();
    }
}

impl EditorState {
    fn game_text_focus(&self, app: &App) -> Option<Entity> {
        (self.game_input.captured && self.focus_panel == FocusPanel::Game && self.game_input_active())
            .then(|| app.world.resource::<CanvasRuntime>().focused_input()).flatten()
    }

    pub(crate) fn route_game_text_key(&mut self, app: &App, key: EditorKeyInput<'_>, modifiers: Modifiers) -> bool {
        let EditorKeyInput { code, pressed, repeat, text } = key;
        let focused = self.game_text_focus(app).is_some();
        let input = &mut self.game_input;
        if let Some(code) = code {
            let owned = input.text.held.contains(&code);
            if !pressed {
                input.text.held.remove(&code);
                if focused { input.platform.set_key(super::key_code(code), false); }
                return owned || focused;
            }
            if repeat && focused != owned { return true; }
            if !repeat {
                input.text.held.remove(&code);
                if focused { input.text.held.insert(code); }
            }
        }
        if !focused { return false; }
        if !pressed { return true; }

        let shortcut = modifiers.ctrl && !modifiers.alt && !modifiers.super_key;
        let key = code.map(|code| if code == NativeKey::NumpadEnter { KeyCode::Enter } else { super::key_code(code) });
        match key {
            Some(KeyCode::Escape) if repeat => {}
            Some(key @ (KeyCode::Enter | KeyCode::Escape | KeyCode::Backspace | KeyCode::Delete | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
                input.text.pending.push(TextEvent::Key(key, modifiers));
            }
            Some(key @ (KeyCode::A | KeyCode::C | KeyCode::V | KeyCode::X)) if shortcut => input.text.pending.push(TextEvent::Key(key, modifiers)),
            _ if !shortcut && !modifiers.super_key && let Some(text) = text => {
                let printable: String = text.chars().filter(|ch| !ch.is_control()).collect();
                if !printable.is_empty() { input.text.pending.push(TextEvent::Text(printable)); }
            }
            _ => {}
        }
        true
    }

    pub(crate) fn flush_game_text(&mut self, app: &mut App, window: Option<&Window>) {
        let time = self.game_input.text.ime_time.take();
        let pending = std::mem::take(&mut self.game_input.text.pending);
        if pending.is_empty() || self.game_text_focus(app).is_none() { return; }
        let time = time.unwrap_or_else(|| self.game_input.next_sequence());
        for event in pending {
            match event {
                TextEvent::Key(key, modifiers) => {
                    let paste = window.filter(|_| key == KeyCode::V && modifiers.ctrl && !app.world.resource::<CanvasRuntime>().input_is_composing()
                        && self.game_text_focus(app).and_then(|entity| app.world.get::<UiInputField>(entity)).is_some_and(|field| !field.read_only))
                        .and_then(clipboard::read);
                    let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_key(world, CanvasKeySample { key, modifiers, time }, paste.as_deref()));
                    if let (Some(window), Some(text)) = (window, result.clipboard) { clipboard::write(window, &text); }
                    if key == KeyCode::Escape && !result.consumed {
                        self.release_game_input();
                        self.flush_game_pointer(app);
                        break;
                    }
                }
                TextEvent::Text(text) => {
                    app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_text(world, &text, time));
                }
            }
        }
    }

    fn text_owner(&self, app: &App) -> Option<TextOwner> {
        if !self.game_input.text.window_focused { return None; }
        self.game_text_focus(app).map(TextOwner::Game)
            .or_else(|| (self.focused_input != FocusedInput::None).then_some(TextOwner::Editor(self.focused_input)))
    }

    pub(crate) fn game_window_focus(&mut self, app: &mut App, focused: bool) {
        self.game_input.text.window_focused = focused;
        if !focused {
            self.ime_preedit.clear();
            self.release_game_input();
            self.flush_game_pointer(app);
        }
    }

    pub(crate) fn route_native_ime(&mut self, app: &mut App, event: Ime) {
        let owner = self.text_owner(app);
        if event == Ime::Enabled { self.game_input.text.caret = None; }
        if owner != self.game_input.text.owner || !self.game_input.text.ime.accepts(owner, &event) { return; }
        match owner {
            Some(TextOwner::Game(_)) => {
                let sample = match &event {
                    Ime::Preedit(text, cursor) => CanvasImeEvent::Preedit(text, *cursor),
                    Ime::Commit(text) => CanvasImeEvent::Commit(text),
                    Ime::Disabled => CanvasImeEvent::Disabled,
                    Ime::Enabled => unreachable!(),
                };
                // Correlate keys and IME notifications from this window-event batch.
                let time = self.game_input.text.ime_time.unwrap_or_else(|| self.game_input.next_sequence());
                self.game_input.text.ime_time = Some(time);
                app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_ime(world, sample, time));
            }
            Some(TextOwner::Editor(_)) => match event {
                Ime::Preedit(text, _) => self.ime_preedit = text,
                Ime::Commit(text) => {
                    self.ime_preedit.clear();
                    crate::keyboard::push_text(self, &text);
                }
                Ime::Disabled => self.ime_preedit.clear(),
                Ime::Enabled => unreachable!(),
            },
            None => {}
        }
    }

    fn sync_text_owner(&mut self, app: &App) -> (Option<TextOwner>, Option<TextOwner>) {
        let owner = self.text_owner(app);
        let input = &mut self.game_input.text;
        let previous = std::mem::replace(&mut input.owner, owner);
        if previous != owner {
            input.ime = ImeSession::default();
            input.caret = None;
            self.ime_preedit.clear();
        }
        (previous, owner)
    }

    pub(crate) fn sync_game_text_window(&mut self, window: &Window, app: &App, cursor: [f32; 2], editor_anchor: Option<[f32; 4]>) {
        let (previous, owner) = self.sync_text_owner(app);
        let changed = previous != owner;
        if changed {
            if previous.is_some() { window.set_ime_allowed(false); }
            if owner.is_some() { window.set_ime_allowed(true); }
        }
        let physical = match owner {
            Some(TextOwner::Game(_)) => app.world.resource::<CanvasRuntime>().ime_cursor_area(&app.world).map(|rect| [rect.x, rect.y, rect.width, rect.height]),
            Some(TextOwner::Editor(_)) if editor_anchor.is_some() => editor_anchor,
            Some(TextOwner::Editor(_)) if changed => Some([cursor[0], cursor[1], 0.0, 0.0]),
            _ => return,
        };
        let caret = physical.map(|area| logical_candidate_area(area, window.scale_factor()));
        let input = &mut self.game_input.text;
        if caret != input.caret {
            input.caret = caret;
            if let Some(area) = caret { set_ime_cursor_area(window, area); }
        }
    }
}

#[cfg(test)]
mod tests;
