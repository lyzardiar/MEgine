//! Pointer capture and Scene overlay routing for particle authoring and preview.

use super::EditorInputController;
use crate::{controls_ctx::region_at, inspector_particle_3d, particle_preview::input as preview_input, state::EditorState};
use me_app::App;
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};

impl EditorInputController {
    pub(super) fn move_particle_input(&self, tree: Option<&UiTree>, state: &mut EditorState) -> bool {
        let [x, y] = self.cursor_px;
        if inspector_particle_3d::pointer_move([x, y], state) || preview_input::captured_move(&mut state.particle_preview, x) { return true; }
        if state.particle_preview.is_3d() && self.active_drag.is_none()
            && tree.is_some_and(|tree| region_at(tree, x, y, &[preview_input::ROOT]).is_some()) {
            state.tile_brush.pointer_left();
            return true;
        }
        false
    }

    pub(super) fn particle_capture_button(&self, button: MouseButton, edge: ElementState, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        if inspector_particle_3d::captured_button(button, edge, tree, self.cursor_px, state, app) { return true; }
        let navigation = button != MouseButton::Left || self.modifiers.alt_key() || self.space_held;
        state.particle_preview.is_3d() && self.active_drag.is_none()
            && preview_input::pointer_with_navigation(state, app, tree, self.cursor_px, button, edge, navigation)
    }
}
