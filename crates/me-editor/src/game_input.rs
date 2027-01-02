//! Game View pointer, wheel, keyboard and text input.

mod anchor;
pub(crate) mod camera;
pub(crate) mod resolution;
pub(crate) mod safe_area;
mod text;
pub(crate) mod touch;
#[cfg(test)]
pub(crate) use anchor::editor_anchor;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use text::reverse_tab_fixed_steps_and_lifecycle_replay;

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_base::Vec2;
use me_ecs::bevy_ecs;
use me_render::{CameraStackTarget2D, ExtractedScene, PixelPerfectLayout};
use me_render::particle_3d_frame::ParticleDrawFrame3D;
use me_platform::{GamepadId, GamepadState, InputState, KeyCode, Modifiers, MouseButton};
use me_scene::{CanvasScaleMode, CanvasScaler, UiCanvas};
use me_ui::pointer::PointerAction;
use me_ui::{UiRect, UiTree};
#[cfg(any(test, feature = "qa-harness"))]
use me_ui::PaintOutput;
use me_ui_bridge::{CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasScreenPresentation, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample, MOUSE_POINTER_ID};
use std::sync::Arc;
use winit::event::{DeviceId, MouseScrollDelta};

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

/// Last measured live Game slot. Canvas authoring retains its separate last valid reference.
#[derive(Clone, Copy, Default, me_ecs::Resource)]
pub(crate) struct GameContentSlot(pub Option<UiRect>);

/// Populated only when the headless replay requests input evidence.
#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameWheelTrace(pub Vec<serde_json::Value>);

#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameScreenPlan(pub Option<Arc<CanvasScreenPresentation>>);

#[derive(me_ecs::Resource, Default)]
pub(crate) struct GameCameraFrame {
    pub frame: Option<me_render::FrameCamera>,
    pub candidate_center: Option<[f64; 2]>,
}

/// The last prepared Play frame also informs Game Canvas input between viewport renders.
#[derive(me_ecs::Resource)]
pub(crate) struct GameParticleDrawFrame3D(pub ParticleDrawFrame3D);

pub(crate) fn layout_game_canvas(world: &mut me_ecs::World, runtime: &mut CanvasRuntime, view: CanvasView) {
    if let Some(screen) = world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_ref()) {
        let plan = screen.canvas_plan();
        runtime.layout_screen_view(world, view, plan);
    } else { runtime.layout_frame(world, view); }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GamePixelStatus {
    NoCamera,
    Disabled,
    Paused,
    Unavailable(&'static str),
    Active(PixelPerfectLayout),
}

impl GamePixelStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NoCamera => "No active camera",
            Self::Disabled => "Disabled",
            Self::Paused => "Paused · zero Game slot",
            Self::Unavailable(_) => "Pixel Perfect unavailable",
            Self::Active(layout) if layout.crop() != [0; 4] => "Active · Cropped",
            Self::Active(_) => "Active",
        }
    }
}

pub(crate) fn physical_game_slot(slot: UiRect) -> Option<UiRect> {
    let size = [slot.width, slot.height];
    (valid_game_size(size) && [slot.x, slot.y].into_iter().all(f32::is_finite)).then(|| UiRect {
        x: slot.x.round(), y: slot.y.round(), width: slot.width.round(), height: slot.height.round(),
    })
}

fn scaled_game_slot(slot: UiRect, scale: f32) -> Option<UiRect> {
    physical_game_slot(UiRect { x: slot.x * scale, y: slot.y * scale, width: slot.width * scale, height: slot.height * scale })
}

fn game_pixel_status(scene: &ExtractedScene, slot: UiRect, texture_limit: u32) -> GamePixelStatus {
    if scene.active_camera.is_none() { return GamePixelStatus::NoCamera; }
    if scene.camera.pixel_perfect_2d.is_none() { return GamePixelStatus::Disabled; }
    let Some(slot) = physical_game_slot(slot) else { return GamePixelStatus::Paused; };
    let size = physical_size([slot.width, slot.height]);
    match scene.pixel_perfect_layout(size, texture_limit) {
        Ok(None) => GamePixelStatus::Disabled,
        Ok(Some(_)) if size.into_iter().any(|side| side > texture_limit) =>
            GamePixelStatus::Unavailable("Game slot exceeds the GPU texture limit"),
        Ok(Some(layout)) => GamePixelStatus::Active(layout),
        Err(reason) => GamePixelStatus::Unavailable(reason),
    }
}

pub(crate) fn game_pixel_status_for_slot(world: &me_ecs::World, slot: UiRect) -> GamePixelStatus {
    let scene = world.resource::<ExtractedScene>();
    let limit = game_viewport_metrics(world).texture_limit;
    if resolution::fixed(world).is_some() && physical_game_slot(slot).is_none() { return GamePixelStatus::Paused; }
    let slot = resolution::camera_rect(world, slot);
    if resolution::unsupported(world) { return GamePixelStatus::Unavailable("Fixed resolution exceeds this device's limits"); }
    // An explicit preview is always a regular perspective screen camera.
    if camera::selected(world).is_some() { return GamePixelStatus::Disabled; }
    if scene.camera.pixel_perfect_2d.is_some() && let Some(frame) = world.get_resource::<GameParticleDrawFrame3D>() {
        return game_pixel_status(&ExtractedScene { particle_draws_3d: frame.0.clone(), ..scene.clone() }, slot, limit);
    }
    game_pixel_status(scene, slot, limit)
}

pub(crate) type GameSlot = ([f32; 2], [u32; 2], f32);

fn valid_game_size(size: [f32; 2]) -> bool { size.into_iter().all(|axis| axis.is_finite() && axis >= 1.0) }

fn valid_game_slot(viewport: CanvasViewport) -> Option<GameSlot> {
    let size = [viewport.window_slot.width, viewport.window_slot.height];
    (viewport.is_valid() && viewport.dpi_scale > 0.0 && valid_game_size(size)).then_some((size, viewport.target_size, viewport.dpi_scale))
}

