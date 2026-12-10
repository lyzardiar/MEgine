//! Shared assertions and frame receipts for CLF-01 through CLF-08.

use me_base::canvas_layout_probe::{Counts, Window};
use me_ecs::{Entity, LocalTransform, SceneActive, World};
use me_gpu::wgpu;
use me_scene::{RectTransform, SceneName, UiText};
use me_script::{ScriptHost, canvas_layout_replay::{self, Event}};
use me_ui::rect_layout::CanvasRect;
use me_ui_bridge::{CanvasFrame, CanvasLayoutMeasure, CanvasPointerSample, CanvasRuntime, MOUSE_POINTER_ID, PointerAction};
use serde_json::{Value, json};
use std::{cell::RefCell, io::Write};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};

#[path = "canvas_layout_flush_replay/scene.rs"]
mod scene;
use scene::{PICK, Scene, child, measure, rect, spawn};
pub use scene::script_options;

pub const SIZE: [u32; 2] = [320, 240];

#[cfg(all(feature = "canvas-layout-replay", not(target_arch = "wasm32")))]
pub fn output_arg(args: &[std::ffi::OsString]) -> Option<Result<&std::path::Path, &'static str>> {
    let index = args.iter().position(|arg| arg == "--verify-canvas-layout-flush")?;
    let path = args.get(index + 1).filter(|path| !path.is_empty() && !path.to_string_lossy().starts_with("--"));
    Some(match path {
        Some(path) if args.iter().any(|arg| arg == "--nographics") => Ok(std::path::Path::new(path)),
        _ => Err("--verify-canvas-layout-flush requires --nographics and an output JSONL path"),
    })
}

pub fn write_jsonl<H: Host>(writer: impl Write, host_name: &str, host: impl FnMut() -> H) -> std::io::Result<()> {
    let writer = RefCell::new(Ok(writer));
    let emit = |row: Value| {
        let mut result = writer.borrow_mut();
        if let Ok(writer) = result.as_mut() {
            if let Err(error) = writeln!(writer, "{row}").and_then(|()| writer.flush()) { *result = Err(error); }
        }
    };
    emit(json!({"stage": "start", "host": host_name, "schema": 1}));
    run(host, &emit);
    emit(json!({"stage": "complete", "host": host_name, "passed": 8}));
    writer.into_inner().map(drop)
}

#[cfg(all(feature = "canvas-layout-replay", not(target_arch = "wasm32")))]
pub fn write_report<H: Host>(path: &std::path::Path, host_name: &str, host: impl FnMut() -> H) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    write_jsonl(std::fs::File::create(path)?, host_name, host)
}

/// Supply the same view preparation and normal frame publication used by the host in Play.
pub trait Host {
    fn world(&self) -> &World;
    fn world_mut(&mut self) -> &mut World;
    fn start(&mut self);
    fn prepare_view(&mut self, size: [u32; 2]);
    fn frame(&mut self);
}

#[derive(Default)]
struct Measurements {
    target_widths: Mutex<Vec<f32>>,
    target_calls: Mutex<Vec<String>>,
    inject_failure: AtomicBool,
    probe_reentry: AtomicBool,
    saw_reentry: AtomicBool,
}

struct Replay<'a, H> {
    host: H,
    scene: Scene,
    fixture: &'static str,
    emit: &'a dyn Fn(Value),
    frame_number: u32,
    checkpoint: u32,
    measurements: Arc<Measurements>,
}

impl<'a, H: Host> Replay<'a, H> {
    fn new(mut host: H, fixture: &'static str, publish: bool, emit: &'a dyn Fn(Value)) -> Self {
        let scene = spawn(host.world_mut());
        let Scene { text, other, .. } = scene;
        let measurements = Arc::new(Measurements::default());
        let fixture_measurements = measurements.clone();
        host.world_mut().insert_resource(CanvasLayoutMeasure::new(move |entity, display, width| {
            if entity == text && let Some(width) = width {
                fixture_measurements.target_widths.lock().unwrap().push(width);
                fixture_measurements.target_calls.lock().unwrap().push(display.to_owned());
                if fixture_measurements.probe_reentry.swap(false, Ordering::SeqCst) {
                    assert_eq!(display, "A\nA\nA", "CLF-05 must probe the pending three-line solve");
                    assert!(canvas_layout_replay::run_probe(), "CLF-05 no script continuation in vertical measurement");
                    fixture_measurements.saw_reentry.store(true, Ordering::SeqCst);
                }
            }
            if entity == other && width.is_some() && fixture_measurements.inject_failure.swap(false, Ordering::SeqCst) {
                return Err(());
            }
            Ok(Some(measure(display, width)))
        }));
        host.start();
        let mut replay = Self { host, scene, fixture, emit, frame_number: 0, checkpoint: 0, measurements };
        replay.prepare(SIZE);
        if publish { replay.publish(); }
        replay
    }

