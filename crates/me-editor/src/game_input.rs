//! Game input is forwarded only while the visible Game image owns focus.

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_base::Vec2;
use me_ecs::bevy_ecs;
use me_platform::{InputState, KeyCode, MouseButton};
use me_render::{ExtractedScene, PixelPerfectLayout};
use me_ui::pointer::PointerAction;
use me_ui::{UiRect, UiTree};
use me_ui_bridge::{CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport};

/// Input exposed to game systems during the simulation tick.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameInputState(pub InputState);

#[derive(Clone, Copy, me_ecs::Resource)]
pub(crate) struct GameViewportMetrics {
    pub texture_limit: u32,
    pub dpi_scale: f32,
}

pub(crate) fn game_viewport_metrics(world: &me_ecs::World) -> GameViewportMetrics {
    world.get_resource::<GameViewportMetrics>().copied().unwrap_or(GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.0 })
}

#[derive(Clone, Copy)]
pub(crate) enum GamePixelStatus {
    NoCamera,
    Disabled,
    Paused,
    Active(PixelPerfectLayout),
    Unavailable(&'static str),
}

impl GamePixelStatus {
    pub(crate) fn for_slot(world: &me_ecs::World, size: [u32; 2]) -> Self {
        let scene = world.resource::<ExtractedScene>();
        if scene.active_camera.is_none() { return Self::NoCamera; }
        if scene.camera.pixel_perfect_2d.is_none() { return Self::Disabled; }
        if size.contains(&0) { return Self::Paused; }
        match game_pixel_layout(scene, size, game_viewport_metrics(world).texture_limit) {
            Ok(Some(layout)) => Self::Active(layout),
            Ok(None) => Self::Paused,
            Err(reason) => Self::Unavailable(reason),
        }
    }
}

pub(crate) fn pixel_crop(layout: PixelPerfectLayout) -> [i64; 4] {
    let [x, y] = layout.offset;
    let [w, h] = layout.world_size.map(i64::from);
    let [sw, sh] = layout.output_size().map(i64::from);
    [(-x).max(0), (-y).max(0), (x + w - sw).max(0), (y + h - sh).max(0)]
}

#[derive(Default)]
pub(crate) struct GameInput {
    pub captured: bool,
    pub platform: InputState,
    pub pointer: Vec<(PointerAction, Option<[f32; 2]>, UiRect)>,
    sequence: u64,
    pub last_hit: Option<me_ecs::Entity>,
}

impl EditorState {
    pub(crate) fn flush_game_input(&mut self, app: &mut App) {
        app.world.resource_mut::<GameInputState>().0 = self.game_input.platform.clone();
        self.game_input.platform.begin_frame();
        self.flush_game_pointer(app);
    }

    pub(crate) fn flush_game_pointer(&mut self, app: &mut App) {
        for (action, position, slot) in std::mem::take(&mut self.game_input.pointer) {
            if action == PointerAction::Cancel {
                app.world.resource_mut::<CanvasRuntime>().cancel_pointer();
                self.game_input.last_hit = None;
            } else {
                self.route_game_pointer(app, slot, position, action);
            }
        }
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn sync_after_scene_edit(&mut self, app: &mut App) {
        let view = app.world.resource::<CanvasRuntime>().frame().view();
        if let Some(view) = view.filter(|view| view.id == 2) {
            self.sync_game_slot(app, view.viewport.window_slot);
        } else {
            app.tick_edit_only();
        }
    }

    pub(crate) fn sync_game_slot(&mut self, app: &mut App, slot: UiRect) {
        let view = sync_game_view(app, self, slot).1;
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame(world, view); });
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn route_game_pointer(&mut self, app: &mut App, slot: UiRect, position: Option<[f32; 2]>, action: PointerAction) -> CanvasPointerEvent {
        let view = sync_game_view(app, self, slot).1;
        self.game_input.sequence += 1;
        let sample = CanvasPointerSample { pointer_id: 0, action, position, time: self.game_input.sequence };
        let event = app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.route_pointer_in_view(world, view, sample));
        self.game_input.last_hit = event.hit.map(|hit| hit.entity);
        if event.layout_changed { self.sync_game_slot(app, slot); }
        self.log_canvas_diagnostics(app);
        event
    }

    pub(crate) fn log_canvas_diagnostics(&mut self, app: &mut App) {
        let mut runtime = app.world.resource_mut::<CanvasRuntime>();
        let diagnostics = runtime.take_diagnostics();
        let cancels = runtime.take_pointer_cancels();
        for issue in diagnostics {
            self.log("WARN", format!("Canvas view={} canvas={:?} entity={} mode={:?} binding={:?} reason={:?}",
                issue.view_id, issue.name, issue.entity.to_bits(), issue.mode, issue.binding_id(), issue.reason));
        }
        for event in cancels {
            self.log("INFO", format!("Canvas pointer canceled in Game: {:?}", event.cancel_reason));
        }
    }

