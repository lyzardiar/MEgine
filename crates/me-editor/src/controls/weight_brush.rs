//! Pointer ownership for Scene weight strokes and viewport tool synchronization.
use super::{App, EditorInputController, EditorState, ElementState, MouseButton, UiTree, tile_brush};
use crate::inspector_skin2d::brush;

impl EditorInputController {
    pub(crate) fn tile_brush_pointer_left(&mut self, state: &mut EditorState) {
        self.tile_brush_has_pointer = false;
        self.weight_brush_left_held = false;
        state.tile_brush.pointer_left();
        state.skin2d.brush.cancel();
    }

    pub(crate) fn sync_tile_brush_hover(&self, tree: &UiTree, state: &mut EditorState, app: &App) {
        if self.tile_brush_has_pointer { brush::motion(state, app, Some(tree), self.cursor_px, false); }
        if self.tile_brush_has_pointer && self.active_drag.is_none() && !self.space_held {
            tile_brush::sync_hover(state, app, tree, self.cursor_px);
        }
    }

    pub(super) fn move_weight_brush(&self, tree: Option<&UiTree>, state: &mut EditorState, app: &App) -> bool {
        let weight_captured = state.skin2d.brush.captured();
        if self.active_drag.is_none() && !self.space_held {
            brush::motion(state, app, tree, self.cursor_px, true);
        } else { state.skin2d.brush.cancel(); }
        weight_captured
    }

    pub(super) fn weight_brush_button(&mut self, button: MouseButton, btn_state: ElementState, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        if button == MouseButton::Left {
            if btn_state == ElementState::Released && (self.weight_brush_left_held || state.skin2d.brush.captured()) {
                self.weight_brush_left_held = false;
                brush::release(state, app, tree, self.cursor_px);
                return true;
            }
            if btn_state == ElementState::Pressed && self.active_drag.is_none() && !self.space_held
                && brush::press(state, app, tree, self.cursor_px) {
                self.weight_brush_left_held = true;
                return true;
            }
        } else if btn_state == ElementState::Pressed { state.skin2d.brush.cancel(); }
        false
    }
}
