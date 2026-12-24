//! Pointer capture for the Atlas and Sprite Editor canvases.

use super::{ActiveDrag, EditorInputController};
use crate::canvas_preview::PreviewCamera;
use crate::controls_ctx::resolve_hit;
use crate::state::EditorState;
use me_app::App;
use me_ui::{UiRect, UiTree};
use std::path::{Path, PathBuf};
use winit::event::{ElementState, MouseButton};

#[derive(Clone, Copy, Debug)]
enum Canvas { Atlas, Slice }

impl Canvas {
    fn named(name: &str) -> Option<Self> {
        match name { "SpriteAtlasPagePreview" => Some(Self::Atlas), "SpriteSliceCanvas" => Some(Self::Slice), _ => None }
    }

    fn camera(self, state: &mut EditorState) -> Option<(&Path, &mut PreviewCamera)> {
        match self {
            Self::Atlas => state.sprite_atlas.as_mut().map(|draft| draft.preview_camera()),
            Self::Slice => state.sprite_import.as_mut().map(|draft| draft.preview_camera()),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PreviewPan {
    canvas: Canvas,
    asset: PathBuf,
    start: [f32; 2],
    pan: [f32; 2],
}

impl PreviewPan {
    fn apply(&self, state: &mut EditorState, position: [f32; 2]) {
        if let Some((asset, camera)) = self.canvas.camera(state) && asset == self.asset {
            camera.pan_px = std::array::from_fn(|axis| self.pan[axis] + position[axis] - self.start[axis]);
        }
    }
}

impl EditorInputController {
    pub(crate) fn cancel_sprite_asset_drag(&mut self, state: &mut EditorState) -> bool {
        if !matches!(self.active_drag, Some(ActiveDrag::SpriteAsset { .. } | ActiveDrag::AudioAsset { .. })) { return false; }
        state.audio.drop_feedback = None;
        state.physics_ui.material_drag_owner = None;
        state.physics_ui.material_hover = None;
        state.material_drag = None;
        state.render_texture.hover = None;
        crate::inspector_panel::tile_inspector_actions::input::drag_hover(state, None, self.cursor_px, None);
        self.active_drag = None;
        crate::inspector_particle_2d::flipbook_actions::cancel_drag(state);
        true
    }

    pub(super) fn press_sprite_preview(&mut self, state: &mut EditorState, app: &mut App, name: &str, rect: UiRect, button: MouseButton) -> bool {
        let Some(canvas) = Canvas::named(name) else { return false };
        if !matches!(button, MouseButton::Left | MouseButton::Middle) { return false; }
        crate::keyboard::finish_text_focus(state, app);
        state.close_menus();
        if button == MouseButton::Middle {
            self.active_drag = canvas.camera(state).map(|(asset, camera)| ActiveDrag::SpritePreviewPan(PreviewPan {
                canvas, asset: asset.to_owned(), start: self.cursor_px, pan: camera.pan_px,
            }));
        } else {
            match canvas {
                Canvas::Atlas => crate::sprite_atlas_ui::select_preview_entry(state, rect, self.cursor_px),
                Canvas::Slice => {
                    let dpi = crate::game_input::game_viewport_metrics(&app.world).dpi_scale;
                    self.active_drag = crate::sprite_slice_editor::begin_drag(state, rect, self.cursor_px, dpi).map(|drag| ActiveDrag::SpriteSlice(Box::new(drag)));
                }
            }
        }
        true
    }

    pub(super) fn move_sprite_preview(&self, state: &mut EditorState) -> bool {
        match &self.active_drag {
            Some(ActiveDrag::SpritePreviewPan(pan)) => pan.apply(state, self.cursor_px),
            Some(ActiveDrag::SpriteSlice(_)) => {}
            _ => return false,
        }
        true
    }

    pub(super) fn sprite_preview_button(&mut self, state: &mut EditorState, button: MouseButton, action: ElementState) -> bool {
        match &self.active_drag {
            Some(ActiveDrag::SpritePreviewPan(pan)) => {
                if button == MouseButton::Middle && action == ElementState::Released {
                    pan.apply(state, self.cursor_px);
                    self.active_drag = None;
                }
                true
            }
            Some(ActiveDrag::SpriteSlice(_)) => button != MouseButton::Left || action.is_pressed(),
            _ => false,
        }
    }

    pub(crate) fn cancel_sprite_preview_drag(&mut self, state: &mut EditorState) -> bool {
        if !matches!(self.active_drag, Some(ActiveDrag::SpritePreviewPan(_) | ActiveDrag::SpriteSlice(_))) { return false; }
        if let Some(ActiveDrag::SpritePreviewPan(pan)) = self.active_drag.take() { pan.apply(state, pan.start); }
        true
    }

    pub(super) fn wheel_sprite_preview(&self, tree: &UiTree, state: &mut EditorState, lines: f32) -> bool {
        if matches!(self.active_drag, Some(ActiveDrag::SpritePreviewPan(_) | ActiveDrag::SpriteSlice(_))) { return true; }
        let [x, y] = self.cursor_px;
        let Some((name, view)) = tree.hit_test(x, y).and_then(|id| resolve_hit(tree, id)) else { return false };
        match Canvas::named(&name) {
            Some(Canvas::Atlas) => crate::sprite_atlas_ui::zoom_preview(state, view, self.cursor_px, lines),
            Some(Canvas::Slice) => if let Some(draft) = &mut state.sprite_import { draft.zoom_preview(view, self.cursor_px, lines); },
            None => return false,
        }
        true
    }
}