    pub(crate) fn release_game_input(&mut self) {
        self.game_input.captured = false;
        self.game_input.platform = InputState::default();
        self.game_input.pointer.clear();
        self.game_cursor_left();
    }

    pub(crate) fn game_cursor_left(&mut self) {
        if self.game_input.pointer.last().is_none_or(|event| event.0 != PointerAction::Cancel) {
            self.game_input.pointer.push((PointerAction::Cancel, None, UiRect::default()));
        }
    }

    pub(crate) fn game_pointer(&mut self, tree: &UiTree, cursor: [f32; 2], action: PointerAction) -> bool {
        if !self.is_playing || self.is_paused {
            return false;
        }
        let inside = hover_name(tree, cursor[0], cursor[1]) == "game_view";
        if matches!(action, PointerAction::Press(_)) && !inside && self.game_input.captured {
            self.release_game_input();
            return false;
        }
        if inside && action == PointerAction::Press(MouseButton::Left) {
            self.game_input.captured = true;
            self.focus_panel = FocusPanel::Game;
        }
        if !self.game_input.captured {
            return false;
        }
        let Some(slot) = find_named_rect(tree, "game_view") else {
            self.release_game_input();
            return false;
        };
        let position = (inside || !me_ui::rect_layout::contains_pixel(slot, cursor)).then_some(cursor);
        if let Some(position) = position {
            let cursor = Vec2::from_array(position) - Vec2::new(slot.x, slot.y);
            self.game_input.platform.cursor_delta += cursor - self.game_input.platform.cursor_position;
            self.game_input.platform.cursor_position = cursor;
        }
        match action {
            PointerAction::Press(button) => self.game_input.platform.set_mouse_button(button, true),
            PointerAction::Release(button) => self.game_input.platform.set_mouse_button(button, false),
            _ => {}
        }
        if matches!(action, PointerAction::Move | PointerAction::Press(MouseButton::Left) | PointerAction::Release(MouseButton::Left)) {
            self.game_input.pointer.push((action, position, slot));
        }
        true
    }
}

pub(crate) fn canvas_viewport(size: [f32; 2], target_size: [u32; 2]) -> CanvasViewport {
    CanvasViewport { window_slot: UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] }, target_size, dpi_scale: 1.0 }
}

pub(crate) fn viewport_dimensions(world: &me_ecs::World, size: [f32; 2]) -> [u32; 2] {
    let render_scale = world.get_resource::<me_render::RenderPipelineAsset>().map_or(1.25, |p| p.render_scale.clamp(0.5, 2.0));
    size.map(|value| ((value.round().max(64.0) * render_scale).round() as u32).clamp(64, 4096))
}

pub(crate) fn game_viewport_dimensions(world: &me_ecs::World, size: [f32; 2]) -> [u32; 2] {
    let physical = physical_size(size);
    if physical.contains(&0) { return physical; }
    let max_side = game_viewport_metrics(world).texture_limit;
    let pixel = world.get_resource::<ExtractedScene>()
        .is_some_and(|scene| matches!(game_pixel_layout(scene, physical, max_side), Ok(Some(_))));
    if pixel { physical } else { viewport_dimensions(world, size) }
}

pub(crate) fn game_canvas_viewport(world: &me_ecs::World, size: [f32; 2], target: [u32; 2]) -> CanvasViewport {
    CanvasViewport { dpi_scale: game_viewport_metrics(world).dpi_scale, ..canvas_viewport(size, target) }
}

fn game_pixel_layout(scene: &ExtractedScene, size: [u32; 2], limit: u32) -> Result<Option<PixelPerfectLayout>, &'static str> {
    if scene.camera.pixel_perfect_2d.is_some() && size.into_iter().any(|side| side > limit) {
        return Err("Game slot exceeds the GPU texture limit");
    }
    scene.pixel_perfect_layout(size, limit)
}

// Dock slot bounds are already measured in window physical pixels.
pub(crate) fn physical_size(size: [f32; 2]) -> [u32; 2] {
    if size.into_iter().any(|axis| !axis.is_finite() || axis <= 0.0) { return [0; 2]; }
    size.map(|value| value.round().max(1.0) as u32)
}

pub(crate) fn game_view(world: &me_ecs::World, slot: UiRect, target_size: [u32; 2], scene: &me_render::ExtractedScene) -> CanvasView {
    let metrics = game_viewport_metrics(world);
    let viewport = CanvasViewport { window_slot: slot, target_size, dpi_scale: metrics.dpi_scale };
    CanvasView::from_extracted(2, viewport, scene, metrics.texture_limit)
}

