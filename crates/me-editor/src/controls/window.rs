use super::{ActiveDrag, App, EditorInputController, EditorState, ElementState, MouseButton, SceneRenderer, UiTree};
use crate::state::WindowAction;

pub(super) fn title_action(state: &mut EditorState, name: &str, double: bool) -> bool {
    state.window_action = Some(match name {
        "WinMinBtn" => WindowAction::Minimize,
        "WinMaxBtn" => WindowAction::ToggleMaximize,
        "TitleDragArea" => if double { WindowAction::ToggleMaximize } else { WindowAction::Drag },
        _ => return false,
    });
    true
}

impl crate::NativeEditorRunner {
    pub(crate) fn handle_focus_lost(&mut self) {
        crate::script_hot_reload::focus_changed(&mut self.editor_state);
        self.editor_touch = None;
        self.editor_state.external_projects.release_pointer();
        self.controls.cancel_canvas_drag(&mut self.editor_state, &mut self.app);
        if self.editor_state.numeric_field.as_deref().is_some_and(crate::inspector_canvas_group_actions::is_alpha_field) {
            crate::keyboard::finish_text_focus(&mut self.editor_state, &mut self.app);
        }
        self.controls.handle_window_focus_lost(&mut self.editor_state, &mut self.app);
    }
}

impl EditorInputController {
    pub(super) fn workspace_pointer(&mut self, button: MouseButton, edge: ElementState, tree: &UiTree, state: &mut EditorState) -> bool {
        // Match suppressed presses and canceled drags with their releases, even across workspace switches.
        if self.ignored_button_releases.remove(&button) && !edge.is_pressed() { return true; }
        if !crate::surface_preview::graph::active(state) { return false; }
        crate::surface_preview::graph::input::pointer(tree, self.cursor_px, button, edge, state);
        if edge.is_pressed() && !crate::surface_preview::graph::active(state) { self.ignored_button_releases.insert(button); }
        true
    }

    pub(super) fn authoring_motion(&mut self, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) -> bool {
        let x = self.cursor_px[0];
        if crate::rig_3d::motion(state, app, tree, self.cursor_px) || crate::physics_material_2d::asset::motion(state, app, x) { return true; }
        self.move_frame_debugger_picker(tree, state);
        crate::nav_actions::link::input::motion(state, app, self.cursor_px, self.modifiers.control_key())
            || crate::inspector_2d::adaptive::motion(state, app, x)
            || crate::physics_2d::area_force::move_number_drag(state, x)
            || self.motion_sprite_shape(state, app)
            || self.ik_inspector_motion(state, app)
            || self.ik2d_motion(tree, state, app)
    }

    pub(super) fn authoring_pointer(&mut self, button: MouseButton, btn_state: ElementState, tree: &UiTree, state: &mut EditorState, app: &mut App, renderer: Option<&SceneRenderer>) -> bool {
        if crate::inspector_panel::data_asset::pointer(tree, self.cursor_px, button, btn_state, state, app) { return true; }
        if crate::physics_material_2d::asset::pointer(tree, self.cursor_px, button, btn_state, state, app) { return true; }
        if crate::rig_3d::pointer(state, app, tree, self.cursor_px, button, btn_state,
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key() && state.tile_brush.mode().is_none() && state.code.debugger.paused.is_none()
            && !crate::inspector_components::physics_3d::joint_tool::tool_active(state)) { return true; }
        if button == MouseButton::Left && btn_state.is_pressed() {
            crate::inspector_lod_group::before_press(tree, self.cursor_px, state, app);
        }
        if btn_state == ElementState::Released && self.release_frame_debugger(button, tree, state) { return true; }
        if button == MouseButton::Left && !btn_state.is_pressed() && crate::inspector_2d::adaptive::release(state, app, self.cursor_px[0]) { return true; }
        if button == MouseButton::Left && !btn_state.is_pressed() && crate::physics_2d::area_force::finish_number_drag(state, app, self.cursor_px[0]) { return true; }
        if crate::nav_actions::link::input::pointer(state, app, tree, self.cursor_px, button, btn_state,
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key() && state.tile_brush.mode().is_none() && state.code.debugger.paused.is_none(),
            renderer) { return true; }
        self.button_sprite_shape(tree, state, app, button, btn_state) || self.ik_inspector_pointer(button, btn_state, tree, state, app) || self.ik2d_pointer(button, btn_state, tree, state, app)
    }

    pub(super) fn move_rect_drag(&mut self, mut drag: crate::rect_tool::RectDrag, cursor: [f32; 2], tree: Option<&me_ui::UiTree>, state: &EditorState, app: &mut App) {
        let viewport = tree.and_then(|tree| crate::workspace::find_rect(tree, "scene_view"));
        self.active_drag = crate::rect_tool::update_with_alt(&mut drag, cursor, self.modifiers.shift_key(), self.modifiers.control_key(), self.modifiers.alt_key(), state, app, viewport)
            .then_some(super::ActiveDrag::Rect(drag));
    }

