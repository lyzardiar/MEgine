use me_app::{App, Time};
use me_ecs::Mut;
use me_platform::MouseButton;
use me_render::ExtractedScene;
use me_scene::SceneName;
use me_ui_bridge::{CanvasCancelReason, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, MOUSE_POINTER_ID, PointerAction};
use serde::Deserialize;
use std::path::Path;

const PLAYER_VIEW_ID: u64 = 1;

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    Pointer(PointerAction, Option<[f32; 2]>),
}

impl CanvasEvent {
    pub fn left(position: Option<[f32; 2]>, pressed: bool) -> Self {
        let action = if pressed { PointerAction::Press(MouseButton::Left) } else { PointerAction::Release(MouseButton::Left) };
        Self::Pointer(action, position)
    }
}

#[derive(Deserialize)]
enum ScriptEvent {
    Resize(u32, u32),
    Move(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
}

pub fn load_event_script(path: &Path) -> Result<Vec<CanvasEvent>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    let events: Vec<ScriptEvent> = ron::from_str(&source).map_err(|err| format!("parse Canvas event script {}: {err}", path.display()))?;
    events.into_iter().enumerate().map(|(index, event)| {
        let point = |x: f32, y: f32| {
            [x, y].into_iter().all(f32::is_finite).then_some([x, y]).ok_or_else(|| {
                format!("Canvas event script {} event #{} requires finite coordinates", path.display(), index + 1)
            })
        };
        Ok(match event {
            ScriptEvent::Resize(width, height) => CanvasEvent::Resize(width, height),
            ScriptEvent::Move(x, y) => CanvasEvent::Pointer(PointerAction::Move, Some(point(x, y)?)),
            ScriptEvent::Press(x, y) => CanvasEvent::left(Some(point(x, y)?), true),
            ScriptEvent::Release(x, y) => CanvasEvent::left(Some(point(x, y)?), false),
        })
    }).collect()
}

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
                self.sample_time += 1;
                let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: self.sample_time };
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
        }
        Ok(())
    }

    pub fn tick(&self, app: &mut App) {
        let step_dt = app.world.resource::<Time>().fixed_dt;
        app.tick(step_dt);
        self.sync_layout(app);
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
