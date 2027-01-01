//! Pointer ownership for Scene 2D authoring handles.

use super::{ActiveDrag, App, EditorInputController, EditorState, FocusPanel, SceneRenderer, UiRect, tile_brush};
use me_render::GizmoMode;
use crate::{camera_follow_gizmos as camera, inspector_camera_follow_2d::{input as fields, polygon as bounds}, lighting_2d_input as lighting};
use crate::gizmo_drag::begin_gizmo_press;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

#[path = "sprite_shape_gizmo.rs"]
pub(crate) mod sprite_shape_gizmo;
use sprite_shape_gizmo as shape;

pub(crate) fn cancel_sprite_shape(state: &mut EditorState, app: &mut App) -> bool {
    crate::inspector_2d::inspector_sprite_shape_2d::actions::cancel_preview(state, app) || shape::finish(state, app, false)
}

pub(crate) fn cancel_authoring(state: &mut EditorState, app: &mut App, preserve_polygon_drag: bool) -> bool {
    state.camera_follow.drop_hover = false;
    let scene = camera::finish(state, app, false);
    let polygon = !preserve_polygon_drag && bounds::finish_drag(state, false);
    fields::finish_number(state, app, false) | cancel_sprite_shape(state, app) | scene | polygon
}

pub(crate) fn cancel_transaction_previews(state: &mut EditorState, app: &mut App) -> bool {
    crate::rig_3d::cancel_drag(state) | crate::physics_2d::joints_gizmo::finish(state, app, false) | crate::scene_ik2d_overlay::finish(state, app, false) | cancel_sprite_shape(state, app)
}

pub(crate) fn draw_scene_guides(tree: &mut UiTree, vp: UiNodeId, app: &mut App, state: &EditorState, size: [f32; 2], floating_tools: bool) {
    let [w, h] = size;
    if state.multi_selected() {
        crate::viewport_scene::gizmo_types::draw(tree, vp, app, state, size);
        crate::scene_ops::multi_selection::draw_markers(tree, vp, app, state, size);
        return;
    }
    let composite = crate::composite_scene::SceneOutline::collect(app, state);
    let sensor_outline = crate::physics_2d::draw(tree, vp, app, state, size, &composite.suppressed);
    composite.draw(tree, vp, app, state, size);
    crate::physics_2d::draw_buoyancy(tree, vp, app, state, size);
    crate::state::audio::overlay::draw(tree, vp, app, state, size);
    crate::rect_tool::draw(tree, vp, app, state, size);
    crate::physics_2d::joints_gizmo::draw(tree, vp, app, state, size);
    camera::draw(tree, vp, app, state, size);
    shape::draw(tree, vp, app, state, size);
    crate::nav_panel::overlay(tree, app, state, vp, w, h);
    crate::nav_actions::link::overlay::draw(tree, vp, app, state, size);
    if !state.is_playing && state.tile_brush.mode().is_none() { crate::lighting_2d_gizmos::draw(tree, vp, app, state, size); }
    crate::viewport_scene::gizmo_types::draw(tree, vp, app, state, size);
    crate::scene_skin2d_overlay::draw(tree, vp, app, state, size);
    crate::canvas_nav_gizmos::draw(tree, vp, app, state, UiRect { x: 0.0, y: 0.0, width: w, height: h }, floating_tools);
    crate::polygon_vertices::draw(tree, vp, app, state, size, sensor_outline || state.selected.is_some_and(|entity| composite.suppressed.contains(&entity)));
    crate::inspector_panel::line_renderer_2d::scene::draw(tree, vp, app, state, size);
    crate::scene_ik2d_overlay::draw(tree, vp, app, state, size);
    crate::scene_sprite_adaptive::draw(tree, vp, app, state, size);
}

