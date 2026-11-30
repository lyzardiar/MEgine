use crate::canvas_events::CanvasEvent;
use me_app::App;
use me_ecs::Mut;
use me_platform::KeyCode;
use me_render::ExtractedScene;
use me_scene::SceneName;
use me_ui_bridge::{CanvasCancelReason, CanvasKeySample, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};

const PLAYER_VIEW_ID: u64 = 1;

pub struct PlayerCanvas {
    viewport: CanvasViewport,
    max_texture_side: u32,
    sample_time: u64,
}

impl PlayerCanvas {
    pub fn new(app: &mut App, width: u32, height: u32, dpi: f32, max_texture_side: u32) -> Result<Self, String> {
        let mut canvas = Self { viewport: CanvasViewport::from_target(0, 0, dpi), max_texture_side, sample_time: 0 };
        canvas.set_size(app, width, height)?;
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

    pub fn apply(&mut self, app: &mut App, event: CanvasEvent) -> Result<(), String> {
        let time = self.next_sample_time();
        self.apply_at(app, event, time, None).map(|_| ())
    }

    pub fn next_sample_time(&mut self) -> u64 {
        self.sample_time += 1;
        self.sample_time
    }

    pub fn apply_at(&mut self, app: &mut App, event: CanvasEvent, time: u64, clipboard: Option<&str>) -> Result<Option<String>, String> {
        let mut clipboard_write = None;
        match event {
            CanvasEvent::Resize(width, height) => {
                self.set_size(app, width, height)?;
                self.refresh(app);
            }
            CanvasEvent::Dpi(dpi) => {
                self.viewport.dpi_scale = dpi;
                self.sync_layout(app);
            }
            CanvasEvent::Pointer(action, position) => {
                let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time };
                let event = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_pointer(world, sample));
                self.report_cancels(app);
                self.report_cancel(event);
                if let Some(click) = event.click {
                    let button = app.world.get::<SceneName>(click.button).map_or("", |name| name.0.as_str());
                    println!("Canvas click: button={button:?} count={}", click.count);
                }
                // Click bindings can change a world Sprite without changing the Canvas hierarchy.
                if event.layout_changed || event.click.is_some() { self.refresh(app); }
            }
            CanvasEvent::Wheel { position, delta, shift } => {
                let sample = CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time };
                let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_wheel(world, sample));
                self.report_cancels(app);
                if result.layout_changed { self.refresh(app); }
            }
            CanvasEvent::Key { key, modifiers } => {
                let sample = CanvasKeySample { key, modifiers, time };
                let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_key(world, sample, clipboard));
                if !result.consumed && key == KeyCode::Escape {
                    let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action: PointerAction::Cancel, position: None, time };
                    let event = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_pointer(world, sample));
                    self.report_cancel(event);
                }
                if result.value_changed || result.submitted { self.refresh(app); }
                clipboard_write = result.clipboard;
            }
            CanvasEvent::Text(text) => {
                let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_text(world, &text, time));
                if result.value_changed { self.refresh(app); }
            }
            CanvasEvent::Ime(event) => {
                let result = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_ime(world, event.sample(), time));
                if result.value_changed { self.refresh(app); }
            }
            CanvasEvent::FocusLost => {
                app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
                self.report_cancels(app);
            }
        }
        Ok(clipboard_write)
    }

    pub fn tick(&self, app: &mut App, delta_seconds: f32) {
        if self.viewport.is_valid() { app.tick(delta_seconds); }
        self.sync_layout(app);
    }

    pub fn tick_fixed(&self, app: &mut App) -> bool {
        let stepped = self.viewport.is_valid();
        if stepped { app.tick_fixed_once(); }
        self.sync_layout(app);
        stepped
    }

    pub fn refresh(&self, app: &mut App) {
        // Re-extract after a resize or an action that changes visibility, without advancing simulation.
        if self.viewport.is_valid() { app.tick_edit_only(); }
        self.sync_layout(app);
    }

    fn sync_layout(&self, app: &mut App) {
        let view = CanvasView::from_extracted(PLAYER_VIEW_ID, self.viewport, app.world.resource::<ExtractedScene>(), self.max_texture_side);
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            canvas.layout_frame(world, view);
            // CanvasRuntime already logs new diagnostics and deduplicates continuous failures.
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
