use super::{App, EditorInputController, EditorState};

impl EditorInputController {
    pub(crate) fn cancel_joint_drag_for_history(&mut self, code: winit::keyboard::KeyCode, state: &mut EditorState, app: &mut App) -> bool {
        use winit::keyboard::KeyCode;
        if !matches!(code, KeyCode::KeyZ | KeyCode::KeyY) || !(crate::inspector_components::physics_3d::joint_tool::finish(state, app, false) || crate::physics_2d::joints_gizmo::finish(state, app, false)) { return false; }
        self.editor_shortcut_keys.insert(code);
        true
    }

    pub(crate) fn cancel_bone_drag(&mut self, state: &mut EditorState) -> bool {
        use crate::controls::ActiveDrag;
        if !matches!(self.active_drag, Some(ActiveDrag::BoneRotate(_))) { return false; }
        if let Some(ActiveDrag::BoneRotate(drag)) = self.active_drag.take() { drag.finish(state, false); }
        true
    }

    pub(crate) fn cancel_canvas_field_drag(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        use crate::controls::ActiveDrag;
        if !matches!(self.active_drag, Some(ActiveDrag::CanvasField(_))) { return false; }
        if let Some(ActiveDrag::CanvasField(drag)) = self.active_drag.take() { drag.finish(self.cursor_px[0], false, state, app, false); }
        true
    }

    pub(crate) fn handle_window_focus_lost(&mut self, state: &mut EditorState, app: &mut App) {
        crate::inspector_components::physics_3d::joint_tool::finish(state, app, false);
        if crate::skinning_3d::finish_slider(state, app, None, false) { self.active_drag = None; }
        crate::physics_2d::joints_gizmo::finish(state, app, false);
        self.cancel_bone_drag(state);
        self.cancel_canvas_field_drag(state, app);
        crate::inspector_image_fill_actions::cancel_drag(state, app);
        crate::inspector_image_fill_actions::finish_draft(state, app, false);
        state.sprite_normal_preview.drag = None;
        crate::inspector_particle_2d::window_unfocus(state, app);
        crate::particle_preview::input::window_blur(&mut state.particle_preview);
        state.tile_brush.cancel("Window lost focus");
        self.cancel_scene_handles(state, app);
        if crate::inspector_camera_follow_2d::picker::is_open(state) || crate::sprite_importer::normal_map::picker_open(state) { state.close_menus(); }
        self.tile_brush_pointer_left(state);
        self.cancel_sprite_asset_drag(state);
        self.cancel_sprite_preview_drag(state);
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