pub(crate) fn game_view_hit(tree: &UiTree, cursor: [f32; 2]) -> bool {
    matches!(hover_name(tree, cursor[0], cursor[1]).as_str(), "game_view" | "GameViewportStage")
        && game_slot_contains(find_named_rect(tree, "game_view"), cursor)
}

fn game_slot_contains(slot: Option<UiRect>, cursor: [f32; 2]) -> bool {
    slot.and_then(physical_game_slot).is_some_and(|slot| me_ui::rect_layout::contains_pixel(slot, cursor))
}

pub(crate) fn game_stats_hit(tree: &UiTree, cursor: [f32; 2]) -> bool {
    hover_name(tree, cursor[0], cursor[1]) == "GameStatsOverlay"
}

#[derive(Default, PartialEq)]
enum MousePositionState {
    #[default]
    Unset,
    AwaitingCapturePress,
    Tracking,
}

#[derive(Default)]
pub(crate) struct GameInput {
    // Only the windowed editor has a compositor that will publish mask assets
    // after scene edits. Headless tools continue to report issues immediately.
    pub(crate) pending_mask_checks: Option<Vec<me_ui_bridge::CanvasDiagnostic>>,
    pub captured: bool,
    pub(crate) actions: crate::game_actions::GameActions,
    pub platform: InputState,
    mouse_position: MousePositionState,
    pub pointer: Vec<(PointerAction, Option<[f32; 2]>, UiRect)>,
    touches: CanvasTouchInput<DeviceId>,
    touch_window: Option<u64>,
    pub(crate) gamepads: Vec<(GamepadId, GamepadState)>,
    pub(crate) key_presses: Vec<KeyCode>,
    pub(crate) key_modifiers: Option<Modifiers>,
    pub(crate) typed_samples: Vec<(Option<KeyCode>, std::ops::Range<usize>)>,
    pub(crate) held_keys: std::collections::HashSet<winit::keyboard::KeyCode>,
    pub(crate) frozen: bool,
    // Shift state for a physically held Tab already admitted by Canvas navigation.
    pub(crate) canvas_tab_shift: Option<bool>,
    pub(crate) hidden_mouse_releases: std::collections::HashSet<MouseButton>,
    pub(crate) routed_mouse_buttons: std::collections::HashSet<MouseButton>,
    sequence: u64,
    text: text::GameTextInput,
    pub last_hit: Option<me_ecs::Entity>,
}

impl GameInput {
    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    pub(crate) fn script_pointer(&self) -> me_script::ScriptPointerInput {
        let position = (self.mouse_position == MousePositionState::Tracking).then(|| self.platform.cursor_position.to_array());
        me_script::ScriptPointerInput::from_state(&self.platform, position,
            |button| !self.hidden_mouse_releases.contains(&button) || self.platform.is_mouse_down(button))
    }

    pub(crate) fn cancel_touch_contacts(&mut self) {
        if let Some(window) = self.touch_window.take() { self.touches.cancel_window(window, self.sequence); }
    }
}

impl crate::NativeEditorRunner {
    pub(crate) fn sync_game_layout(&mut self, size: [u32; 2]) {
        if size.contains(&0) {
            self.last_tree = None;
            self.editor_state.sync_game_slot(&mut self.app, UiRect::default());
        } else {
            self.last_tree = Some(self.editor_state.layout_live_viewport_tree(&mut self.app, size));
        }
    }
}

impl EditorState {
    pub(crate) fn flush_game_pointer(&mut self, app: &mut App) {
        self.flush_game_pointer_observed(app, |_, _| {});
    }

