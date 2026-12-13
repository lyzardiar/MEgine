//! Interactive input controller for the Unity-aligned native editor:
//! - True recursive Dock tab drag-and-drop (5-zone split/merge + float detach), dynamic splitters, floating window move/resize
//! - Zero-blind-spot right-click routing across Project, Hierarchy, Scene (click vs orbit drag), Inspector components, Dock tabs, Console
//! - Cascading submenu hover-open + top menu bar hover-switch
//! - Interactive 3D Preview orbit/zoom + Transform/UV drag scrub + Gizmo ray picking.

#[path = "tile_brush.rs"]
pub(crate) mod tile_brush;
mod drag;
mod animator_graph;
mod sprite_asset;
mod sprite_preview;
mod wheel;
mod window;
mod weight_brush;
mod camera_fly;
mod particle_input;
#[path = "scene_2d_gizmo_input.rs"]
pub(crate) mod scene_2d_gizmo_input;

use crate::control_actions::{
    apply_slider_value, handle_unity_command, parse_dock_tab_id, route_dynamic_click,
};
pub use crate::controls_ctx::hover_name;
use crate::controls_ctx::{
    apply_anim_node_drag, apply_timeline_key_drag,
    compute_dock_drop, dispatch_right_click, find_named_rect,
    sync_focus_panel_from_tab, update_menu_hover,
};
use crate::gizmo_drag::{scene_ray, update_gizmo_hover};
use crate::inspector_actions::material;
use crate::state::{
    DockDragPreview, EditorState, FocusPanel, FocusedInput, OpenMenu,
};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{GizmoMode, SceneRenderer};
use me_ui::pointer::PointerAction;
use me_ui::{SplitAxis, UiRect, UiTree};
use std::collections::HashSet;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) use drag::ActiveDrag;

pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub(crate) fly_keys: HashSet<KeyCode>,
    pub fly_speed: f32,
    pub space_held: bool,
    pub(crate) editor_shortcut_keys: HashSet<KeyCode>,
    pub(crate) active_drag: Option<ActiveDrag>,
    ignored_project_split_buttons: HashSet<MouseButton>,
    pub(crate) editor_touch: bool,
    game_transport_left_held: bool,
    tile_brush_left_held: bool,
    weight_brush_left_held: bool,
    tile_brush_has_pointer: bool,
}

impl Default for EditorInputController {
    fn default() -> Self {
        Self {
            modifiers: ModifiersState::default(),
            cursor_px: [0.0, 0.0],
            fly_keys: HashSet::new(),
            fly_speed: 8.0,
            space_held: false,
            editor_shortcut_keys: HashSet::new(),
            active_drag: None,
            ignored_project_split_buttons: HashSet::new(),
            editor_touch: false,
            game_transport_left_held: false,
            tile_brush_left_held: false,
            weight_brush_left_held: false,
            tile_brush_has_pointer: false,
        }
    }
}

// Compare physical pointer positions, never the distance of a single event.
// Recheck on release too: other overlays can consume motion before the fly handler.
fn scene_rmb_dragged(start: [f32; 2], at: [f32; 2]) -> bool {
    (at[0] - start[0]).hypot(at[1] - start[1]) >= 3.0
}

