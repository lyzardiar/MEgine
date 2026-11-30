//! Game View pointer, wheel, keyboard and text input.

mod text;

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_base::Vec2;
use me_ecs::bevy_ecs;
use me_platform::{GamepadId, GamepadState, InputState, KeyCode, Modifiers, MouseButton};
use me_scene::{CanvasScaleMode, CanvasScaler, UiCanvas};
use me_ui::pointer::PointerAction;
use me_ui::{PaintOutput, UiRect, UiTree};
use me_ui_bridge::{CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID};
use winit::event::MouseScrollDelta;

/// Input exposed to game systems during the simulation tick.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameInputState(pub InputState, pub Vec<(GamepadId, GamepadState)>);

#[derive(Clone, Copy, me_ecs::Resource)]
pub(crate) struct GameViewportMetrics {
    pub texture_limit: u32,
    pub dpi_scale: f32,
}

pub(crate) fn game_viewport_metrics(world: &me_ecs::World) -> GameViewportMetrics {
    world.get_resource::<GameViewportMetrics>().copied().unwrap_or(GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.0 })
}

pub(crate) type GameSlot = ([f32; 2], [u32; 2], f32);

fn valid_game_size(size: [f32; 2]) -> bool { size.into_iter().all(|axis| axis.is_finite() && axis >= 1.0) }

fn valid_game_slot(viewport: CanvasViewport) -> Option<GameSlot> {
    let size = [viewport.window_slot.width, viewport.window_slot.height];
    (viewport.is_valid() && viewport.dpi_scale > 0.0 && valid_game_size(size)).then_some((size, viewport.target_size, viewport.dpi_scale))
}