    pub(crate) fn flush_game_pointer_observed(&mut self, app: &mut App, mut observe: impl FnMut(&me_ecs::World, &CanvasPointerEvent)) {
        self.sync_game_lifecycle(app);
        for (action, position, slot) in std::mem::take(&mut self.game_input.pointer) {
            if action == PointerAction::Cancel {
                let window_lost = !self.game_input.window_accepts_input();
                me_ui_bridge::cancel_game_touches(&mut app.world, self.game_input.sequence);
                app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
                    // Window focus loss owns the reason; other capture releases are host cancels.
                    if window_lost { canvas.set_canvas_event_trigger_input_active(world, false); }
                    let _ = canvas.handle_pointer(world, None, action);
                    if !window_lost { canvas.set_canvas_event_trigger_input_active(world, false); }
                });
                *app.world.resource_mut::<GameInputState>() = GameInputState::default();
                // A recapture can precede the next frame. Drop any script edges
                // retained for its independent fixed and frame update queues now.
                if let Some(mut input) = app.world.get_resource_mut::<me_script::ScriptGameInput>() {
                    *input = Default::default();
                }
                self.game_input.last_hit = None;
            } else if self.game_live() {
                let escape_pending = self.game_input.key_presses.contains(&KeyCode::Escape);
                if escape_pending || matches!(action, PointerAction::Press(_) | PointerAction::Release(_)) && !self.game_input.actions.pending_keys.is_empty() {
                    self.publish_game_input(app, 0.0, self.game_captured(), None, |_, _, _, _| {});
                }
                if !self.game_captured() && let PointerAction::Press(button) | PointerAction::Release(button) = action {
                    // A queued edge can outlive capture when the preceding Escape exits Game.
                    let event = me_ui_bridge::canvas_replay::CanvasEvent::MouseButton(button, matches!(action, PointerAction::Press(_)));
                    self.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default());
                    continue;
                }
                if action == PointerAction::Press(MouseButton::Left)
                    && self.game_input.mouse_position == MousePositionState::AwaitingCapturePress
                {
                    self.game_input.mouse_position = MousePositionState::Unset;
                }
                let Some(event) = self.route_game_action_pointer(app, slot, position, action) else { continue };
                observe(&app.world, &event);
                if !self.game_captured() { continue; }
                let input = &mut self.game_input;
                if let Some(position) = position && input.mouse_position != MousePositionState::AwaitingCapturePress {
                    let cursor = if resolution::fixed(&app.world).is_some() {
                        physical_game_slot(slot).and_then(|slot| viewport_for_game_slot(&app.world, slot, GamePixelStatus::Disabled)
                            .window_to_target_unbounded(position)).map(Vec2::from_array)
                    } else { Some(Vec2::from_array(position) - Vec2::new(slot.x, slot.y)) };
                    let Some(cursor) = cursor else { continue };
                    if input.mouse_position == MousePositionState::Tracking && !event.consumed {
                        input.platform.cursor_delta += cursor - input.platform.cursor_position;
                    }
                    input.platform.cursor_position = cursor;
                    input.mouse_position = MousePositionState::Tracking;
                }
                let consumed = event.consumed || event.hit.is_some();
                match action {
                    PointerAction::Press(button) if !consumed => input.platform.set_mouse_button(button, true),
                    PointerAction::Release(button) if input.platform.is_mouse_down(button) => {
                        if consumed { input.hidden_mouse_releases.insert(button); }
                        input.platform.set_mouse_button(button, false);
                    }
                    _ => {}
                }
            }
        }
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn canvas_reference(&self, world: &mut me_ecs::World) -> CanvasViewport {
        if let crate::state::GameAspect::Fixed([w, h]) = self.game_aspect
            && resolution::validate([w, h], game_viewport_metrics(world).texture_limit).is_ok()
        { return CanvasViewport::from_target(w, h, 1.0); }
        let (size, target, dpi_scale) = self.last_valid_game_slot.unwrap_or_else(|| {
            let reference = world.query::<&UiCanvas>().iter(world).next().is_some()
                .then(|| me_ui_bridge::first_active_overlay(world)).flatten()
                .and_then(|root| world.get::<CanvasScaler>(root))
                .filter(|scaler| scaler.scale_mode != CanvasScaleMode::ConstantPixelSize && valid_game_size(scaler.reference_resolution));
            let size = reference.map_or([1280.0, 720.0], |scaler| scaler.reference_resolution);
            (size, physical_size(size), 1.0)
        });
        CanvasViewport { dpi_scale, ..canvas_viewport(size, target) }
    }

    pub(crate) fn refresh_canvas_reference(&self, app: &mut App) {
        if self.is_playing && app.world.get_resource::<GameContentSlot>().is_some_and(|slot| slot.0.is_none()) { return; }
        let mut viewport = self.canvas_reference(&mut app.world);
        let cached = app.world.resource::<CanvasRuntime>().frame().view().filter(|view| view.id == 2);
        if let Some(cached) = cached.filter(|view| valid_game_slot(view.viewport) == self.last_valid_game_slot && self.last_valid_game_slot.is_some()) {
            viewport.window_slot = cached.viewport.window_slot;
        }
        let screen_active = app.world.get_resource::<GameScreenPlan>().is_some_and(|plan| plan.0.is_some()) || CanvasScreenPresentation::is_configured(&mut app.world);
        let view = if screen_active || camera::selected(&app.world).is_some() { sync_game_view(app, self, viewport.window_slot).1 } else {
            let mut view = game_view(&app.world, viewport.window_slot, viewport.target_size, app.world.resource::<ExtractedScene>());
            view.viewport.dpi_scale = viewport.dpi_scale;
            view
        };
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| layout_game_canvas(world, &mut canvas, view));
    }

    pub(crate) fn sync_after_scene_edit(&mut self, app: &mut App) {
        // A committed edit can remove group members. Keep survivors in both the Hierarchy and pinned Inspector.
        self.prune_selection(app);
        crate::inspector_actions::components::selection_changed(self);
        self.invalidate_lod_views(app);
        self.tools.tl_preview = None;
        crate::tool_state::SelectedKeyframe::sync(self, app);
        crate::physics_2d::sync_one_way_after_edit(self, app);
        self.sync_skinning_3d(app, None);
        app.tick_edit_only();
        crate::physics_material_2d::refresh(self, app);
        if !self.is_playing && app.world.get_resource::<me_scene::NavMeshRegistry3D>().is_some_and(|registry| registry.loaded_mesh.is_some()) {
            me_scene::rebind_navmesh_editor_surface_3d(&mut app.world);
        }
        crate::nav_actions::link::reconcile(self, app);
        if !self.is_playing {
            crate::physics_2d::refresh_auto_anchors(&mut app.world);
            me_scene::sync_cloth_softbody_preview(&mut app.world);
        }
        self.refresh_canvas_reference(app);
        self.log_canvas_diagnostics(app);
        crate::physics_2d::report_diagnostics(self, app);
        crate::inspector_components::physics_3d::report_diagnostics(self, app);
        crate::polygon_vertices::reconcile(self, app);
        crate::inspector_panel::line_renderer_2d::scene::reconcile(self, app);
    }

    pub(crate) fn remember_game_view(&mut self, viewport: CanvasViewport) -> bool {
        let Some(reference) = valid_game_slot(viewport) else { return false; };
        self.last_valid_game_slot = Some(reference);
        true
    }

    pub(crate) fn sync_game_slot(&mut self, app: &mut App, slot: UiRect) {
        app.world.insert_resource(GameContentSlot(physical_game_slot(slot)));
        let view = sync_game_view(app, self, slot).1;
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| layout_game_canvas(world, &mut canvas, view));
        if !self.remember_game_view(view.viewport) {
            if self.game_input.captured {
                self.release_game_input();
                self.flush_game_pointer(app);
            } else {
                // The invalid layout already clears live focus and cancels its view. Preserve Play's
                // pending default focus when no valid Game frame has committed yet.
                if !self.is_playing {
                    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.focus_lost(world));
                }
                self.game_input.last_hit = None;
            }
            self.refresh_canvas_reference(app);
        }
        self.log_canvas_diagnostics(app);
    }

    pub(crate) fn prepare_startup_game_layout(&self, app: &mut App) {
        if let Some(slot) = app.world.get_resource::<GameContentSlot>().and_then(|slot| slot.0) {
            sync_game_view(app, self, slot);
        } else {
            me_script::ScriptCanvasLayoutSource::invalidate(&mut app.world);
        }
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn build_live_viewport_tree(&mut self, app: &mut App, size: [u32; 2], mut collect: impl FnMut(&UiTree) -> PaintOutput) -> (UiTree, PaintOutput) {
        let tree = self.layout_live_viewport_tree(app, size);
        let paint = collect(&tree);
        (tree, paint)
    }

    pub(crate) fn layout_live_viewport_tree(&mut self, app: &mut App, size: [u32; 2]) -> UiTree {
        resolution::sync(&mut app.world, self.game_aspect);
        use crate::profiler_cpu::{Scope, measure};
        let scale = self.ui_scale_factor.clamp(0.5, 4.0);
        let [width, height] = size.map(|axis| axis as f32 / scale);
        crate::localization_preview::sync(self, &mut app.world);
        measure(Scope::CanvasReference, || self.refresh_canvas_reference(app));
        self.log_canvas_diagnostics(app);
        let mut tree = crate::workspace::layout_inspector_focus(app, self, |app, state| {
            let mut tree = crate::workspace::build_live_editor_ui_tree(app, state, width, height);
            tree.set_scale_factor(scale);
            tree
        });
        let slot = me_ui::UiPainter::find_viewport_rect(&tree, 2);
        let prior = app.world.resource::<CanvasRuntime>().frame().view().map(|view| view.viewport);
        let next = slot.and_then(|slot| game_slot_viewport(&app.world, slot));
        let reference_changed = next.is_some_and(|viewport| valid_game_slot(viewport) != self.last_valid_game_slot || Some(viewport) != prior);
        let current = app.world.get_resource::<GameContentSlot>().and_then(|slot| slot.0);
        if reference_changed || slot.and_then(physical_game_slot) != current || (self.game_input.captured && next.is_none()) {
            measure(Scope::GameSlot, || self.sync_game_slot(app, slot.unwrap_or_default()));
            tree = crate::workspace::build_live_editor_ui_tree(app, self, width, height);
            tree.set_scale_factor(scale);
        }
        tree
    }

    pub(crate) fn route_game_pointer(&mut self, app: &mut App, slot: UiRect, position: Option<[f32; 2]>, action: PointerAction) -> CanvasPointerEvent {
        let view = sync_game_view(app, self, slot).1;
        let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: self.game_input.next_sequence() };
        let event = route_pointer_sample(&mut app.world, view, sample);
        self.observe_game_pointer(app, slot, &event);
        event
    }

    fn route_game_action_pointer(&mut self, app: &mut App, slot: UiRect, position: Option<[f32; 2]>, action: PointerAction) -> Option<CanvasPointerEvent> {
        use me_ui_bridge::{canvas_replay::CanvasEvent, input_actions::CanvasActionFeedback};
        if !self.game_captured() || !self.game_input.actions.running() {
            return Some(self.route_game_pointer(app, slot, position, action));
        }
        let view = sync_game_view(app, self, slot).1;
        let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: self.game_input.next_sequence() };
        let mut routed = None;
        self.game_input.actions.event(&mut app.world, CanvasEvent::Pointer(action, position), false, |world, _| {
            let overrides = |world: &me_ecs::World| world.get_resource::<me_script::ScriptActionState>().map(|state| state.evaluator().bindings().overrides());
            let before = matches!(action, PointerAction::Release(MouseButton::Left)).then(|| overrides(world)).flatten();
            let event = route_pointer_sample(world, view, sample);
            if event.click.is_some() && world.get_resource::<me_script::ScriptActionState>().is_some_and(|state| state.evaluator().rebind_owns_input() || before != overrides(world)) {
                // Action binding controls hand the next physical edge back to the action router.
                world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.focus_lost(world));
            }
            let consumed = event.consumed || event.hit.is_some();
            routed = Some(event);
            CanvasActionFeedback::from_canvas(world.resource::<CanvasRuntime>(), consumed, Default::default())
        });
        if let Some(event) = &routed { self.observe_game_pointer(app, slot, event); }
        routed
    }

    fn observe_game_pointer(&mut self, app: &mut App, slot: UiRect, event: &CanvasPointerEvent) {
        #[cfg(any(test, feature = "qa-harness"))]
        {
            me_ui_bridge::canvas_virtual_list_replay::record_cancel(&mut app.world, event);
            me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record(&mut app.world, &event, false);
        }
        me_ui_bridge::canvas_a11y::replay::scrollbar::ScrollbarReplayTrace::record(&mut app.world, &event, false);
        if event.sample.pointer_id == MOUSE_POINTER_ID { self.game_input.last_hit = event.hit.map(|hit| hit.entity); }
        if let Some(click) = event.click { self.log_canvas_click(app, click); }
        #[cfg(any(test, feature = "qa-harness"))]
        if let Some(cancel) = &event.link_cancel { self.log("INFO", me_ui_bridge::canvas_replay_trace::CanvasTrace::link_cancel_line(&app.world, cancel)); }
        if event.layout_changed { self.sync_game_slot(app, slot); }
        self.log_canvas_diagnostics(app);
    }

    fn log_canvas_standard_controls(&mut self, runtime: &mut CanvasRuntime) {
        for message in runtime.take_standard_control_logs() {
            self.log(if message.starts_with("InvalidToggleGroup") { "WARN" } else { "INFO" }, message);
        }
    }

    /// Associate the windowed host's publication boundary with its shared Game
    /// reference runtime. Reapply after a scene/world replaces that runtime.
    pub(crate) fn set_mask_checks(&mut self, app: &mut App, enabled: bool) {
        self.game_input.pending_mask_checks = enabled.then(Vec::new);
        app.world.resource_mut::<CanvasRuntime>().defer_mask_warnings_for_view(enabled.then_some(2));
    }


    pub(crate) fn log_canvas_diagnostics(&mut self, app: &mut App) {
        let mut runtime = app.world.resource_mut::<CanvasRuntime>();
        let diagnostics = runtime.take_diagnostics();
        let cancels = runtime.take_pointer_cancels();
        let controls = runtime.take_control_diagnostics();
        let content_fit = runtime.take_content_fit_diagnostics();
        self.log_canvas_standard_controls(&mut runtime);
        for issue in diagnostics {
            let deferred = runtime.mask_warning_deferred(&issue);
            if deferred
                && let Some(pending) = &mut self.game_input.pending_mask_checks
            {
                if !pending.iter().any(|prior| prior.same_occurrence(&issue)) { pending.push(issue); }
            } else {
                if deferred { issue.trace_warning(); }
                self.log_canvas_diagnostic(issue);
            }
        }
        #[cfg(any(test, feature = "qa-harness"))]
        me_ui_bridge::canvas_alpha_hit_replay::AlphaDiagnostics::record(&mut app.world, &controls);
        for issue in controls {
            self.log("WARN", format!("Canvas view={} entity={} control={:?}", issue.view_id, issue.entity.to_bits(), issue.issue));
        }
        self.log_content_fit_diagnostics(content_fit);
        for event in cancels {
            #[cfg(any(test, feature = "qa-harness"))]
            {
                me_ui_bridge::canvas_virtual_list_replay::record_cancel(&mut app.world, &event);
                me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record(&mut app.world, &event, true);
            }
            me_ui_bridge::canvas_a11y::replay::scrollbar::ScrollbarReplayTrace::record(&mut app.world, &event, true);
            #[cfg(any(test, feature = "qa-harness"))]
            if let Some(cancel) = &event.link_cancel { self.log("INFO", me_ui_bridge::canvas_replay_trace::CanvasTrace::link_cancel_line(&app.world, cancel)); }
            else { self.log("INFO", format!("Canvas pointer canceled in Game: {:?}", event.cancel_reason)); }
            #[cfg(not(any(test, feature = "qa-harness")))]
            if event.link_cancel.is_none() { self.log("INFO", format!("Canvas pointer canceled in Game: {:?}", event.cancel_reason)); }
        }
    }

    /// The first layout can run before sprite publication. Flush after sync
    /// because the runtime deduplicates issues and may never emit them again.
    pub(crate) fn finish_mask_checks(&mut self, app: &mut App) {
        // An isolated animation preview can publish its own assets through the
        // compositor. It cannot resolve diagnostics belonging to the editor world.
        if !app.world.get_resource::<CanvasRuntime>().is_some_and(|runtime| runtime.mask_warnings_deferred_for_view(2)) { return; }
        let Some(queue) = &mut self.game_input.pending_mask_checks else { return };
        let mut pending = std::mem::take(queue);
        // Font/scene/input changes can rebuild the shared layout immediately
        // before publication, without passing through the usual log drain.
        for issue in app.world.resource_mut::<CanvasRuntime>().take_deferred_mask_diagnostics() {
            if !pending.iter().any(|prior| prior.same_occurrence(&issue)) { pending.push(issue); }
        }
        for issue in pending {
            let missing = app.world.get::<me_scene::UiMask>(issue.entity).is_some_and(|mask| mask.enabled)
                && app.world.get::<me_scene::UiImage>(issue.entity).is_some_and(|image| {
                    !me_ui_bridge::CanvasMaskAssets::valid_mask_source(&app.world, image)
                });
            if missing {
                issue.trace_warning();
                self.log_canvas_diagnostic(issue);
            } else {
                app.world.resource_mut::<CanvasRuntime>().clear_deferred_mask_warning(&issue);
            }
        }
    }

    pub(crate) fn log_canvas_diagnostic(&mut self, issue: me_ui_bridge::CanvasDiagnostic) {
        self.log("WARN", format!("Canvas view={} canvas={:?} entity={} mode={:?} binding={:?} reason={:?}",
            issue.view_id, issue.name, issue.entity.to_bits(), issue.mode, issue.binding_id(), issue.reason));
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
        self.game_input.cancel_touch_contacts();
        self.game_input.canvas_tab_shift = None;
        self.game_input.platform = InputState::default();
        self.game_input.mouse_position = MousePositionState::Unset;
        self.game_input.clear_pending_text();
        self.game_input.key_presses.clear();
        self.game_input.key_modifiers = None;
        self.game_input.typed_samples.clear();
        self.game_input.gamepads.clear();
        self.game_input.hidden_mouse_releases.clear();
        self.game_input.routed_mouse_buttons.clear();
        self.game_input.pointer.clear();
        self.game_input.pointer.push((PointerAction::Cancel, None, UiRect::default()));
    }

    pub(crate) fn game_transport_press(&self, tree: &UiTree, cursor: [f32; 2], button: winit::event::MouseButton, edge: winit::event::ElementState) -> bool {
        // Transport owns the press; Pause and Step retain capture ownership while suspending delivery.
        self.is_playing && edge.is_pressed() && button == winit::event::MouseButton::Left
            && matches!(hover_name(tree, cursor[0], cursor[1]).as_str(), "PlayButton" | "StopButton" | "PauseButton" | "StepButton")
    }

    pub(crate) fn stop_game_input(&mut self, app: &mut App) {
        self.release_game_input();
        self.game_input.pointer.clear();
        self.game_input.last_hit = None;
        *app.world.resource_mut::<GameInputState>() = GameInputState::default();
        me_ui_bridge::cancel_game_touches(&mut app.world, self.game_input.sequence);
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
            canvas.focus_lost(world);
            self.log_canvas_standard_controls(&mut canvas);
            canvas.reset_interaction();
            canvas.take_pointer_cancels();
        });
    }

    pub(crate) fn game_touch(&mut self, app: &mut App, tree: &UiTree, key: CanvasTouchKey<DeviceId>, phase: CanvasTouchPhase, position: [f32; 2]) -> bool {
        self.flush_game_pointer(app);
        let stats = game_stats_hit(tree, position);
        if stats && matches!(phase, CanvasTouchPhase::Down | CanvasTouchPhase::Move) { return true; }
        if !self.game_live() || !self.game_input.window_accepts_input() || !self.dock.is_tab_active("game_view") { return false; }
        if phase == CanvasTouchPhase::Down && self.game_input.touches.contains(&key) { return true; }
        let s = tree.scale_factor;
        let phys_pos = [position[0] * s, position[1] * s];
        let Some(slot) = find_named_rect(tree, "game_view").and_then(|slot| scaled_game_slot(slot, s)) else {
            if !self.game_input.touches.contains(&key) { return false; }
            self.sync_game_slot(app, UiRect::default());
            return true;
        };
        let down_view = (phase == CanvasTouchPhase::Down && game_view_hit(tree, position))
            .then(|| game_slot_viewport(&app.world, slot)).flatten().map(|_| 2);
        if phase == CanvasTouchPhase::Down && down_view.is_none() { return false; }
        if matches!(phase, CanvasTouchPhase::Down | CanvasTouchPhase::Up)
            && (!self.game_input.key_presses.is_empty() || !self.game_input.actions.pending_keys.is_empty()) {
            self.publish_game_input(app, 0.0, self.game_captured(), None, |_, _, _, _| {});
        }
        let time = self.game_input.next_sequence();
        let Some(contact) = self.game_input.touches.ingest(key, phase, (!stats).then_some(phys_pos), time, down_view) else { return false; };
        if phase == CanvasTouchPhase::Down {
            self.game_input.touch_window = Some(key.window);
            if !self.game_capture_owned() {
                crate::keyboard::finish_text_focus(self, app);
                self.ime_preedit.clear();
                self.close_menus();
                self.game_input.captured = true;
                self.focus_panel = FocusPanel::Game;
                self.viewport_tab = crate::state::ViewportTab::Game;
                self.sync_game_action_gate(app);
            }
        }
        let view = sync_game_view(app, self, slot).1;
        let event = route_pointer_sample(&mut app.world, view, contact.sample);
        let mut game_contact = contact;
        game_contact.sample.position = contact.sample.position.and_then(|point| view.viewport.window_to_target_unbounded(point));
        me_ui_bridge::publish_game_touch(&mut app.world, game_contact, event.consumed);
        self.observe_game_pointer(app, slot, &event);
        true
    }

    pub(crate) fn game_pointer(&mut self, tree: &UiTree, cursor: [f32; 2], action: PointerAction) -> bool {
        self.game_pointer_with_hover(tree, cursor, action, &hover_name(tree, cursor[0], cursor[1]))
    }

    pub(crate) fn game_pointer_with_hover(&mut self, tree: &UiTree, cursor: [f32; 2], action: PointerAction, hovered: &str) -> bool {
        // The HUD consumes editor input even when the Game session is inactive.
        if hovered == "GameStatsOverlay" {
            let finishing = if let PointerAction::Release(button) = action { self.game_input.routed_mouse_buttons.remove(&button) }
                else { false };
            if self.game_live() && self.game_input.window_accepts_input()
                && (self.game_captured() && finishing
                    || action == PointerAction::Move && self.game_input.last_hit.is_some())
                && let Some(slot) = find_named_rect(tree, "game_view").and_then(|slot| scaled_game_slot(slot, tree.scale_factor))
            {
                // An existing drag must end, but the HUD never supplies a Canvas hit point.
                self.game_input.pointer.push((action, None, slot));
            }
            return true;
        }
        if !self.game_pointer_available() { return false; }
        let slot = find_named_rect(tree, "game_view");
        let inside = matches!(hovered, "game_view" | "GameViewportStage") && game_slot_contains(slot, cursor);
        let scale = tree.scale_factor;
        self.queue_game_pointer_in_slot(slot.and_then(|slot| scaled_game_slot(slot, scale)), inside, [cursor[0] * scale, cursor[1] * scale], action)
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn queue_game_pointer(&mut self, slot: Option<UiRect>, inside: bool, cursor: [f32; 2], action: PointerAction) -> bool {
        if !self.game_pointer_available() { return false; }
        self.queue_game_pointer_in_slot(slot, inside, cursor, action)
    }

    fn game_pointer_available(&self) -> bool {
        self.game_live() && self.game_input.window_accepts_input() && self.dock.is_tab_active("game_view")
    }

    fn queue_game_pointer_in_slot(&mut self, slot: Option<UiRect>, inside: bool, cursor: [f32; 2], action: PointerAction) -> bool {
        if inside && action == PointerAction::Press(MouseButton::Left) {
            if !self.game_capture_owned() {
                // Hover samples already in the queue precede the click that starts this drag.
                self.game_input.mouse_position = MousePositionState::AwaitingCapturePress;
            }
            self.game_input.captured = true;
            self.focus_panel = FocusPanel::Game;
            self.viewport_tab = crate::state::ViewportTab::Game;
        }
        let captured = self.game_captured();
        if !captured && (action != PointerAction::Move || !inside && self.game_input.last_hit.is_none()) { return false; }
        let Some(slot) = slot else {
            self.release_game_input();
            return false;
        };
        let position = (inside || !me_ui::rect_layout::contains_pixel(slot, cursor)).then_some(cursor);
        match action {
            PointerAction::Press(button) => { self.game_input.routed_mouse_buttons.insert(button); }
            PointerAction::Release(button) => { self.game_input.routed_mouse_buttons.remove(&button); }
            _ => {}
        }
        if matches!(action, PointerAction::Move | PointerAction::Press(_) | PointerAction::Release(_)) {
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
        if game_stats_hit(tree, position) { return true; }
        let s = tree.scale_factor;
        let phys_pos = [position[0] * s, position[1] * s];
        let hit = game_view_hit(tree, position);
        let slot = if hit || app.world.contains_resource::<GameWheelTrace>() { find_named_rect(tree, "game_view").and_then(|slot| scaled_game_slot(slot, s)) } else { None };
        let available = self.game_pointer_available();
        let canvas = slot.filter(|_| hit && available).map(|slot| self.route_game_wheel(app, slot, phys_pos, delta, shift));
        let handled = canvas.is_some() || hit && self.is_playing;
        if let Some(mut trace) = app.world.get_resource_mut::<GameWheelTrace>() {
            let rect = |slot: UiRect| [slot.x, slot.y, slot.width, slot.height];
            trace.0.push(serde_json::json!({
                "position_px": phys_pos, "hover": hover_name(tree, position[0], position[1]), "slot_px": slot.map(rect),
                "stage_px": find_named_rect(tree, "GameViewportStage").map(|r| [r.x * s, r.y * s, r.width * s, r.height * s]),
                "inside_slot": slot.is_some_and(|slot| me_ui::rect_layout::contains_pixel(slot, phys_pos)),
                "game_hit": hit, "game_available": available, "game_handled": handled,
                "canvas_consumed": canvas.map(|result| result.consumed),
                "layout_changed": canvas.map(|result| result.layout_changed),
                "scroll_offset": canvas.and_then(|result| result.scroll).map(|scroll| scroll.offset),
            }));
        }
        handled
    }

    fn route_game_wheel(&mut self, app: &mut App, slot: UiRect, position: [f32; 2], delta: MouseScrollDelta, shift: bool) -> CanvasWheelResult {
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
            layout_game_canvas(world, &mut canvas, view);
            canvas.route_wheel(world, sample)
        });
        #[cfg(any(test, feature = "qa-harness"))]
        me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record_wheel(&mut app.world, sample, result);
        self.log_canvas_diagnostics(app);
        if !result.consumed && self.game_captured() { self.game_input.platform.scroll_delta += Vec2::from_array(raw); }
        result
    }
}

