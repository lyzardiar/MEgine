use crate::canvas_events::CanvasEvent;
use crate::canvas_input::{CanvasInput, GameInputState};
use me_ui_bridge::canvas_replay_trace::CanvasTrace;
use me_app::App;
use me_base::Vec2;
use me_ecs::Mut;
use me_platform::{GamepadId, GamepadState};
use me_render::ExtractedScene;
use me_ui_bridge::{CanvasCancelReason, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};

const PLAYER_VIEW_ID: u64 = 1;

pub struct PlayerCanvas {
    viewport: CanvasViewport,
    max_texture_side: u32,
    sample_time: u64,
    input: CanvasInput,
    trace: CanvasTrace,
}

impl PlayerCanvas {
    pub fn new(app: &mut App, width: u32, height: u32, dpi: f32, max_texture_side: u32) -> Result<Self, String> {
        let mut canvas = Self { viewport: CanvasViewport::from_target(0, 0, dpi), max_texture_side, sample_time: 0, input: CanvasInput::default(), trace: CanvasTrace::default() };
        canvas.set_size(app, width, height)?;
        app.world.init_resource::<GameInputState>();
        Ok(canvas)
    }

    pub fn target_size(&self) -> [u32; 2] { self.viewport.target_size }

    fn set_size(&mut self, app: &mut App, width: u32, height: u32) -> Result<(), String> {
        if width > 0 && height > 0 && (width > self.max_texture_side || height > self.max_texture_side) {
            return Err(format!("requested Canvas target {width}x{height} exceeds GPU limit {}", self.max_texture_side));
        }
        self.viewport = CanvasViewport::from_target(width, height, self.viewport.dpi_scale);
        if self.viewport.is_valid() {
            app.world.resource_mut::<ExtractedScene>().aspect = width as f32 / height as f32;
        }
        Ok(())
    }

    pub fn apply_frame(&mut self, app: &mut App, events: Vec<CanvasEvent>, mut dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>) -> Result<Option<String>, String> {
        let focus_lost = events.iter().any(|event| matches!(event, CanvasEvent::FocusLost));
        if focus_lost { self.focus_lost(app); }
        self.sample_time = self.sample_time.wrapping_add(1);
        let time = self.sample_time;
        let mut refresh = false;
        for event in events {
            match event {
                CanvasEvent::Resize(width, height) => {
                    self.set_size(app, width, height)?;
                    self.refresh(app);
                }
                CanvasEvent::Dpi(dpi) => {
                    self.viewport.dpi_scale = dpi;
                    self.sync_layout(app);
                }
                _ if focus_lost => continue,
                CanvasEvent::Pointer(action, position) => {
                    let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time };
                    let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_pointer(world, sample));
                    self.input.pointer(position, result.consumed);
                    match action {
                        PointerAction::Press(button) => self.input.mouse_button(button, true, result.consumed),
                        PointerAction::Release(button) => self.input.mouse_button(button, false, result.consumed),
                        _ => {}
                    }
                    self.report_cancels(app);
                    self.report_cancel(result);
                    if let Some(click) = result.click { self.trace.click(&app.world, click); }
                    refresh |= result.layout_changed || result.click.is_some();
                }
                CanvasEvent::MouseButton(button, pressed) => self.input.mouse_button(button, pressed, false),
                CanvasEvent::Wheel { position, delta, shift } => {
                    let sample = CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time };
                    let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_wheel(world, sample));
                    if !result.consumed {
                        let axes = match delta { CanvasWheelDelta::Lines(axes) | CanvasWheelDelta::PhysicalPixels(axes) => axes };
                        self.input.wheel(Vec2::from_array(axes));
                    }
                    self.report_cancels(app);
                    refresh |= result.layout_changed;
                }
                CanvasEvent::Key { key, phase, modifiers } => self.input.key(key, phase, modifiers),
                CanvasEvent::Modifiers(modifiers) => self.input.modifiers(modifiers),
                CanvasEvent::Text(text) => self.input.text(&text),
                CanvasEvent::Ime(event) => self.input.ime(event),
                CanvasEvent::GamepadButton(button, pressed) => self.input.gamepad_button(button, pressed),
                CanvasEvent::GamepadStick(axes) => self.input.gamepad_stick(axes),
                CanvasEvent::StepMs(ms) => dt += ms as f32 * 0.001,
                CanvasEvent::FocusLost => unreachable!(),
            }
        }
        if focus_lost { return Ok(None); }
        let input = self.input.nav_input(dt, pads, clipboard);
        let (output, previous) = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            let previous = canvas.focused_input().or_else(|| canvas.focused_entity());
            let output = canvas.route_nav_input(world, &input);
            (output, previous)
        });
        *app.world.resource_mut::<GameInputState>() = self.input.publish(input, &output.consumption);
        for click in output.clicks { self.trace.click(&app.world, click); }
        for diagnostic in output.diagnostics { self.trace.diagnostic(&app.world, diagnostic); }
        if output.layout_changed {
            if let Some(entity) = previous { self.trace.input_callbacks(&app.world, entity); }
            if let Some(entity) = output.focused_entity.filter(|&entity| Some(entity) != previous) {
                self.trace.input_callbacks(&app.world, entity);
            }
        }
        if let Some(source) = output.canvas_cancel { println!("Canvas navigation cancel: source={source:?}"); }
        if refresh || output.layout_changed { self.refresh(app); }
        self.report_focus(app);
        Ok(output.clipboard)
    }

    pub fn focus_lost(&mut self, app: &mut App) {
        self.input = CanvasInput::default();
        *app.world.resource_mut::<GameInputState>() = GameInputState::default();
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
        self.report_cancels(app);
        self.report_focus(app);
    }

    pub fn tick(&self, app: &mut App, delta_seconds: f32) {
        if self.viewport.is_valid() { app.tick(delta_seconds); }
        self.finish_frame(app);
    }

    pub fn tick_fixed(&self, app: &mut App) -> bool {
        let stepped = self.viewport.is_valid();
        if stepped { app.tick_fixed_once(); }
        self.finish_frame(app);
        stepped
    }

    fn finish_frame(&self, app: &mut App) {
        let mut game = app.world.resource_mut::<GameInputState>();
        game.keyboard_pointer.begin_frame();
        for (_, pad) in &mut game.gamepads { pad.begin_frame(); }
        self.sync_layout(app);
    }

    pub fn refresh(&self, app: &mut App) {
        if self.viewport.is_valid() { app.tick_edit_only(); }
        self.sync_layout(app);
    }

    pub fn report_focus(&mut self, app: &App) { self.trace.focus(&app.world); }

    pub fn report_step(&mut self, app: &App, index: usize) {
        self.report_focus(app);
        self.trace.step(&app.world, self.target_size(), index);
    }

    fn sync_layout(&self, app: &mut App) {
        let view = CanvasView::from_extracted(PLAYER_VIEW_ID, self.viewport, app.world.resource::<ExtractedScene>(), self.max_texture_side);
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            canvas.layout_frame(world, view);
            canvas.take_diagnostics();
        });
        self.report_cancels(app);
    }

    fn report_cancels(&self, app: &mut App) {
        for event in app.world.resource_mut::<CanvasRuntime>().take_pointer_cancels() {
            self.report_cancel(event);
        }
    }

    fn report_cancel(&self, event: CanvasPointerEvent) {
        match event.cancel_reason {
            Some(CanvasCancelReason::ViewUnavailable) if self.target_size().contains(&0) => println!("Canvas cancel: reason=ZeroViewport"),
            Some(reason) => println!("Canvas cancel: reason={reason:?}"),
            None => {}
        }
    }
}
