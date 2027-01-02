//! Mouse button release completion for active drags and context menus.

use super::{
    ActiveDrag, App, EditorInputController, EditorState, FocusPanel, InspectorDrag, MouseButton,
    OpenMenu, SceneRenderer, UiTree, animator_graph, find_named_rect, hover_name,
    route_dynamic_click, scene_ray, scene_rmb_dragged, sprite_asset, tile_brush,
};

impl EditorInputController {
    pub(super) fn handle_mouse_release(
        &mut self,
        button: MouseButton,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
    ) {
            state.inspector_pro.pressed_node = None;
            if button == MouseButton::Left
                && let Some(insp_drag) = self.inspector_drag.take()
            {
                match insp_drag {
                    InspectorDrag::InspectorScroll { tab_id, grab_offset } => {
                        crate::panels::inspector_scroll::drag(tree, state, &tab_id, self.cursor_px[1], grab_offset);
                    }
                    InspectorDrag::PreviewResize { .. } | InspectorDrag::InspectorLabelSplit { .. } => {}
                    InspectorDrag::CompReorder { trigger, active, .. } => {
                        let drag = state.inspector_pro.comp_drag.take();
                        if active {
                            let target = drag.and_then(|d| d.insert_before);
                            crate::inspector_pro::actions::apply_comp_reorder(state, app, &trigger, target.as_deref());
                        } else {
                            crate::control_actions::handle_unity_command(&trigger, state, app, renderer.as_deref_mut());
                        }
                    }
                }
                return;
            }
            let released = self.active_drag.take();
            if button == MouseButton::Left {
                self.finish_value_scrub(state, app, true);
            } else if button == MouseButton::Right && self.value_scrub_dragging {
                self.finish_value_scrub(state, app, false);
                self.ignored_button_releases.insert(MouseButton::Left);
                return;
            }
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if id == "Slider_ProjZoom") {
                crate::project_panel::split::save_view(state);
            }
            if matches!(released, Some(ActiveDrag::SceneRmbFly { .. })) { self.fly_keys.clear(); }
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if crate::audio_mixer_input::is_mixer_slider(id)) { state.mixer.finish_drag(false, app, state.is_playing); }
            if button == MouseButton::Left { crate::skinning_3d::finish_slider(state, app, renderer.as_deref_mut(), true); }
            crate::inspector_anim2d::finish_controller_drag(state);
            if button == MouseButton::Left {
                crate::legacy_animation::finish_marquee(state, app, tree, self.cursor_px);
                crate::legacy_animation::finish_drag(state, app);
            }
            else { crate::legacy_animation::cancel_drag(state); }
            if button == MouseButton::Left && matches!(&released, Some(ActiveDrag::Slider { id, .. }) if id == crate::animator_override_layers::SLIDER) { crate::animator_override_layers::finish_drag(state, app); }
            let uv_click = matches!(&released, Some(ActiveDrag::ScrubUv { start_x, .. }) if (self.cursor_px[0] - start_x).abs() < 3.0);
            let uv_invalid = matches!(&released, Some(ActiveDrag::ScrubUv { owner: Some(owner), .. }) if !owner.valid(state));
            crate::timeline_2d_actions::finish_color_drag(state);
            crate::color_picker::finish_input_color_drag(app, state, !uv_click && !uv_invalid);
            crate::rule_tile_actions::finish_tint(state);
            crate::inspector_panel::tile_inspector_actions::input::finish_tint(state);
            match released {
                Some(ActiveDrag::TimelineMarquee) => return,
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
                Some(ActiveDrag::HierReparent { entity, stable_id, active: true, camera_canvas, script_drop_owner, .. }) => {
                    let hit = hover_name(tree, self.cursor_px[0], self.cursor_px[1]);
                    crate::inspector_ik2d::hover_target(state, app, None, entity);
                    if crate::inspector_ik2d::drop_target(state, app, &hit, entity) || crate::inspector_camera_follow_2d::input::drop_target(state, app, &hit, entity) || crate::inspector_components::physics_3d::drop_joint_body(state, app, &hit, entity) || crate::physics_2d::drop_joint_body(state, app, &hit, entity, stable_id) || crate::canvas_nav_actions::drop_entity(state, app, &hit, entity) || crate::inspector_virtual_list_actions::drop_entity(state, app, &hit, entity) || crate::inspector_canvas_control_actions::drop_entity(state, app, &hit, entity) || crate::inspector_panel::script_assets::drop_entity(tree, self.cursor_px, state, app, &hit, entity, script_drop_owner) || crate::timeline_2d_actions::drop_entity(state, app, &hit, entity) {
                        state.hier_drop_target = None;
                    } else if hit == crate::canvas_binding_ui::CAMERA_PICKER {
                        if camera_canvas.as_deref() == Some(state.inspected_entities()) && let Some(canvas) = state.active_inspected_entity() {
                            crate::canvas_binding_ui::bind_camera(state, app, canvas, Some(entity));
                        }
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
                Some(ActiveDrag::ScrubUv { owner: Some(_), kind, .. }) => {
                    if uv_click && !uv_invalid { crate::inspector_actions::begin_number_edit(state, app, &kind); }
                    return;
                }
                Some(ActiveDrag::Mask(drag)) => crate::canvas_clip_gizmos::finish(drag, state, app, true),
                Some(ActiveDrag::CanvasField(drag, thumb_x)) => drag.finish(self.cursor_px[0], self.modifiers.shift_key(), state, app, thumb_x != Some(self.cursor_px[0])),
                Some(ActiveDrag::Rect(drag)) => crate::rect_tool::finish(drag, state, app, find_named_rect(tree, "scene_view")),
                Some(ActiveDrag::BoneRotate(drag)) => drag.finish(state, true),
                Some(ActiveDrag::Timeline2d(drag)) => crate::timeline_2d_actions::finish_pointer(drag, state),
                Some(ActiveDrag::SpriteSlice(drag)) => crate::sprite_slice_editor::finish_drag(state, *drag, self.cursor_px),
                Some(ActiveDrag::AudioAsset { source, pointer }) => pointer.finish(tree, self.cursor_px, state, app, source.as_deref(), renderer),
                Some(ActiveDrag::SpriteAsset { source, path, key, folder, deferred_click, inspector, start, moved }) => {
                    sprite_asset::finish_drag(source, path, key, folder, deferred_click, inspector, start, moved, self.cursor_px, tree, state, app, renderer);
                }
                _ => {}
            }
            crate::hierarchy_reparent::clear(state);
            return;
    }
}
