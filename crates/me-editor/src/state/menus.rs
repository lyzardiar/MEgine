use super::{ColorTarget, EditorState, FocusedInput, OpenMenu, audio};

impl EditorState {
    pub(crate) fn clear_scene_context(&mut self) {
        self.scene_ctx_hit = None;
        self.scene_ctx_front = None;
        self.scene_ctx_ground = None;
        self.scene_ctx_point_2d = None;
    }

    pub fn close_menus(&mut self) {
        if crate::inspector_panel::prefab::apply::writing(self) { return; }
        self.restore_probe.get_mut().take();
        self.clear_scene_context();
        if matches!(self.open_menu, OpenMenu::AlbedoTexPick | OpenMenu::NormalTexPick) { self.skin_ui.mesh_menu_owner = None; }
        if self.open_menu == OpenMenu::Skin3dPicker { crate::animator_skin3d_ext::authoring::close_picker(self); }
        if crate::inspector_2d::sprite_browser::active(self) { self.ime_preedit.clear(); }
        self.sprite_browser = Default::default();
        self.raw_image.picker = None;
        self.color_wheel.reset_interaction();
        if self.raw_image.tint_draft.take().is_some() { self.color_target = None; }
        crate::inspector_standard_control_actions::close_scrollbar_picker(self);
        crate::canvas_layout_actions::aspect::close_picker(self);
        crate::inspector_2d::text_overflow::close_picker(self);
        crate::inspector_canvas_sprite_swap::close_picker(self);
        self.canvas_controls.mask_picker_owner = None;
        crate::physics_2d::interpolation::close_picker(self);
        crate::inspector_panel::trail::close_popup(self);
        crate::inspector_image_fill::gradient::cancel(self);
        if matches!(self.color_target, Some(ColorTarget::GraphicEffect(_))) { crate::inspector_graphic_effects::cancel(self); }
        self.prefab_ui.apply.close();
        crate::inspector_panel::tile_inspector_actions::input::finish_tint(self);
        self.tile_asset_draft.picker_anchor = None;
        audio::input::closed_clip_picker(self);
        self.audio.search_focused = false;
        crate::rule_tile_actions::finish_tint(self);
        self.tile_brush.menu_open = false;
        if crate::component_search::active(self.open_menu) { self.ime_preedit.clear(); }
        // The search field lives inside the popup. Leaving its id here steals the
        // first Tab from the newly added component, even after the popup is gone.
        if self.canvas_controls.focus.as_deref() == Some(crate::component_search::INPUT) {
            self.canvas_controls.focus = None;
        }
        self.component_search = Default::default();
        self.inspector_folds.menu_targets = None;
        self.component_menu_owner = None;
        self.skin2d.joint_picker = None;
        self.skin2d.rig_picker = None;
        crate::rig_3d::close_picker(self);
        self.open_menu = OpenMenu::None;
        self.inline_sprite_inspector.close_picker();
        self.event_trigger_picker = None;
        crate::inspector_particle_2d::collision::popup::dismiss(self);
        self.physics_3d_ui.clear_popup();
        self.physics_ui.dismiss_popups();
        self.physics_ui.dismiss_composite_picker();
        self.rule_tile.picker_anchor = None;
        self.script_ui.popup = None;
        self.script_ui.open_dropdown = None;
        self.camera_follow.picker = None;
        crate::render_texture_actions::dismiss(self);
        crate::inspector_camera_stack_2d::dismiss_popup(self);
        if self.font_ui.picker.take().is_some() { self.ime_preedit.clear(); }
        crate::localization_actions::close_picker(self);
        if self.focused_input == FocusedInput::CameraFollowTargetSearch { self.focused_input = FocusedInput::None; self.ime_preedit.clear(); }
        if self.focused_input == FocusedInput::ScriptMenuSearch { self.focused_input = FocusedInput::None; }
        if matches!(self.focused_input, FocusedInput::PhysicsBodySearch | FocusedInput::PhysicsMaterialSearch) {
            self.focused_input = FocusedInput::None;
            self.ime_preedit.clear();
        }
        self.submenu_id = None;
        self.menu_navigation.reset();
    }
}
