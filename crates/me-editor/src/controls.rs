//! Interactive input controller for the Unity-aligned native editor:
//! - True recursive Dock tab drag-and-drop (5-zone split/merge + float detach), dynamic splitters, floating window move/resize
//! - Zero-blind-spot right-click routing across Project, Hierarchy, Scene (click vs orbit drag), Inspector components, Dock tabs, Console
//! - Cascading submenu hover-open + top menu bar hover-switch
//! - Interactive 3D Preview orbit/zoom + Transform/UV drag scrub + Gizmo ray picking.

#[path = "tile_brush.rs"]
pub(crate) mod tile_brush;
pub(crate) mod terrain_brush;
mod drag;
mod mouse_button;
mod chat_drop;
mod animator_graph;
mod sprite_asset;
pub(crate) mod material_drop;
mod sprite_preview;
mod wheel;
mod window;
mod weight_brush;
mod camera_fly;
mod particle_input;
#[path = "scene_2d_gizmo_input.rs"]
pub(crate) mod scene_2d_gizmo_input;

use crate::asset_db::material_inspector;
use crate::control_actions::apply_slider_value;
pub use crate::controls_ctx::hover_name;
use crate::controls_ctx::{
    apply_anim_node_drag, apply_timeline_key_drag,
    compute_dock_drop, update_menu_hover,
};
use crate::gizmo_drag::update_gizmo_hover;
use crate::inspector_actions::material;
use crate::state::{
    DockDragPreview, EditorState, FocusPanel, FocusedInput, OpenMenu,
};
use me_app::App;
use me_base::Vec3;
use me_render::SceneRenderer;
use me_ui::pointer::PointerAction;
use me_ui::{SplitAxis, UiRect, UiTree};
use std::collections::HashSet;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) use drag::ActiveDrag;

#[derive(Clone, Debug)]
pub(crate) enum InspectorDrag {
    InspectorScroll { tab_id: String, grab_offset: f32 },
    PreviewResize { start_y: f32, start_h: f32 },
    InspectorLabelSplit { start_x: f32, panel_w: f32, start_ratio: f32 },
    CompReorder { trigger: String, start_y: f32, active: bool },
}

pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub(crate) fly_keys: HashSet<KeyCode>,
    pub fly_speed: f32,
    pub space_held: bool,
    pub(crate) editor_shortcut_keys: HashSet<KeyCode>,
    pub(crate) active_drag: Option<ActiveDrag>,
    pub(crate) inspector_drag: Option<InspectorDrag>,
    ignored_button_releases: HashSet<MouseButton>,
    pub(crate) editor_touch: bool,
    game_transport_left_held: bool,
    tile_brush_left_held: bool,
    weight_brush_left_held: bool,
    tile_brush_has_pointer: bool,
    pub(crate) value_scrub_dragging: bool,
    pub(crate) value_scrub_origin_y: Option<f32>,
    pub(crate) transform_scrub_well: Option<([f32; 2], bool)>,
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
            inspector_drag: None,
            ignored_button_releases: HashSet::new(),
            editor_touch: false,
            game_transport_left_held: false,
            tile_brush_left_held: false,
            weight_brush_left_held: false,
            tile_brush_has_pointer: false,
            value_scrub_dragging: false,
            value_scrub_origin_y: None,
            transform_scrub_well: None,
        }
    }
}

// Compare physical pointer positions, never the distance of a single event.
// Recheck on release too: other overlays can consume motion before the fly handler.
fn scene_rmb_dragged(start: [f32; 2], at: [f32; 2]) -> bool {
    (at[0] - start[0]).hypot(at[1] - start[1]) >= 3.0
}

impl EditorInputController {
    pub(crate) fn dock_tab_captured(&self) -> bool {
        matches!(self.active_drag, Some(ActiveDrag::DockTab { .. }))
    }

    pub(crate) fn mask_softness_pointer(&mut self, tree: &UiTree, button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
        self.canvas_scalar_pointer(tree, button, event, state, app)
    }

    pub(crate) fn mask_softness_drag(&self) -> bool {
        self.canvas_scalar_drag()
    }

    pub(crate) fn cancel_dock_tab(&mut self, state: &mut EditorState) -> bool {
        if !self.dock_tab_captured() { return false; }
        self.active_drag = None;
        state.last_click = None;
        state.dock_drag = None;
        self.ignored_button_releases.insert(MouseButton::Left);
        true
    }