    fn prepare(&mut self, size: [u32; 2]) {
        self.host.prepare_view(size);
        self.record("prepare", json!({"size": size}));
    }

    fn publish(&mut self) {
        self.host.frame();
        self.frame_number += 1;
        self.record("normal_frame", json!({}));
    }

    fn frame(&self) -> &CanvasFrame { self.host.world().resource::<CanvasRuntime>().frame() }

    fn draw_text_rect(&self) -> Option<[f32; 4]> {
        let world = self.host.world();
        let rect = world.resource::<CanvasRuntime>().draw_commands(world, |_, _, _| None).into_iter()
            .find(|command| command.font_entity() == Some(self.scene.text))?.rect;
        Some([rect.x, rect.y, rect.width, rect.height])
    }

    fn targets(&self) -> [(&'static str, Entity); 5] {
        let Scene { panel, row, text, footer, other, .. } = self.scene;
        [("P", panel), ("R", row), ("T", text), ("F", footer), ("S", other)]
    }

    fn record(&mut self, stage: &str, detail: Value) {
        self.checkpoint += 1;
        let frame = self.frame();
        let hit = frame.hit_test(PICK).and_then(|hit| self.host.world().get::<SceneName>(hit.entity)).map(|name| &name.0);
        let published = self.targets().into_iter().map(|(label, entity)| {
            let rects = frame.node(entity).map(|node| json!({"local": tuple(node.local_rect), "parent": tuple(node.effective_parent_rect)}));
            (label, rects)
        }).collect::<std::collections::BTreeMap<_, _>>();
        let text = |entity| self.host.world().get::<UiText>(entity).map(|text| &text.text);
        (self.emit)(json!({"fixture": self.fixture, "frame": self.frame_number, "checkpoint": self.checkpoint, "stage": stage,
            "published": published, "hit_at_64_62": hit, "committed_text": {"T": text(self.scene.text), "S": text(self.scene.other)},
            "published_text_lines": frame.text_intrinsic(self.scene.text).map(|metrics| metrics.line_count),
            "draw_text_rect": self.draw_text_rect(), "detail": detail}));
    }

    fn callback(&mut self, step: u32) -> Vec<Event> { self.invoke(step, false) }

    fn invoke(&mut self, step: u32, rollback: bool) -> Vec<Event> {
        let targets = self.targets();
        let runner = if rollback { self.scene.rollback_runner } else { self.scene.runner };
        let before = self.measurements.target_widths.lock().unwrap().len();
        let world = self.host.world_mut();
        let (_, flushes) = canvas_layout_replay::capture(&targets, || me_script::call_canvas_entity_click(world, runner, step));
        let diagnostics: Vec<_> = world.non_send_mut::<ScriptHost>().drain_logs().iter().map(|log| log.formatted_message()).collect();
        let marker = world.get::<LocalTransform>(runner).unwrap().translation_vec().x;
        let widths = self.measurements.target_widths.lock().unwrap()[before..].to_vec();
        self.record("callback", json!({"phase": step, "flushes": flushes, "vertical_widths": widths, "marker": marker, "diagnostics": diagnostics}));
        if rollback {
            assert_eq!(diagnostics.len(), 1);
            assert!(diagnostics[0].contains("CLF-06 intentional rollback"));
            assert_eq!(marker, 0.0);
        } else {
            assert!(diagnostics.is_empty(), "CLF phase {step}: {diagnostics:?}");
            assert_eq!(marker, (step + 1) as f32, "CLF phase {step} did not commit its marker");
        }
        flushes
    }

    fn assert_hit(&self, expected: Option<Entity>) {
        assert_eq!(self.frame().hit_test(PICK).map(|hit| hit.entity), expected);
    }

    fn assert_texts(&self, t: &str, s: &str) {
        assert_eq!(self.host.world().get::<UiText>(self.scene.text).unwrap().text, t);
        assert_eq!(self.host.world().get::<UiText>(self.scene.other).unwrap().text, s);
    }

    fn take_measured_texts(&self) -> Vec<String> { std::mem::take(&mut *self.measurements.target_calls.lock().unwrap()) }

    fn normal_text_height(&self) -> f32 { self.frame().node(self.scene.text).unwrap().local_rect.size().y }
}

fn tuple(rect: CanvasRect) -> [f32; 4] { [rect.min[0], rect.min[1], rect.size().x, rect.size().y] }

fn render_submit_control() -> Window {
    let (device, queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("CLF-05 offscreen target"), size: wgpu::Extent3d::default(), mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("CLF-05 positive control"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    }));
    let commands = encoder.finish();
    let before = Counts::snapshot();
    me_gpu::submit_render_commands(&queue, Some(commands));
    Window::since(before)
}

