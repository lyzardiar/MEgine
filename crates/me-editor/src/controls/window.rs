use super::{App, EditorInputController, EditorState};

impl EditorInputController {
    pub(crate) fn cancel_one_way_drag(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if matches!(self.active_drag, Some(super::ActiveDrag::OneWay(_))) { self.active_drag = None; }
        crate::physics_2d::finish_one_way_drag(state, app, false)
    }

    pub(crate) fn handle_window_focus_lost(&mut self, state: &mut EditorState, app: &mut App) {
        self.cancel_one_way_drag(state, app);
        self.cancel_canvas_field_drag(state, app);
        if crate::physics_2d::has_one_way_draft(state) { crate::keyboard::finish_text_focus(state, app); }
        crate::inspector_particle_2d::window_unfocus(state, app);
        crate::particle_preview::input::window_blur(&mut state.particle_preview);
        state.tile_brush.cancel("Window lost focus");
        if crate::lighting_2d_input::finish(state, app, false) { self.active_drag = None; }
        self.tile_brush_pointer_left(state);
        self.cancel_sprite_asset_drag(state);
        self.space_held = false;
        state.canvas_nav.pick = None;
        state.canvas_nav.alt = false;
        state.canvas_nav.drop_slot = None;
        if state.canvas_nav.focus_color.is_some() {
            crate::color_picker::finish_input_color_drag(app, state, true);
            self.active_drag = None;
        }
        state.game_window_focus(app, false);
    }

    pub(crate) fn handle_window_cursor_left(&mut self, state: &mut EditorState, app: &mut App) {
        self.tile_brush_pointer_left(state);
        self.cancel_sprite_asset_drag(state);
        state.hovered.clear();
        state.canvas_nav.cursor = None;
        state.canvas_nav.drop_slot = None;
        state.hovered_gizmo_axis = None;
        state.game_pointer_left(app);
    }
}
