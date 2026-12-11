//! Pointer ownership for Scene 2D camera and lighting handles.

use super::{ActiveDrag, App, EditorInputController, EditorState, Entity, FocusPanel, GizmoMode, SceneRenderer, UiRect, scene_ray, tile_brush};
use crate::{camera_follow_gizmos as camera, inspector_camera_follow_2d::{input as fields, polygon as bounds}, lighting_2d_input as lighting};
use crate::gizmo_drag::try_begin_gizmo_drag;
use me_render::pick_entity_ray_filtered;
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};

pub(crate) fn cancel_camera(state: &mut EditorState, app: &mut App) -> bool {
    state.camera_follow.drop_hover = false;
    let scene = camera::finish(state, app, false);
    let polygon = bounds::finish_drag(state, false);
    fields::finish_number(state, app, false) || scene || polygon
}

impl EditorInputController {
    pub(super) fn motion_polygon_vertices(&self, tree: Option<&UiTree>, state: &mut EditorState, app: &App) -> bool {
        let hover = self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key();
        crate::polygon_vertices::pointer_motion(state, app, self.cursor_px, tree, hover)
    }

    pub(super) fn motion_scene_handles(&self, state: &mut EditorState, app: &mut App) -> bool {
        state.camera_follow_gizmo.cursor = self.cursor_px;
        bounds::motion(state, self.cursor_px) || camera::motion(state, self.cursor_px, self.modifiers.shift_key(), self.modifiers.alt_key())
            || fields::move_number(state, self.cursor_px[0], self.modifiers.shift_key()) || lighting::motion(state, app, self.cursor_px)
    }

    pub(super) fn button_scene_handles(&mut self, state: &mut EditorState, app: &mut App, button: MouseButton, event: ElementState) -> bool {
        let captured = camera::dragging(state) || bounds::dragging(state) || fields::dragging_number(state);
        let left_up = button == MouseButton::Left && event == ElementState::Released;
        if captured && left_up {
            bounds::motion(state, self.cursor_px);
            bounds::finish_drag(state, true);
            camera::motion(state, self.cursor_px, self.modifiers.shift_key(), self.modifiers.alt_key());
            fields::move_number(state, self.cursor_px[0], self.modifiers.shift_key());
            camera::finish(state, app, true);
            fields::finish_number(state, app, true);
        }
        let handled = captured || lighting::button(state, app, button, event);
        if handled && left_up { self.active_drag = None; }
        handled
    }

    pub(crate) fn cancel_scene_handles(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        let camera = cancel_camera(state, app);
        let lighting = lighting::finish(state, app, false);
        if camera || lighting { self.active_drag = None; }
        camera || lighting
    }

    pub(super) fn press_scene_view(&mut self, state: &mut EditorState, app: &mut App, rect: UiRect, joint_handle: Option<&str>, renderer: Option<&SceneRenderer>) {
        self.press_scene_view_inner(state, app, rect, joint_handle, renderer);
        if crate::physics_2d::relative_draft_active(state) || crate::physics_2d::buoyancy_draft_active(state) { crate::keyboard::finish_text_focus(state, app); }
    }

    fn press_scene_view_inner(&mut self, state: &mut EditorState, app: &mut App, rect: UiRect, joint_handle: Option<&str>, renderer: Option<&SceneRenderer>) {
        state.focus_panel = FocusPanel::Scene;
        let alt = self.modifiers.alt_key();
        if !self.space_held && !alt && self.active_drag.is_none() && bounds::scene_press(state, app, self.cursor_px, rect) { return; }
        if !self.space_held && !alt && self.active_drag.is_none() && crate::polygon_vertices::press(state, app, self.cursor_px, rect) { return; }
        if !self.space_held && !alt && self.active_drag.is_none() && tile_brush::press(state, app, self.cursor_px, rect) {
            self.tile_brush_left_held = state.tile_brush.captured();
            return;
        }
        if state.tile_brush.mode().is_some() && !self.space_held { return; }
        if !self.space_held && !alt && self.active_drag.is_none()
            && crate::physics_2d::joints_gizmo::press(state, app, self.cursor_px, rect, joint_handle) { return; }
        let pan = self.space_held || (!state.rect_tool && state.gizmo_mode == GizmoMode::View);
        if alt && !state.scene_is_2d {
            self.active_drag = Some(ActiveDrag::SceneAltOrbit);
            return;
        }
        if !pan && self.active_drag.is_none() && camera::press(state, app, self.cursor_px, rect) { return; }
        if !self.space_held && !alt && crate::lighting_2d_gizmos::press(state, app, self.cursor_px, rect, self.modifiers.control_key()) { return; }
        if pan {
            state.tile_brush.pointer_left();
            self.active_drag = Some(ActiveDrag::Pan);
        } else if alt && let Some(drag) = crate::canvas_clip_gizmos::begin(app, state, self.cursor_px, rect) {
            self.active_drag = Some(ActiveDrag::Mask(drag));
        } else if let Some(drag) = crate::rect_tool::begin(app, state, self.cursor_px, rect) {
            self.active_drag = Some(ActiveDrag::Rect(drag));
        } else if !state.rect_tool && let Some(g) = try_begin_gizmo_drag(self.cursor_px, rect, state, app) {
            self.active_drag = Some(ActiveDrag::Gizmo(g));
        } else {
            let mask = crate::scene_sprite_mask_overlay::pick(app, state, self.cursor_px, rect, renderer);
            let picked = mask.as_ref().filter(|pick| pick.marker).map(|pick| pick.entity)
                .or_else(|| crate::rect_tool::pick(app, state, self.cursor_px, rect));
            if let Some(entity) = picked {
                crate::state::audio::actions::select(state, app, Some(entity), FocusPanel::Scene);
                return;
            }
            let ray = scene_ray(state, self.cursor_px, rect);
            let hidden = &state.hidden_entities;
            let locked = &state.locked_entities;
            let allow = |e: Entity| {
                let b = e.to_bits();
                !hidden.contains(&b) && !locked.contains(&b)
            };
            let picked = match renderer {
                Some(r) => r.pick_entity_ray_exact(&mut app.world, ray, allow),
                None => pick_entity_ray_filtered(&mut app.world, ray, allow),
            }
            .map(|h| h.entity)
            .filter(|&e| EditorState::is_entity_active(app, e)).or_else(|| mask.map(|pick| pick.entity));
            crate::state::audio::actions::select(state, app, picked, FocusPanel::Scene);
        }
    }
}