pub(crate) fn draw_scene_drop_hint(tree: &mut UiTree, vp: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) {
    use crate::{kit, theme_ext::pk};
    if !state.sprite_drop_hint { return; }
    let outline = tree.spawn("scene_view::sprite_drop", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(w), height: Some(h), overlay: true,
        border_width: 2.0, border_color: pk::PINK, ..Default::default()
    });
    let message = kit::text(tree, "scene_view::sprite_message", "Drop to spawn Sprite", 12.0, pk::PINK, FontKind::SansSemibold, None);
    tree.set_style(message, UiStyle { absolute_pos: Some([12.0, h - 26.0]), overlay: true, ..tree.get(message).unwrap().style });
    tree.add_child(outline, message);
    tree.add_child(vp, outline);
}

impl EditorInputController {
    pub(super) fn motion_sprite_shape(&self, state: &mut EditorState, app: &mut App) -> bool {
        state.tools.sprite_shape.cursor.set(self.cursor_px);
        shape::motion(state, app, self.cursor_px, self.modifiers.shift_key(), self.modifiers.control_key(), self.modifiers.alt_key())
    }

    pub(super) fn button_sprite_shape(&mut self, tree: &UiTree, state: &mut EditorState, app: &mut App, button: MouseButton, event: ElementState) -> bool {
        if shape::pointer_dragging(state) {
            if button == MouseButton::Right && event.is_pressed() {
                self.active_drag = None;
                return shape::finish(state, app, false);
            }
            if button == MouseButton::Left && !event.is_pressed() {
                self.motion_sprite_shape(state, app);
                shape::finish(state, app, true);
                self.active_drag = None;
            }
            return true;
        }
        if !event.is_pressed() || button != MouseButton::Right || !self.modifiers.control_key() || self.modifiers.alt_key()
            || self.active_drag.is_some() || self.space_held || state.open_menu != crate::state::OpenMenu::None
            || state.active_modal != crate::state::ActiveModal::None || state.code.debugger.paused.is_some() { return false; }
        if crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]) != "scene_view" { return false; }
        crate::controls_ctx::find_named_rect(tree, "scene_view").is_some_and(|rect| shape::press(state, app, self.cursor_px, rect, true))
    }

    pub(crate) fn cancel_sprite_shape_key(&mut self, state: &mut EditorState, app: &mut App, key: KeyCode, ctrl: bool) -> bool {
        if !(key == KeyCode::Escape || ctrl && matches!(key, KeyCode::KeyZ | KeyCode::KeyY)) { return false; }
        if !cancel_sprite_shape(state, app) && !(key == KeyCode::Escape
            && matches!(state.focus_panel, FocusPanel::Scene | FocusPanel::Inspector)
            && state.open_menu == crate::state::OpenMenu::None
            && state.focused_input == crate::state::FocusedInput::None && shape::leave_editing(state)) { return false; }
        self.active_drag = None;
        self.editor_shortcut_keys.insert(key);
        true
    }

    pub(crate) fn delete_sprite_shape_point(&self, state: &mut EditorState, app: &mut App) -> bool {
        shape::delete_key(state, app)
    }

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

    pub(crate) fn cancel_scene_handles(&mut self, state: &mut EditorState, app: &mut App, preserve_polygon_drag: bool) -> bool {
        let authoring = cancel_authoring(state, app, preserve_polygon_drag);
        let lighting = lighting::finish(state, app, false);
        if authoring || lighting { self.active_drag = None; }
        authoring || lighting
    }

    pub(super) fn press_scene_view(&mut self, state: &mut EditorState, app: &mut App, rect: UiRect, joint_handle: Option<&str>, renderer: Option<&SceneRenderer>) {
        self.press_scene_view_inner(state, app, rect, joint_handle, renderer);
        if crate::physics_2d::relative_draft_active(state) || crate::physics_2d::buoyancy_draft_active(state) { crate::keyboard::finish_text_focus(state, app); }
    }

    fn press_scene_view_inner(&mut self, state: &mut EditorState, app: &mut App, rect: UiRect, joint_handle: Option<&str>, renderer: Option<&SceneRenderer>) {
        state.focus_panel = FocusPanel::Scene;
        let alt = self.modifiers.alt_key();
        let multi = state.multi_selected();
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let extend = !alt && !self.space_held && (ctrl || shift) && !state.is_playing;
        let pan = self.space_held || (!state.rect_tool && state.gizmo_mode == GizmoMode::View);
        if !multi {
            if !self.space_held && !alt && self.active_drag.is_none() && bounds::scene_press(state, app, self.cursor_px, rect) { return; }
            if !self.space_held && !alt && self.active_drag.is_none() && crate::polygon_vertices::press(state, app, self.cursor_px, rect) { return; }
            if !self.space_held && !alt && self.active_drag.is_none() && crate::controls::terrain_brush::press(state, app, self.cursor_px, rect) { return; }
            if !self.space_held && !alt && self.active_drag.is_none() && tile_brush::press(state, app, self.cursor_px, rect) {
                self.tile_brush_left_held = state.tile_brush.captured();
                return;
            }
            if state.tile_brush.mode().is_some() && !self.space_held { return; }
            if !self.space_held && !alt && self.active_drag.is_none()
                && crate::physics_2d::joints_gizmo::press(state, app, self.cursor_px, rect, joint_handle) { return; }
            if !extend && self.active_drag.is_none() && crate::sorting_group_gizmos::pick_before_tools(app, state, self.cursor_px, rect, [self.space_held, alt, self.modifiers.shift_key()]) { return; }
        }
        if alt && !state.scene_is_2d {
            self.active_drag = Some(ActiveDrag::SceneAltOrbit);
            return;
        }
        if !multi && !self.space_held && !alt && self.active_drag.is_none() && shape::press(state, app, self.cursor_px, rect, false) { return; }
        if !multi && !pan && self.active_drag.is_none() && camera::press(state, app, self.cursor_px, rect) { return; }
        if !multi && !self.space_held && !alt && crate::lighting_2d_gizmos::press(state, app, self.cursor_px, rect, self.modifiers.control_key()) { return; }
        if pan {
            state.tile_brush.pointer_left();
            self.active_drag = Some(ActiveDrag::Pan { rect });
        } else if !multi && alt && let Some(drag) = crate::canvas_clip_gizmos::begin(app, state, self.cursor_px, rect) {
            self.active_drag = Some(ActiveDrag::Mask(drag));
        } else if !multi && !extend && let Some(drag) = crate::rect_tool::begin(app, state, self.cursor_px, rect) {
            self.active_drag = Some(ActiveDrag::Rect(drag));
        } else if !state.rect_tool && let Some(press) = begin_gizmo_press(self.cursor_px, rect, state, app) {
            match press {
                Ok(drag) => self.active_drag = Some(ActiveDrag::Gizmo(drag)),
                Err(reason) => state.status_message = reason.into(),
            }
        } else {
            if !alt && let Some(entity) = crate::viewport_scene::gizmo_types::pick(app, state, self.cursor_px, rect)
                .or_else(|| crate::lighting_2d_gizmos::pick_marker(state, app, self.cursor_px, rect))
            {
                state.pick_entity(app, Some(entity), FocusPanel::Scene, extend && ctrl, extend && shift);
                return;
            }
            let mask = crate::scene_sprite_mask_overlay::pick(app, state, self.cursor_px, rect, renderer);
            if let Some(hit) = mask.as_ref().filter(|pick| pick.marker) {
                state.pick_mask_marker(app, hit, extend && ctrl, extend && shift);
                return;
            }
            if state.scene_is_2d && !extend && crate::sorting_group_gizmos::pick_click(app, state, self.cursor_px, rect, false) { return; }
            if (!state.scene_is_2d || extend) && let Some(entity) = crate::rect_tool::pick(app, state, self.cursor_px, rect) {
                state.pick_entity(app, Some(entity), FocusPanel::Scene, extend && ctrl, extend && shift);
                return;
            }
            let picked = crate::scene_camera::pick_scene_object(app, state, self.cursor_px, rect, renderer)
                .map(|hit| hit.entity)
                .or_else(|| mask.map(|pick| pick.entity));
            state.pick_entity(app, picked, FocusPanel::Scene, extend && ctrl, extend && shift);
        }
    }
}
