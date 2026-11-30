//! Game input is forwarded only while the visible Game image owns focus.

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_base::Vec2;
use me_ecs::bevy_ecs;
use me_platform::{InputState, KeyCode, MouseButton};
use me_ui::pointer::PointerAction;
use me_ui::{UiRect, UiTree};
use me_ui_bridge::{CanvasRuntime, CanvasViewport};

/// Input exposed to game systems during the simulation tick.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameInputState(pub InputState);

#[derive(Default)]
pub(crate) struct GameInput {
    pub captured: bool,
    pub platform: InputState,
    pub pointer: Vec<(PointerAction, Option<[f32; 2]>, [f32; 2])>,
}

impl EditorState {
    pub(crate) fn flush_game_input(&mut self, app: &mut App) {
        app.world.resource_mut::<GameInputState>().0 = self.game_input.platform.clone();
        self.game_input.platform.begin_frame();
        if self.game_input.pointer.is_empty() {
            return;
        }
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
            for (action, position, size) in self.game_input.pointer.drain(..) {
                if let PointerAction::Cancel = action {
                    canvas.cancel_pointer();
                } else {
                    let viewport = canvas_viewport(size, crate::viewport_dimensions(world, size));
                    canvas.layout_frame(world, viewport);
                    canvas.handle_pointer(world, position, action);
                }
            }
        });
    }

    pub(crate) fn release_game_input(&mut self) {
        self.game_input.captured = false;
        self.game_input.platform = InputState::default();
        self.game_cursor_left();
    }

    pub(crate) fn game_cursor_left(&mut self) {
        if self.game_input.pointer.last().is_none_or(|event| event.0 != PointerAction::Cancel) {
            self.game_input.pointer.push((PointerAction::Cancel, None, [0.0; 2]));
        }
    }

    pub(crate) fn game_pointer(&mut self, tree: &UiTree, cursor: [f32; 2], action: PointerAction) -> bool {
        if !self.is_playing || self.is_paused {
            return false;
        }
        let inside = hover_name(tree, cursor[0], cursor[1]) == "game_view";
        if matches!(action, PointerAction::Press(_)) && !inside && self.game_input.captured {
            self.release_game_input();
            return false;
        }
        if inside && action == PointerAction::Press(MouseButton::Left) {
            self.game_input.captured = true;
            self.focus_panel = FocusPanel::Game;
        }
        if !self.game_input.captured {
            return false;
        }
        let Some(slot) = find_named_rect(tree, "game_view") else {
            self.release_game_input();
            return false;
        };
        let position = inside.then(|| local_position(cursor, slot));
        if let Some(position) = position {
            let cursor = Vec2::from_array(position);
            self.game_input.platform.cursor_delta += cursor - self.game_input.platform.cursor_position;
            self.game_input.platform.cursor_position = cursor;
        }
        match action {
            PointerAction::Press(button) => self.game_input.platform.set_mouse_button(button, true),
            PointerAction::Release(button) => self.game_input.platform.set_mouse_button(button, false),
            _ => {}
        }
        if matches!(action, PointerAction::Move | PointerAction::Press(MouseButton::Left) | PointerAction::Release(MouseButton::Left)) {
            let sample = (action, position, [slot.width, slot.height]);
            if action == PointerAction::Move && let Some(last) = self.game_input.pointer.last_mut() && last.0 == PointerAction::Move {
                *last = sample;
            } else {
                self.game_input.pointer.push(sample);
            }
        }
        true
    }
}

pub(crate) fn canvas_viewport(size: [f32; 2], target_size: [u32; 2]) -> CanvasViewport {
    CanvasViewport { window_slot: UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] }, target_size, dpi_scale: 1.0 }
}

pub(crate) fn viewport_dimensions(world: &me_ecs::World, size: [f32; 2]) -> [u32; 2] {
    let render_scale = world.get_resource::<me_render::RenderPipelineAsset>().map_or(1.25, |p| p.render_scale.clamp(0.5, 2.0));
    size.map(|value| ((value.round().max(64.0) * render_scale).round() as u32).clamp(64, 4096))
}

fn local_position(cursor: [f32; 2], slot: UiRect) -> [f32; 2] {
    [cursor[0] - slot.x, cursor[1] - slot.y]
}

pub(crate) fn mouse_button(button: winit::event::MouseButton) -> Option<MouseButton> {
    use winit::event::MouseButton as W;
    Some(match button {
        W::Left => MouseButton::Left,
        W::Right => MouseButton::Right,
        W::Middle => MouseButton::Middle,
        W::Back => MouseButton::Back,
        W::Forward => MouseButton::Forward,
        W::Other(_) => return None,
    })
}

pub(crate) fn key_code(key: winit::keyboard::KeyCode) -> KeyCode {
    use winit::keyboard::KeyCode as W;
    match key {
        W::KeyB => KeyCode::B, W::KeyC => KeyCode::C, W::KeyF => KeyCode::F,
        W::KeyG => KeyCode::G, W::KeyH => KeyCode::H, W::KeyI => KeyCode::I,
        W::KeyJ => KeyCode::J, W::KeyK => KeyCode::K, W::KeyL => KeyCode::L,
        W::KeyM => KeyCode::M, W::KeyN => KeyCode::N, W::KeyO => KeyCode::O,
        W::KeyP => KeyCode::P, W::KeyR => KeyCode::R, W::KeyT => KeyCode::T,
        W::KeyU => KeyCode::U, W::KeyV => KeyCode::V, W::KeyX => KeyCode::X,
        W::Digit0 => KeyCode::Digit0, W::Digit1 => KeyCode::Digit1, W::Digit2 => KeyCode::Digit2,
        W::Digit3 => KeyCode::Digit3, W::Digit4 => KeyCode::Digit4, W::Digit5 => KeyCode::Digit5,
        W::Digit6 => KeyCode::Digit6, W::Digit7 => KeyCode::Digit7, W::Digit8 => KeyCode::Digit8,
        W::Digit9 => KeyCode::Digit9, W::F3 => KeyCode::F3, W::F4 => KeyCode::F4,
        W::F6 => KeyCode::F6, W::F7 => KeyCode::F7, W::F8 => KeyCode::F8,
        W::F9 => KeyCode::F9, W::F10 => KeyCode::F10, W::F11 => KeyCode::F11, W::F12 => KeyCode::F12,
        _ => KeyCode::from_winit(key),
    }
}