pub(crate) fn sync_game_view(app: &mut App, state: &EditorState, slot: UiRect) -> (crate::ViewportSceneSlot, CanvasView) {
    let size = [slot.width, slot.height];
    let aspect = slot.width.max(1.0) / slot.height.max(1.0);
    app.world.resource_mut::<me_render::ExtractedScene>().aspect = aspect;
    app.tick_edit_only();
    let [w, h] = game_viewport_dimensions(&app.world, size);
    let mut scene = crate::build_viewport_scene(app, state, false, aspect);
    if physical_size(size).into_iter().any(|side| side > game_viewport_metrics(&app.world).texture_limit) {
        scene.camera.pixel_perfect_2d = None;
    }
    let view = game_view(&app.world, slot, [w, h], &scene);
    ((![w, h].contains(&0)).then_some((scene, w, h)), view)
}

pub(crate) fn mouse_button(button: winit::event::MouseButton) -> Option<MouseButton> {
    use winit::event::MouseButton as W;
    Some(match button {
        W::Left => MouseButton::Left,
        W::Right => MouseButton::Right,
        W::Middle => MouseButton::Middle,
        W::Back => MouseButton::Back,
        W::Forward => MouseButton::Forward,
        W::Other(_) => return None,
    })
}

pub(crate) fn key_code(key: winit::keyboard::KeyCode) -> KeyCode {
    use winit::keyboard::KeyCode as W;
    match key {
        W::KeyB => KeyCode::B, W::KeyC => KeyCode::C, W::KeyF => KeyCode::F,
        W::KeyG => KeyCode::G, W::KeyH => KeyCode::H, W::KeyI => KeyCode::I,
        W::KeyJ => KeyCode::J, W::KeyK => KeyCode::K, W::KeyL => KeyCode::L,
        W::KeyM => KeyCode::M, W::KeyN => KeyCode::N, W::KeyO => KeyCode::O,
        W::KeyP => KeyCode::P, W::KeyR => KeyCode::R, W::KeyT => KeyCode::T,
        W::KeyU => KeyCode::U, W::KeyV => KeyCode::V, W::KeyX => KeyCode::X,
        W::Digit0 => KeyCode::Digit0, W::Digit1 => KeyCode::Digit1, W::Digit2 => KeyCode::Digit2,
        W::Digit3 => KeyCode::Digit3, W::Digit4 => KeyCode::Digit4, W::Digit5 => KeyCode::Digit5,
        W::Digit6 => KeyCode::Digit6, W::Digit7 => KeyCode::Digit7, W::Digit8 => KeyCode::Digit8,
        W::Digit9 => KeyCode::Digit9, W::F3 => KeyCode::F3, W::F4 => KeyCode::F4,
        W::F6 => KeyCode::F6, W::F7 => KeyCode::F7, W::F8 => KeyCode::F8,
        W::F9 => KeyCode::F9, W::F10 => KeyCode::F10, W::F11 => KeyCode::F11, W::F12 => KeyCode::F12,
        _ => KeyCode::from_winit(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_render::{CameraClearFlags, CameraProjection, ExtractedCamera, ExtractedScene, PixelPerfectCamera2D, RenderPipelineAsset};

    #[test]
    fn pixel_perfect_game_input_uses_physical_size_and_native_dpi() {
        let mut world = me_ecs::World::new();
        world.insert_resource(RenderPipelineAsset { render_scale: 1.25, ..Default::default() });
        world.insert_resource(GameViewportMetrics { texture_limit: 8192, dpi_scale: 1.5 });
        let camera = world.spawn_empty().id();
        world.insert_resource(ExtractedScene {
            active_camera: Some(camera),
            camera: ExtractedCamera {
                projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor, view: me_base::Mat4::IDENTITY,
                pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default()
            }, ..Default::default()
        });
        let slot = [1025.0, 769.0];
        let physical = game_viewport_dimensions(&world, slot);
        assert_eq!(physical, [1025, 769]);
        let viewport = game_canvas_viewport(&world, slot, physical);
        assert_eq!(viewport.dpi_scale, 1.5);
        let local = viewport.window_to_target([8.0, 8.0]).unwrap();
        assert!((Vec2::from_array(local) - Vec2::splat(8.0)).length() < 0.0001);
        world.resource_mut::<ExtractedScene>().camera.pixel_perfect_2d = None;
        let scaled = game_viewport_dimensions(&world, slot);
        assert_eq!(scaled, [1281, 961]);
        assert_eq!(game_canvas_viewport(&world, slot, scaled).dpi_scale, 1.5);
    }
}