impl EditorInputController {
    pub(crate) fn cancel_stale_canvas_picker(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        let cancelled = crate::color_picker::cancel_stale_canvas_picker(app, state);
        if cancelled && matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if id.starts_with("Slider_Color")) {
            self.active_drag = None;
        }
        cancelled
    }

    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        let [dx, dy] = [x - self.cursor_px[0], y - self.cursor_px[1]];
        self.cursor_px = [x, y];
        self.cancel_stale_canvas_picker(state, app);
        if crate::modal_windows::blocks_workspace(state) {
            state.asset_preview.release();
            crate::project_panel::marquee::cancel(state);
            state.hovered = tree.map(|tree| crate::controls_ctx::hover_name(tree, x, y)).unwrap_or_default();
            return;
        }
        if crate::project_panel::marquee::motion(tree, state, self.cursor_px) { return; }
        // Do not route a captured Scene drag to the Game viewport under the pointer.
        if let Some(ActiveDrag::Rect(drag @ crate::rect_tool::RectDrag::Sprite { .. })) = &self.active_drag {
            self.move_rect_drag(drag.clone(), [x, y], tree, state, app);
            return;
        }
        if self.move_gizmo_to_cursor(state, app) { return; }
        if let Some(ActiveDrag::ScrubTransform(drag)) = self.active_drag.as_mut() {
            if state.script_debug.paused.is_some() || !drag.motion(x, state, app) {
                self.finish_transform_scrub(state, app, false);
            }
            return;
        }
        if crate::inspector_components::static_preview::motion(state, tree, self.cursor_px) { return; }
        if state.project_split.motion(x) { return; }
        if crate::color_picker::wheel::motion(state, app, self.cursor_px) { return; }
        if crate::external_project_ui::motion(tree, self.cursor_px, state) { return; }
        if self.authoring_motion(tree, state, app) { return; }
        if crate::state::audio::overlay::gizmos::motion(state, app, tree, self.cursor_px, self.modifiers.shift_key()) { return; }
        if self.move_particle_input(tree, state) { return; }
        if self.move_weight_brush(tree, state, app) { return; }
        if state.script_debug.paused.is_some() || self.motion_polygon_vertices(tree, state, app) { return; }
        if crate::inspector_panel::line_renderer_2d::scene::motion(state, app, tree, self.cursor_px,
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key(), self.modifiers.shift_key()) { return; }
        if crate::nav_actions::scrub_motion(state, x, self.modifiers.shift_key()) || crate::inspector_panel::trail::motion(state, x) || crate::inspector_image_fill::gradient::motion(state, x) { return; }
        if crate::inspector_virtual_camera_2d::motion(state, x) || crate::inspector_camera_stack_2d::motion(state, self.cursor_px) || crate::inspector_graphic_effects::pointer_move(state, app, x) { return; }
        if crate::inspector_components::physics_3d::joint_tool::motion(state, app, self.cursor_px, self.modifiers.control_key(), self.modifiers.shift_key()) || crate::physics_2d::joints_gizmo::motion(state, app, self.cursor_px, self.modifiers.shift_key()) { return; }
        if crate::inspector_panel::tile_inspector_actions::input::motion(state, tree, self.cursor_px) { return; }
        if crate::state::audio::input::update_drag(state, app, x) { return; }
        if state.canvas_nav.pick.is_some() { state.canvas_nav.cursor = tree.and_then(|tree| crate::canvas_nav_gizmos::scene_point(tree, [x, y])); }
        if self.move_sprite_preview(state) { return; }
        if crate::inspector_panel::script_actions::move_scrub(state, app, x) { return; }
        if crate::inspector_particle_2d::pointer_move([x, y], state) { return; }
        if state.sprite_normal_preview.point(self.cursor_px) || crate::inspector_2d::inspector_sprite_shape_2d::fields::Slider::motion(state, app, self.cursor_px[0]) || self.motion_scene_handles(state, app) { return; }
        self.tile_brush_has_pointer = true;
        if self.active_drag.is_some() || self.space_held {
            state.tile_brush.pointer_left();
        } else if state.tile_brush.mode().is_some() {
            let captured = state.tile_brush.captured();
            tile_brush::update_hover(state, app, tree, self.cursor_px);
            if captured { return; }
        }
        if let Some(t) = tree {
            update_menu_hover(t, x, y, state);
            if !self.editor_touch && !self.canvas_range_drag(state) && state.skin_ui.draft.is_none() && state.game_pointer(t, self.cursor_px, PointerAction::Move) {
                return;
            }
        }

        let Some(drag) = self.active_drag.clone() else {
            if let Some(t) = tree {
                if state.tile_brush.mode().is_none() { update_gizmo_hover(t, [x, y], state, app); }
            }
            return;
        };

        match drag {
            ActiveDrag::SceneRmbFly { start_pos, rect, mut moved, previous_focus } => {
                if !moved && scene_rmb_dragged(start_pos, self.cursor_px) {
                    moved = true;
                    self.active_drag = Some(ActiveDrag::SceneRmbFly { start_pos, rect, moved, previous_focus });
                }
                if moved && state.scene_is_2d {
                    state.pan_scene([dx, dy], rect.height);
                } else if moved && (dx != 0.0 || dy != 0.0) {
                    // Unity RMB Flythrough: rotate IN-PLACE around camera eye, keeping eye fixed!
                    let (eye, _) = state.scene_camera_pose();
                    state.rotate_scene_camera(dx, dy, 0.0045);
                    let new_fwd = state.scene_camera_rotation() * Vec3::NEG_Z;
                    state.cam_target = eye + new_fwd * state.cam_distance.max(0.5);
                }
            }
            ActiveDrag::SceneAltOrbit => {
                if !state.scene_is_2d {
                    // Unity Alt + LMB: orbit around pivot (`cam_target`)
                    state.rotate_scene_camera(dx, dy, 0.0055);
                }
            }
            ActiveDrag::SceneAltZoom => {
                // Unity Alt + RMB: smooth exponential dolly zoom
                state.zoom_scene(-(dx + dy) * 0.006);
            }
            ActiveDrag::Pan { rect } => state.pan_scene([dx, dy], rect.height),
            ActiveDrag::PreviewOrbit => {
                state.preview_yaw += dx * 0.012;
                state.preview_pitch = (state.preview_pitch + dy * 0.012).clamp(-1.35, 1.35);
            }
            ActiveDrag::Gizmo(_) | ActiveDrag::ScrubTransform(_) => return, // Already handled above.
            ActiveDrag::Mask(drag) => crate::canvas_clip_gizmos::update(&drag, [x, y], app),
            ActiveDrag::OneWay(drag) => drag.update(x, state, app),
            ActiveDrag::CanvasField(drag) => drag.update_from_pointer(x, self.modifiers.shift_key(), state, app),
            ActiveDrag::Rect(drag) => self.move_rect_drag(drag, [x, y], tree, state, app),
            ActiveDrag::AudioAsset { path, start, .. } => {
                if (x - start[0]).hypot(y - start[1]) >= 5.0 && let Some(tree) = tree {
                    crate::state::audio::input::hover_drop(tree, [x, y], state, app, &path);
                } else { state.audio.drop_feedback = None; }
            }
            ActiveDrag::SpriteAsset { start, moved, path, key, folder, .. } => {
                let crossed = moved || (x - start[0]).hypot(y - start[1]) >= 5.0;
                crate::physics_2d::material::drag_hover(state, app, tree, self.cursor_px, crossed.then_some(path.as_path()));
                if let Some(ActiveDrag::SpriteAsset { moved, .. }) = &mut self.active_drag { *moved = crossed; }
                crate::inspector_panel::tile_inspector_actions::input::drag_hover(state, tree, self.cursor_px, (crossed && !folder).then_some(path.as_path())); crate::render_texture_actions::drag_hover(state, tree, self.cursor_px, crossed.then_some(path.as_path())); crate::inspector_2d::inspector_sprite_shape_2d::sprites::refresh_drop(state, tree, self.cursor_px, crossed.then_some(path.as_path()), key);
                if let Some(tree) = tree.filter(|_| crossed && !folder) { crate::inspector_particle_2d::flipbook_actions::drag_hover(state, app, &hover_name(tree, x, y), &path, key); } else { crate::inspector_particle_2d::flipbook_actions::cancel_drag(state); }
            }
            ActiveDrag::SpriteSlice(_) | ActiveDrag::SpritePreviewPan(_) => {}
            ActiveDrag::BoneRotate(mut drag) => {
                drag.motion(state, app, [x, y], self.modifiers.shift_key());
                self.active_drag = Some(ActiveDrag::BoneRotate(drag));
            }
            ActiveDrag::Timeline2d(drag) => crate::timeline_2d_actions::move_pointer(drag, x, state),
            ActiveDrag::HierReparent { entity, stable_id, start, mut active, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click } => {
                if !active && (y - start[1]).hypot(x - start[0]) >= 5.0 {
                    active = true;
                    state.hier_drag_entity = Some(entity);
                    self.active_drag = Some(ActiveDrag::HierReparent { entity, stable_id, start, active, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click });
                }
                if active
                    && let Some(t) = tree
                {
                    let over = hover_name(t, x, y);
                    crate::inspector_ik2d::hover_target(state, app, Some(&over), entity); state.camera_follow.drop_hover = over == crate::inspector_camera_follow_2d::PICK;
                    crate::hierarchy_reparent::track(t, state, app, entity, [x, y]);
                }
            }
            ActiveDrag::DockTab { src_path, src_idx, label, start_pos, mut active } => {
                if !active && (x - start_pos[0]).hypot(y - start_pos[1]) > 6.5 {
                    active = true;
                    self.active_drag = Some(ActiveDrag::DockTab {
                        src_path: src_path.clone(),
                        src_idx,
                        label: label.clone(),
                        start_pos,
                        active,
                    });
                }
                if active {
                    let (target, float_drop) = compute_dock_drop(state, x, y);
                    state.dock_drag = Some(DockDragPreview {
                        src_path,
                        src_idx,
                        label,
                        cursor: [x, y],
                        target,
                        float_drop,
                    });
                }
            }
            ActiveDrag::DockSplitter { path, axis, parent_rect } => {
                let r = match axis {
                    SplitAxis::Horizontal => (x - parent_rect.x) / parent_rect.width.max(1.0),
                    SplitAxis::Vertical => (y - parent_rect.y) / parent_rect.height.max(1.0),
                };
                state.dock.set_split_ratio(&path, r);
            }
            ActiveDrag::FloatMove { wid, offset } => {
                if let Some(fl) = state.dock.floating.iter_mut().find(|f| f.window_id == wid) {
                    fl.position = [x - offset[0], y - offset[1]];
                }
            }
            ActiveDrag::FloatResize { wid, start_pos, start_size } => {
                if let Some(fl) = state.dock.floating.iter_mut().find(|f| f.window_id == wid) {
                    fl.size = [
                        (start_size[0] + (x - start_pos[0])).clamp(260.0, 1400.0),
                        (start_size[1] + (y - start_pos[1])).clamp(180.0, 900.0),
                    ];
                }
            }
            ActiveDrag::LeftSplitV { start_y, start_val } => {
                state.left_split_ratio = (start_val + (y - start_y) / 700.0).clamp(0.2, 0.8);
            }
            ActiveDrag::ScrubUv { kind, start_x } => material::scrub_uv(state, app, &kind, x - start_x),
            ActiveDrag::LocalizationParam(drag) => drag.update(app, x),
            ActiveDrag::Slider { id, rect } => {
                if material::owns_slider(state, &id) && !material::dragging(state) {
                    self.active_drag = None;
                    return;
                }
                let timeline = matches!(id.as_str(), "Slider_TlDur" | "Slider_TlClipDur");
                let animator = id.starts_with("Slider_Anim") && id != crate::animator_override_layers::SLIDER;
                let draft = crate::legacy_animation::is_dragging(state) || animator && state.animator2d.drag_before.is_some();
                if !state.is_playing && (timeline || animator) && !draft {
                    self.active_drag = None;
                    return;
                }
                apply_slider_value(&id, crate::audio_mixer_input::slider_fraction(&id, rect, [x, y]), state, app);
            }
            ActiveDrag::FrameDebugPan { rect } => Self::pan_frame_debugger(rect, [dx, dy], state),
            ActiveDrag::FrameDebugPick { rect, start, dragged, can_confirm } => {
                let distance = (x - start[0]).hypot(y - start[1]);
                let now_dragged = dragged || distance >= crate::tool_state::frame_debugger_pixel_history::PICK_DRAG_DISTANCE;
                if now_dragged && state.tools.frame_dbg.zoom_pixel && state.tools.frame_dbg.pixel_history.picking {
                    let delta = if dragged { [dx, dy] } else { [x - start[0], y - start[1]] };
                    Self::pan_frame_debugger(rect, delta, state);
                }
                self.active_drag = Some(ActiveDrag::FrameDebugPick { rect, start, dragged: now_dragged, can_confirm });
            }
            ActiveDrag::FrameDebugSplit { left, start_x, start_width } => {
                let fd = &mut state.tools.frame_dbg;
                if left { fd.left_width = Some((start_width + x - start_x).clamp(260.0, 380.0)); }
                else { fd.right_width = Some((start_width + start_x - x).clamp(280.0, 400.0)); }
            }
            ActiveDrag::TimelineKey { track, idx, lane_x, lane_w } => {
                let new_idx = apply_timeline_key_drag(track, idx, x, lane_x, lane_w, state, app);
                self.active_drag = Some(ActiveDrag::TimelineKey { track, idx: new_idx, lane_x, lane_w });
            }
            ActiveDrag::AnimNode { state_idx, start_cursor, start_pos } => {
                if state.animator2d.drag_before.is_none() && !crate::legacy_animation::is_dragging(state) {
                    self.active_drag = None;
                    return;
                }
                apply_anim_node_drag(state_idx, [x, y], start_cursor, start_pos, state, app);
            }
            ActiveDrag::AnimGraphLayout { node, group, start_cursor, start_pos } => animator_graph::move_layout(node, group, start_cursor, start_pos, [x, y], state, app),
            ActiveDrag::AnimGraphLink { .. } => {}
            ActiveDrag::AnimRmb { start_pos, mut panning } => {
                if !panning && (x - start_pos[0]).hypot(y - start_pos[1]) >= 3.5 {
                    panning = true;
                    self.active_drag = Some(ActiveDrag::AnimRmb { start_pos, panning });
                }
                if panning {
                    state.tools.anim_pan[0] += dx;
                    state.tools.anim_pan[1] += dy;
                }
            }
        }
    }
    pub(crate) fn cancel_project_split(&mut self, state: &mut EditorState) {
        if state.project_split.dragging() {
            self.ignored_project_split_buttons.insert(MouseButton::Left);
            state.last_click = None;
            state.project_split.cancel();
        }
    }

    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
    ) {
        // Pair a suppressed press with its release even if the divider drag has ended.
        let ignored = self.ignored_project_split_buttons.remove(&button);
        if ignored && !btn_state.is_pressed() { return; }
        if self.cancel_stale_canvas_picker(state, app)
            && find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(self.cursor_px[0], self.cursor_px[1]))
        {
            return;
        }
        if btn_state.is_pressed() && state.snap_draft.is_some() {
            let hit = crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
            if crate::state::snap_step::press(state, &hit, button == MouseButton::Left) { return; }
        }
        if crate::modal_windows::blocks_workspace(state) {
            state.asset_preview.release();
            crate::project_panel::marquee::cancel(state);
            if material::dragging(state) {
                material::cancel(state, app);
                self.active_drag = None;
            }
            self.finish_gizmo_drag(state, app, false);
            self.finish_transform_scrub(state, app, false);
            self.cancel_rect_drag(app);
            self.cancel_sprite_asset_drag(state);
            self.cancel_camera_fly();
            self.space_held = false;
            if button == MouseButton::Left && btn_state.is_pressed() {
                let hit = crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
                if hit == "SceneSaveAsName" && state.active_modal == crate::state::ActiveModal::SceneSaveAs {
                    crate::scene_document::save_as::place_cursor(state, tree, self.cursor_px[0]);
                } else {
                    crate::modal_windows::confirm_command(&hit, state, app, renderer);
                }
            }
            return;
        }
        if crate::project_panel::marquee::pointer(tree, state, self.cursor_px, button, btn_state) { return; }
        let no_popup = state.open_menu == OpenMenu::None && state.submenu_id.is_none();
        if material::dragging(state) {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                if let Some(ActiveDrag::ScrubUv { kind, start_x }) = self.active_drag.take() {
                    material::release_uv(state, app, &kind, self.cursor_px[0] - start_x);
                } else {
                    crate::prefab_input::finish(app, state, true);
                }
            } else if button == MouseButton::Right && btn_state.is_pressed() {
                material::cancel(state, app);
                self.active_drag = None;
            }
            return;
        }
        if matches!(self.active_drag, Some(ActiveDrag::Rect(crate::rect_tool::RectDrag::Sprite { .. }))) {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                let viewport = find_named_rect(tree, "scene_view");
                if let Some(ActiveDrag::Rect(drag)) = self.active_drag.take() {
                    if viewport.is_some() { crate::rect_tool::finish(drag, state, app, viewport); }
                    else { crate::rect_tool::cancel(&drag, app); }
                }
            } else if button == MouseButton::Right && btn_state.is_pressed() {
                self.cancel_rect_drag(app);
            }
            return;
        }
        if matches!(self.active_drag, Some(ActiveDrag::Gizmo(_))) {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                if self.updates_gizmo_at_release() { self.move_gizmo_to_cursor(state, app); }
                self.finish_gizmo_drag(state, app, true);
            } else if button == MouseButton::Right && btn_state.is_pressed() {
                self.finish_gizmo_drag(state, app, false);
            }
            return;
        }
        if matches!(self.active_drag, Some(ActiveDrag::ScrubTransform(_))) {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                self.finish_transform_scrub(state, app, true);
            } else if button == MouseButton::Right && btn_state.is_pressed() {
                self.finish_transform_scrub(state, app, false);
            }
            return;
        }
        if state.project_split.dragging() {
            if button == MouseButton::Left && !btn_state.is_pressed() {
                crate::project_panel::split::finish(state, self.cursor_px[0]);
            } else if button != MouseButton::Left && btn_state.is_pressed() {
                self.ignored_project_split_buttons.insert(button);
                if button == MouseButton::Right { self.cancel_project_split(state); }
            }
            return;
        }
        if let Some(ActiveDrag::OneWay(drag)) = self.active_drag {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                drag.update(self.cursor_px[0], state, app);
                crate::physics_2d::finish_one_way_drag(state, app, true);
                self.active_drag = None;
            }
            return;
        }
        if crate::external_project_ui::pointer(tree, self.cursor_px, button, btn_state, state, app) { return; }
        if crate::inspector_2d::sprite_browser::pointer(tree, self.cursor_px, button, btn_state, state, app, renderer.as_deref_mut()) { return; }
        if button == MouseButton::Left && btn_state == ElementState::Released
            && crate::preview_lighting::finish(state, app, crate::preview_lighting::Gesture::Slider, true)
        {
            self.active_drag = None;
            return;
        }
        if crate::color_picker::wheel::pointer(tree, self.cursor_px, button, btn_state, self.modifiers.control_key(), state, app) { return; }
        if button == MouseButton::Left && (btn_state.is_pressed() || matches!(state.open_menu, OpenMenu::Component | OpenMenu::AddComponent))
            && crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1],
                &["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu"]).is_some() {
            if crate::inspector_raw_image::texture_picker::stale_tree(state, tree)
                || crate::inspector_particle_2d::flipbook_actions::stale_tree(state, tree) { return; }
            let marker = tree.iter().find_map(|(_, node)| node.name.starts_with("ComponentTarget::").then_some(node.name.as_str()));
            if marker != crate::component_search::popup_marker(state).as_deref() { return; }
            if marker.is_some() {
                if btn_state.is_pressed() && state.ime_preedit.is_empty() {
                    let name = crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
                    if state.open_menu == OpenMenu::AddComponent && name == crate::component_search::INPUT {
                        crate::component_search::place_caret(tree, state, self.cursor_px[0]);
                    } else if !crate::controls_ctx::press_submenu(&name, state) {
                        state.context_pos = self.cursor_px;
                        if state.open_menu == OpenMenu::Component {
                            if handle_unity_command(&name, state, app, renderer.as_deref_mut())
                                && state.open_menu == OpenMenu::Component { state.close_menus(); }
                        } else {
                            crate::component_search::activate(&name, state, app, renderer.as_deref_mut());
                        }
                    }
                }
                return;
            }
        }
        if self.active_drag.is_none() && crate::inspector_components::static_preview::pointer(state, tree, self.cursor_px, button, btn_state) { return; }
        if self.authoring_pointer(button, btn_state, tree, state, app, renderer.as_deref()) { return; }
        let preview_3d = state.particle_preview.is_3d();
        use crate::inspector_panel::line_renderer_2d::scene as line;
        if button == MouseButton::Left && btn_state.is_pressed() { line::begin_pointer_press(state); }
        if button == MouseButton::Left && btn_state == ElementState::Released && (crate::nav_actions::finish_scrub(state, app, self.cursor_px[0], self.modifiers.shift_key()) || line::release(state, app, self.cursor_px)) { return; }
        if btn_state.is_pressed() && (crate::audio_mixer_input::pointer_target(tree, state, self.cursor_px) != "scene_view" || button != MouseButton::Left) { line::blur(state); }
        if !state.multi_selected() && crate::state::audio::overlay::gizmos::pointer(state, app, tree, self.cursor_px, button, btn_state,
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key() && state.tile_brush.mode().is_none() && state.script_debug.paused.is_none(), self.modifiers.shift_key()) { return; }
        if self.particle_capture_button(button, btn_state, tree, state, app) { return; }
        if self.weight_brush_button(button, btn_state, tree, state, app) { return; }
        if self.mask_softness_pointer(tree, button, btn_state, state, app) { return; }
        if crate::script_debug_ui::guard_mouse(state, button, btn_state, tree, self.cursor_px) || crate::polygon_vertices::pointer_button(state, app, tree, self.cursor_px, button, btn_state) { return; }
        if crate::inspector_panel::trail::pointer(tree, self.cursor_px, button, btn_state, state, app) || crate::inspector_image_fill::gradient::pointer(tree, self.cursor_px, button, btn_state, state, app) { return; }
        if crate::inspector_graphic_effects::pointer_button(tree, self.cursor_px, button, btn_state, state, app) { return; }
        if btn_state.is_pressed() && crate::inspector_panel::prefab::apply::pointer(tree, self.cursor_px, button == MouseButton::Left, state, app) { return; }
        if button == MouseButton::Left && btn_state.is_pressed() && crate::inspector_panel::nested_asset::click(&crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]), state, app) { return; }
        if !state.multi_selected() && crate::inspector_components::physics_3d::joint_tool::pointer(state, app, tree, self.cursor_px, button, btn_state) { return; }
        if crate::physics_2d::joints_gizmo::active(state) {
            if button == MouseButton::Left && !btn_state.is_pressed() { crate::physics_2d::joints_gizmo::finish(state, app, true); }
            return;
        }
        if (self.canvas_range_drag(state) || state.skin_ui.draft.is_some()) && button != MouseButton::Left { return; }
        if self.sprite_preview_button(state, button, btn_state) { return; }
        if button == MouseButton::Left {
            if btn_state.is_pressed() {
                if crate::state::audio::input::mouse_press(tree, self.cursor_px, state, app) { return; }
            } else if crate::state::audio::input::finish_drag(state, app, self.cursor_px[0]) { return; }
        }
        let game_transport = if button != MouseButton::Left { false }
            else if btn_state.is_pressed() {
                self.game_transport_left_held = state.game_transport_press(tree, self.cursor_px, button, btn_state);
                self.game_transport_left_held
            } else { std::mem::take(&mut self.game_transport_left_held) };
        if btn_state.is_pressed() && state.game_input.captured && !crate::game_input::game_view_hit(tree, self.cursor_px)
            && !crate::game_input::game_stats_hit(tree, self.cursor_px) && !game_transport {
            state.release_game_input();
            state.flush_game_pointer(app);
        }
        if self.active_drag.is_none() && crate::state::input_actions_editor::pointer(tree, self.cursor_px, button, btn_state, self.modifiers, state, app) { return; }
        if crate::inspector_particle_3d::pointer_button(button, btn_state, tree, self.cursor_px, state, app) { return; }
        if crate::controls_ctx::inspector_pointer(tree, self.cursor_px, button, btn_state, state, app) { return; }
        if btn_state == ElementState::Pressed && crate::canvas_nav_gizmos::scene_press(state, app, tree, self.cursor_px, button) { return; }
        if crate::inspector_particle_2d::pointer_button(button, btn_state, tree, self.cursor_px, state, app) { return; }
        if button == MouseButton::Left && btn_state == ElementState::Released && (self.tile_brush_left_held || state.tile_brush.captured()) {
            self.tile_brush_left_held = false;
            tile_brush::release(state, app);
            return;
        }
        if !btn_state.is_pressed() && matches!((button, state.sprite_normal_preview.drag),
            (MouseButton::Left, Some(crate::sprite_importer::normal_map::PreviewDrag::Orbit(_)))
            | (MouseButton::Middle, Some(crate::sprite_importer::normal_map::PreviewDrag::Pan(_))))
        { state.sprite_normal_preview.drag = None; return; }
        if button == MouseButton::Left && btn_state == ElementState::Released && crate::inspector_2d::inspector_sprite_shape_2d::fields::Slider::finish(state, app, true) || self.button_scene_handles(state, app, button, btn_state) { return; }
        if button == MouseButton::Left && btn_state == ElementState::Released && crate::inspector_panel::tile_inspector_actions::input::release(state) { return; }
        if button == MouseButton::Left && btn_state == ElementState::Released && crate::inspector_panel::script_actions::finish_scrub(state, app) { return; }
        let sprite_drag = matches!(self.active_drag, Some(ActiveDrag::SpriteAsset { .. } | ActiveDrag::AudioAsset { .. }));
        if sprite_drag && button != MouseButton::Left { return; }
        if !preview_3d && self.active_drag.is_none() && crate::particle_preview::input::pointer(state, app, tree, self.cursor_px, button, btn_state) { return; }
        let editor_release = (sprite_drag || matches!(self.active_drag, Some(ActiveDrag::SpriteSlice(_))) || state.skin_ui.draft.is_some()) && btn_state == ElementState::Released;
        if !self.editor_touch && !editor_release && !self.canvas_range_drag(state) && !game_transport && let Some(button) = crate::game_input::mouse_button(button) {
            let pressed = btn_state.is_pressed();
            let action = if pressed { PointerAction::Press(button) } else { PointerAction::Release(button) };
            if state.game_pointer(tree, self.cursor_px, action) {
                if pressed {
                    crate::keyboard::finish_text_focus(state, app);
                    state.ime_preedit.clear();
                    self.active_drag = None;
                    self.cancel_camera_fly();
                    self.space_held = false;
                    state.close_menus();
                }
                state.flush_game_pointer(app);
                return;
            }
            if pressed { state.flush_game_pointer(app); }
        }
        if btn_state == ElementState::Released {
            let released = self.active_drag.take();
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if id == "Slider_ProjZoom") {
                crate::project_panel::split::save_view(state);
            }
            if matches!(released, Some(ActiveDrag::SceneRmbFly { .. })) { self.fly_keys.clear(); }
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if crate::audio_mixer_input::is_mixer_slider(id)) { state.mixer.finish_drag(false, app, state.is_playing); }
            if button == MouseButton::Left { crate::skinning_3d::finish_slider(state, app, renderer.as_deref_mut(), true); }
            crate::inspector_anim2d::finish_controller_drag(state);
            if button == MouseButton::Left { crate::legacy_animation::finish_drag(state, app); }
            else { crate::legacy_animation::cancel_drag(state); }
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if id == crate::animator_override_layers::SLIDER) { crate::animator_override_layers::finish_drag(state, app); }
            crate::timeline_2d_actions::finish_color_drag(state);
            crate::color_picker::finish_input_color_drag(app, state, true);
            crate::rule_tile_actions::finish_tint(state);
            crate::inspector_panel::tile_inspector_actions::input::finish_tint(state);
            match released {
                Some(ActiveDrag::AnimGraphLink { source, start_cursor }) => { animator_graph::release_link(source, start_cursor, self.cursor_px, tree, state, app); return; }
                Some(ActiveDrag::LocalizationParam(drag)) => { drag.finish(state, app, Some(self.cursor_px[0])); return; }
                Some(ActiveDrag::Pan { .. }) if state.tile_brush.mode().is_some() && !self.space_held => {
                    tile_brush::update_hover(state, app, Some(tree), self.cursor_px);
                }
                Some(ActiveDrag::SceneRmbFly { start_pos, rect, moved: false, previous_focus })
                    if button == MouseButton::Right && !scene_rmb_dragged(start_pos, self.cursor_px) => {
                    state.close_menus();
                    // Fly needs Scene focus on press. A context click only takes it on command.
                    state.focus_panel = previous_focus;
                    if state.scene_is_2d {
                        let point = crate::rect_tool::world_at(state, self.cursor_px, rect);
                        state.scene_ctx_point_2d = Some(point);
                        state.scene_ctx_hit = crate::rect_tool::pick(app, state, self.cursor_px, rect).map(|entity| (entity, point));
                    } else {
                        let ray = scene_ray(state, self.cursor_px, rect);
                        state.scene_ctx_hit = crate::scene_camera::pick_scene_mesh(app, state, self.cursor_px, rect, renderer.as_deref())
                            .map(|hit| (hit.entity, hit.point));
                        if state.scene_ctx_hit.is_none() {
                            state.scene_ctx_ground = crate::scene_camera::placement_ground(state, ray);
                            if state.scene_ctx_ground.is_none() { state.scene_ctx_front = crate::scene_camera::placement_in_view(state, ray); }
                        }
                    }
                    state.context_pos = self.cursor_px;
                    state.open_menu = OpenMenu::SceneContext;
                    return;
                }
                Some(ActiveDrag::AnimRmb { panning: false, .. }) => {
                    state.context_pos = self.cursor_px;
                    state.submenu_id = None;
                    state.open_menu = OpenMenu::AnimatorContext;
                    return;
                }
                Some(ActiveDrag::DockTab { active: true, .. }) => {
                    if let Some(preview) = state.dock_drag.take() {
                        if let Some((dst_path, _, zone)) = preview.target {
                            if state.dock.dock_drop(&preview.src_path, preview.src_idx, &dst_path, zone) {
                                state.layout = crate::state::EditorLayout::Custom;
                                state.log("INFO", format!("Docked '{}' -> {zone:?}", preview.label));
                            }
                        } else if preview.float_drop {
                            let pos = [self.cursor_px[0].max(24.0), self.cursor_px[1].max(48.0)];
                            if state.dock.float_existing_tab(&preview.src_path, preview.src_idx, pos, [460.0, 320.0]).is_some() {
                                state.layout = crate::state::EditorLayout::Custom;
                                state.log("INFO", format!("Detached '{}' to Floating Window", preview.label));
                            }
                        }
                    }
                    return;
                }
                Some(ActiveDrag::DockTab { .. }) => {
                    state.dock_drag = None;
                    return;
                }
                Some(ActiveDrag::HierReparent { entity, stable_id, active: true, camera_canvas, script_drop_owner, .. }) => {
                    let hit = hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
                    crate::inspector_ik2d::hover_target(state, app, None, entity);
                    if crate::inspector_ik2d::drop_target(state, app, &hit, entity) || crate::inspector_camera_follow_2d::input::drop_target(state, app, &hit, entity) || crate::inspector_components::physics_3d::drop_joint_body(state, app, &hit, entity) || crate::physics_2d::drop_joint_body(state, app, &hit, entity, stable_id) || crate::canvas_nav_actions::drop_entity(state, app, &hit, entity) || crate::inspector_virtual_list_actions::drop_entity(state, app, &hit, entity) || crate::inspector_canvas_control_actions::drop_entity(state, app, &hit, entity) || crate::inspector_panel::script_assets::drop_entity(tree, self.cursor_px, state, app, &hit, entity, script_drop_owner) || crate::timeline_2d_actions::drop_entity(state, app, &hit, entity) {
                        state.hier_drop_target = None;
                    } else if hit == "CanvasCameraPickBtn"
                        && let Some(canvas) = camera_canvas
                    {
                        crate::canvas_binding_ui::bind_camera(state, app, canvas, Some(entity));
                        state.hier_drop_target = None;
                    } else { crate::hierarchy_reparent::finish(tree, state, app, entity, self.cursor_px, &hit); }
                    crate::hierarchy_reparent::clear(state);
                    return;
                }
                Some(ActiveDrag::HierReparent { entity, active: false, deferred_script_click: Some(double_click), .. }) => {
                    route_dynamic_click(&format!("EntityRow_{}", entity.to_bits()), double_click, state, app, renderer);
                    return;
                }
                Some(ActiveDrag::HierReparent { entity, active: false, preserve_inspector: true, .. }) => {
                    state.focus_panel = FocusPanel::Hierarchy;
                    crate::state::audio::actions::select(state, app, Some(entity), FocusPanel::Hierarchy);
                    return;
                }
                Some(ActiveDrag::Mask(drag)) => crate::canvas_clip_gizmos::finish(drag, state, app, true),
                Some(ActiveDrag::CanvasField(drag)) => drag.finish(self.cursor_px[0], self.modifiers.shift_key(), state, app, true),
                Some(ActiveDrag::Rect(drag)) => crate::rect_tool::finish(drag, state, app, find_named_rect(tree, "scene_view")),
                Some(ActiveDrag::BoneRotate(drag)) => drag.finish(state, true),
                Some(ActiveDrag::Timeline2d(drag)) => crate::timeline_2d_actions::finish_pointer(drag, state),
                Some(ActiveDrag::SpriteSlice(drag)) => crate::sprite_slice_editor::finish_drag(state, *drag, self.cursor_px),
                Some(ActiveDrag::AudioAsset { source, path, start, double }) => crate::state::audio::input::finish_asset_pointer(tree, self.cursor_px, state, app, source.as_deref(), path, start, double, renderer),
                Some(ActiveDrag::SpriteAsset { source, path, key, folder, deferred_click, start, moved }) => {
                    let material_owner = state.physics_ui.material_drag_owner.take();
                    state.physics_ui.material_hover = None;
                    crate::inspector_particle_2d::flipbook_actions::cancel_drag(state); state.render_texture.hover = None; crate::inspector_2d::inspector_sprite_shape_2d::sprites::refresh_drop(state, None, self.cursor_px, None, None);
                    crate::inspector_panel::tile_inspector_actions::input::drag_hover(state, None, self.cursor_px, None);
                    let [x, y] = self.cursor_px;
                    let hit = hover_name(tree, x, y);
                    if sprite_asset::completed_drag(state, moved, start, self.cursor_px) {
                        if key.is_none_or(|key| key.slice_id == 0)
                            && crate::asset_db::relocation::drop_in_project(tree, state, app, self.cursor_px, &hit, &path, folder, source.as_deref())
                        {
                            return;
                        }
                        if crate::physics_2d::material::finish_drop(state, app, &hit, &path, material_owner) { return; }
                        if crate::asset_db::typed_material::drop_asset(state, app, &hit, &path) { return; }
                        if crate::inspector_components::physics_3d::material::drop_asset(state, app, &hit, &path) { return; }
                        if crate::inspector_2d::inspector_sprite_shape_2d::sprites::drop_asset(state, app, tree, self.cursor_px, &path, key) || crate::inspector_raw_image::drop_asset(state, app, &hit, &path) || crate::render_texture_actions::drop_asset(state, app, tree, self.cursor_px, &path) || !folder && crate::localization_settings_ui::drop_table(tree, state, app, self.cursor_px, &path) { return; }
                        if !folder && (crate::inspector_virtual_list_actions::drop_prefab(state, app, &hit, &path) || sprite_asset::drop_prefab(tree, state, app, self.cursor_px, &hit, &path, renderer.as_deref())) { return; }
                        if !folder && !key.is_some_and(|key| key.slice_id != 0 && !state.project_slice_is_current(&path, key))
                            && crate::inspector_panel::tile_inspector_actions::input::drop_asset(state, tree, self.cursor_px, &path, key) { return; }
                        if crate::inspector_font_ui::drop_asset(state, app, &hit, &path) || sprite_asset::drop_rig(tree, state, app, self.cursor_px, &hit, &path) { return; }
                        if crate::controls_ctx::region_at(tree, x, y, &["SpriteAtlasMembers"]).is_some() {
                            if let Some(key) = key {
                                crate::sprite_atlas_ui::add_entry(state, me_asset::SpriteAtlasEntry::Sprite { guid: key.guid, path: state.rel_path(&path), slice_id: key.slice_id });
                            } else {
                                crate::sprite_atlas_ui::add(state, &path, (!folder).then_some(0));
                            }
                        } else if !folder && !key.is_some_and(|key| key.slice_id != 0 && !state.project_slice_is_current(&path, key))
                            && !crate::inspector_panel::script_assets::drop_asset(tree, state, app, self.cursor_px, &path)
                            && !crate::timeline_2d_actions::drop_motion(state, app, &hit, &path)
                            && !crate::skinning_3d::drop_gltf_model(tree, state, app, renderer.as_deref_mut(), self.cursor_px, &hit, &path) && crate::canvas_ops::image_asset(&path) {
                            sprite_asset::drop_sprite(tree, state, app, self.cursor_px, &hit, &path, key.filter(|key| key.slice_id != 0));
                        }
                    } else if let Some(dbl) = deferred_click {
                        let same = if hit == "ProjDir_Root" { path == state.assets_root }
                            else { crate::canvas_ops::project_drag_asset(state, &hit).is_some_and(|asset| asset.path == path && asset.is_dir == folder) };
                        if same && crate::project_panel::hit::current(tree, self.cursor_px, &hit, state) { route_dynamic_click(&hit, dbl, state, app, renderer); crate::inspector_particle_2d::flipbook_actions::keep_fill_target(state, tree, &path, dbl); }
                    } else if let Some(key) = key && state.project_slice_is_current(&path, key)
                        && crate::project_panel::hit::current(tree, self.cursor_px, &hit, state)
                        && state.project_slice_at(&hit) == Some((path.as_path(), key))
                    {
                        crate::sprite_draft_leave::select_slice(state, path, key.slice_id);
                    }
                }
                _ => {}
            }
            crate::hierarchy_reparent::clear(state);
            return;
        }
        let previous_focus = state.focus_panel;
        let Some((name, rect)) = crate::controls_ctx::pointer_hit(tree, self.cursor_px, button, state, app) else { return; };
        if button == MouseButton::Left && crate::gpu_profiler_ui::press(tree, self.cursor_px, &name, state, app) {
            self.space_held = false;
            self.cancel_camera_fly();
            return;
        }
        let name = if name == crate::canvas_binding_ui::PIXEL_ROW { crate::canvas_binding_ui::PIXEL_TOGGLE.into() } else { name };
        if button == MouseButton::Left { crate::inspector_2d::adaptive::cancel_for_press(state, &name); }
        if button == MouseButton::Left && name == "ModalBackdrop" && let Some(path) = crate::localization_settings_ui::table_drag_source(tree, state, self.cursor_px) {
            self.active_drag = Some(ActiveDrag::SpriteAsset { source: None, path, key: None, folder: false, deferred_click: None, start: self.cursor_px, moved: false });
            return;
        }

        if state.open_menu == OpenMenu::Physics3dLayers && button != MouseButton::Left { state.close_menus(); return; }
        let joint_handle = name.starts_with("P2Handle_").then(|| name.clone());
        let (name, rect) = if joint_handle.is_some() {
            ("scene_view".into(), find_named_rect(tree, "scene_view").unwrap_or(rect))
        } else { (name, rect) };

        if button == MouseButton::Left && name == "scene_view"
            && (state.tile_brush.mode().is_some() || state.tile_brush.menu_open) && tile_brush::blocked(state)
        {
            crate::keyboard::finish_text_focus(state, app);
            state.ime_preedit.clear();
            state.close_menus();
            state.anim2d.slice_picker_anchor = None;
            state.focus_panel = FocusPanel::Scene;
            state.tile_brush.pointer_left();
            return;
        }
        if state.sprite_ui.leave.is_some() && !name.starts_with("SpriteLeave") { return; }
        if button == MouseButton::Left || button == MouseButton::Middle {
            crate::sprite_authoring_ui::pointer(tree, state, self.cursor_px, &name);
        }
        if button == MouseButton::Left && crate::tile_palette::choose_creation_in_palette(&name, state, app) || crate::rule_tile_actions::press(button, &name, state, app) { return; }
        if crate::inspector_panel::tile_inspector_actions::input::pointer_focus(state, tree, self.cursor_px) && button == MouseButton::Left && (name.starts_with("TileScrub_") || name.starts_with("TileFrameGrip_") || matches!(name.as_str(), "Slider_TileAnimSpeed" | "Slider_TileNormalScale")) {
            crate::keyboard::finish_text_focus(state, app);
            state.close_menus();
            if crate::inspector_panel::tile_inspector_actions::input::press(state, &name, rect, self.cursor_px[0]) { return; }
        }
        if crate::rule_tile_actions::pointer_focus(state, tree, self.cursor_px) {
            state.focus_panel = FocusPanel::Inspector;
        }
        if self.press_frame_debugger(button, &name, rect, tree, state, app) { return; }
        if crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["TilePalette"]).is_some() {
            if button == MouseButton::Left { crate::tile_palette::press(&name, state, app); }
            self.space_held = false;
            self.cancel_camera_fly();
            return;
        }
        if name == "TileCreateBackdrop" || name == "TileCreateDialog" { return; }
        if name == "scene_view" && button == MouseButton::Left && !state.is_playing && state.scene_is_2d
            && state.tile_palette.active_tool().is_some()
            && (state.focused_input != FocusedInput::None || state.open_menu != OpenMenu::None)
        {
            crate::keyboard::finish_text_focus(state, app);
            state.close_menus();
            state.focus_panel = FocusPanel::Scene;
            return;
        }
        if matches!(state.focus_panel, FocusPanel::FrameDebugger | FocusPanel::TilePalette | FocusPanel::AudioMixer | FocusPanel::Profiler) {
            match crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["InspectorBody", "HierarchySection", "GamePane", "ScenePane"]).as_deref() {
                Some("InspectorBody") => state.focus_panel = FocusPanel::Inspector,
                Some("HierarchySection") => state.focus_panel = FocusPanel::Hierarchy,
                Some("GamePane") => sync_focus_panel_from_tab(state, "game_view"),
                Some("ScenePane") => sync_focus_panel_from_tab(state, "scene_view"),
                _ => {}
            }
        }

        if name == "SpritePreviewBox" && let Some(path) = state.selected_asset.as_deref() {
            use crate::sprite_importer::normal_map::{PreviewDrag, PreviewMode};
            let mode = if crate::sprite_importer::is_sprite(state, path) { state.sprite_normal_preview.mode } else { PreviewMode::Albedo };
            let drag = match (button, mode) {
                (MouseButton::Left, PreviewMode::LitOrbit) => Some(PreviewDrag::Orbit(rect)),
                (MouseButton::Middle, PreviewMode::Albedo) => Some(PreviewDrag::Pan(self.cursor_px)),
                _ => None,
            };
            if let Some(drag) = drag {
                state.sprite_normal_preview.drag = Some(drag);
                state.sprite_normal_preview.point(self.cursor_px);
                return;
            }
        }
        if self.press_sprite_preview(state, app, &name, rect, button) { return; }

        if name == "scene_view" && button != MouseButton::Left {
            state.tile_brush.pointer_left();
            state.close_menus();
            state.focus_panel = FocusPanel::Scene;
            let alt = self.modifiers.alt_key();
            self.fly_keys.clear();
            self.active_drag = Some(if button == MouseButton::Right {
                if alt && !state.scene_is_2d {
                    ActiveDrag::SceneAltZoom
                } else {
                    ActiveDrag::SceneRmbFly { start_pos: self.cursor_px, rect, moved: false, previous_focus }
                }
            } else {
                // MMB or Alt+MMB: Unity Pan
                ActiveDrag::Pan { rect }
            });
            return;
        }

        if name == "AnimatorCanvas" && button != MouseButton::Left {
            state.close_menus();
            state.focus_panel = FocusPanel::Animator;
            self.active_drag = Some(ActiveDrag::AnimRmb {
                start_pos: self.cursor_px,
                panning: button == MouseButton::Middle,
            });
            return;
        }
        if button == MouseButton::Right {
            if state.open_menu == OpenMenu::SceneContext { state.close_menus(); }
            crate::canvas_layout_actions::aspect::cancel_ratio(state); crate::inspector_panel::script_input::blur(state, app);
            if !crate::timeline_2d_actions::events::right_click(&name, state) { dispatch_right_click(self.cursor_px, &name, tree, state, app); }
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        if crate::inspector_canvas_control_actions::Control::from_menu(&name).is_some()
            && !crate::inspector_canvas_control_actions::menu::header_current(tree, state)
        {
            return;
        }
        if crate::inspector_actions::components::command_is_item(&name) {
            // A queued pointer event can still refer to the previous popup's hit tree.
            if !crate::inspector_actions::components::pointer_menu_current(tree, state) { return; }
            // Component menu commands validate the live popup before it is dismissed.
            crate::controls_ctx::finish_text_focus_on_press(&name, state, app);
            let menu = state.open_menu;
            handle_unity_command(&name, state, app, renderer.as_deref_mut());
            let keep_layers = menu == OpenMenu::CanvasPicker
                && crate::lighting_2d_actions::layer_picker_anchor(&name)
                    .is_some_and(|anchor| state.canvas_picker.as_deref() == Some(anchor))
                && crate::inspector_actions::components::current_owner(state, app).is_some();
            if state.open_menu == menu && !keep_layers { state.close_menus(); }
            return;
        }

        if crate::canvas_binding_ui::camera_picker_press(state, &name) {
            if crate::inspector_actions::components::pointer_menu_current(tree, state) {
                crate::controls_ctx::finish_text_focus_on_press(&name, state, app);
                handle_unity_command(&name, state, app, renderer.as_deref_mut());
            }
            return;
        }
        if crate::physics_2d::material::picker::click(&name, state, app) { return; }
        if crate::inspector_camera_follow_2d::picker::click(&name, state, app) || crate::render_texture_actions::click(&name, state, app) { return; }
        crate::controls_ctx::finish_text_focus_on_press(&name, state, app);
        // Committing an inline rename rebuilds the asset index during this same press.
        if !crate::project_panel::hit::current(tree, self.cursor_px, &name, state) { return; }
        if !crate::menus::hierarchy_item_current(tree, self.cursor_px, state, &name) { return; }
        if no_popup && name.starts_with("ProjectGrid_") && self.active_drag.is_none()
            && !self.space_held && !self.modifiers.alt_key() && !self.editor_touch
            && crate::project_panel::marquee::begin(tree, state, self.cursor_px, self.modifiers.control_key(), self.modifiers.shift_key())
        {
            return;
        }
        if crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["SceneToolsOverlay", "SceneViewOverlay"]).is_some() {
            state.focus_panel = FocusPanel::Scene;
        }
        if crate::inspector_2d::inspector_sprite_shape_2d::fields::Slider::press(state, app, tree, &name, self.cursor_px[0]) { return; }
        if let Some(drag) = crate::localization_actions::ParamDrag::begin(state, app, &name, self.cursor_px[0]) {
            self.active_drag = Some(ActiveDrag::LocalizationParam(drag));
            return;
        }
        if crate::inspector_skin2d::selected(state) && crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["AssetInsp_SpriteRig2D", "InspectorBody"]).is_some() {
            state.focus_panel = FocusPanel::Inspector;
        }
        state.canvas_pick_modifiers = [self.modifiers.shift_key(), self.modifiers.alt_key()];
        if crate::inspector_2d::adaptive::begin_track(&name, rect, self.cursor_px[0], state, app) || crate::inspector_camera_follow_2d::input::press(state, app, tree, &name, self.cursor_px) { return; }
        state.canvas_controls.focus = (crate::insp_widgets::shared_tab_control(&name) || crate::inspector_2d::adaptive::control(&name) || crate::canvas_binding_ui::tab_control(&name) || crate::inspector_raw_image::tab_control(&name) || crate::inspector_event_trigger::tab_control(&name) || crate::inspector_tilemap::tab_control(&name) || crate::inspector_2d::text_overflow::tab_control(&name) || crate::inspector_standard_control_actions::is_scrollbar_control(&name) || crate::inspector_image_fill_actions::is_control(&name) || crate::inspector_graphic_effects::tab_control(state, &name) || crate::inspector_panel::trail::tab_control(state, &name)).then(|| name.clone());
        crate::physics_2d::pointer_focus(&name, state);
        if state.open_menu != OpenMenu::Physics3dLayers { state.physics_3d_ui.keyboard_target = None; }
        if crate::inspector_components::physics_3d::popup_press(&name, state, app) { return; }
        if crate::inspector_components::physics_3d::pointer_focus(&name, state) { state.focus_panel = FocusPanel::Inspector; }
        if crate::inspector_particle_2d::collision::popup::press(&name, state, app) { return; }
        if crate::physics_2d::popup_press(&name, state, app) { return; }
        if crate::physics_2d::is_joint_control(&name) || state.canvas_controls.focus.is_some() { state.focus_panel = FocusPanel::Inspector; }
        if name == "PlayButton" && state.is_playing { state.canvas_controls.focus = Some(name.clone()); }

        if crate::controls_ctx::press_submenu(&name, state) { return; }
        if crate::inspector_skin2d::joint_picker_input(state, &name) {
            if crate::inspector_skin2d::joint_picker_marker(state)
                .is_some_and(|marker| tree.iter().any(|(_, node)| node.name == marker))
            {
                handle_unity_command(&name, state, app, renderer.as_deref_mut());
                if matches!(name.as_str(), "CanvasPickerNext" | "CanvasPickerPrevious") {
                    state.menu_navigation.reset();
                } else { state.close_menus(); }
            }
            return;
        }
        if crate::skinning_3d::picker_row(&name) {
            if state.open_menu == OpenMenu::Skin3dPicker {
                let handled = handle_unity_command(&name, state, app, renderer.as_deref_mut());
                if handled && (name.starts_with("SkinPage_") || name == "SkinMenu_Rebind"
                    && state.skin_ui.picker.as_ref().is_some_and(|(anchor, _, _)| anchor == "SkinMenu_Rebind"))
                {
                    state.submenu_id = None;
                    state.menu_navigation.reset();
                } else { state.close_menus(); }
            }
            return;
        }
        if state.open_menu == OpenMenu::SceneContext {
            let on_menu = crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1],
                &["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu"]).is_some();
            if on_menu {
                state.focus_panel = FocusPanel::Scene;
                handle_unity_command(&name, state, app, renderer.as_deref_mut());
                if state.open_menu == OpenMenu::SceneContext { state.close_menus(); }
                else { state.clear_scene_context(); }
                return;
            }
            state.close_menus();
        }
        if crate::inspector_event_trigger::picker_row(&name)
            && !crate::inspector_event_trigger::picker_marker(state)
                .is_some_and(|marker| tree.iter().any(|(_, node)| node.name == marker))
        {
            return;
        }
        if crate::inspector_event_trigger::command(&name, state, app) { return; }
        if crate::inspector_particle_2d::sub_emitter_page_command(&name, state, app) { return; }
        let tile_source_picker = state.open_menu == OpenMenu::CanvasPicker
            && state.tile_asset_draft.picker_anchor.is_some()
            && state.canvas_picker.as_deref().is_some_and(|picker| picker.starts_with("TileFrameNewSourcePick_"));
        if matches!(name.as_str(), "CanvasPickerNext" | "CanvasPickerPrevious")
            && (tile_source_picker || crate::inspector_anim2d::blend::picker_open(state)
                || crate::inspector_canvas_sprite_swap::keep_picker(state, &name)
                || crate::inspector_drag_drop_actions::picker_open(state))
        {
            crate::inspector_2d_actions::handle_command(&name, state, app);
            return;
        }
        if !state.multi_selected() && let Some((joint, rotate)) = crate::scene_skin2d_overlay::handle_id(&name) && let Some(view) = find_named_rect(tree, "scene_view") {
            state.close_menus();
            self.active_drag = crate::scene_skin2d_overlay::press(state, app, joint, rotate, view, self.cursor_px).map(|drag| ActiveDrag::BoneRotate(Box::new(drag)));
            return;
        }
        if name == crate::project_panel::split::ID
            && (self.active_drag.is_some() || state.sprite_normal_preview.drag.is_some())
        {
            self.ignored_project_split_buttons.insert(button);
            return;
        }
        let dbl = state.register_click(&name);
        if name == crate::project_panel::split::ID {
            state.close_menus();
            state.focus_panel = FocusPanel::Project;
            if let Some(body) = find_named_rect(tree, "ProjectBody") {
                state.project_split.begin(self.cursor_px[0], body, dbl);
            }
            return;
        }
        if self.press_graph(&name, button, dbl, state, app) { return; }
        if crate::script_debug_ui::jump_command(state, &name, dbl && self.modifiers.alt_key()) || crate::inspector_panel::script_input::press(state, app, &name, self.cursor_px, dbl) { return; }
        if matches!(name.as_str(), "Timeline2dRuler" | "Tl2dEventLane") || ["Tl2dEventMarker_", "Tl2dStepKey_", "Tl2dDiamond_", "Tl2dBoneKey_", "Tl2dLane_"].iter().any(|p| name.starts_with(p)) {
            state.close_menus();
            state.focus_panel = FocusPanel::Timeline;
            self.active_drag = crate::timeline_2d_actions::begin_pointer(&name, tree, self.cursor_px[0], dbl, state, app).map(ActiveDrag::Timeline2d);
            return;
        }
        if name.starts_with("Btn_Tl2d") || name.starts_with("Tl2d") || name.starts_with("Input_Tl2d") || name.starts_with("Pick_Tl2dEvent") || name == "Seg_Tl2dWrapMode" || name == "Timeline2dRoot" {
            state.focus_panel = FocusPanel::Timeline;
        } else if name == "Slot_AnimStateMotion2D" { state.focus_panel = FocusPanel::Animator; }
        else if name.starts_with("Slot_Anim2d") || name.starts_with("Btn_Anim2d") || name.starts_with("Chk_Anim2d") || name.starts_with("Input_Anim2d") || name == "Seg_Anim2dDriver" { state.focus_panel = FocusPanel::Inspector; }
        // Dock Tab click / double-click Maximize / drag start
        if let Some((path, idx)) = parse_dock_tab_id(&name, "DockTab_") {
            state.close_menus();
            if crate::sprite_authoring_ui::leave::request_switch(state, &path, idx) { return; }
            state.dock.activate_tab(&path, idx);
            if let Some(tab) = state.dock.get_tab(&path, idx) {
                sync_focus_panel_from_tab(state, &tab.id);
                if dbl {
                    state.dock.toggle_maximize(tab);
                    return;
                }
                self.active_drag = Some(ActiveDrag::DockTab {
                    src_path: path,
                    src_idx: idx,
                    label: tab.title,
                    start_pos: self.cursor_px,
                    active: false,
                });
            }
            return;
        }
        // Recursive Dock Splitter drag
        if let Some(path) = name.strip_prefix("DockSplit_") {
            state.close_menus();
            if let Some((_, axis, prect)) = state.dock_split_rects.borrow().iter().find(|(p, _, _)| p == path).cloned() {
                self.active_drag = Some(ActiveDrag::DockSplitter { path: path.to_owned(), axis, parent_rect: prect });
            }
            return;
        }
        if name == "Splitter_LeftV" {
            self.active_drag = Some(ActiveDrag::LeftSplitV { start_y: self.cursor_px[1], start_val: state.left_split_ratio });
            return;
        }
        // Floating Dock Window move & resize
        if let Some(wid) = name.strip_prefix("FloatBar_").and_then(|s| s.parse::<u64>().ok()) {
            if let Some(fl) = state.dock.floating.iter().find(|f| f.window_id == wid) {
                self.active_drag = Some(ActiveDrag::FloatMove {
                    wid,
                    offset: [self.cursor_px[0] - fl.position[0], self.cursor_px[1] - fl.position[1]],
                });
            }
            return;
        }
        if let Some(wid) = name.strip_prefix("FloatResize_").and_then(|s| s.parse::<u64>().ok()) {
            if let Some(fl) = state.dock.floating.iter().find(|f| f.window_id == wid) {
                self.active_drag = Some(ActiveDrag::FloatResize { wid, start_pos: self.cursor_px, start_size: fl.size });
            }
            return;
        }

        if name == "MaterialPreviewViewport" {
            if crate::inspector_skinned_3d::selected_model(state).is_none() { state.focus_panel = FocusPanel::Inspector; }
            self.active_drag = Some(ActiveDrag::PreviewOrbit);
            return;
        }

        if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) { if crate::font_importer::guard_dynamic(&name, dbl, state) { return; }
            let entity = Entity::from_bits(bits);
            if state.multi_selected() || self.modifiers.control_key() || self.modifiers.shift_key() {
                // A selection gesture must never also begin a single-row reparent.
                if crate::sprite_draft_leave::guard_dynamic(&name, dbl, state)
                    || crate::localization_table_ui::guard_dynamic(&name, dbl, state) { return; }
                state.close_menus();
                state.pick_entity(app, Some(entity), FocusPanel::Hierarchy, self.modifiers.control_key(), self.modifiers.shift_key());
                return;
            }
            let camera_canvas = state.inspected_entity().filter(|&canvas| {
                app.world.get::<me_render::Camera3D>(entity).is_some() && app.world.get::<me_scene::UiCanvas>(canvas)
                    .is_some_and(|canvas| canvas.render_mode != me_scene::CanvasRenderMode::ScreenSpaceOverlay)
            });
            let script_drop_owner = crate::inspector_panel::script_assets::entity_drop_owner(tree, state);
            let deferred_script_click = (script_drop_owner.is_some() && !state.inspector_locked).then_some(dbl);
            let preserve_inspector = deferred_script_click.is_some() || camera_canvas.is_some() || crate::canvas_nav_actions::has_slots(state, &app.world) || crate::timeline_2d_actions::active_player(state, app).is_some()
                || state.inspected_entity().is_some_and(|e| app.world.get::<me_render::SpriteIk2D>(e).is_some() || app.world.get::<me_render::CameraFollow2D>(e).is_some() || app.world.get::<me_scene::ScrollRect>(e).is_some() || app.world.get::<me_scene::UiInputField>(e).is_some() || crate::physics_2d::has_joint(&app.world, e));
            let stable_id = crate::physics_2d::relative::stable_id(&app.world, entity);
            self.active_drag = Some(ActiveDrag::HierReparent {
                entity, stable_id, start: self.cursor_px, active: false, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click,
            });
            if deferred_script_click.is_some() { state.close_menus(); }
            if preserve_inspector { return; }
        }
        if let Some(kind) = name.strip_prefix("Scrub_") && let Some(e) = state.inspected_entity() {
            if crate::insp_widgets::is_transform_axis(kind) || kind.starts_with("Uv") {
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                crate::keyboard::finish_text_focus(state, app);
            }
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            if kind.starts_with("Pos_") && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation") {
                state.status_message = "Nested placement is locked in the scene".into(); return;
            }
            if kind.starts_with("Uv") {
                if material::begin_uv(state, app, e, kind) {
                    self.active_drag = Some(ActiveDrag::ScrubUv { kind: kind.to_owned(), start_x: self.cursor_px[0] });
                }
            } else if let Some(initial) = app.world.get::<LocalTransform>(e).copied() {
                self.active_drag = Some(ActiveDrag::ScrubTransform(drag::TransformScrub::new(e, kind, self.cursor_px[0], initial, state.is_playing)));
            }
            return;
        }

        if let Some(rest) = name.strip_prefix("TlKey_")
            && let Some((tr_s, idx_s)) = rest.split_once('_')
            && let (Ok(track), Ok(idx)) = (tr_s.parse::<u8>(), idx_s.parse::<usize>())
        {
            state.close_menus();
            state.focus_panel = FocusPanel::Timeline;
            state.tools.tl_selected_key = Some(crate::tool_state::SelectedKeyframe { track, index: idx });
            if !state.is_playing && let Some(lr) = find_named_rect(tree, &format!("TlLane_{track}")) {
                crate::legacy_animation::begin_timeline_drag(state, app, "Move Timeline key");
                self.active_drag = Some(ActiveDrag::TimelineKey { track, idx, lane_x: lr.x, lane_w: lr.width });
            }
            return;
        }
        if self.press_legacy_anim_state(&name, state, app, renderer.as_deref_mut()) { return; }

        if let Some(drag) = crate::physics_2d::begin_one_way_drag(&name, rect, self.cursor_px[0], state, app) {
            self.active_drag = Some(ActiveDrag::OneWay(drag));
            return;
        }
        if (button == MouseButton::Left && self.begin_mixer_fader(&name, rect, state, app)) || self.begin_canvas_field(&name, rect, state, app) { return; }
        if name.starts_with("Slider_") && name != "Slider_SliderValue" {
            if crate::preview_lighting::is_slider(&name) {
                crate::preview_lighting::begin(state, app, crate::preview_lighting::Gesture::Slider);
            } else {
                crate::prefab_input::begin(state, app);
            }
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            if name.starts_with("Slider_Anim") && name != crate::animator_override_layers::SLIDER { crate::inspector_anim2d::begin_controller_drag(state, app); }
            if matches!(name.as_str(), "Slider_TlScrub" | "Slider_TlClipDur") { state.focus_panel = FocusPanel::Timeline; }
            if matches!(name.as_str(), "Slider_TlTime" | "Slider_TlDur") { state.focus_panel = FocusPanel::Inspector; }
            if matches!(name.as_str(), "Slider_TlClipDur" | "Slider_TlDur") {
                crate::legacy_animation::begin_timeline_drag(state, app, "Set Timeline duration");
            }
            if name.starts_with("Slider_Color") {
                crate::timeline_2d_actions::begin_color_drag(state);
                crate::color_picker::begin_input_color_drag(app, state);
                crate::rule_tile_actions::begin_tint(state);
                crate::lighting_2d_input::begin_color(state, app);
            }
            apply_slider_value(&name, t, state, app);
            self.active_drag = Some(ActiveDrag::Slider { id: name.clone(), rect });
            if !name.starts_with("Slider_Color") {
                state.close_menus();
            }
            return;
        }
        if crate::localization_preview::click(&name, state, app) || crate::localization_ui::picker_pointer(&name, state, app) { return; }
        if crate::inspector_panel::prefab::variant_asset::click(&name, state, app)
            || crate::inspector_panel::prefab::prefab_ops::click(&name, state, app) { return; }
        let menu_for = match name.as_str() {
            "Menu_File" => Some(OpenMenu::File),
            "Menu_Edit" => Some(OpenMenu::Edit),
            "Menu_Assets" => Some(OpenMenu::Assets),
            "Menu_GameObject" => Some(OpenMenu::GameObject),
            "Menu_Component" => Some(OpenMenu::Component),
            "Menu_Window" => Some(OpenMenu::Window),
            "Menu_Help" => Some(OpenMenu::Help),
            "LayoutMenuBtn" => Some(OpenMenu::Layout),
            "Hier_Create" => Some(OpenMenu::Create),
            "OpenAddCompBtn" => Some(OpenMenu::AddComponent),
            "InspMeshField" => {
                state.skin_ui.mesh_page = 0;
                Some(OpenMenu::MeshPick)
            }
            "CycleShaderBtn" => Some(OpenMenu::ShaderPick),
            "ShadowModePickBtn" => Some(OpenMenu::ShadowModePick),
            "AlbedoTexPickBtn" => Some(OpenMenu::AlbedoTexPick),
            "NormalTexPickBtn" => Some(OpenMenu::NormalTexPick),
            "InspTagPick" => Some(OpenMenu::TagPick),
            "InspLayerPick" => Some(OpenMenu::LayerPick),
            "ProjCreateBtn" => Some(OpenMenu::ProjectCreate),
            "ProjTypeFilterBtn" => Some(OpenMenu::ProjectTypeFilter),
            crate::project_panel::favorites::BUTTON => Some(OpenMenu::ProjectFavorites),
            "ShadingBtn" => Some(OpenMenu::Shading),
            "SceneGizmoTypesBtn" => Some(OpenMenu::SceneGizmoTypes),
            "GameDisplayLbl" => Some(OpenMenu::GameCamera),
            "GameAspectBtn" => Some(OpenMenu::GameAspect),
            "RectAnchorPresetBtn" if state.inspected_entity().is_some_and(|e| crate::canvas_layout_actions::driven_parent(app, e).is_none()) => Some(OpenMenu::AnchorPreset),
            _ => None,
        };
        if let Some(m) = menu_for {
            if m == OpenMenu::AddComponent { crate::component_search::reset(state); }
            if matches!(m, OpenMenu::AlbedoTexPick | OpenMenu::NormalTexPick) {
                if state.open_menu == m { state.close_menus(); }
                else { crate::inspector_2d::sprite_browser::open_texture(state, app, m == OpenMenu::NormalTexPick); }
                return;
            }
            if matches!(m, OpenMenu::MeshPick | OpenMenu::ShadowModePick | OpenMenu::ShaderPick) {
                state.skin_ui.mesh_menu_owner = state.inspected_entity().map(|entity| (m, entity));
            }
            state.submenu_id = None;
            state.menu_navigation.reset();
            state.open_menu = if state.open_menu == m { OpenMenu::None } else { m };
            return;
        }
        if crate::tile_anim_scene_preview::click(&name, state) { return; }
        if tile_brush::toolbar::click(&name, state, app) {
            crate::keyboard::finish_text_focus(state, app);
            state.open_menu = OpenMenu::None;
            state.focus_panel = FocusPanel::Scene;
            return;
        }
        if crate::inspector_actions::folds::is_command(&name)
            || matches!(name.as_str(), crate::inspector_lod_group::RESET | crate::inspector_lod_group::REMOVE)
            || crate::inspector_particle_2d::flipbook_actions::keep_menu(state, &name)
            || crate::inspector_ik2d::keep_picker_open(state, &name) || crate::inspector_panel::line_renderer_2d::keep_color_menu(state, &name) || crate::inspector_raw_image::keep_menu(state, &name) || crate::inspector_2d::inspector_sprite_shape_2d::actions::keep_menu(state, &name) {
            handle_unity_command(&name, state, app, renderer.as_deref_mut());
            return;
        }
        if crate::nav_actions::begin_scrub(state, app, &name, self.cursor_px[0]) || matches!(name.as_str(), "NavAddSurfaceBtn" | "NavAddAgentBtn" | "NavAddLinkBtn") && crate::nav_actions::command(&name, state, app, renderer.as_deref()) { return; } else if crate::inspector_components::physics_3d::is_attachment(&name) && crate::inspector_components::physics_3d::command(&name, state, app) { state.close_menus(); return; }
        let keep_audio_menu = crate::state::audio::input::is_popup(state.open_menu) && name.starts_with("Audio");
        let keep_canvas_warning = state.open_menu == OpenMenu::GameCanvasWarnings
            && crate::viewport_tabs::canvas_warnings::routes_in_menu(&name);
        let keep_canvas_mode = name == crate::canvas_binding_ui::MODE_PICKER && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(name.as_str());
        let keep_mask_picker = crate::inspector_2d::inspector_ui_mask_actions::keep_sprite_picker(state, &name);
        if !keep_mask_picker && !keep_canvas_warning && !keep_audio_menu && !keep_canvas_mode && !crate::inspector_tilemap::keep_picker(state, &name) && !crate::inspector_skin2d::swap::keep_picker(state, &name) && !crate::inspector_2d::text_overflow::keep_picker(state, &name) && !crate::inspector_canvas_sprite_swap::keep_picker(state, &name) && !crate::canvas_layout_actions::aspect::keep_menu(state, &name) && !crate::script_debug_ui::keep_menu(state, &name) && !crate::lighting_2d_input::keep_menu(state, &name) && !crate::sprite_importer::normal_map::keep_menu(state, &name) && !crate::inspector_sprite_mask::keep_menu(state, &name) && !crate::inspector_2d::inline_sprites::keep_picker(state, &name) && !crate::inspector_standard_control_actions::keep_scrollbar_picker(state, &name) { state.close_menus(); }
        if handle_unity_command(&name, state, app, renderer.as_deref_mut()) {
            crate::physics_2d::area_force::begin_number_drag(state, &name, self.cursor_px[0]);
            crate::sprite_authoring_ui::capture_input(state, &name);
            crate::lighting_2d_input::after_command(state, app, &name, self.cursor_px[0]);
            if name == "RectEditPrefSizeBtn" { crate::canvas_layout_ui::reveal_preferred(state, app, tree); }
            return;
        }
        if button == MouseButton::Left && btn_state.is_pressed()
            && (name.starts_with("ProjItem_") || name.starts_with("ProjSlice_"))
            && crate::project_panel::hit::current(tree, self.cursor_px, &name, state)
        {
            let cursor = state.project_slice_at(&name)
                .map(|(path, key)| crate::project_panel::rows::Cursor::Slice { path: path.to_owned(), key })
                .or_else(|| crate::canvas_ops::project_drag_asset(state, &name).map(|asset| crate::project_panel::rows::Cursor::Asset(asset.path)));
            if let Some(cursor) = cursor {
                let ctrl = self.modifiers.control_key();
                let shift = self.modifiers.shift_key();
                if ctrl || shift {
                    crate::project_panel::selection::modified_click(state, cursor, ctrl, shift);
                    return;
                }
                crate::project_panel::selection::clear(state);
            }
        }
        if let Some(index) = name.strip_prefix("ProjSliceFold_").and_then(|index| index.parse::<usize>().ok())
            && let Some(entry) = state.asset_index.get(index)
            && let Some(source) = state.project_sprite_sources.get(&entry.path)
        {
            let guid = source.guid;
            if !state.expanded_project_sprites.remove(&guid) { state.expanded_project_sprites.insert(guid); }
            return;
        }
        if let Some((path, key)) = state.project_slice_at(&name) {
            if state.project_slice_is_current(path, key) {
                self.active_drag = Some(ActiveDrag::SpriteAsset { source: None, path: path.to_owned(), key: Some(key), folder: false, deferred_click: None, start: self.cursor_px, moved: false });
            }
            return;
        }
        let preserve_atlas = name.starts_with("Proj") && find_named_rect(tree, "SpriteAtlasMembers").is_some();
        if preserve_atlas && name == "ProjDir_Root" {
            self.active_drag = Some(ActiveDrag::SpriteAsset { source: None, path: state.assets_root.clone(), key: None, folder: true, deferred_click: Some(dbl), start: self.cursor_px, moved: false });
            return;
        }
        let project_row = name.starts_with("ProjItem_") || name.starts_with("ProjDir_");
        if let Some(asset) = crate::canvas_ops::project_drag_asset(state, &name) && (!asset.is_dir || preserve_atlas || project_row) {
            let key = if preserve_atlas && !asset.is_dir && crate::canvas_ops::image_asset(&asset.path) {
                crate::canvas_preview::asset_meta(&asset.path).map(|meta| me_asset::SpriteKey { guid: meta.guid, slice_id: 0 })
            } else { None };
            let source = crate::asset_db::relocation::MoveSource::capture(state, &asset.path).ok().map(std::sync::Arc::new);
            if !asset.is_dir && crate::state::audio::is_audio(&asset.path) {
                self.active_drag = Some(ActiveDrag::AudioAsset { source, path: asset.path, start: self.cursor_px, double: dbl });
                return;
            }
            let material_slot = crate::physics_2d::material::has_slot(tree);
            state.physics_ui.material_drag_owner = state.inspected_entity().filter(|_| material_slot);
            let defer = asset.is_dir || material_slot || crate::asset_db::typed_material::is_asset(&asset.path) && crate::asset_db::typed_material::has_drop_slot(tree)
                || crate::render_texture_actions::target_available(tree) || crate::inspector_panel::tile_inspector_actions::input::preserve_inspector_for_drag(state, &asset.path)
                || asset.name.to_ascii_lowercase().ends_with(".physmat.ron") && find_named_rect(tree, crate::inspector_components::physics_3d::material::PICK).is_some()
                || crate::asset_db::is_prefab_asset(&asset.path) && find_named_rect(tree, crate::inspector_virtual_list_actions::TEMPLATE).is_some()
                || preserve_atlas || crate::inspector_2d::inspector_sprite_shape_2d::sprites::preserve(tree) || crate::inspector_skinned_3d::is_model(&asset.path) || name.starts_with("Proj") && crate::canvas_ops::image_asset(&asset.path) && find_named_rect(tree, crate::inspector_particle_2d::flipbook_actions::DROP).is_some();
            self.active_drag = Some(ActiveDrag::SpriteAsset { source, path: asset.path, key, folder: asset.is_dir, deferred_click: defer.then_some(dbl), start: self.cursor_px, moved: false });
            if defer { return; }
        }

        if window::title_action(state, &name, dbl) { return; }
        let axis_button = name.strip_suffix("_Diagram").unwrap_or(&name);
        if let Some(axis) = crate::scene_camera::SCENE_AXIS_VIEWS.into_iter().find(|axis| axis.button == axis_button) {
            state.focus_panel = FocusPanel::Scene;
            state.set_camera_preset(Some(axis), app);
            return;
        }
        match name.as_str() {
            "AgentPromptInput" => state.focused_input = FocusedInput::AgentPrompt,
            "HierarchySearchInput" => { state.focused_input = FocusedInput::HierarchySearch; state.focus_panel = FocusPanel::Hierarchy; }
            "AssetSearchInput" => { state.focused_input = FocusedInput::AssetSearch; state.focus_panel = FocusPanel::Assets; }
            "ProjectSearchInput" => { state.focused_input = FocusedInput::ProjectSearch; state.focus_panel = FocusPanel::Project; }
            "ConsoleSearchInput" => { state.focused_input = FocusedInput::ConsoleSearch; state.focus_panel = FocusPanel::Console; }

            "GizmoMoveBtn" => { state.skin2d.brush.exit(); crate::tile_palette::deactivate_tool(state, "Tool changed"); state.set_rect_tool(false); state.gizmo_mode = GizmoMode::Translate; }
            "GizmoRotBtn" if crate::gizmo_drag::block_multi_transform_tool(state) => {},
            "GizmoRotBtn" => { state.skin2d.brush.exit(); crate::tile_palette::deactivate_tool(state, "Tool changed"); state.set_rect_tool(false); state.gizmo_mode = GizmoMode::Rotate; }
            "GizmoScaleBtn" if crate::gizmo_drag::block_multi_transform_tool(state) => {},
            "GizmoScaleBtn" => { state.skin2d.brush.exit(); crate::tile_palette::deactivate_tool(state, "Tool changed"); state.set_rect_tool(false); state.gizmo_mode = GizmoMode::Scale; }
            "ToggleGridBtn" => state.show_grid = !state.show_grid,
            "CamPreset_Persp" => state.set_camera_preset(None, app),
            "game_view" => sync_focus_panel_from_tab(state, "game_view"),
            "scene_view" => {
                if !state.multi_selected() && !self.space_held && !self.modifiers.alt_key() && crate::nav_actions::pick(state, app, self.cursor_px, rect, self.modifiers.shift_key(), self.modifiers.control_key(), renderer.as_deref()) { return; } else if !state.multi_selected() && !self.space_held && !self.modifiers.alt_key() && self.active_drag.is_none() && joint_handle.is_none()
                    && crate::inspector_panel::line_renderer_2d::scene::press(state, app, self.cursor_px, rect, self.modifiers.shift_key())
                {
                    crate::inspector_panel::line_renderer_2d::scene::reveal_selection(state, tree);
                    if crate::physics_2d::buoyancy_draft_active(state) { crate::keyboard::finish_text_focus(state, app); }
                } else { self.press_scene_view(state, app, rect, joint_handle.as_deref(), renderer.as_deref()); }
                crate::inspector_particle_2d::finish_limit_focus(state, app);
            }
            other => route_dynamic_click(other, dbl, state, app, renderer),
        }
    }
}
