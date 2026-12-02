//! Player input and offscreen evidence for the shared AspectRatioProbe protocol.

use super::{CanvasEvent, ScriptFrame};
use crate::{args::Options, canvas::{PlayerCanvas, RoutedCanvasInput}, presentation::Presentation, write_png};
use me_app::App;
use me_ecs::{Entity, World};
use me_gpu::GpuDevice;
use me_scene::{SceneName, scene_record_id};
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, canvas_aspect_ratio_probe::{AspectRatioProbe, AspectRatioProbeFrame}};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn parse(source: &str, path: &Path) -> Result<Vec<ScriptFrame>, String> {
    let probe = AspectRatioProbe::parse(source, path)?;
    if probe.frames.is_empty() { return Err(format!("AspectRatioProbe {} requires at least one frame", path.display())); }
    Ok(probe.frames.into_iter().map(|probe| ScriptFrame { aspect: Some(AspectFrame { probe, inputs: Inputs::default() }), ..Default::default() }).collect())
}

pub struct AspectFrame {
    probe: AspectRatioProbeFrame,
    inputs: Inputs,
}

impl AspectFrame {
    pub(crate) fn replay(&mut self, app: &mut App, canvas: &mut PlayerCanvas, presentation: &mut Presentation) -> Result<(), String> {
        self.probe.apply_before(&mut app.world)?;
        presentation.sync_canvas_mask_assets(app);
        canvas.refresh(app);
        let events = std::mem::take(&mut self.probe.input);
        self.inputs.replay(app, canvas, events).map_err(|err| format!("AspectRatioProbe Player frame {:?}: {err}", self.probe.id))
    }

    pub(crate) fn sample(&self, app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, options: &Options, step: usize) -> Result<Value, String> {
        self.sample_frame(app, canvas, presentation, gpu, options, step).map_err(|err| format!("AspectRatioProbe Player frame {:?}: {err}", self.probe.id))
    }

    fn sample_frame(&self, app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, options: &Options, step: usize) -> Result<Value, String> {
        let [width, height] = canvas.target_size();
        let image = if self.probe.capture || !self.probe.points.is_empty() {
            if width == 0 || height == 0 { return Err("AspectRatioProbe needs a nonzero capture target".into()); }
            let (rgba, _) = presentation.capture(app, gpu, width, height)?;
            Some(image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid AspectRatioProbe readback size")?)
        } else { None };

        let observed = self.probe.sample(&app.world, app.world.resource::<CanvasRuntime>())?;
        if observed.target_size != [width, height] { return Err("Player readback and CanvasFrame target sizes differ".into()); }
        let pixels: Vec<_> = observed.points.iter().map(|point| {
            let [x, y] = point.target;
            let rgba = image.as_ref().and_then(|image| {
                if x < 0.0 || y < 0.0 { return None; }
                image.get_pixel_checked(x as u32, y as u32).map(|pixel| pixel.0)
            });
            json!({"id": point.id, "target": point.target, "rgba": rgba})
        }).collect();

        let mut row = serde_json::to_value(observed).map_err(|err| err.to_string())?;
        if let Some(image) = image.filter(|_| self.probe.capture) {
            let capture = options.capture.as_deref().ok_or("AspectRatioProbe PNG requires --headless-capture")?;
            let stem = capture.file_stem().ok_or("AspectRatioProbe PNG requires a file name")?.to_string_lossy();
            let png = capture.with_file_name(format!("{stem}-frame-{step:03}.png"));
            write_png(&png, &image, width, height)?;
            let report = options.canvas_aspect_report.as_deref().ok_or("AspectRatioProbe requires --canvas-aspect-report")?;
            let path = if report.parent() == png.parent() { Path::new(png.file_name().unwrap()).to_owned() }
                else { std::path::absolute(&png).map_err(|err| format!("resolve {}: {err}", png.display()))? };
            row["png"] = json!(path);
        }
        row["pixels"] = json!(pixels);
        row["wheel"] = json!(self.inputs.wheels);
        row["pointer"] = json!(self.inputs.pointers);
        row["clicks"] = json!(self.inputs.clicks);
        Ok(row)
    }
}

#[derive(Default)]
struct Inputs {
    wheels: Vec<Value>,
    pointers: Vec<Value>,
    clicks: Vec<Value>,
}

impl Inputs {
    fn replay(&mut self, app: &mut App, canvas: &mut PlayerCanvas, events: Vec<CanvasEvent>) -> Result<(), String> {
        let expected = events.iter().filter(|event| matches!(event, CanvasEvent::Pointer(..) | CanvasEvent::Wheel { .. })).count();
        canvas.apply_observed_frame(app, events, |world, event| self.record(world, event))?;
        if self.pointers.len() + self.wheels.len() != expected { return Err("not every scripted pointer/wheel event was routed".into()); }
        Ok(())
    }