pub fn run<H: Host>(mut host: impl FnMut() -> H, emit: impl Fn(Value)) -> String {
    let mut new = |fixture, publish| Replay::new(host(), fixture, publish, &emit);
    let mut receipts = Vec::new();
    let mut first = new("CLF-01", false);
    first.callback(10);
    assert_eq!(first.take_measured_texts(), ["A"]);
    assert!(first.frame().node(first.scene.text).is_none());
    receipts.push("CLF-01 first callback: one candidate batch, no normal frame");

    for (phase, value) in [(20, "A\nA"), (90, "AA AA")] {
        let mut replay = new(if phase == 20 { "CLF-02/lines" } else { "CLF-02/wrap" }, true);
        replay.assert_hit(None);
        let draw_before = replay.draw_text_rect().expect("T draw command at R1");
        replay.take_measured_texts();
        replay.callback(phase);
        assert_eq!(replay.take_measured_texts(), [value]);
        replay.assert_texts(value, "A");
        assert_eq!(replay.normal_text_height(), 20.0);
        assert_eq!(replay.draw_text_rect(), Some(draw_before));
        replay.assert_hit(None);
        replay.publish();
        assert_eq!(replay.normal_text_height(), 40.0);
        assert_eq!(replay.draw_text_rect().unwrap()[3], 40.0);
        assert_eq!(replay.frame().text_intrinsic(replay.scene.text).unwrap().line_count, 2);
        replay.assert_hit(Some(replay.scene.text));
        replay.callback(phase + 1);
        assert!(replay.measurements.target_widths.lock().unwrap().iter().all(|&width| width == 76.0));
    }
    receipts.push("CLF-02 explicit lines and wrap: width=76, normal hit none → T after publish");

    let mut replay = new("CLF-03", true);
    replay.take_measured_texts();
    replay.callback(30);
    assert_eq!(replay.take_measured_texts(), ["A\nA", "A\nA\nA"]);
    receipts.push("CLF-03 repeated refresh: two candidate batches");

    let mut replay = new("CLF-04", true);
    let target_rect = rect([260.0, 20.0], [16.0, 10.0], [0.0, 1.0], 0.0);
    let world = replay.host.world_mut();
    let stale = child(world, replay.scene.canvas, "stale", target_rect);
    let disabled = child(world, replay.scene.canvas, "disabled", target_rect);
    world.entity_mut(disabled).insert(SceneActive(false));
    world.spawn((SceneName("orphan".into()), RectTransform::default()));
    replay.publish();
    replay.callback(40);
    let world = replay.host.world_mut();
    let replacement = world.despawn_no_free(stale).unwrap();
    assert_eq!(replacement.index(), stale.index());
    assert_ne!(replacement.generation(), stale.generation());
    world.spawn_at(replacement, (me_ecs::ParentEntity(replay.scene.canvas), SceneName("N".into()), target_rect)).unwrap();
    replay.callback(41);
    receipts.push("CLF-04 invalid targets: old generation null, replacement readable");

    let mut replay = new("CLF-05", true);
    replay.take_measured_texts();
    replay.measurements.target_widths.lock().unwrap().clear();
    replay.measurements.probe_reentry.store(true, Ordering::SeqCst);
    let before_callback = Counts::snapshot();
    let events = replay.callback(50);
    let driver_callback = Window::since(before_callback);
    let [
        Event::FlushBegin { depth: 0 },
        Event::MeasurementProbe { depth: 0 },
        Event::FlushBegin { depth: 1 },
        Event::FlushEnd { depth: 1, status: Some("reentrant"), rects: inner, side_effects: nested_effects },
        Event::FlushEnd { depth: 0, status: Some("fresh"), rects: outer, side_effects: outer_effects },
        Event::FlushBegin { depth: 0 },
        Event::FlushEnd { depth: 0, status: Some("unchanged"), rects: repeated, side_effects: repeat_effects },
    ] = events.as_slice() else { panic!("CLF-05 unexpected flush sequence: {events:?}"); };
    for (status, window) in [("reentrant", nested_effects), ("fresh", outer_effects), ("unchanged", repeat_effects)] {
        assert_eq!(window.delta, Counts::default(), "CLF-05 {status} side effects: {window:?}");
    }
    assert_eq!(driver_callback.delta, Counts { script_callbacks: 1, ..Counts::default() }, "CLF-05 driver callback control");
    assert_eq!(outer_effects.before, driver_callback.after, "CLF-05 driver must enter before the first refresh");
    for (rects, t, f) in [
        (inner, [20.0, -24.0, 76.0, 20.0], [10.0, -54.0, 100.0, 12.0]),
        (outer, [20.0, -64.0, 76.0, 60.0], [10.0, -94.0, 100.0, 12.0]),
    ] {
        assert_eq!(rects.iter().find(|rect| rect.target == "T").unwrap().parent, Some(t));
        assert_eq!(rects.iter().find(|rect| rect.target == "F").unwrap().parent, Some(f));
    }
    assert_eq!(outer, repeated);
    assert!(replay.measurements.saw_reentry.load(Ordering::SeqCst));
    assert_eq!(replay.take_measured_texts(), ["A\nA\nA"]);
    assert_eq!(*replay.measurements.target_widths.lock().unwrap(), [76.0]);
    assert_eq!(replay.normal_text_height(), 20.0);
    replay.publish();
    assert_eq!(replay.normal_text_height(), 60.0);
    let render = render_submit_control();
    let before_input = Counts::snapshot();
    let event = replay.host.world_mut().resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
        runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action: PointerAction::Move, position: Some(PICK), time: 1 })
    });
    let input = Window::since(before_input);
    assert_eq!(event.hit.map(|hit| hit.entity), Some(replay.scene.text));
    assert_eq!(render.delta, Counts { render_submissions: 1, ..Counts::default() }, "CLF-05 render submit control");
    assert_eq!(input.delta, Counts { input_dispatches: 1, ..Counts::default() }, "CLF-05 input dispatch control");
    replay.record("side_effect_positive_controls", json!({"driver_callback": driver_callback, "offscreen_render_submit": render, "pointer_move_dispatch": input}));
    let Counts { render_submissions, input_dispatches, script_callbacks } = outer_effects.delta;
    let reentry_receipt = format!("CLF-05 vertical measurement width=76: nested=1 reentrant T=(20,-24,76,20) F=(10,-54,100,12); outer=fresh R3 T=(20,-64,76,60) F=(10,-94,100,12); next=unchanged; batches=1; flush deltas: render={render_submissions} input={input_dispatches} callbacks={script_callbacks}");
    receipts.push(&reentry_receipt);

    let mut replay = new("CLF-06/commit", true);
    replay.callback(60);
    replay.assert_texts("A\nA", "A\nA\nA");
    assert_eq!(replay.normal_text_height(), 20.0);
    replay.callback(61);
    replay.publish();
    replay.callback(62);
    assert_eq!(replay.normal_text_height(), 40.0);
    let mut replay = new("CLF-06/rollback", true);
    // The runtime disables a faulted slot. Read the post-rollback layout from the healthy slot.
    replay.invoke(63, true);
    replay.assert_texts("A", "A");
    replay.callback(64);
    replay.publish();
    replay.callback(65);
    assert_eq!(replay.normal_text_height(), 20.0);
    receipts.push("CLF-06 two roots: commit and rollback verified before and after normal frames");

    let mut replay = new("CLF-07", true);
    replay.measurements.inject_failure.store(true, Ordering::SeqCst);
    replay.take_measured_texts();
    replay.callback(70);
    assert!(!replay.measurements.inject_failure.load(Ordering::SeqCst));
    let measured = replay.take_measured_texts();
    assert!(!measured.is_empty() && measured.iter().all(|text| text == "A\nA"));
    replay.prepare([0, SIZE[1]]);
    replay.callback(71);
    replay.prepare(SIZE);
    replay.callback(72);
    receipts.push("CLF-07 injected failure: retained baseline, retried and recovered view");

    let mut replay = new("CLF-08", true);
    replay.take_measured_texts();
    replay.callback(80);
    assert!(replay.take_measured_texts().is_empty());
    replay.callback(81);
    replay.publish();
    assert!(replay.frame().node(replay.scene.footer).is_none());
    receipts.push("CLF-08 setActive: baseline in originating callback, disabled subtree in next callback and frame");
    receipts.join("\n")
}