impl crate::NativeEditorRunner {
    pub(crate) fn sync_game_text_window(&mut self) {
        if let Some(window) = self.docks.window(self.docks.focused).or(self.window.as_deref()) {
            let origin = self.docks.focused.and_then(|wid| self.editor_state.native_docks.region(wid)).unwrap_or_default();
            let local = |[x, y, w, h]: [f32; 4]| [x - origin.x, y - origin.y, w, h];
            let mut request = self.app.world.resource::<CanvasRuntime>().nav_ime_request(&self.app.world);
            request.cursor_area_px = request.cursor_area_px.map(local);
            let cursor = [self.cursor_phys.0 as f32 - origin.x, self.cursor_phys.1 as f32 - origin.y];
            let editor_anchor = self.last_tree.as_ref().and_then(|tree| anchor::editor_anchor(tree, &self.editor_state));
            self.editor_state.sync_game_text_window(window, &self.app, cursor, request, editor_anchor.map(local));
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

pub(crate) fn physical_size(size: [f32; 2]) -> [u32; 2] {
    size.map(|value| value.round().max(1.0) as u32)
}

fn game_slot_viewport(world: &me_ecs::World, slot: UiRect) -> Option<CanvasViewport> {
    let physical = physical_game_slot(slot)?;
    let viewport = viewport_for_game_slot(world, physical, game_pixel_status_for_slot(world, physical));
    valid_game_slot(viewport).map(|_| viewport)
}

fn viewport_for_game_slot(world: &me_ecs::World, physical: UiRect, pixel: GamePixelStatus) -> CanvasViewport {
    let size = [physical.width, physical.height];
    let metrics = game_viewport_metrics(world);
    if let Some(target) = resolution::fixed(world) {
        let target_size = if resolution::validate(target, metrics.texture_limit).is_ok() { target } else { [0; 2] };
        return CanvasViewport { window_slot: physical, target_size, dpi_scale: 1.0 };
    }
    let target_size = if matches!(pixel, GamePixelStatus::Active(_)) { physical_size(size) }
        else { viewport_dimensions(world, size).map(|side| side.min(metrics.texture_limit)) };
    CanvasViewport { window_slot: physical, target_size, dpi_scale: metrics.dpi_scale }
}

pub(crate) fn live_game_pixel_status(world: &me_ecs::World) -> GamePixelStatus {
    let slot = world.get_resource::<GameContentSlot>().and_then(|slot| slot.0).unwrap_or_default();
    game_pixel_status_for_slot(world, slot)
}

pub(crate) fn game_view(world: &me_ecs::World, slot: UiRect, target_size: [u32; 2], scene: &ExtractedScene) -> CanvasView {
    let metrics = game_viewport_metrics(world);
    let window_slot = physical_game_slot(slot).unwrap_or(slot);
    let fixed = resolution::fixed(world).is_some();
    let viewport = CanvasViewport { window_slot, target_size, dpi_scale: if fixed { 1.0 } else { metrics.dpi_scale } };
    safe_area::apply(world, CanvasView { layout_in_target_pixels: fixed, ..CanvasView::from_extracted(2, viewport, scene, metrics.texture_limit) })
}

pub(crate) fn sync_game_view(app: &mut App, state: &EditorState, slot: UiRect) -> (crate::ViewportSceneSlot, CanvasView) {
    resolution::sync(&mut app.world, state.game_aspect);
    let supported = !resolution::unsupported(&app.world);
    let metrics = game_viewport_metrics(&app.world);
    let Some(physical) = physical_game_slot(slot).filter(|_| supported && metrics.dpi_scale.is_finite() && metrics.dpi_scale > 0.0) else {
        app.world.insert_resource(GameScreenPlan::default());
        if let Some(mut viewport) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
            viewport.target_size = [0; 2];
            viewport.polygon_target_size = Some([0; 2]);
        }
        app.world.insert_resource(GameCameraFrame::default());
        let target_size = if supported && metrics.dpi_scale.is_finite() && metrics.dpi_scale > 0.0 {
            [slot.width, slot.height].map(|axis| if axis.is_finite() && axis >= 1.0 { axis.round() as u32 } else { 0 })
        } else { [0; 2] };
        let view = CanvasView::new(2, CanvasViewport { window_slot: slot, target_size, dpi_scale: metrics.dpi_scale }, None);
        if state.is_playing {
            app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.prepare_script_view(world, view, None));
        }
        return (None, view);
    };
    let camera_rect = resolution::camera_rect(&app.world, physical);
    let aspect = camera_rect.width / camera_rect.height;
    let continuous = viewport_for_game_slot(&app.world, physical, GamePixelStatus::Disabled).target_size;
    if let Some(mut viewport) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
        viewport.target_size = [camera_rect.width as u32, camera_rect.height as u32];
        viewport.polygon_target_size = Some(continuous);
        viewport.max_texture_side = metrics.texture_limit;
    }
    app.world.resource_mut::<ExtractedScene>().aspect = aspect;
    app.tick_edit_only();
    let mut scene = crate::build_viewport_scene(app, state, false, aspect);
    if let Some((entity, camera)) = camera::reconcile(app, aspect) {
        scene.active_camera = Some(entity);
        scene.camera = camera;
    }
    if state.is_playing && scene.active_camera.is_some() && let Some(frame) = app.world.get_resource::<GameParticleDrawFrame3D>() {
        scene.particle_draws_3d = frame.0.clone();
    }
    let pixel = game_pixel_status(&scene, camera_rect, metrics.texture_limit);
    let mut viewport = viewport_for_game_slot(&app.world, physical, pixel);
    // An oversized physical slot can still have a smaller fallback target. Do not re-enable pixel rendering on it.
    if [camera_rect.width, camera_rect.height].into_iter().any(|side| side > metrics.texture_limit as f32) {
        scene.camera.pixel_perfect_2d = None;
    }
    let target = |size| CameraStackTarget2D { size, max_texture_side: metrics.texture_limit, has_depth: true };
    let mut plan = CanvasScreenPresentation::build(&mut app.world, &scene, target(viewport.target_size));
    if !scene.particle_draws_3d.is_empty() && plan.as_ref().is_some_and(|screen| screen.plan.members().first().and_then(|member| member.entity()).is_none()) {
        scene.particle_draws_3d = ParticleDrawFrame3D::default();
        plan = CanvasScreenPresentation::build(&mut app.world, &scene, target(viewport.target_size));
    }
    if let Some(screen) = &plan {
        if let Some(member) = screen.plan.members().first() {
            scene.active_camera = member.entity();
            scene.camera = member.extracted_camera();
        }
        let current_pixel = game_pixel_status(&scene, camera_rect, metrics.texture_limit);
        let updated = viewport_for_game_slot(&app.world, physical, current_pixel);
        if updated.target_size != viewport.target_size {
            viewport = updated;
            plan = CanvasScreenPresentation::build(&mut app.world, &scene, target(viewport.target_size));
            if let Some(member) = plan.as_ref().and_then(|screen| screen.plan.members().first()) {
                scene.active_camera = member.entity();
                scene.camera = member.extracted_camera();
            }
        }
    }
    let [w, h] = viewport.target_size;
    if let Some(mut follow) = app.world.get_resource_mut::<me_render::CameraFollowViewport2D>() {
        follow.polygon_target_size = Some([w, h]);
    }
    CanvasScreenPresentation::report_diagnostics(&mut app.world, plan.as_deref());
    let view = safe_area::apply(&app.world, CanvasView { layout_in_target_pixels: resolution::fixed(&app.world).is_some(),
        ..CanvasView::from_extracted(2, viewport, &scene, metrics.texture_limit) });
    if state.is_playing {
        let script_plan = plan.as_ref().map(|screen| screen.canvas_plan());
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.prepare_script_view(world, view, script_plan));
    }
    let frame = match &plan {
        Some(screen) => screen.plan.members().first().and_then(|member| member.frame),
        None => scene.frame_camera(viewport.target_size, metrics.texture_limit),
    };
    let display = scene.uses_runtime_display.then(|| app.world.get_resource::<me_ecs::transform::RuntimeDisplayTransforms>()).flatten();
    let candidate_center = frame.and_then(|frame| frame.entity).and_then(|entity| {
        let authority = app.world.get::<me_ecs::WorldTransform>(entity)?;
        let center = me_render::display_transform(display, entity, authority).translation().truncate();
        center.is_finite().then(|| center.to_array().map(f64::from))
    });
    app.world.insert_resource(GameCameraFrame { frame, candidate_center });
    app.world.insert_resource(GameScreenPlan(plan));
    (valid_game_slot(viewport).map(|_| (scene, w, h)), view)
}