    fn update_dock_tab(&mut self, state: &mut EditorState) {
        let Some(ActiveDrag::DockTab { src_path, src_idx, tab_id, start_pos, active }) = &mut self.active_drag else { return };
        let [x, y] = self.cursor_px;
        let Some(tab) = state.dock.get_tab(src_path, *src_idx).filter(|tab| tab.id == *tab_id) else {
            self.cancel_dock_tab(state);
            return;
        };
        if state.dock.maximized.is_some() || crate::modal_windows::blocks_workspace(state) || !x.is_finite() || !y.is_finite() {
            self.cancel_dock_tab(state);
            return;
        }
        *active |= (x - start_pos[0]).hypot(y - start_pos[1]) > 6.5;
        if !*active {
            state.dock_drag = None;
            return;
        }
        state.last_click = None;
        let (target, float_drop) = compute_dock_drop(state, x, y);
        state.dock_drag = Some(DockDragPreview {
            src_path: src_path.clone(),
            src_idx: *src_idx,
            label: tab.title,
            cursor: [x, y],
            target,
            float_drop,
        });
    }

    fn release_dock_tab(&mut self, state: &mut EditorState) {
        // Layout and cursor may have changed since the last captured motion event.
        self.update_dock_tab(state);
        self.ignored_button_releases.remove(&MouseButton::Left);
        self.active_drag = None;
        let Some(preview) = state.dock_drag.take() else { return };
        let path = &preview.src_path;
        if let Some((dst_path, _, zone)) = preview.target {
            if state.dock.dock_drop(path, preview.src_idx, &dst_path, zone) {
                state.layout = crate::state::EditorLayout::Custom;
                state.log("INFO", format!("Docked '{}' -> {zone:?}", preview.label));
            }
        } else if preview.float_drop {
            let pos = if state.native_docks.enabled() {
                state.native_docks.detach_position(self.cursor_px)
            } else {
                [self.cursor_px[0].max(24.0), self.cursor_px[1].max(48.0)]
            };
            // Moving the last tab on the desktop must retain the OS window and its size.
            if state.native_docks.enabled()
                && let Some(wid) = path.strip_prefix('f').and_then(|s| s.strip_suffix("_r")).and_then(|s| s.parse::<u64>().ok())
                && let Some(window) = state.dock.floating.iter_mut().find(|w| w.window_id == wid)
                && matches!(&window.root, me_ui::DockNode::Tabs { tabs, .. } if tabs.len() == 1)
            {
                window.position = pos;
                window.desktop_position = None;
                state.layout = crate::state::EditorLayout::Custom;
                return;
            }
            if state.dock.float_existing_tab(path, preview.src_idx, pos, [460.0, 320.0]).is_some() {
                state.layout = crate::state::EditorLayout::Custom;
                state.log("INFO", format!("Detached '{}' to Floating Window", preview.label));
            }
        }
    }