    fn record(&mut self, world: &World, event: RoutedCanvasInput<'_>) {
        let identify = |entity: Entity| json!({"id": scene_record_id(world, entity), "name": world.get::<SceneName>(entity).map(|name| &name.0)});
        match event {
            RoutedCanvasInput::Pointer(result) => {
                let click = result.click.map(|click| json!({"button": identify(click.button), "count": click.count}));
                self.pointers.push(json!({"position_px": result.sample.position, "action": format!("{:?}", result.sample.action), "routed": true,
                    "hit": result.hit.map(|hit| identify(hit.entity)), "canvas_consumed": result.consumed, "click": click}));
                if let Some(click) = click { self.clicks.push(click); }
            }
            RoutedCanvasInput::Wheel(sample, result) => {
                let (unit, delta) = match sample.delta { CanvasWheelDelta::Lines(delta) => ("lines", delta), CanvasWheelDelta::PhysicalPixels(delta) => ("physical_pixels", delta) };
                self.wheels.push(json!({"position_px": sample.position, "unit": unit, "delta": delta, "shift": sample.shift,
                    "canvas_consumed": result.consumed, "layout_changed": result.layout_changed,
                    "scroll": result.scroll.map(|scroll| identify(scroll.receiver.entity)), "scroll_offset": result.scroll.map(|scroll| scroll.offset)}));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::ParentEntity;
    use me_scene::{AspectRatioFitMode, AspectRatioFitter, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage};

    #[test]
    fn aspect_probe_routes_clicks_against_the_current_clip() {
        let source = r#"AspectRatioProbe(frames: [
            (id: "free", input: "[Press(180,300), Release(180,300)]", nodes: ["Child"], points: [(id: "outer", target: (180.0,300.0))]),
            (id: "clip", before: [RectClip("Parent", true)], input: "[Press(180,300), Release(180,300), Press(400,300), Release(400,300)]",
                nodes: ["Child"], points: [(id: "outer", target: (180.0,300.0)), (id: "inner", target: (400.0,300.0))]),
        ])"#;
        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let root = app.world.spawn((SceneName("Canvas".into()), UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let parent = app.world.spawn((ParentEntity(root), SceneName("Parent".into()), RectTransform { size_delta: [400.0, 300.0], ..Default::default() })).id();
        let child = app.world.spawn((ParentEntity(parent), SceneName("Child".into()), UiImage::default(), UiButton::default(),
            AspectRatioFitter { mode: AspectRatioFitMode::EnvelopeParent, aspect_ratio: 16.0 / 9.0 })).id();
        let mut canvas = PlayerCanvas::new(&mut app, 800, 600, 1.0, 4096).unwrap();
        let mut frames = parse(source, Path::new("aspect.ron")).unwrap().into_iter();
        for (index, name) in ["free", "clip"].into_iter().enumerate() {
            let mut frame = frames.next().unwrap().aspect.unwrap();
            frame.probe.apply_before(&mut app.world).unwrap();
            canvas.refresh(&mut app);
            frame.inputs.replay(&mut app, &mut canvas, std::mem::take(&mut frame.probe.input)).unwrap();
            let runtime = app.world.resource::<CanvasRuntime>();
            let row = frame.probe.sample(&app.world, runtime).unwrap();
            assert_eq!(row.id, name);
            assert!((row.nodes[0].unscrolled_rect.unwrap()[2] - 533.3333).abs() < 0.001);
            assert_eq!(row.points[0].hit.is_some(), index == 0);
            assert_eq!(runtime.click_count(child), index as u32 + 1);
            assert_eq!(frame.inputs.clicks.len(), 1);
            assert_eq!(frame.inputs.clicks[0]["button"]["name"], "Child");
            assert_eq!(frame.inputs.clicks[0]["count"], index + 1);
            if index == 1 { assert!(row.points[1].hit.is_some()); }
        }
    }

    #[test]
    fn aspect_probe_rejects_empty_and_invalid_input() {
        let path = Path::new("aspect.ron");
        assert!(parse("AspectRatioProbe(frames: [])", path).is_err());
        assert!(parse(r#"AspectRatioProbe(frames: [(id: "invalid", input: "[Wheel(0,0,0,NaN)]")])"#, path).is_err());
    }
}