pub(crate) fn game_view_hit(tree: &UiTree, cursor: [f32; 2]) -> bool {
    match hover_name(tree, cursor[0], cursor[1]).as_str() {
        "game_view" => true,
        "GameStatsOverlay" => find_named_rect(tree, "game_view").is_some_and(|slot| me_ui::rect_layout::contains_pixel(slot, cursor)),
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct GameInput {
    pub captured: bool,
    pub platform: InputState,
    pub pointer: Vec<(PointerAction, Option<[f32; 2]>, UiRect)>,
    pub(crate) gamepads: Vec<(GamepadId, GamepadState)>,
    pub(crate) key_presses: Vec<KeyCode>,
    pub(crate) key_modifiers: Option<Modifiers>,
    pub(crate) typed_samples: Vec<(Option<KeyCode>, std::ops::Range<usize>)>,
    pub(crate) held_keys: std::collections::HashSet<winit::keyboard::KeyCode>,
    pub(crate) frozen: bool,
    pub(crate) hide_left_release: bool,
    sequence: u64,
    text: text::GameTextInput,
    pub last_hit: Option<me_ecs::Entity>,
}

impl GameInput {
    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }
}

impl EditorState {
    pub(crate) fn flush_game_pointer(&mut self, app: &mut App) {
        self.sync_game_lifecycle(app);
        for (action, position, slot) in std::mem::take(&mut self.game_input.pointer) {
            if action == PointerAction::Cancel {
                app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.focus_lost(world));
                *app.world.resource_mut::<GameInputState>() = GameInputState::default();
                self.game_input.last_hit = None;
            } else if self.game_live() {
                let event = self.route_game_pointer(app, slot, position, action);
                if !self.game_captured() { continue; }
                let input = &mut self.game_input;
                if let Some(position) = position {
                    let cursor = Vec2::from_array(position) - Vec2::new(slot.x, slot.y);
                    if !event.consumed { input.platform.cursor_delta += cursor - input.platform.cursor_position; }
                    input.platform.cursor_position = cursor;
                }
                match action {
                    PointerAction::Press(MouseButton::Left) if !event.consumed => input.platform.set_mouse_button(MouseButton::Left, true),
                    PointerAction::Release(MouseButton::Left) if input.platform.is_mouse_down(MouseButton::Left) => {
                        input.hide_left_release = event.consumed;
                        input.platform.set_mouse_button(MouseButton::Left, false);
                    }
                    _ => {}
                }
            }
        }
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn canvas_reference(&self, world: &mut me_ecs::World) -> CanvasViewport {
        let (size, target, dpi_scale) = self.last_valid_game_slot.unwrap_or_else(|| {
            let reference = world.query::<&UiCanvas>().iter(world).next().is_some()
                .then(|| me_ui_bridge::first_active_overlay(world)).flatten()
                .and_then(|root| world.get::<CanvasScaler>(root))
                .filter(|scaler| scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize && valid_game_size(scaler.reference_resolution));
            let size = reference.map_or([1280.0, 720.0], |scaler| scaler.reference_resolution);
            (size, physical_size(size), 1.0)
        });
        CanvasViewport { dpi_scale, ..canvas_viewport(size, target) }
    }

    pub(crate) fn refresh_canvas_reference(&self, app: &mut App) {
        let mut viewport = self.canvas_reference(&mut app.world);
        let cached = app.world.resource::<CanvasRuntime>().frame().view().filter(|view| view.id == 2);
        if let Some(cached) = cached.filter(|view| valid_game_slot(view.viewport) == self.last_valid_game_slot && self.last_valid_game_slot.is_some()) {
            viewport.window_slot = cached.viewport.window_slot;
        }
        let scene = app.world.resource::<me_render::ExtractedScene>();
        let mut view = game_view(&app.world, viewport.window_slot, viewport.target_size, scene);
        view.viewport.dpi_scale = viewport.dpi_scale;
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame_with_text(world, view, None); });
    }

    pub(crate) fn sync_after_scene_edit(&mut self, app: &mut App) {
        app.tick_edit_only();
        self.refresh_canvas_reference(app);
        self.log_canvas_diagnostics(app);
        crate::physics_2d::report_diagnostics(self, app);
    }

    pub(crate) fn remember_game_view(&mut self, viewport: CanvasViewport) -> bool {
        let Some(reference) = valid_game_slot(viewport) else { return false; };
        self.last_valid_game_slot = Some(reference);
        true
    }

    pub(crate) fn sync_game_slot(&mut self, app: &mut App, slot: UiRect) {
        let view = sync_game_view(app, self, slot).1;
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame_with_text(world, view, None); });
        if !self.remember_game_view(view.viewport) {
            if self.game_input.captured {
                self.release_game_input();
                self.flush_game_pointer(app);
            } else {
                app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.focus_lost(world));
                self.game_input.last_hit = None;
            }
            self.refresh_canvas_reference(app);
        }
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn build_live_viewport_tree(&mut self, app: &mut App, size: [u32; 2], mut collect: impl FnMut(&UiTree) -> PaintOutput) -> (UiTree, PaintOutput) {
        let theme = crate::theme_ext::build_ide_theme();
        let [width, height] = size.map(|axis| axis as f32);
        self.refresh_canvas_reference(app);
        self.log_canvas_diagnostics(app);
        let mut tree = crate::workspace::build_editor_ui_tree(&theme, app, self, width, height);
        let mut paint = collect(&tree);
        let slot = paint.viewports.iter().find(|slot| slot.view_id == 2).map(|slot| slot.rect);
        let prior = app.world.resource::<CanvasRuntime>().frame().view().map(|view| view.viewport);
        let next = slot.map(|slot| game_slot_viewport(&app.world, slot)).filter(|viewport| valid_game_slot(*viewport).is_some());
        let reference_changed = next.is_some_and(|viewport| valid_game_slot(viewport) != self.last_valid_game_slot || Some(viewport) != prior);
        if reference_changed || (self.game_input.captured && next.is_none()) {
            self.sync_game_slot(app, next.map_or(UiRect::default(), |viewport| viewport.window_slot));
            tree = crate::workspace::build_editor_ui_tree(&theme, app, self, width, height);
            paint = collect(&tree);
        }
        (tree, paint)
    }

    pub(crate) fn route_game_pointer(&mut self, app: &mut App, slot: UiRect, position: Option<[f32; 2]>, action: PointerAction) -> CanvasPointerEvent {
        let view = sync_game_view(app, self, slot).1;
        let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: self.game_input.next_sequence() };
        let event = app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
            canvas.layout_frame_with_text(world, view, None);
            canvas.route_pointer(world, sample)
        });
        self.game_input.last_hit = event.hit.map(|hit| hit.entity);
        if let Some(click) = event.click { self.log_canvas_click(app, click); }
        if event.layout_changed { self.sync_game_slot(app, slot); }
        self.log_canvas_diagnostics(app);
        event
    }

    pub(crate) fn log_canvas_diagnostics(&mut self, app: &mut App) {
        let mut runtime = app.world.resource_mut::<CanvasRuntime>();
        let diagnostics = runtime.take_diagnostics();
        let cancels = runtime.take_pointer_cancels();
        let controls = runtime.take_control_diagnostics();
        let content_fit = runtime.take_content_fit_diagnostics();
        for message in runtime.take_standard_control_logs() {
            self.log(if message.starts_with("InvalidToggleGroup") { "WARN" } else { "INFO" }, message);
        }
        for issue in diagnostics {
            self.log("WARN", format!("Canvas view={} canvas={:?} entity={} mode={:?} binding={:?} reason={:?}",
                issue.view_id, issue.name, issue.entity.to_bits(), issue.mode, issue.binding_id(), issue.reason));
        }
        for issue in controls {
            self.log("WARN", format!("Canvas view={} entity={} control={:?}", issue.view_id, issue.entity.to_bits(), issue.issue));
        }
        self.log_content_fit_diagnostics(content_fit);
        for event in cancels {
            self.log("INFO", format!("Canvas pointer canceled in Game: {:?}", event.cancel_reason));
        }
    }

    pub(crate) fn log_canvas_click(&mut self, app: &App, click: me_ui_bridge::CanvasClick) {
        let button = app.world.get::<me_scene::SceneName>(click.button).map_or("", |name| name.0.as_str());
        self.log("INFO", format!("Canvas click: button={button:?} count={}", click.count));
    }

    pub(crate) fn log_content_fit_diagnostics(&mut self, content_fit: Vec<(u64, me_ui_bridge::ContentFitIssue)>) {
        for (view, issue) in content_fit {
            self.log("WARN", format!("Canvas view={view} canvas={} entity={} axis={} issue={:?} parent={:?}", issue.canvas.to_bits(), issue.entity.to_bits(), issue.axis, issue.kind, issue.parent));
        }
    }

    pub(crate) fn release_game_input(&mut self) {
        self.game_input.captured = false;
        self.game_input.platform = InputState::default();
        self.game_input.clear_pending_text();
        self.game_input.key_presses.clear();
        self.game_input.key_modifiers = None;
        self.game_input.typed_samples.clear();
        self.game_input.gamepads.clear();
        self.game_input.hide_left_release = false;
        self.game_input.pointer.clear();
        self.game_input.pointer.push((PointerAction::Cancel, None, UiRect::default()));
    }

    pub(crate) fn game_pointer(&mut self, tree: &UiTree, cursor: [f32; 2], action: PointerAction) -> bool {
        let inside = game_view_hit(tree, cursor);
        if !self.game_live() || !self.game_input.window_accepts_input() { return false; }
        if inside && action == PointerAction::Press(MouseButton::Left) {
            self.game_input.captured = true;
            self.focus_panel = FocusPanel::Game;
        }
        let captured = self.game_captured();
        if !captured && (action != PointerAction::Move || !inside && self.game_input.last_hit.is_none()) { return false; }
        let Some(slot) = find_named_rect(tree, "game_view") else {
            self.release_game_input();
            return false;
        };
        let position = (inside || !me_ui::rect_layout::contains_pixel(slot, cursor)).then_some(cursor);
        match action {
            PointerAction::Press(button) if captured && button != MouseButton::Left => self.game_input.platform.set_mouse_button(button, true),
            PointerAction::Release(button) if captured && button != MouseButton::Left => self.game_input.platform.set_mouse_button(button, false),
            _ => {}
        }
        if matches!(action, PointerAction::Move | PointerAction::Press(MouseButton::Left) | PointerAction::Release(MouseButton::Left)) {
            self.game_input.pointer.push((action, position, slot));
        }
        captured
    }

    pub(crate) fn game_cursor_icon(&self, app: &App) -> Option<winit::window::CursorIcon> {
        (self.game_live() && self.game_input.last_hit.is_some() && app.world.resource::<CanvasRuntime>().hovered_input(&app.world).is_some())
            .then_some(winit::window::CursorIcon::Text)
    }

    pub(crate) fn game_pointer_left(&mut self, app: &mut App) {
        if self.game_input.last_hit.is_none() && !self.game_input.captured { return; }
        self.flush_game_pointer(app);
        if !self.game_live() { return; }
        let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action: PointerAction::Move, position: None, time: self.game_input.next_sequence() };
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.route_pointer(world, sample));
        self.game_input.last_hit = None;
    }

    pub(crate) fn game_wheel(&mut self, tree: &UiTree, position: [f32; 2], delta: MouseScrollDelta, shift: bool, app: &mut App) -> bool {
        if !game_view_hit(tree, position) { return false; }
        if !self.game_live() || !self.game_input.window_accepts_input() { return self.is_playing; }
        let Some(slot) = find_named_rect(tree, "game_view") else { return false; };
        self.flush_game_pointer(app);
        let view = sync_game_view(app, self, slot).1;
        let (delta, raw) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (CanvasWheelDelta::Lines([x, y]), [x, y]),
            MouseScrollDelta::PixelDelta(pos) => {
                let pixels = [pos.x as f32, pos.y as f32];
                (CanvasWheelDelta::PhysicalPixels(pixels), pixels)
            }
        };
        let sample = CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time: self.game_input.next_sequence() };
        let result = app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
            canvas.layout_frame_with_text(world, view, None);
            canvas.route_wheel(world, sample)
        });
        self.log_canvas_diagnostics(app);
        if !result.consumed && self.game_captured() { self.game_input.platform.scroll_delta += Vec2::from_array(raw); }
        true
    }
}