    pub(crate) fn cancel_stale_canvas_picker(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        let cancelled = crate::color_picker::cancel_stale_canvas_picker(app, state);
        if cancelled && matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if id.starts_with("Slider_Color")) {
            self.active_drag = None;
        }
        cancelled
    }

    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        self.handle_cursor_moved_with_hover(x, y, tree, None, state, app);
    }

    pub(crate) fn handle_cursor_moved_with_hover(&mut self, x: f32, y: f32, tree: Option<&UiTree>, hovered: Option<&str>, state: &mut EditorState, app: &mut App) {
        let [dx, dy] = [x - self.cursor_px[0], y - self.cursor_px[1]];
        self.cursor_px = [x, y];
        if crate::surface_preview::graph::active(state) {
            state.hovered = hovered.map(str::to_owned).unwrap_or_else(|| tree.map(|tree| hover_name(tree, x, y)).unwrap_or_default());
            crate::surface_preview::graph::input::motion(tree, self.cursor_px, state);
            return;
        }
        state.tools.gpu_profiler.set_timeline_pointer(self.cursor_px);
        let first_thumb_move = match &mut self.active_drag {
            Some(ActiveDrag::Slider { thumb, .. }) => {
                if thumb.as_ref().is_some_and(|grab| !grab.moved(x, state)) { return; }
                thumb.take().is_some()
            }
            Some(ActiveDrag::CanvasField(_, thumb_x)) => {
                if *thumb_x == Some(x) { return; }
                *thumb_x = None;
                false
            }
            _ => false,
        };
        if self.dock_tab_captured() {
            self.update_dock_tab(state);
            return;
        }
        self.cancel_stale_canvas_picker(state, app);
        if let Some(ActiveDrag::HierarchyScroll(drag)) = self.active_drag {
            if crate::modal_windows::blocks_workspace(state) || !drag.motion(tree, state, y) {
                self.active_drag = None;
            }
            return;
        }
        if let Some(drag) = self.inspector_drag.clone() {
            if crate::modal_windows::blocks_workspace(state) {
                state.inspector_pro.comp_drag = None;
                self.inspector_drag = None;
                return;
            }
            match drag {
                InspectorDrag::InspectorScroll { tab_id, grab_offset } => {
                    if let Some(tree) = tree {
                        crate::panels::inspector_scroll::drag(tree, state, &tab_id, y, grab_offset);
                    }
                }
                InspectorDrag::PreviewResize { start_y, start_h } => {
                    state.inspector_pro.set_preview_height(start_h + (start_y - y));
                }
                InspectorDrag::InspectorLabelSplit { start_x, panel_w, start_ratio } => {
                    state.inspector_pro.set_label_ratio(start_ratio + (x - start_x) / panel_w.max(1.0));
                }
                InspectorDrag::CompReorder { trigger, start_y, active } => {
                    let now_active = active || (y - start_y).abs() >= 6.0;
                    if now_active {
                        let insert_before = tree.and_then(|t| {
                            crate::inspector_pro::actions::resolve_comp_reorder_target(t, state, &trigger, y)
                        });
                        state.inspector_pro.comp_drag = Some(crate::inspector_pro::state_ext::CompDragState {
                            trigger: trigger.clone(),
                            insert_before,
                        });
                    }
                    self.inspector_drag = Some(InspectorDrag::CompReorder { trigger, start_y, active: now_active });
                }
            }
            return;
        }
        if crate::modal_windows::blocks_workspace(state) {
            state.asset_preview.release();
            crate::project_panel::marquee::cancel(state);
            state.hovered = hovered.map(str::to_owned).unwrap_or_else(|| tree.map(|tree| hover_name(tree, x, y)).unwrap_or_default());
            return;
        }
        if crate::code_editor::motion(state, tree, self.cursor_px) { return; }
        if crate::name_edit::motion(state, tree, self.cursor_px) || crate::inspector_2d::text_edit::motion(state, tree, self.cursor_px) { return; }
        if crate::project_panel::marquee::motion(tree, state, self.cursor_px) { return; }
        // Do not route a captured Scene drag to the Game viewport under the pointer.
        if let Some(ActiveDrag::Rect(drag @ crate::rect_tool::RectDrag::Sprite { .. })) = &self.active_drag {
            self.move_rect_drag(drag.clone(), [x, y], tree, state, app);
            return;
        }
        if self.move_gizmo_to_cursor(state, app) { return; }
        if let Some(ActiveDrag::ScrubTransform(drag)) = self.active_drag.as_mut() {
            if let Some(([start_x, start_y], active)) = self.transform_scrub_well.as_mut() {
                let adx = (x - *start_x).abs();
                let ady = (y - *start_y).abs();
                if !*active {
                    if adx >= 6.0 && adx > ady * 1.5 {
                        *active = true;
                    } else {
                        return;
                    }
                }
            }
            let (shift, alt, ctrl) = (self.modifiers.shift_key(), self.modifiers.alt_key(), self.modifiers.control_key());
            if state.code.debugger.paused.is_some() || !drag.preview_with_modifiers(state, app, x, shift, alt, ctrl) {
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
        if state.code.debugger.paused.is_some() || self.motion_polygon_vertices(tree, state, app) { return; }
        if crate::inspector_panel::line_renderer_2d::scene::motion(state, app, tree, self.cursor_px,
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key(), self.modifiers.shift_key()) { return; }
        if crate::nav_actions::scrub_motion(state, x, self.modifiers.shift_key()) || crate::inspector_panel::trail::motion(state, x) || crate::inspector_image_fill::gradient::motion(state, x) { return; }
        if crate::inspector_virtual_camera_2d::motion(state, x) || crate::inspector_camera_stack_2d::motion(state, self.cursor_px) || crate::inspector_graphic_effects::pointer_move(state, app, x) { return; }
        if crate::inspector_components::physics_3d::joint_tool::motion(state, app, self.cursor_px, self.modifiers.control_key(), self.modifiers.shift_key()) || crate::physics_2d::joints_gizmo::motion(state, app, self.cursor_px, self.modifiers.shift_key()) { return; }
        if crate::inspector_panel::tile_inspector_actions::input::motion(state, tree, self.cursor_px) { return; }
        if crate::state::audio::input::update_drag(state, app, x) { return; }
        if state.canvas_nav.pick.is_some() { state.canvas_nav.cursor = tree.and_then(|tree| crate::canvas_nav_gizmos::scene_point(tree, [x, y])); }
        if self.move_sprite_preview(state) { return; }
        if crate::inspector_panel::script_actions::move_scrub_with_mods(state, app, x, self.modifiers.shift_key(), self.modifiers.alt_key(), self.modifiers.control_key()) { return; }
        if let Some((field, base_val, start_x)) = state.inspector_pro.value_scrub.clone() {
            let delta = x - start_x;
            let crossed = if let Some(start_y) = self.value_scrub_origin_y {
                let dy = (y - start_y).abs();
                delta.abs() >= 6.0 && delta.abs() > dy * 1.5
            } else {
                delta.abs() >= 3.0
            };
            if self.value_scrub_dragging || crossed {
                if !self.value_scrub_dragging {
                    self.value_scrub_dragging = true;
                    crate::prefab_input::begin(state, app);
                }
                if state.focused_input == FocusedInput::InspectorNumber {
                    crate::name_edit::clear(state);
                    state.focused_input = FocusedInput::None;
                    state.numeric_field = None;
                    state.numeric_draft.clear();
                    state.canvas_replace_draft = false;
                }
                let bare = field.strip_prefix("Scrub_").unwrap_or(&field);
                if crate::inspector_actions::transforms::Axis::parse(bare).is_some() {
                    crate::inspector_actions::fields::scrub_numeric_field_delta(
                        state,
                        app,
                        &field,
                        base_val,
                        delta,
                        self.modifiers.shift_key(),
                        self.modifiers.alt_key(),
                        self.modifiers.control_key(),
                    );
                } else {
                    let mult = if self.modifiers.alt_key() {
                        10.0
                    } else if self.modifiers.shift_key() {
                        0.1
                    } else {
                        1.0
                    };
                    let step = crate::inspector_actions::fields::scrub_step(bare);
                    let raw = base_val + delta * step * mult;
                    let whole = crate::inspector_actions::fields::whole_number(bare);
                    let next = if self.modifiers.control_key() {
                        let snap = if whole { 1.0 } else { 0.1 };
                        (raw / snap).round() * snap
                    } else if whole {
                        raw.round()
                    } else {
                        raw
                    };
                    if next.is_finite() {
                        crate::inspector_actions::fields::set(state, app, bare, next, false);
                    }
                }
                return;
            }
        }
        if crate::inspector_particle_2d::pointer_move([x, y], state) { return; }
        if state.sprite_normal_preview.point(self.cursor_px) || crate::inspector_2d::inspector_sprite_shape_2d::fields::Slider::motion(state, app, self.cursor_px[0]) || self.motion_scene_handles(state, app) { return; }
        if state.tools.terrain_brush.dragging() && terrain_brush::drag(state, app, tree, self.cursor_px) { return; }
        if self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key() && state.tools.terrain_brush.active() {
            terrain_brush::update_hover(state, app, tree, self.cursor_px);
        }
        self.tile_brush_has_pointer = true;
        if self.active_drag.is_some() || self.space_held {
            state.tile_brush.pointer_left();
        } else if state.tile_brush.mode().is_some() {
            let captured = state.tile_brush.captured();
            tile_brush::update_hover(state, app, tree, self.cursor_px);
            if captured { return; }
        }
        if let Some(t) = tree {
            if state.open_menu != OpenMenu::None { update_menu_hover(t, x, y, state); }
            if !self.editor_touch && !self.canvas_range_drag(state) && state.skin_ui.draft.is_none()
                && !matches!(self.active_drag, Some(ActiveDrag::TimelineMarquee | ActiveDrag::TimelineKey { group: true, .. }))
            {
                let routed = match hovered {
                    Some(name) => state.game_pointer_with_hover(t, self.cursor_px, PointerAction::Move, name),
                    None => state.game_pointer(t, self.cursor_px, PointerAction::Move),
                };
                if routed { return; }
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
            ActiveDrag::PreviewLightOrbit => {
                state.preview_light_yaw += dx * 0.015;
                state.preview_light_pitch = (state.preview_light_pitch + dy * 0.015).clamp(-1.35, 1.35);
            }
            ActiveDrag::Gizmo(_) | ActiveDrag::ScrubTransform(_) | ActiveDrag::HierarchyScroll(_) => return, // Already handled above.
            ActiveDrag::Mask(drag) => crate::canvas_clip_gizmos::update(&drag, [x, y], app),
            ActiveDrag::OneWay(drag) => drag.update(x, state, app),
            ActiveDrag::CanvasField(drag, _) => drag.update_from_pointer(x, self.modifiers.shift_key(), state, app),
            ActiveDrag::Rect(drag) => self.move_rect_drag(drag, [x, y], tree, state, app),
            ActiveDrag::AudioAsset { source, mut pointer } => {
                pointer.motion(tree, self.cursor_px, state, app);
                self.active_drag = Some(ActiveDrag::AudioAsset { source, pointer });
            }
            ActiveDrag::SpriteAsset { start, moved, path, key, folder, .. } => {
                let crossed = moved || (x - start[0]).hypot(y - start[1]) >= 5.0;
                crate::physics_2d::material::drag_hover(state, app, tree, self.cursor_px, crossed.then_some(path.as_path()));
                if let Some(ActiveDrag::SpriteAsset { moved, .. }) = &mut self.active_drag { *moved = crossed; }
                material_drop::hover(state, tree.filter(|_| crossed), self.cursor_px);
                crate::inspector_panel::tile_inspector_actions::input::drag_hover(state, tree, self.cursor_px, (crossed && !folder).then_some(path.as_path())); crate::render_texture_actions::drag_hover(state, tree, self.cursor_px, crossed.then_some(path.as_path())); crate::inspector_2d::inspector_sprite_shape_2d::sprites::refresh_drop(state, tree, self.cursor_px, crossed.then_some(path.as_path()), key);
                if let Some(tree) = tree.filter(|_| crossed && !folder) { crate::inspector_particle_2d::flipbook_actions::drag_hover(state, app, &hover_name(tree, x, y), &path, key); } else { crate::inspector_particle_2d::flipbook_actions::cancel_drag(state); }
            }
            ActiveDrag::SpriteSlice(_) | ActiveDrag::SpritePreviewPan(_) => {}
            ActiveDrag::BoneRotate(mut drag) => {
                drag.motion(state, app, [x, y], self.modifiers.shift_key());
                self.active_drag = Some(ActiveDrag::BoneRotate(drag));
            }
            ActiveDrag::Timeline2d(drag) => crate::timeline_2d_actions::move_pointer(drag, [x, y], state),
            ActiveDrag::HierReparent { entity, stable_id, start, mut active, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click } => {
                if !active && (y - start[1]).hypot(x - start[0]) >= 5.0 {
                    active = true;
                    crate::hierarchy_reparent::begin(state, app, entity);
                    self.active_drag = Some(ActiveDrag::HierReparent { entity, stable_id, start, active, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click });
                }
                if active
                    && let Some(t) = tree
                {
                    let over = hover_name(t, x, y);
                    crate::inspector_ik2d::hover_target(state, app, Some(&over), entity); state.camera_follow.drop_hover = over == crate::inspector_camera_follow_2d::PICK;
                    crate::hierarchy_reparent::track(t, state, app, [x, y]);
                }
            }
            ActiveDrag::DockTab { .. } => self.update_dock_tab(state),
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
            ActiveDrag::LeftSplitV { origin_y, available } => {
                state.left_split_ratio = ((y - origin_y) / available).clamp(0.2, 0.8);
            }
            ActiveDrag::ScrubUv { owner, kind, start_x, initial } => {
                let (shift, alt, ctrl) = (self.modifiers.shift_key(), self.modifiers.alt_key(), self.modifiers.control_key());
                let mult = if alt { 10.0 } else if shift { 0.1 } else { 1.0 };
                let raw_px = x - start_x;
                if let Some(owner) = owner {
                    if owner.valid(state) {
                        let delta = if raw_px.abs() < 3.0 { 0.0 } else { raw_px * 0.01 * mult };
                        crate::inspector_actions::fields::scrub_uv_with_modifiers(state, app, &kind, initial, delta, ctrl);
                    } else {
                        crate::prefab_input::finish(app, state, false);
                        self.active_drag = None;
                    }
                } else {
                    let scaled = if raw_px.abs() < 3.0 { 0.0 } else { raw_px * mult };
                    material::scrub_uv(state, app, &kind, scaled);
                }
            }
            ActiveDrag::LocalizationParam(drag) => drag.update(app, x),
            ActiveDrag::Slider { id, rect, .. } => {
                if material::owns_slider(state, &id) && !material::dragging(state) && !material_inspector::dragging(state) && !(first_thumb_move && state.prefab_drag.is_some()) {
                    self.active_drag = None;
                    return;
                }
                let timeline = id == "Slider_TlClipDur";
                let animator = id.starts_with("Slider_Anim") && id != crate::animator_override_layers::SLIDER;
                let draft = crate::legacy_animation::is_dragging(state) || animator && state.animator2d.drag_before.is_some();
                if !state.is_playing && (timeline || animator) && !draft {
                    self.active_drag = None;
                    return;
                }
                if !crate::color_picker::valid_canvas_drag(state) {
                    crate::color_picker::finish_input_color_drag(app, state, false);
                    self.active_drag = None;
                } else if !material_inspector::changed_target(state) {
                    apply_slider_value(&id, crate::audio_mixer_input::slider_fraction(&id, rect, [x, y]), state, app);
                }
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
            ActiveDrag::TimelineTangent(drag) => drag.motion([x, y], state, app),
            ActiveDrag::TimelineMarquee => crate::legacy_animation::move_marquee(state, [x, y]),
            ActiveDrag::TimelineKey { key, start, lane_w, channel, group } => {
                let channel = channel.map(|(axis, rate)| (axis, if self.modifiers.shift_key() { rate * 0.1 } else { rate }));
                apply_timeline_key_drag(key, [x - start[0], y - start[1]], lane_w, channel, group, state, app);
            }
            ActiveDrag::AnimNode { owner, state_idx, start_cursor, start_pos } => {
                if state.inspected_entity() != Some(owner) || (state.animator2d.drag_before.is_none() && !crate::legacy_animation::is_dragging(state)) {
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
            self.ignored_button_releases.insert(MouseButton::Left);
            state.last_click = None;
            state.project_split.cancel();
        }
    }
}

#[cfg(test)]
mod dock_capture_tests {
    use super::*;
    use me_ui::{DockNode, DockTab};

    fn begin() -> (EditorInputController, EditorState) {
        let mut state = EditorState::default();
        state.dock.main = DockNode::Tabs {
            tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("project", "Project", true)],
            active: 1,
        };
        state.dock.floating.clear();
        state.dock.maximized = None;
        let controls = EditorInputController {
            active_drag: Some(ActiveDrag::DockTab {
                src_path: "r".into(), src_idx: 1, tab_id: "project".into(), start_pos: [50.0, 10.0], active: false,
            }),
            cursor_px: [50.0, 10.0],
            ..Default::default()
        };
        (controls, state)
    }

    #[test]
    fn cursor_leave_keeps_capture_and_release_rechecks_the_final_position() {
        let (mut controls, mut state) = begin();
        let mut app = crate::build_editor_app(true);
        let tree = UiTree::new();
        state.dock_leaf_rects.borrow_mut().push(("r".into(), UiRect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 }));
        controls.handle_cursor_moved(200.0, 160.0, Some(&tree), &mut state, &mut app);
        assert!(state.dock_drag.as_ref().unwrap().target.is_some());
        controls.handle_window_cursor_left(&mut state, &mut app);
        assert!(controls.dock_tab_captured());
        controls.cursor_px = [-130.0, -40.0];
        controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(!controls.dock_tab_captured() && state.dock_drag.is_none());
        assert_eq!(state.dock.floating.len(), 1);
        assert_eq!(state.dock.floating[0].position, [24.0, 48.0]); // In-editor fallback.
    }

    #[test]
    fn stale_or_maximized_source_cannot_detach_a_different_tab() {
        for maximize in [false, true] {
            let (mut controls, mut state) = begin();
            controls.cursor_px = [-120.0, 90.0];
            controls.update_dock_tab(&mut state);
            assert!(state.dock_drag.is_some());
            if maximize {
                state.dock.maximized = state.dock.get_tab("r", 0);
            } else if let DockNode::Tabs { tabs, .. } = &mut state.dock.main {
                tabs.swap(0, 1);
            }
            controls.release_dock_tab(&mut state);
            assert_eq!(state.dock.total_main_tabs(), 2);
            assert!(state.dock.floating.is_empty() && state.dock_drag.is_none() && !controls.dock_tab_captured());
        }
    }

    #[test]
    fn escape_and_focus_loss_cancel_before_mouse_release() {
        let mut app = crate::build_editor_app(true);
        for escape in [true, false] {
            let (mut controls, mut state) = begin();
            controls.handle_cursor_moved(-110.0, 300.0, None, &mut state, &mut app);
            assert_eq!(state.dock_drag.as_ref().unwrap().cursor, [-110.0, 300.0]);
            if escape {
                let key = crate::keyboard::EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None };
                controls.route_key(key, &mut state, &mut app, None);
            } else {
                controls.handle_window_focus_lost(&mut state, &mut app);
            }
            assert!(state.dock_drag.is_none() && !controls.dock_tab_captured());
            controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &UiTree::new(), &mut state, &mut app, None);
            assert_eq!(state.dock.total_main_tabs(), 2);
            assert!(state.dock.floating.is_empty());
        }
    }

    #[test]
    fn value_scrub_commits_single_undo_and_escape_or_blur_rolls_back() {
        use me_ecs::LocalTransform;
        use me_render::DirectionalLight;
        use me_scene::TransactionLog;

        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let e = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight { intensity: 2.0, ..Default::default() })).id();
        state.select_entity(Some(e), &app);
        let tree = UiTree::new();

        // 20 horizontal mouse moves -> 0 Undo commits during drag, 1 Undo batch on release.
        let h0 = app.world.resource::<TransactionLog>().undo_len();
        let mut controls = EditorInputController { cursor_px: [100.0, 50.0], ..Default::default() };
        state.inspector_pro.value_scrub = Some(("Slider_DirLightIntensity_Val".into(), 2.0, 100.0));
        for step in 1..=20 {
            controls.handle_cursor_moved(100.0 + step as f32 * 4.0, 50.0, Some(&tree), &mut state, &mut app);
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), h0);
        }
        let live_after_drag = app.world.get::<DirectionalLight>(e).unwrap().intensity;
        assert!(live_after_drag > 2.0);
        controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), h0 + 1);
        assert!(state.inspector_pro.value_scrub.is_none());
        assert!(!controls.value_scrub_dragging);
        assert!((app.world.get::<DirectionalLight>(e).unwrap().intensity - live_after_drag).abs() < 1e-4);

        // Escape restores original value with 0 Undo batches.
        let h1 = app.world.resource::<TransactionLog>().undo_len();
        let before_esc = app.world.get::<DirectionalLight>(e).unwrap().intensity;
        state.inspector_pro.value_scrub = Some(("Slider_DirLightIntensity_Val".into(), before_esc, 100.0));
        controls.cursor_px = [100.0, 50.0];
        controls.handle_cursor_moved(140.0, 50.0, Some(&tree), &mut state, &mut app);
        assert!(controls.value_scrub_dragging);
        assert!(app.world.get::<DirectionalLight>(e).unwrap().intensity > before_esc);
        let esc = crate::keyboard::EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None };
        controls.route_key(esc, &mut state, &mut app, None);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), h1);
        assert!(state.inspector_pro.value_scrub.is_none());
        assert!(!controls.value_scrub_dragging);
        assert!((app.world.get::<DirectionalLight>(e).unwrap().intensity - before_esc).abs() < 1e-4);

        // Window focus loss also restores original value with 0 Undo batches.
        state.inspector_pro.value_scrub = Some(("Slider_DirLightIntensity_Val".into(), before_esc, 100.0));
        controls.cursor_px = [100.0, 50.0];
        controls.handle_cursor_moved(140.0, 50.0, Some(&tree), &mut state, &mut app);
        assert!(controls.value_scrub_dragging);
        controls.handle_window_focus_lost(&mut state, &mut app);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), h1);
        assert!(state.inspector_pro.value_scrub.is_none());
        assert!(!controls.value_scrub_dragging);
        assert!((app.world.get::<DirectionalLight>(e).unwrap().intensity - before_esc).abs() < 1e-4);
    }
}
