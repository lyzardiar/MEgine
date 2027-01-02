//! Mouse wheel routing for the active editor surface.

use super::{ActiveDrag, EditorInputController};
use crate::controls_ctx::{hover_name, route_wheel_scroll};
use crate::state::EditorState;
use me_app::App;
use me_ui::UiTree;
use winit::event::MouseScrollDelta;

impl EditorInputController {
    pub fn handle_wheel(&mut self, delta: MouseScrollDelta, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        // A minimized window drops its last tree. There is no surface to scroll.
        if tree.is_none() || self.dock_tab_captured() { return; }
        crate::agent_panel::approval_keys::clear(state);
        if crate::surface_preview::graph::active(state) {
            crate::surface_preview::graph::input::wheel(delta, tree, self.cursor_px, state);
            return;
        }
        crate::project_panel::marquee::cancel(state);
        if crate::modal_windows::blocks_workspace(state) { return; }
        if state.project_split.dragging()
            || self.inspector_drag.is_some()
            || matches!(self.active_drag, Some(ActiveDrag::HierarchyScroll(_)))
        {
            return;
        }
        if crate::external_project_ui::wheel(delta, tree, self.cursor_px, state) { return; }
        if state.ik2d_drag.is_some() || crate::physics_2d::joints_gizmo::active(state) || crate::state::audio::overlay::gizmos::captured(state) { return; }
        if state.code.debugger.paused.is_some() {
            let lines = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(at) => at.y as f32 / 40.0 };
            if let Some(tree) = tree { crate::script_debug_ui::paused_wheel(tree, state, self.cursor_px, lines); }
            return;
        }
        // A held Scene RMB owns fly speed even after the pointer crosses another dock.
        // Game keeps priority when it actually owns the input capture.
        if !state.scene_is_2d && !state.game_capture_owned()
            && let Some(ActiveDrag::SceneRmbFly { moved, .. }) = self.active_drag.as_mut()
        {
            let lines = match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 36.0,
            };
            if lines.is_finite() && lines != 0.0 {
                *moved = true;
                self.fly_speed = (self.fly_speed * (1.0 + lines * 0.18).clamp(0.5, 1.8)).clamp(1.0, 80.0);
                state.status_message = format!("Fly Speed: {:.1} m/s", self.fly_speed);
            }
            return;
        }
        if tree.is_some_and(|tree| self.wheel_frame_debugger_graph(tree, delta, state)) { return; }
        let scroll = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 36.0 };
        if tree.is_some_and(|tree| crate::menu_engine::native::wheel(tree, state, self.cursor_px, scroll)) { return; }
        if tree.is_some_and(|tree| crate::urp_settings::scroll_quality(state, tree, self.cursor_px, scroll)) { return; }
        if crate::inspector_2d::sprite_browser::wheel(state, scroll) { return; }
        if tree.is_some_and(|tree| crate::color_picker::wheel::contains_point(tree, self.cursor_px)) { return; }
        if tree.is_some_and(|tree| crate::component_search::wheel(state, app, tree, self.cursor_px, scroll) || crate::inspector_skin2d::swap::wheel(state, app, tree, self.cursor_px, scroll)) { return; }
        if tree.is_some_and(|tree| crate::inspector_particle_2d::scroll(state, tree, self.cursor_px, scroll)) { return; }
        if tree.is_some_and(|tree| crate::menu_engine::wheel_main_menu(tree, state, self.cursor_px, scroll)) { return; }
        if tree.is_some_and(|tree| self.wheel_sprite_preview(tree, state, scroll)) { return; }
        if tree.is_some_and(|tree| state.game_wheel(tree, self.cursor_px, delta, self.modifiers.shift_key(), app)) { return; }
        if crate::particle_preview::input::scroll(&mut state.particle_preview, tree, self.cursor_px, scroll) { return; }
        if let Some(tree) = tree {
            let horizontal = match delta { MouseScrollDelta::LineDelta(x, _) => x, MouseScrollDelta::PixelDelta(p) => p.x as f32 / 36.0 };
            if state.dock.is_tab_active("copilot") && scroll.is_finite()
                && crate::controls_ctx::region_at(tree, self.cursor_px[0], self.cursor_px[1], &["AgentMessages"]).is_some()
                && crate::agent_panel::scroll(state, scroll * 36.0) { return; }
            if crate::code_editor::wheel(state, tree, self.cursor_px, horizontal, scroll, self.modifiers.shift_key()) { return; }
            if crate::gpu_profiler_ui::scroll(state, tree, self.cursor_px, [horizontal, scroll]) { return; }
            if crate::inspector_particle_3d::scroll(state, self.cursor_px, scroll) { return; }
            if crate::inspector_components::physics_3d::scroll(state, tree, self.cursor_px, scroll) || crate::physics_2d::scroll(state, app, tree, self.cursor_px, scroll) { return; }
            let [x, y] = self.cursor_px;
            if self.active_drag.is_none() && self.modifiers.control_key()
                && crate::project_panel::split::zoom_wheel(tree, state, self.cursor_px, scroll) { return; }
            if crate::controls_ctx::region_at(tree, x, y, &["TlDopesheetBody"]).is_some()
                && let (Some(view), Some(content)) = (crate::controls_ctx::find_named_rect(tree, "TlDopesheetBody"), crate::controls_ctx::find_named_rect(tree, "TlDopesheetTracks"))
            {
                state.tools.tl_scroll = (view.y - content.y - scroll * 24.0).clamp(0.0, (content.height - view.height).max(0.0));
                return;
            }
            if crate::controls_ctx::region_at(tree, x, y, &["AudioMixerPane"]).is_some() {
                if let (Some(view), Some(content)) = (crate::controls_ctx::find_named_rect(tree, "AudioMixerPane"), crate::controls_ctx::find_named_rect(tree, "AudioMixerPane::Body")) {
                    state.mixer_scroll = (state.mixer_scroll - scroll * 36.0).clamp(0.0, (content.height - view.height).max(0.0));
                }
                return;
            }
            if crate::controls_ctx::region_at(tree, x, y, &["TilePalette"]).is_some() {
                crate::tile_palette::scroll(state, scroll);
                return;
            }
            if self.modifiers.control_key() && hover_name(tree, x, y) == "SpritePreviewBox"
                && state.sprite_normal_preview.mode == crate::sprite_importer::normal_map::PreviewMode::Albedo
            {
                state.sprite_normal_preview.zoom = (state.sprite_normal_preview.zoom * (scroll * 0.12).exp()).clamp(0.5, 8.0);
                return;
            }
            if crate::sprite_authoring_ui::scroll(state, tree, self.cursor_px, scroll) { return; }
            if crate::controls_ctx::region_at(tree, x, y, &["AudioImporter"]).is_some() {
                let max = state.scroll_max.get()[3];
                state.insp_scroll = (state.insp_scroll - scroll * 24.0).clamp(0.0, max);
                return;
            }
            let insp_lines = match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
            };
            for tab_id in ["inspector#2", "inspector#3", "inspector#4"] {
                let body_name = crate::panels::inspector_scroll::body_name(tab_id);
                if crate::controls_ctx::region_at(tree, x, y, &[body_name.as_str()]).is_some() {
                    let max_scroll = state.inspector_pro.secondary_scroll_max(tab_id).max(0.0);
                    let step = insp_lines * 3.0 * 22.0;
                    let tab = state.inspector_pro.secondary_mut(tab_id);
                    tab.scroll = (tab.scroll - step).clamp(0.0, max_scroll);
                    return;
                }
            }
        }
        if state.tile_brush.mode().is_some() && tree.is_some_and(|tree| hover_name(tree, self.cursor_px[0], self.cursor_px[1]) == "scene_view") {
            state.tile_brush.begin_scroll();
        }
        route_wheel_scroll(self.cursor_px, delta, tree, state, app);
    }
}