impl crate::NativeEditorRunner {
    pub(crate) fn sync_game_text_window(&mut self) {
        if let Some(window) = &self.window {
            let request = self.app.world.resource::<CanvasRuntime>().nav_ime_request(&self.app.world);
            let cursor = [self.cursor_phys.0 as f32, self.cursor_phys.1 as f32];
            let editor_anchor = self.last_tree.as_ref().and_then(|tree| {
                if self.editor_state.open_menu == crate::state::OpenMenu::AddComponent {
                    crate::workspace::find_rect(tree, crate::component_search::INPUT).map(|rect| [rect.x, rect.y, rect.width, rect.height])
                } else { crate::rule_tile_ui::ime_anchor(tree, &self.editor_state) }
            });
            self.editor_state.sync_game_text_window(window, &self.app, cursor, request, editor_anchor);
        }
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
    if !valid_game_size(size) { return [0; 2]; }
    let physical = physical_size(size);
    if game_has_pixel_viewport(world, physical) { physical } else { viewport_dimensions(world, size) }
}

#[cfg(test)]
fn game_canvas_viewport(world: &me_ecs::World, size: [f32; 2], target: [u32; 2]) -> CanvasViewport {
    CanvasViewport { dpi_scale: game_viewport_metrics(world).dpi_scale, ..canvas_viewport(size, target) }
}

fn game_has_pixel_viewport(world: &me_ecs::World, physical: [u32; 2]) -> bool {
    let max_side = game_viewport_metrics(world).texture_limit;
    physical.into_iter().all(|side| side <= max_side) && world.get_resource::<me_render::ExtractedScene>()
        .is_some_and(|scene| matches!(scene.pixel_perfect_layout(physical, max_side), Ok(Some(_))))
}

pub(crate) fn physical_size(size: [f32; 2]) -> [u32; 2] {
    size.map(|value| value.round().max(1.0) as u32)
}

fn game_slot_viewport(world: &me_ecs::World, slot: UiRect) -> CanvasViewport {
    game_target_viewport(world, slot, game_viewport_dimensions(world, [slot.width, slot.height]))
}

pub(crate) fn game_target_viewport(world: &me_ecs::World, slot: UiRect, target_size: [u32; 2]) -> CanvasViewport {
    CanvasViewport { window_slot: slot, target_size, dpi_scale: game_viewport_metrics(world).dpi_scale }
}

pub(crate) fn game_view(world: &me_ecs::World, slot: UiRect, target_size: [u32; 2], scene: &me_render::ExtractedScene) -> CanvasView {
    let metrics = game_viewport_metrics(world);
    let viewport = game_target_viewport(world, slot, target_size);
    CanvasView::from_extracted(2, viewport, scene, metrics.texture_limit)
}

pub(crate) fn sync_game_view(app: &mut App, state: &EditorState, slot: UiRect) -> (crate::ViewportSceneSlot, CanvasView) {
    let size = [slot.width, slot.height];
    let dpi_scale = game_viewport_metrics(&app.world).dpi_scale;
    if !valid_game_size(size) || ![slot.x, slot.y, dpi_scale].into_iter().all(f32::is_finite) || dpi_scale <= 0.0 {
        return (None, CanvasView::new(2, CanvasViewport { window_slot: slot, target_size: [0; 2], dpi_scale }, None));
    }
    let aspect = slot.width / slot.height;
    app.world.resource_mut::<me_render::ExtractedScene>().aspect = aspect;
    app.tick_edit_only();
    let [w, h] = game_viewport_dimensions(&app.world, size);
    let mut scene = crate::build_viewport_scene(app, state, false, aspect);
    if physical_size(size).into_iter().any(|side| side > game_viewport_metrics(&app.world).texture_limit) {
        scene.camera.pixel_perfect_2d = None;
    }
    let view = game_view(&app.world, slot, [w, h], &scene);
    (valid_game_slot(view.viewport).map(|_| (scene, w, h)), view)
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
    KeyCode::from_winit(key)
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