    pub(crate) fn refresh_scene_drags(&mut self, state: &mut EditorState, app: &mut App, tree: &me_ui::UiTree) -> bool {
        crate::rig_3d::refresh(state, app, tree);
        self.refresh_rect_drag(state, app, tree)
    }

    pub(crate) fn refresh_rect_drag(&mut self, state: &EditorState, app: &mut App, tree: &me_ui::UiTree) -> bool {
        let Some(super::ActiveDrag::Rect(drag)) = &self.active_drag else { return false };
        let viewport = crate::workspace::find_rect(tree, "scene_view");
        if viewport.is_some() && !crate::rect_tool::invalidated(drag, state, app, viewport) { return false; }
        self.cancel_rect_drag(state, app)
    }

    pub(crate) fn cancel_rect_drag(&mut self, state: &EditorState, app: &mut App) -> bool {
        let Some(super::ActiveDrag::Rect(drag)) = &self.active_drag else { return false };
        crate::rect_tool::cancel(drag, state, app);
        self.active_drag = None;
        true
    }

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

    pub(crate) fn cancel_one_way_drag(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if matches!(self.active_drag, Some(super::ActiveDrag::OneWay(_))) { self.active_drag = None; }
        crate::physics_2d::finish_one_way_drag(state, app, false)
    }

    pub(crate) fn cancel_canvas_field_drag(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        use crate::controls::ActiveDrag;
        if !matches!(self.active_drag, Some(ActiveDrag::CanvasField(..))) { return false; }
        if let Some(ActiveDrag::CanvasField(drag, _)) = self.active_drag.take() { drag.finish(self.cursor_px[0], false, state, app, false); }
        true
    }

    pub(crate) fn ignore_left_release(&mut self) {
        self.ignored_button_releases.insert(MouseButton::Left);
    }

    pub(crate) fn finish_value_scrub(&mut self, state: &mut EditorState, app: &mut App, commit: bool) -> bool {
        let was_scrub = state.inspector_pro.value_scrub.take().is_some();
        let was_dragging = std::mem::take(&mut self.value_scrub_dragging);
        self.value_scrub_origin_y = None;
        if was_dragging {
            crate::prefab_input::finish(app, state, commit);
            state.inspector_pro.bump_cache();
            return true;
        }
        was_scrub && !commit
    }

    pub(crate) fn finish_transform_scrub(&mut self, state: &mut EditorState, app: &mut App, commit: bool) {
        let scrub_well = self.transform_scrub_well.take();
        if !matches!(self.active_drag, Some(ActiveDrag::ScrubTransform(_))) { return; }
        if let Some(ActiveDrag::ScrubTransform(drag)) = self.active_drag.take() {
            if commit && state.code.debugger.paused.is_none() {
                let finish_x = match scrub_well {
                    Some(([start_x, _], false)) => start_x,
                    _ => self.cursor_px[0],
                };
                drag.finish_with_modifiers(state, app, finish_x, self.modifiers.shift_key(), self.modifiers.alt_key(), self.modifiers.control_key());
            } else if drag.restore(app) {
                state.sync_after_scene_edit(app);
            }
        }
    }

