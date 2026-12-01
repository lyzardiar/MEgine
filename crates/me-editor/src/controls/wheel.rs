//! Mouse wheel routing for the active editor surface.

use super::{ActiveDrag, EditorInputController};
use crate::controls_ctx::{find_named_rect, hover_name, route_wheel_scroll};
use crate::state::EditorState;
use me_app::App;
use me_ui::UiTree;
use winit::event::MouseScrollDelta;

impl EditorInputController {
    pub fn handle_wheel(&mut self, delta: MouseScrollDelta, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        if state.script_debug.paused.is_some() {
            let lines = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(at) => at.y as f32 / 40.0 };
            if let Some(tree) = tree { crate::script_debug_ui::paused_wheel(tree, state, self.cursor_px, lines); }
            return;
        }
        if tree.is_some_and(|tree| state.game_wheel(tree, self.cursor_px, delta, self.modifiers.shift_key(), app)) { return; }
        if crate::particle_preview::input::blocks_wheel(&state.particle_preview, tree, self.cursor_px) { return; }
        let scroll = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 36.0 };
        if let Some(tree) = tree {
            if crate::inspector_particle_2d::scroll(state, tree, self.cursor_px, scroll) || crate::physics_2d::scroll(state, tree, self.cursor_px, scroll) { return; }
            let [x, y] = self.cursor_px;
            if crate::controls_ctx::region_at(tree, x, y, &["TilePalette"]).is_some() {
                crate::tile_palette::scroll(state, scroll);
                return;
            }
            if let Some(rect) = find_named_rect(tree, "SpriteSliceCanvas").filter(|rect| rect.contains(x, y)) {
                crate::sprite_slice_editor::zoom(state, rect, self.cursor_px, scroll);
                return;
            }
            if self.modifiers.control_key() && hover_name(tree, x, y) == "SpritePreviewBox"
                && state.sprite_normal_preview.mode == crate::sprite_importer::normal_map::PreviewMode::Albedo
            {
                state.sprite_normal_preview.zoom = (state.sprite_normal_preview.zoom * (scroll * 0.12).exp()).clamp(0.5, 8.0);
                return;
            }
            if ["SpriteSliceProperties", "SpriteAtlasBody", "SpriteImporterBody", "TileAssetInspectorBody"].iter().any(|name| find_named_rect(tree, name).is_some_and(|rect| rect.contains(x, y))) {
                let max = state.scroll_max.get()[3];
                state.insp_scroll = (state.insp_scroll - scroll * 24.0).clamp(0.0, max);
                return;
            }
        }
        if !state.scene_is_2d && matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) {
            let dy = match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 36.0,
            };
            self.fly_speed = (self.fly_speed * (1.0 + dy * 0.18).clamp(0.5, 1.8)).clamp(1.0, 80.0);
            state.status_message = format!("Fly Speed: {:.1} m/s", self.fly_speed);
            return;
        }
        if state.tile_brush.mode().is_some() && tree.is_some_and(|tree| hover_name(tree, self.cursor_px[0], self.cursor_px[1]) == "scene_view") {
            state.tile_brush.begin_scroll();
        }
        route_wheel_scroll(self.cursor_px, delta, tree, state, app);
    }
}