fn route_pointer_sample(world: &mut me_ecs::World, view: CanvasView, sample: CanvasPointerSample) -> CanvasPointerEvent {
    world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
        if view.viewport.is_valid() && sample.position.is_some() && matches!(sample.action, PointerAction::Move | PointerAction::Press(MouseButton::Left)) {
            canvas.set_canvas_event_trigger_input_active(world, true);
        }
        layout_game_canvas(world, &mut canvas, view);
        canvas.route_pointer(world, sample)
    })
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
        world.insert_resource(GameViewportMetrics { texture_limit: 8192, dpi_scale: 1.25 });
        let camera = world.spawn_empty().id();
        world.insert_resource(ExtractedScene {
            active_camera: Some(camera),
            camera: ExtractedCamera {
                projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor, view: me_base::Mat4::IDENTITY,
                pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default()
            }, ..Default::default()
        });
        let slot = UiRect { x: 20.4, y: 14.6, width: 960.0, height: 540.0 };
        let viewport = game_slot_viewport(&world, slot).unwrap();
        assert_eq!(viewport.target_size, [960, 540]);
        assert_eq!(viewport.dpi_scale, 1.25);
        assert_eq!(viewport.window_slot, UiRect { x: 20.0, y: 15.0, ..slot });
        let local = viewport.window_to_target([28.0, 23.0]).unwrap();
        assert!((Vec2::from_array(local) - Vec2::splat(8.0)).length() < 0.0001);
        resolution::sync(&mut world, crate::state::GameAspect::Fixed([1920, 1080]));
        let GamePixelStatus::Active(fixed) = game_pixel_status_for_slot(&world, slot) else { panic!("fixed pixel camera unavailable"); };
        let expected = world.resource::<ExtractedScene>().pixel_perfect_layout([1920, 1080], 8192).unwrap().unwrap();
        assert_eq!(fixed, expected);
        assert_eq!(game_slot_viewport(&world, slot).unwrap().target_size, [1920, 1080]);
        resolution::sync(&mut world, crate::state::GameAspect::Free);
        world.resource_mut::<ExtractedScene>().camera.pixel_perfect_2d = None;
        let scaled = game_slot_viewport(&world, slot).unwrap();
        assert_eq!(scaled.target_size, [1200, 675]);
        assert_eq!(scaled.dpi_scale, 1.25);
    }
}