    pub(crate) fn cancel_timeline_preview_scrub(&mut self) {
        if matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if matches!(id.as_str(), "Slider_TlPreview" | "Slider_TlScrub")) {
            self.active_drag = None;
            self.ignored_button_releases.insert(MouseButton::Left);
        }
    }

    pub(crate) fn handle_window_focus_lost(&mut self, state: &mut EditorState, app: &mut App) {
        crate::agent_panel::approval_keys::clear(state);
        crate::surface_preview::graph::blur(state);
        self.cancel_dock_tab(state);
        if crate::name_edit::id(state.focused_input).is_some() { crate::keyboard::finish_text_focus(state, app); }
        crate::inspector_2d::text_edit::finish(state, app);
        crate::inspector_panel::data_asset::cancel(state);
        crate::physics_material_2d::asset::cancel(state, app);
        crate::state::snap_step::cancel(state);
        crate::project_panel::marquee::cancel(state);
        self.cancel_rect_drag(state, app);
        self.finish_gizmo_drag(state, app, false);
        self.finish_transform_scrub(state, app, false);
        self.finish_value_scrub(state, app, false);
        if crate::inspector_actions::material::dragging(state) {
            crate::inspector_actions::material::cancel(state, app);
            self.active_drag = None;
        }
        if state.focused_input == crate::state::FocusedInput::InspectorNumber
            && state.numeric_field.as_deref().is_some_and(|field| crate::insp_widgets::is_transform_axis(field)
                || crate::inspector_actions::material::uv_field(field)) {
            crate::keyboard::finish_text_focus(state, app);
        }
        crate::inspector_actions::clear_stale_number_draft(state);
        self.cancel_camera_fly();
        if self.ignored_button_releases.contains(&MouseButton::Left)
            && matches!(self.active_drag, Some(ActiveDrag::Pan { .. } | ActiveDrag::SceneAltZoom | ActiveDrag::AnimRmb { .. }))
        {
            self.active_drag = None;
        }
        self.cancel_project_split(state);
        if matches!(self.active_drag, Some(ActiveDrag::HierarchyScroll(_))) { self.active_drag = None; }
        state.inspector_pro.pressed_node = None;
        if let Some(drag) = self.inspector_drag.take() {
            match drag {
                super::InspectorDrag::CompReorder { .. } => state.inspector_pro.comp_drag = None,
                super::InspectorDrag::PreviewResize { start_h, .. } => state.inspector_pro.set_preview_height(start_h),
                super::InspectorDrag::InspectorLabelSplit { start_ratio, .. } => state.inspector_pro.set_label_ratio(start_ratio),
                super::InspectorDrag::InspectorScroll { .. } => {}
            }
        }
        state.asset_preview.release();
        crate::color_picker::wheel::blur(state, app);
        if crate::preview_lighting::finish(state, app, crate::preview_lighting::Gesture::Slider, false) {
            self.active_drag = None;
        }
        if let Some(p) = state.tools.tl_preview.as_mut() { p.running = false; }
        self.cancel_timeline_preview_scrub();
        if crate::color_picker::finish_input_color_drag(app, state, false) || matches!(self.active_drag, Some(ActiveDrag::ScrubUv { .. })) { self.active_drag = None; }
        self.cancel_one_way_drag(state, app);
        if crate::physics_2d::has_one_way_draft(state) { crate::keyboard::finish_text_focus(state, app); }
        state.tools.frame_dbg.pixel_history.cancel_pick();
        if matches!(self.active_drag, Some(super::ActiveDrag::FrameDebugPick { .. } | super::ActiveDrag::FrameDebugPan { .. })) { self.active_drag = None; }
        crate::nav_actions::link::input::finish_drag(state, app, false);
        crate::nav_actions::link::input::finish_draft(state, app, false, false);
        state.nav.link.direction = None;
        crate::inspector_2d::adaptive::cancel(state);
        crate::physics_2d::area_force::cancel_number_drag(state);
        crate::scene_ik2d_overlay::finish(state, app, false);
        state.ik2d_hover = None;
        self.cancel_ik_inspector(state, app);
        crate::state::audio::overlay::gizmos::finish(state, app, false);
        crate::state::audio::overlay::gizmos::pointer_left(state);
        state.input_actions.focus_lost();
        if crate::legacy_animation::cancel_drag(state) { self.active_drag = None; }
        crate::animator_override_layers::cancel_draft(state);
        crate::animator_override_preview::cancel_draft(state);
        if crate::animator_override_layers::cancel_drag(state) { self.active_drag = None; }
        state.mixer.finish_drag(true, app, state.is_playing);
        state.mixer.clear_insert_drafts();
        crate::canvas_layout_actions::aspect::cancel_ratio(state);
        crate::inspector_canvas_control_actions::cancel_softness_draft(state);
        if crate::canvas_layout_actions::aspect::picked(state) { state.close_menus(); }
        // Alt-tabbing during a leave decision must not act as Cancel in an
        // Apply/Cancel popup behind the modal.
        let deciding = crate::scene_leave::blocking(state) || matches!(state.active_modal,
            crate::state::ActiveModal::QuickSearch | crate::state::ActiveModal::SceneOpen | crate::state::ActiveModal::SceneSaveAs | crate::state::ActiveModal::AssetTransfer);
        crate::polygon_vertices::blur(state);
        crate::inspector_panel::line_renderer_2d::scene::blur(state);
        if !deciding || !crate::inspector_camera_stack_2d::mask_changed(state) { crate::inspector_camera_stack_2d::cancel(state); }
        crate::inspector_virtual_camera_2d::reset(state);
        crate::inspector_lod_group::blur_number(state, app);
        if !deciding || state.open_menu != crate::state::OpenMenu::ColorPicker {
            if crate::inspector_panel::trail::blur(state, app) { self.active_drag = None; }
            crate::inspector_image_fill::gradient::cancel(state);
            if crate::inspector_graphic_effects::cancel(state) { self.active_drag = None; }
        } else if matches!(self.active_drag, Some(super::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) {
            self.active_drag = None;
        }
        crate::rig_3d::cancel_drag(state);
        crate::rig_3d::finish_field(state, app, true);
        crate::inspector_components::physics_3d::joint_tool::finish(state, app, false);
        crate::inspector_panel::prefab::apply::blur(state);
        if crate::skinning_3d::finish_slider(state, app, None, false) { self.active_drag = None; }
        crate::physics_2d::joints_gizmo::finish(state, app, false);
        self.cancel_bone_drag(state);
        if crate::timeline_2d_actions::events::cancel_drag(state)
            || matches!(self.active_drag, Some(ActiveDrag::Timeline2d(_)))
        {
            self.active_drag = None;
        }
        crate::timeline_2d_actions::curve::cancel(state);
        state.anim2d.dragged_tick = None;
        if state.numeric_field.as_deref() == Some("SortingGroupOrder") { crate::keyboard::finish_text_focus(state, app); }
        self.cancel_canvas_field_drag(state, app);
        crate::inspector_sprite_mask::cancel_authoring(state);
        crate::inspector_panel::tile_inspector_actions::input::cancel(state);
        crate::inspector_image_fill_actions::cancel_drag(state, app);
        crate::inspector_image_fill_actions::finish_draft(state, app, false);
        state.sprite_normal_preview.drag = None;
        crate::state::audio::input::cancel_drag(state, app);
        if !deciding || (!crate::inspector_particle_2d::curve_open(state) && state.open_menu != crate::state::OpenMenu::ParticleCollisionLayers) {
            crate::inspector_particle_2d::window_unfocus(state, app);
        }
        crate::inspector_particle_3d::window_unfocus(state);
        crate::particle_preview::input::window_blur(&mut state.particle_preview);
        state.tile_brush.cancel("Window lost focus");
        self.cancel_scene_handles(state, app, false);
        if crate::physics_2d::material::picker::is_open(state) || crate::render_texture_actions::is_open(state) || crate::inspector_camera_follow_2d::picker::is_open(state) || crate::sprite_importer::normal_map::picker_open(state) { state.close_menus(); }
        self.tile_brush_pointer_left(state);
        self.cancel_sprite_asset_drag(state);
        self.cancel_sprite_preview_drag(state);
        if matches!(self.active_drag, Some(ActiveDrag::HierReparent { .. })) {
            self.active_drag = None;
            crate::hierarchy_reparent::clear(state);
        }
        self.space_held = false;
        state.canvas_nav.pick = None;
        state.canvas_nav.alt = false;
        state.canvas_nav.drop_slot = None;
        if state.canvas_nav.focus_color.is_some() {
            crate::color_picker::finish_input_color_drag(app, state, true);
            self.active_drag = None;
        }
        // A lost mouse capture need not produce a matching release. Finish tool-specific
        // rollback above, then discard residual drags before another window can move them.
        if let Some(ActiveDrag::LocalizationParam(drag)) = self.active_drag.take() {
            drag.finish(state, app, None);
        }
        self.modifiers = Default::default();
        self.editor_shortcut_keys.clear();
        state.game_window_focus(app, false);
    }

    pub(crate) fn handle_window_cursor_left(&mut self, state: &mut EditorState, app: &mut App) {
        crate::surface_preview::graph::blur(state);
        state.asset_preview.release();
        state.tools.frame_dbg.pixel_history.hovered = None;
        crate::nav_actions::link::input::finish_drag(state, app, false);
        state.ik2d_hover = None;
        crate::state::audio::overlay::gizmos::pointer_left(state);
        crate::polygon_vertices::blur(state);
        crate::inspector_panel::line_renderer_2d::scene::blur(state);
        crate::inspector_camera_stack_2d::cancel(state);
        crate::inspector_virtual_camera_2d::reset(state);
        if crate::inspector_panel::trail::dragging(state) || matches!(state.color_target, Some(crate::state::ColorTarget::Trail(_)))
            && matches!(self.active_drag, Some(super::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) {
            crate::inspector_panel::trail::cancel(state);
            self.active_drag = None;
        }
        if crate::inspector_graphic_effects::dragging(state) || matches!(state.color_target, Some(crate::state::ColorTarget::GraphicEffect(_)))
            && matches!(self.active_drag, Some(super::ActiveDrag::Slider { ref id, .. }) if id.starts_with("Slider_Color")) {
            crate::inspector_graphic_effects::cancel(state);
            self.active_drag = None;
        }
        self.tile_brush_pointer_left(state);
        // A native mouse capture continues to send moves outside its source client.
        if state.native_docks.regions().is_empty() { self.cancel_sprite_asset_drag(state); }
        state.hovered.clear();
        state.canvas_nav.cursor = None;
        state.canvas_nav.drop_slot = None;
        state.hier_drag_cursor = [f32::NEG_INFINITY; 2];
        state.hier_drop_invalid = false;
        state.hovered_gizmo_axis = None;
        state.game_pointer_left(app);
    }
}
