//! Left mouse button press routing for menus, pickers, drags, dock tabs, and viewports.

use super::{
    ActiveDrag, App, EditorInputController, EditorState, ElementState, Entity, FocusPanel,
    FocusedInput, InspectorDrag, MouseButton, OpenMenu, SceneRenderer, UiTree, apply_slider_value,
    find_named_rect, handle_unity_command, material, material_inspector, parse_dock_tab_id,
    route_dynamic_click, sprite_asset, sync_focus_panel_from_tab, tile_brush, window,
};

impl EditorInputController {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_left_press(
        &mut self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
        name: String,
        rect: me_ui::UiRect,
        thumb_x: Option<f32>,
        joint_handle: Option<String>,
        no_popup: bool,
    ) {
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
        if button == MouseButton::Left && crate::lighting_panel::probe::command(state, app, &name) { return; }
        crate::controls_ctx::finish_text_focus_on_press(&name, state, app);
        // Committing an inline rename rebuilds the asset index during this same press.
        if !crate::project_panel::hit::current(tree, self.cursor_px, &name, state) { return; }
        if !crate::menus::hierarchy_item_current(tree, self.cursor_px, state, &name)
            || !crate::menus::mesh_material_item_current(tree, state, &name) { return; }
        if no_popup && name.starts_with("ProjectGrid_") && self.active_drag.is_none()
            && !self.space_held && !self.modifiers.alt_key() && !self.editor_touch
            && crate::project_panel::marquee::begin(tree, state, self.cursor_px, self.modifiers.control_key(), self.modifiers.shift_key())
        {
            return;
        }
        if crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["SceneToolsOverlay", "SceneViewOverlay"]).is_some() {
            state.focus_panel = FocusPanel::Scene;
        }
        if crate::controls_ctx::region_at(
            tree,
            self.cursor_px[0],
            self.cursor_px[1],
            &["InspectorBody", "InspectorBody_inspector#2", "InspectorBody_inspector#3", "InspectorBody_inspector#4"],
        ).is_some() {
            state.inspector_pro.pressed_node = Some(name.clone());
        }
        if crate::inspector_2d::inspector_sprite_shape_2d::fields::Slider::press(state, app, rect, &name, self.cursor_px[0], thumb_x) { return; }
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
        if crate::inspector_skin2d::picker_input(state, &name) {
            if crate::inspector_skin2d::picker_marker(state)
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
            self.ignored_button_releases.insert(button);
            return;
        }
        let dbl = state.register_click(&name);
        if button == MouseButton::Left && crate::code_editor::press(state, app, tree, &name, self.cursor_px, dbl, self.modifiers.shift_key()) { return; }
        if name == crate::project_panel::split::ID {
            state.close_menus();
            state.focus_panel = FocusPanel::Project;
            if let Some(body) = find_named_rect(tree, "ProjectBody") {
                state.project_split.begin(self.cursor_px[0], body, dbl);
            }
            return;
        }
        if self.press_graph(&name, button, dbl, state, app) { return; }
        if crate::script_debug_ui::jump_command(state, &name, dbl && self.modifiers.alt_key()) || crate::inspector_panel::script_input::press_with_rect(state, app, &name, Some(rect), self.cursor_px, dbl) { return; }
        if matches!(name.as_str(), "Timeline2dRuler" | "Tl2dEventLane") || ["Tl2dEventMarker_", "Tl2dStepKey_", "Tl2dDiamond_", "Tl2dBoneKey_", "Tl2dCurveKey_", "Tl2dCurveTangent_", "Tl2dLane_"].iter().any(|p| name.starts_with(p)) {
            state.close_menus();
            state.focus_panel = FocusPanel::Timeline;
            self.active_drag = crate::timeline_2d_actions::begin_pointer(&name, tree, self.cursor_px, dbl, state, app).map(ActiveDrag::Timeline2d);
            return;
        }
        if name.starts_with("Btn_Tl2d") || name.starts_with("Tl2d") || name.starts_with("Input_Tl2d") || name.starts_with("Pick_Tl2dEvent") || name == "Seg_Tl2dWrapMode" || name == "Timeline2dRoot" {
            state.focus_panel = FocusPanel::Timeline;
        } else if name == "Slot_AnimStateMotion2D" { state.focus_panel = FocusPanel::Animator; }
        else if name.starts_with("Slot_Anim2d") || name.starts_with("Btn_Anim2d") || name.starts_with("Chk_Anim2d") || name.starts_with("Input_Anim2d") || name == "Seg_Anim2dDriver" { state.focus_panel = FocusPanel::Inspector; }
        // Dock Tab click / double-click Maximize / drag start
        if let Some((path, idx)) = parse_dock_tab_id(&name, "DockTab_") {
            state.close_menus();
            // A maximized header is synthetic r/0, not the tab at that model address.
            if path == "r" && idx == 0 && let Some(tab) = state.dock.maximized.as_ref() {
                let id = tab.id.clone();
                sync_focus_panel_from_tab(state, &id);
                if dbl { state.dock.maximized = None; }
                return;
            }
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
                    tab_id: tab.id,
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
            if let Some(hit) = tree.hit_test(self.cursor_px[0], self.cursor_px[1])
                && let Some(split) = std::iter::successors(Some(hit), |&id| tree.get(id)?.parent)
                    .filter_map(|id| tree.get(id)).find(|n| n.name == "Splitter_LeftV")
                && let Some(side) = split.parent.and_then(|id| tree.get(id)) {
                let available = side.computed_rect.height - split.computed_rect.height;
                if available > 0.0 {
                    let origin_y = side.computed_rect.y + self.cursor_px[1] - split.computed_rect.y;
                    self.active_drag = Some(ActiveDrag::LeftSplitV { origin_y, available });
                }
            }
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

        if crate::panels::inspector_scroll::is_scrollbar_node(&name).is_some()
            && let Some((tab_id, grab_offset)) = crate::panels::inspector_scroll::press(tree, state, &name, self.cursor_px[1])
        {
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            self.inspector_drag = Some(InspectorDrag::InspectorScroll { tab_id, grab_offset });
            return;
        }
        if name == crate::mesh_inspector::RESIZE_GRIP {
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            let start_h = find_named_rect(tree, "MaterialPreviewViewport")
                .map(|r| r.height)
                .unwrap_or_else(|| state.inspector_pro.preview_height.unwrap_or(crate::mesh_inspector::DEFAULT_VP_H));
            self.inspector_drag = Some(InspectorDrag::PreviewResize {
                start_y: self.cursor_px[1],
                start_h,
            });
            return;
        }
        if name == crate::panels::inspector_scroll::LABEL_SPLIT_ID
            || name.starts_with("InspLabelSplit_")
        {
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            let tab_id = name.strip_prefix("InspLabelSplit_").unwrap_or("inspector");
            let panel_w = find_named_rect(tree, &crate::panels::inspector_scroll::body_name(tab_id))
                .map_or(320.0, |r| r.width);
            self.inspector_drag = Some(InspectorDrag::InspectorLabelSplit {
                start_x: self.cursor_px[0],
                panel_w,
                start_ratio: state.inspector_pro.effective_label_ratio(),
            });
            return;
        }
        if let Some(base) = name.strip_suffix("::ax") {
            if let Some(kind) = base.strip_prefix("Scrub_")
                && crate::insp_widgets::is_transform_axis(kind)
                && !state.inspected_entities().is_empty()
            {
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) {
                    return;
                }
                crate::keyboard::finish_text_focus(state, app);
                state.close_menus();
                state.focus_panel = FocusPanel::Inspector;
                if kind.starts_with("Pos_") && let Some(e) = state.inspected_entity()
                    && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation")
                {
                    state.status_message = "Nested placement is locked in the scene".into();
                    return;
                }
                self.transform_scrub_well = None;
                self.active_drag = crate::inspector_actions::transforms::Scrub::begin(
                    state, app, kind, self.cursor_px[0], self.modifiers.shift_key(),
                ).map(ActiveDrag::ScrubTransform);
                return;
            }
            if let Some(kind) = base.strip_prefix("Scrub_") && kind.starts_with("Uv") {
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) {
                    return;
                }
                crate::keyboard::finish_text_focus(state, app);
                state.close_menus();
                state.focus_panel = FocusPanel::Inspector;
                if let Some(owner) = material_inspector::target_mesh(state, app) {
                    if !owner.valid(state) { return; }
                    if matches!(owner, material_inspector::Target::Asset(_)) || state.inspected_entities().len() > 1 {
                        let initial = if matches!(owner, material_inspector::Target::Asset(_)) {
                            crate::inspector_actions::fields::read(state, app, kind)
                        } else {
                            None
                        };
                        crate::prefab_input::begin(state, app);
                        self.active_drag = Some(ActiveDrag::ScrubUv {
                            owner: Some(owner),
                            kind: kind.into(),
                            start_x: self.cursor_px[0],
                            initial,
                        });
                    } else if let Some(e) = state.inspected_entity() && material::begin_uv(state, app, e, kind) {
                        self.active_drag = Some(ActiveDrag::ScrubUv {
                            owner: None,
                            kind: kind.to_owned(),
                            start_x: self.cursor_px[0],
                            initial: None,
                        });
                    }
                } else if let Some(e) = state.inspected_entity() && material::begin_uv(state, app, e, kind) {
                    self.active_drag = Some(ActiveDrag::ScrubUv {
                        owner: None,
                        kind: kind.to_owned(),
                        start_x: self.cursor_px[0],
                        initial: None,
                    });
                }
                return;
            }
            if let Some(kind) = crate::insp_widgets::number_control(base) && kind.ends_with("_Val") {
                if let Some(owner) = material_inspector::target_mesh(state, app) && !owner.valid(state) { return; }
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                crate::keyboard::finish_text_focus(state, app);
                state.close_menus();
                state.focus_panel = FocusPanel::Inspector;
                if let Some(base_val) = crate::inspector_actions::fields::read(state, app, kind) {
                    crate::prefab_input::begin(state, app);
                    self.value_scrub_dragging = true;
                    self.value_scrub_origin_y = None;
                    state.inspector_pro.value_scrub = Some((kind.to_owned(), base_val, self.cursor_px[0]));
                }
                return;
            }
        }

        if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) { if crate::font_importer::guard_dynamic(&name, dbl, state) { return; }
            let entity = Entity::from_bits(bits);
            if self.modifiers.control_key() || self.modifiers.shift_key() {
                if crate::sprite_draft_leave::guard_dynamic(&name, dbl, state)
                    || crate::localization_table_ui::guard_dynamic(&name, dbl, state) { return; }
                state.close_menus();
                state.pick_entity(app, Some(entity), FocusPanel::Hierarchy, self.modifiers.control_key(), self.modifiers.shift_key());
                return;
            }
            let camera_canvas = (app.world.get::<me_render::Camera3D>(entity).is_some() && state.active_inspected_entity().is_some()
                && state.inspected_entities().iter().all(|&e| app.world.get::<me_scene::UiCanvas>(e).is_some_and(|c| c.render_mode != me_scene::CanvasRenderMode::ScreenSpaceOverlay)))
                .then(|| state.inspected_entities().into());
            let script_drop_owner = crate::inspector_panel::script_assets::entity_drop_owner(tree, state);
            let deferred_script_click = (script_drop_owner.is_some() && !state.inspector_locked).then_some(dbl);
            let preserve_inspector = state.selected_entities().len() > 1 && state.selected_entities().contains(&entity)
                || deferred_script_click.is_some() || camera_canvas.is_some() || crate::canvas_nav_actions::has_slots(state, &app.world) || crate::timeline_2d_actions::active_player(state, app).is_some()
                || state.inspected_entity().is_some_and(|e| app.world.get::<me_render::SpriteIk2D>(e).is_some() || app.world.get::<me_render::CameraFollow2D>(e).is_some() || app.world.get::<me_scene::ScrollRect>(e).is_some() || app.world.get::<me_scene::UiInputField>(e).is_some() || crate::physics_2d::has_joint(&app.world, e));
            let stable_id = crate::physics_2d::relative::stable_id(&app.world, entity);
            self.active_drag = Some(ActiveDrag::HierReparent {
                entity, stable_id, start: self.cursor_px, active: false, camera_canvas, preserve_inspector, script_drop_owner, deferred_script_click,
            });
            if deferred_script_click.is_some() { state.close_menus(); }
            if preserve_inspector { return; }
        }
        if let Some(field) = name.strip_prefix("Scrub_").filter(|field| crate::timeline_curves::is_number_field(field)) {
            crate::timeline_curves::focus_number(state, app, field);
            return;
        }
        if let Some(kind) = crate::insp_widgets::number_control(&name) {
            if crate::inspector_actions::light3d::shadow_number(kind).is_some() {
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                state.close_menus();
                crate::inspector_actions::begin_number_edit(state, app, kind);
                return;
            }
            if kind.ends_with("_Val") {
                if let Some(owner) = material_inspector::target_mesh(state, app) && !owner.valid(state) { return; }
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                state.close_menus();
                state.focus_panel = FocusPanel::Inspector;
                if let Some(base_val) = crate::inspector_actions::fields::read(state, app, kind) {
                    self.value_scrub_dragging = false;
                    self.value_scrub_origin_y = Some(self.cursor_px[1]);
                    state.inspector_pro.value_scrub = Some((kind.to_owned(), base_val, self.cursor_px[0]));
                }
                crate::inspector_actions::begin_number_edit(state, app, kind);
                return;
            }
            if let Some(owner) = material_inspector::target_mesh(state, app) {
                if !owner.valid(state) || state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                state.close_menus();
                state.focus_panel = FocusPanel::Inspector;
                if kind.starts_with("Uv") {
                    if matches!(owner, material_inspector::Target::Asset(_)) || state.inspected_entities().len() > 1 {
                        let initial = if matches!(owner, material_inspector::Target::Asset(_)) { crate::inspector_actions::fields::read(state, app, kind) } else { None };
                        crate::prefab_input::begin(state, app);
                        self.active_drag = Some(ActiveDrag::ScrubUv { owner: Some(owner), kind: kind.into(), start_x: self.cursor_px[0], initial });
                    } else if let Some(e) = state.inspected_entity() && material::begin_uv(state, app, e, kind) {
                        self.active_drag = Some(ActiveDrag::ScrubUv { owner: None, kind: kind.to_owned(), start_x: self.cursor_px[0], initial: None });
                    }
                } else if matches!(owner, material_inspector::Target::Mesh(_)) {
                    if kind.starts_with("Pos_") && let Some(e) = state.inspected_entity()
                        && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation")
                    {
                        state.status_message = "Nested placement is locked in the scene".into();
                        return;
                    }
                    self.transform_scrub_well = Some((self.cursor_px, false));
                    self.active_drag = crate::inspector_actions::transforms::Scrub::begin(state, app, kind, self.cursor_px[0], self.modifiers.shift_key()).map(ActiveDrag::ScrubTransform);
                }
                return;
            }
        }
        if let Some(kind) = name.strip_prefix("Scrub_") && !state.inspected_entities().is_empty() {
            if crate::insp_widgets::is_transform_axis(kind) || kind.starts_with("Uv") {
                if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(kind) { return; }
                crate::keyboard::finish_text_focus(state, app);
            }
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            if kind.starts_with("Pos_") && let Some(e) = state.inspected_entity()
                && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation")
            {
                state.status_message = "Nested placement is locked in the scene".into(); return;
            }
            if kind.starts_with("Uv") {
                if let Some(e) = state.inspected_entity() && material::begin_uv(state, app, e, kind) {
                    self.active_drag = Some(ActiveDrag::ScrubUv { owner: None, kind: kind.to_owned(), start_x: self.cursor_px[0], initial: None });
                }
            } else {
                self.transform_scrub_well = Some((self.cursor_px, false));
                self.active_drag = crate::inspector_actions::transforms::Scrub::begin(state, app, kind, self.cursor_px[0], self.modifiers.shift_key()).map(ActiveDrag::ScrubTransform);
            }
            return;
        }

        if name.starts_with(crate::timeline_curves::TANGENT_HANDLE) {
            if button == MouseButton::Left {
                state.close_menus();
                self.active_drag = crate::timeline_curves::TangentDrag::begin(&name, tree, self.cursor_px, state, app).map(ActiveDrag::TimelineTangent);
            }
            return;
        }
        let toggle_key = self.modifiers.control_key() || self.modifiers.super_key();
        if button == MouseButton::Left && let Some((key, axis)) = crate::timeline_curves::select_handle(&name, state, app, toggle_key) {
            state.close_menus();
            if let Some(key) = key {
                let group = state.tools.tl_selected_keys.len() > 1;
                if !group { state.tools.tl_preview = None; }
                if !state.is_playing && !state.locked_entities.contains(&key.owner.to_bits())
                    && let Some(lane) = find_named_rect(tree, &format!("TlLane_{}", key.track))
                {
                    if group {
                        if !crate::legacy_animation::start_group_drag(state, app) { return; }
                    } else {
                        let label = if axis.is_some() { "Edit Timeline curve key" } else { "Move Timeline key" };
                        crate::legacy_animation::begin_timeline_drag(state, app, label);
                    }
                    let channel = axis.and_then(|axis| {
                        let timeline = app.world.get::<me_anim::TimelinePlayer>(key.owner)?;
                        let range = crate::timeline_curves::bounds(timeline, key.track);
                        crate::legacy_animation::set_curve_range(state, range);
                        Some((axis, (range.1 - range.0) / f64::from((lane.height - 10.0).max(1.0))))
                    });
                    self.active_drag = Some(ActiveDrag::TimelineKey { key, start: self.cursor_px, lane_w: lane.width, channel, group });
                }
            }
            return;
        }
        if button == MouseButton::Left && no_popup && self.active_drag.is_none()
            && let Some(marquee) = crate::timeline_panel::selection::Marquee::begin(tree, state, app, self.cursor_px, toggle_key)
        {
            crate::legacy_animation::start_marquee(state, marquee);
            self.active_drag = Some(ActiveDrag::TimelineMarquee);
            return;
        }
        if self.press_legacy_anim_state(&name, state, app, renderer.as_deref_mut()) { return; }

        if let Some(drag) = crate::physics_2d::begin_one_way_drag(&name, rect, self.cursor_px[0], state, app) {
            self.active_drag = Some(ActiveDrag::OneWay(drag));
            return;
        }
        if button == MouseButton::Left && name == "CanvasMatchSlider::Track" {
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            crate::inspector_2d::scaler_ui::set_match_fraction(t, state, app);
            return;
        }
        if (button == MouseButton::Left && self.begin_mixer_fader(&name, rect, state, app)) || self.begin_canvas_field(&name, rect, thumb_x, state, app) { return; }
        let is_w12_slider = crate::inspector_wave12_actions::is_slider(&name);
        if (name.starts_with("Slider_") && name != "Slider_SliderValue") || is_w12_slider {
            let graph = name.starts_with("Slider_Anim") && name != crate::animator_override_layers::SLIDER;
            let timeline = name == "Slider_TlClipDur";
            let scrub = matches!(name.as_str(), "Slider_TlScrub" | "Slider_TlPreview");
            if crate::preview_lighting::is_slider(&name) {
                crate::preview_lighting::begin(state, app, crate::preview_lighting::Gesture::Slider);
            } else if !graph && !timeline && !scrub && !is_w12_slider {
                crate::prefab_input::begin(state, app);
            }
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            if graph { crate::inspector_anim2d::begin_controller_drag(state, app); }
            if timeline || scrub { state.focus_panel = FocusPanel::Timeline; }
            if matches!(name.as_str(), "Slider_TlTime" | "Slider_TlDur") { state.focus_panel = FocusPanel::Inspector; }
            if timeline {
                crate::legacy_animation::begin_timeline_drag(state, app, "Set Timeline duration");
            }
            if name.starts_with("Slider_Color") {
                crate::timeline_2d_actions::begin_color_drag(state);
                crate::color_picker::begin_input_color_drag(app, state);
                crate::rule_tile_actions::begin_tint(state);
                crate::lighting_2d_input::begin_color(state, app);
            }
            if thumb_x.is_none() { apply_slider_value(&name, t, state, app); }
            let id = if scrub && crate::timeline_panel::preview::current(state).is_some() { "Slider_TlPreview".into() } else { name.clone() };
            self.active_drag = Some(ActiveDrag::slider(id, rect, thumb_x, state));
            if !name.starts_with("Slider_Color") {
                state.close_menus();
            }
            return;
        }
        if crate::localization_preview::click(&name, state, app) || crate::localization_ui::picker_pointer(&name, state, app) { return; }
        if matches!(name.as_str(), "CompCtx_RevertComp" | "CompCtx_RemoveAddedComp" | "CompCtx_ApplyPrefab")
            && matches!(state.open_menu, OpenMenu::CompContext | OpenMenu::CanvasPicker) && state.component_menu_owner.is_some()
            && !crate::inspector_actions::components::pointer_menu_current(tree, state) { return; }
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
            "MaterialPickBtn" => Some(OpenMenu::MaterialPick),
            "TimelinePickBtn" => Some(OpenMenu::AnimationPick(crate::state::CompKind::Timeline)),
            "AnimatorPickBtn" => Some(OpenMenu::AnimationPick(crate::state::CompKind::Animator)),
            "CycleShaderBtn" => Some(OpenMenu::ShaderPick),
            "SurfaceShaderPickBtn" => Some(OpenMenu::SurfaceShaderPick),
            "ShadowModePickBtn" => Some(OpenMenu::ShadowModePick),
            "AlbedoTexPickBtn" => Some(OpenMenu::AlbedoTexPick),
            "NormalTexPickBtn" => Some(OpenMenu::NormalTexPick),
            "OrmTexPickBtn" => Some(OpenMenu::TexturePick(crate::asset_db::MaterialMap::Orm)),
            "EmissionTexPickBtn" | "EmissiveTexPickBtn" => Some(OpenMenu::TexturePick(crate::asset_db::MaterialMap::Emission)),
            "InspTagPick" => Some(OpenMenu::TagPick),
            "InspLayerPick" => Some(OpenMenu::LayerPick),
            "ProjCreateBtn" => Some(OpenMenu::ProjectCreate),
            "ProjTypeFilterBtn" => Some(OpenMenu::ProjectTypeFilter),
            crate::project_panel::favorites::BUTTON => Some(OpenMenu::ProjectFavorites),
            "ShadingBtn" => Some(OpenMenu::Shading),
            "SceneGizmoTypesBtn" => Some(OpenMenu::SceneGizmoTypes),
            "GameDisplayLbl" => Some(OpenMenu::GameCamera),
            "GameAspectBtn" => Some(OpenMenu::GameAspect),
            "RectAnchorPresetBtn" if crate::inspector_2d::selection::enabled(state, app, "RectAnchorPresetBtn") => Some(OpenMenu::AnchorPreset),
            _ => None,
        };
        if let Some(m) = menu_for {
            if matches!(m, OpenMenu::AlbedoTexPick | OpenMenu::NormalTexPick) && !crate::asset_db::material_inspector::active(state) && state.inspected_entities().len() <= 1 {
                if state.open_menu == m { state.close_menus(); }
                else { crate::inspector_2d::sprite_browser::open_texture(state, app, m == OpenMenu::NormalTexPick); }
                return;
            }
            let m = match m {
                OpenMenu::AlbedoTexPick => OpenMenu::TexturePick(crate::asset_db::MaterialMap::Base),
                OpenMenu::NormalTexPick => OpenMenu::TexturePick(crate::asset_db::MaterialMap::Normal),
                other => other,
            };
            let closing = state.open_menu == m;
            if !closing {
                if crate::component_search::active(m) { crate::component_search::reset(state); }
                if matches!(m, OpenMenu::MeshPick | OpenMenu::ShadowModePick | OpenMenu::ShaderPick | OpenMenu::SurfaceShaderPick) {
                    state.skin_ui.mesh_menu_owner = state.inspected_entity().map(|entity| (m, entity));
                }
            }
            state.submenu_id = None;
            state.menu_navigation.reset();
            state.open_menu = if closing { OpenMenu::None } else { m };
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
            || crate::inspector_components::physics_3d::is_joint_menu_anchor(&name)
            || matches!(name.as_str(), crate::inspector_lod_group::RESET | crate::inspector_lod_group::REMOVE)
            || state.open_menu == OpenMenu::ColorPicker && (
                name.starts_with("ColorHdrEv_")
                || name.starts_with("ColorSwatch_")
                    && (state.canvas_color_owner.is_some() || state.skin_ui.mesh_menu_owner.is_some_and(|(menu, _)| menu == OpenMenu::ColorPicker))
            )
            || crate::inspector_particle_2d::flipbook_actions::keep_menu(state, &name)
            || crate::inspector_ik2d::keep_picker_open(state, &name) || crate::inspector_panel::line_renderer_2d::keep_color_menu(state, &name) || crate::inspector_raw_image::keep_menu(state, &name) || crate::inspector_2d::inspector_sprite_shape_2d::actions::keep_menu(state, &name) {
            handle_unity_command(&name, state, app, renderer.as_deref_mut());
            return;
        }
        if crate::nav_actions::begin_scrub(state, app, &name, self.cursor_px[0]) || matches!(name.as_str(), "NavAddSurfaceBtn" | "NavAddAgentBtn" | "NavAddLinkBtn" | "NavAddObstacleBtn") && crate::nav_actions::command(&name, state, app, renderer.as_deref()) { return; } else if crate::inspector_components::physics_3d::is_attachment(&name) && crate::inspector_components::physics_3d::command(&name, state, app) { state.close_menus(); return; }
        if name == crate::project_panel::favorites::ADD_SELECTED {
            if crate::project_panel::favorites::pointer_context_current(tree, state) {
                handle_unity_command(&name, state, app, renderer.as_deref_mut());
                state.close_menus();
            }
            return;
        }
        // Hierarchy creation reads the popup source when resolving its parent.
        let hierarchy_create = state.open_menu == OpenMenu::HierContext && crate::scene_ops::create::menu_kind(&name).is_some()
            && crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1],
                &["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu"]).is_some();
        let keep_audio_menu = crate::state::audio::input::is_popup(state.open_menu) && name.starts_with("Audio");
        let keep_canvas_warning = state.open_menu == OpenMenu::GameCanvasWarnings
            && crate::viewport_tabs::canvas_warnings::routes_in_menu(&name);
        let keep_canvas_mode = name == crate::canvas_binding_ui::MODE_PICKER && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(name.as_str());
        let keep_mask_picker = crate::inspector_2d::inspector_ui_mask_actions::keep_sprite_picker(state, &name);
        let keep_inspector_menu = matches!(
            name.as_str(),
            "InspStaticFlagsBtn" | "InspPanelMenuBtn" | "DirLightType" | "PointLightType" | "SpotLightType"
        ) || name.starts_with("StaticFlag_")
            || name.starts_with("InspPanelMenuBtn_")
            || name.starts_with("CompMenu_")
            || name.starts_with("OpenColor_");
        if name == "InspStaticFlagsBtn" && state.open_menu == OpenMenu::StaticFlagsPick {
            state.close_menus();
            return;
        }
        if (name == "InspPanelMenuBtn" || name.starts_with("InspPanelMenuBtn_"))
            && state.open_menu == OpenMenu::InspectorPanelMenu
            && state.context_anchor_id == name
        {
            state.close_menus();
            return;
        }
        if !hierarchy_create && !keep_mask_picker && !keep_canvas_warning && !keep_audio_menu && !keep_canvas_mode && !keep_inspector_menu && !crate::inspector_particle_3d::keep_shared_picker(state, &name) && !crate::inspector_tilemap::keep_picker(state, &name) && !crate::inspector_skin2d::swap::keep_picker(state, &name) && !crate::inspector_2d::text_overflow::keep_picker(state, &name) && !crate::inspector_canvas_sprite_swap::keep_picker(state, &name) && !crate::canvas_layout_actions::aspect::keep_menu(state, &name) && !crate::script_debug_ui::keep_menu(state, &name) && !crate::lighting_2d_input::keep_menu(state, &name) && !crate::sprite_importer::normal_map::keep_menu(state, &name) && !crate::inspector_sprite_mask::keep_menu(state, &name) && !crate::inspector_2d::inline_sprites::keep_picker(state, &name) && !crate::inspector_standard_control_actions::keep_scrollbar_picker(state, &name) && !crate::texture_inspector::keep_picker(state, &name) { state.close_menus(); }
        let is_reorderable_fold = !state.is_playing
            && !state.multi_selected()
            && state.inspected_entity().is_some()
            && !matches!(name.as_str(), "Fold_Transform" | "Fold_Hierarchy" | "Fold_Assets")
            && (matches!(
                name.as_str(),
                "Fold_MeshFilter" | "Fold_Mesh" | "Fold_DecalProjector" | "Fold_Material"
                    | "Fold_DirLight" | "Fold_PointLight" | "Fold_SpotLight" | "Fold_Camera"
                    | "Fold_Light2D" | "Fold_ShadowCaster2D" | "Fold_NavLink3D" | "Fold_NavObstacle3D"
                    | "Fold_NavSurface3D" | "Fold_NavAgent3D" | "Fold_RigidBody" | "Fold_Collider"
                    | "Fold_Timeline" | "Fold_Animator" | "Fold_Audio" | "Fold_AudioLst"
            ) || name == crate::inspector_components::physics_3d::advanced::FOLD)
            && crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["InspectorBody"]).is_some();
        if is_reorderable_fold {
            state.focus_panel = FocusPanel::Inspector;
            self.inspector_drag = Some(InspectorDrag::CompReorder {
                trigger: name,
                start_y: self.cursor_px[1],
                active: false,
            });
            return;
        }
        let handled = handle_unity_command(&name, state, app, renderer.as_deref_mut());
        if hierarchy_create && state.open_menu == OpenMenu::HierContext { state.close_menus(); }
        if handled {
            if name == "InspSearchBox" || name.starts_with("InspSearchBox_") {
                let tab = state.inspector_pro.active_tab.clone();
                crate::name_edit::begin_search(state, &tab);
            }
            crate::inspector_2d::text_edit::press(state, app, &name, tree, self.cursor_px, self.modifiers.shift_key());
            crate::physics_2d::area_force::begin_number_drag(state, &name, self.cursor_px[0]);
            crate::sprite_authoring_ui::capture_input(state, &name);
            crate::lighting_2d_input::after_command(state, app, &name, self.cursor_px[0]);
            if name == "RectEditPrefSizeBtn" { crate::canvas_layout_ui::reveal_preferred(state, app, tree); }
            return;
        }
        if sprite_asset::press_project_item(
            &name, dbl, self.cursor_px, self.modifiers.control_key(), self.modifiers.shift_key(),
            button == MouseButton::Left && btn_state.is_pressed(), tree, state, app, &mut self.active_drag,
        ) {
            return;
        }

        if window::title_action(state, &name, dbl) { return; }
        let axis_button = name.strip_suffix("_Diagram").unwrap_or(&name);
        if let Some(axis) = crate::scene_camera::SCENE_AXIS_VIEWS.into_iter().find(|axis| axis.button == axis_button) {
            state.focus_panel = FocusPanel::Scene;
            state.set_camera_preset(Some(axis), app);
            return;
        }
        match name.as_str() {
            "HierarchySearchInput" => { state.focused_input = FocusedInput::HierarchySearch; state.focus_panel = FocusPanel::Hierarchy; }
            "AssetSearchInput" => { state.focused_input = FocusedInput::AssetSearch; state.focus_panel = FocusPanel::Assets; }
            "ProjectSearchInput" => { state.focused_input = FocusedInput::ProjectSearch; state.focus_panel = FocusPanel::Project; }
            "ConsoleSearchInput" => { state.focused_input = FocusedInput::ConsoleSearch; state.focus_panel = FocusPanel::Console; }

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
