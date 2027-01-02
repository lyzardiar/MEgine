//! Mouse button routing for editor tools, captured drags, and Game input.

use super::{
    ActiveDrag, EditorInputController, InspectorDrag, animator_graph, scene_rmb_dragged,
    sprite_asset, tile_brush, window,
};
use crate::asset_db::material_inspector;
use crate::control_actions::{apply_slider_value, handle_unity_command, parse_dock_tab_id, route_dynamic_click};
use crate::controls_ctx::{dispatch_right_click, find_named_rect, hover_name, sync_focus_panel_from_tab};
use crate::panels::hierarchy_scroll;
use crate::gizmo_drag::scene_ray;
use crate::inspector_actions::material;
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::Entity;
use me_render::SceneRenderer;
use me_ui::{UiTree, pointer::PointerAction};
use winit::event::{ElementState, MouseButton};


mod left_press;
mod release;
impl EditorInputController {
    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
    ) {
        if btn_state.is_pressed() { crate::agent_panel::approval_keys::clear(state); }
        if button == MouseButton::Left && !btn_state.is_pressed() {
            state.inspector_pro.pressed_node = None;
            crate::code_editor::release(state);
        }
        if self.workspace_pointer(button, btn_state, tree, state) { return; }
        let prefab_slider = state.prefab_drag.is_some() && matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. })
            if !id.starts_with("Slider_Color") && !material::owns_slider(state, id) && !material::dragging(state));
        let animation_drag = crate::legacy_animation::is_dragging(state) || matches!(self.active_drag, Some(ActiveDrag::TimelineKey { .. } | ActiveDrag::TimelineMarquee | ActiveDrag::Timeline2d(crate::timeline_2d_actions::PointerDrag::Curve(_) | crate::timeline_2d_actions::PointerDrag::Tangent(_))))
            || matches!(&self.active_drag, Some(ActiveDrag::Slider { id, .. }) if matches!(id.as_str(), "Slider_TlPreview" | "Slider_TlScrub"));
        if (prefab_slider || animation_drag) && button != MouseButton::Left {
            if btn_state.is_pressed() { self.ignored_button_releases.insert(button); }
            return;
        }
        if self.dock_tab_captured() {
            if button == MouseButton::Left && !btn_state.is_pressed() {
                self.release_dock_tab(state);
            } else if button != MouseButton::Left && btn_state.is_pressed() {
                self.ignored_button_releases.insert(button);
            }
            return;
        }
        if let Some(ActiveDrag::HierarchyScroll(drag)) = self.active_drag {
            if button == MouseButton::Left && !btn_state.is_pressed() {
                self.active_drag = None;
                if !crate::modal_windows::blocks_workspace(state) {
                    drag.motion(Some(tree), state, self.cursor_px[1]);
                }
            }
            return;
        }
        if self.inspector_drag.is_some() && button == MouseButton::Right && btn_state.is_pressed() {
            state.inspector_pro.pressed_node = None;
            if let Some(drag) = self.inspector_drag.take() {
                match drag {
                    InspectorDrag::CompReorder { .. } => state.inspector_pro.comp_drag = None,
                    InspectorDrag::PreviewResize { start_h, .. } => state.inspector_pro.set_preview_height(start_h),
                    InspectorDrag::InspectorLabelSplit { start_ratio, .. } => state.inspector_pro.set_label_ratio(start_ratio),
                    InspectorDrag::InspectorScroll { .. } => {}
                }
            }
            self.ignored_button_releases.insert(MouseButton::Left);
            return;
        }
        if self.cancel_stale_canvas_picker(state, app)
            && find_named_rect(tree, "ColorPickerPopover").is_some_and(|rect| rect.contains(self.cursor_px[0], self.cursor_px[1]))
        {
            return;
        }
        if btn_state.is_pressed() && state.snap_draft.is_some() {
            let hit = crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
            if crate::state::snap_step::press(state, &hit, button == MouseButton::Left) { return; }
        }
        if button == MouseButton::Left && btn_state.is_pressed() {
            if crate::player_build::windows::place_cursor(state, tree, self.cursor_px) { return; }
            if state.material_drag.is_some() { self.cancel_sprite_asset_drag(state); }
        }
        if crate::modal_windows::blocks_workspace(state) {
            if prefab_slider {
                crate::prefab_input::finish(app, state, false);
                self.active_drag = None;
            }
            state.asset_preview.release();
            crate::project_panel::marquee::cancel(state);
            if material::dragging(state) {
                material::cancel(state, app);
                self.active_drag = None;
            }
            self.finish_gizmo_drag(state, app, false);
            self.finish_transform_scrub(state, app, false);
            self.cancel_rect_drag(state, app);
            self.cancel_sprite_asset_drag(state);
            self.cancel_camera_fly();
            self.space_held = false;
            if button == MouseButton::Left && btn_state.is_pressed() {
                let hit = crate::controls_ctx::hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
                match (hit.as_str(), state.active_modal) {
                    ("SceneSaveAsName", crate::state::ActiveModal::SceneSaveAs) => crate::scene_document::save_as::place_cursor(state, tree, self.cursor_px[0]),
                    ("TransferPath", crate::state::ActiveModal::AssetTransfer) => crate::asset_db::transfer::place_cursor(state, tree, self.cursor_px[0]),
                    ("LayoutProfileName", crate::state::ActiveModal::LayoutProfiles) => crate::state::game_layout::profiles::place_cursor(state, tree, self.cursor_px[0]),
                    _ => crate::modal_windows::confirm_command(&hit, state, app, renderer),
                }
            }
            return;
        }
        if button == MouseButton::Left && !btn_state.is_pressed() && self.release_chat_context(tree, state, app) { return; }
        if button != MouseButton::Right && matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) {
            return;
        }
        if crate::name_edit::pointer(state, app, tree, self.cursor_px, button, btn_state.is_pressed(), self.modifiers.shift_key()) { return; }
        if button == MouseButton::Left && crate::inspector_2d::text_edit::pointer_boundary(
            state, app, tree, self.cursor_px, btn_state.is_pressed(),
        ) { return; }
        if crate::project_panel::marquee::pointer(tree, state, app, self.cursor_px, button, btn_state) { return; }
        let no_popup = state.open_menu == OpenMenu::None && state.submenu_id.is_none();
        if material::dragging(state) {
            if button == MouseButton::Left && btn_state == ElementState::Released {
                if let Some(ActiveDrag::ScrubUv { owner: None, kind, start_x, .. }) = self.active_drag.take() {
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
                    else { crate::rect_tool::cancel(&drag, state, app); }
                }
            } else if button == MouseButton::Right && btn_state.is_pressed() {
                self.cancel_rect_drag(state, app);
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
        if self.value_scrub_dragging && button == MouseButton::Right && btn_state.is_pressed() {
            self.finish_value_scrub(state, app, false);
            self.ignore_left_release();
            self.ignored_button_releases.insert(button);
            return;
        }
        if state.project_split.dragging() {
            if button == MouseButton::Left && !btn_state.is_pressed() {
                crate::project_panel::split::finish(state, self.cursor_px[0]);
            } else if button != MouseButton::Left && btn_state.is_pressed() {
                self.ignored_button_releases.insert(button);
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
                    if crate::component_search::active(state.open_menu) && name == crate::component_search::INPUT {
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
            self.active_drag.is_none() && !self.space_held && !self.modifiers.alt_key() && state.tile_brush.mode().is_none() && state.code.debugger.paused.is_none(), self.modifiers.shift_key()) { return; }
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
        if button == MouseButton::Left && btn_state == ElementState::Released && state.tools.terrain_brush.dragging() {
            super::terrain_brush::release(state, app);
            return;
        }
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
        let editor_release = (prefab_slider || animation_drag || sprite_drag || matches!(self.active_drag, Some(ActiveDrag::SpriteSlice(_))) || state.skin_ui.draft.is_some()) && btn_state == ElementState::Released;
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
            self.handle_mouse_release(button, tree, state, app, renderer);
            return;
        }
        let previous_focus = state.focus_panel;
        let Some((name, rect, thumb_x)) = crate::controls_ctx::pointer_hit(tree, self.cursor_px, button, state, app) else { return; };
        if button == MouseButton::Left && crate::gpu_profiler_ui::press(tree, self.cursor_px, &name, state, app) {
            self.space_held = false;
            self.cancel_camera_fly();
            return;
        }
        let name = if name == crate::canvas_binding_ui::PIXEL_ROW { crate::canvas_binding_ui::PIXEL_TOGGLE.into() } else { name };
        if button == MouseButton::Left { crate::inspector_2d::adaptive::cancel_for_press(state, &name); }
        if button == MouseButton::Left && name == "ModalBackdrop" && let Some(path) = crate::localization_settings_ui::table_drag_source(tree, state, self.cursor_px) {
            self.active_drag = Some(ActiveDrag::SpriteAsset { source: None, path, key: None, folder: false, deferred_click: None, inspector: None, start: self.cursor_px, moved: false });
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

        if name == "MaterialPreviewViewport" && button == MouseButton::Right {
            state.close_menus();
            if crate::inspector_skinned_3d::selected_model(state).is_none() { state.focus_panel = FocusPanel::Inspector; }
            self.active_drag = Some(ActiveDrag::PreviewLightOrbit);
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
        if matches!(name.as_str(), hierarchy_scroll::TRACK | hierarchy_scroll::THUMB) {
            if button == MouseButton::Left && self.active_drag.is_none() {
                crate::controls_ctx::finish_text_focus_on_press(&name, state, app);
                state.close_menus();
                state.focus_panel = FocusPanel::Hierarchy;
                self.active_drag = hierarchy_scroll::press(tree, state, self.cursor_px[1]).map(ActiveDrag::HierarchyScroll);
            }
            return;
        }
        if matches!(button, MouseButton::Left | MouseButton::Right)
            && !crate::inspector_actions::components::pointer_header_current(tree, state, &name, button == MouseButton::Right) { return; }
        if button == MouseButton::Right {
            if state.open_menu == OpenMenu::SceneContext { state.close_menus(); }
            crate::canvas_layout_actions::aspect::cancel_ratio(state); crate::inspector_panel::script_input::blur(state, app);
            if !crate::timeline_2d_actions::events::right_click(&name, state) { dispatch_right_click(self.cursor_px, &name, tree, state, app); }
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        self.handle_left_press(button, btn_state, tree, state, app, renderer, name, rect, thumb_x, joint_handle, no_popup);
    }
}
