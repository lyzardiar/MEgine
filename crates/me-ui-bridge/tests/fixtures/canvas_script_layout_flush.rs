use super::{child, rect, replace_child};
use me_ecs::{Entity, LocalTransform, SceneActive, World};
use me_scene::{RectTransform, SceneName, SceneScriptHost, UiText};
use me_script::{ScriptCanvasCoordinates, ScriptCanvasLayoutSource, ScriptHost, ScriptSessionOptions};
use me_ui_bridge::{CanvasLayoutMeasure, CanvasRuntime, CanvasView, CanvasViewport};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};

#[path = "canvas_script_layout_flush_world.rs"]
mod scene;
use scene::{PICK, Scene, install, measure, phase, spawn};

#[derive(Default)]
struct Measurements {
    target_widths: Mutex<Vec<f32>>,
    target_calls: Mutex<Vec<String>>,
    inject_failure: AtomicBool,
    enter_again: Mutex<Option<(ScriptCanvasLayoutSource, ScriptCanvasCoordinates)>>,
    saw_reentry: AtomicBool,
}

struct Replay {
    world: World,
    runtime: CanvasRuntime,
    view: CanvasView,
    canvas: Entity,
    text: Entity,
    other: Entity,
    footer: Entity,
    runner: Entity,
    rollback_runner: Entity,
    measurements: Arc<Measurements>,
}

impl Replay {
    fn new(publish: bool) -> Self {
        let mut world = World::new();
        let Scene { canvas, text, other, footer, runner, rollback_runner } = spawn(&mut world);
        let measurements = Arc::new(Measurements::default());
        let fixture_measurements = measurements.clone();
        world.insert_resource(CanvasLayoutMeasure::new(move |entity, display, width| {
            if entity == text && let Some(width) = width {
                fixture_measurements.target_widths.lock().unwrap().push(width);
                fixture_measurements.target_calls.lock().unwrap().push(display.to_owned());
                let reentry = fixture_measurements.enter_again.lock().unwrap().take();
                if let Some((source, previous)) = reentry {
                    assert!(source.try_enter().is_none(), "CLF-05 a second solve could acquire the view guard");
                    assert_eq!(previous.rect(text).unwrap().parent, [20.0, -24.0, 76.0, 20.0]);
                    assert_eq!(previous.rect(footer).unwrap().parent, [10.0, -54.0, 100.0, 12.0]);
                    fixture_measurements.saw_reentry.store(true, Ordering::SeqCst);
                }
            }
            if entity == other && width.is_some() && fixture_measurements.inject_failure.swap(false, Ordering::SeqCst) {
                return Err(());
            }
            Ok(Some(measure(display, width)))
        }));
        let runtime = CanvasRuntime::default();
        let view = CanvasView::new(1, CanvasViewport::from_target(320, 240, 1.0), None);
        install(&mut world, ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost));
        let mut replay = Self { world, runtime, view, canvas, text, other, footer, runner, rollback_runner, measurements };
        replay.prepare(view);
        if publish { replay.publish(); }
        replay
    }

    fn prepare(&mut self, view: CanvasView) {
        self.runtime.prepare_script_view(&mut self.world, view, None);
    }

    fn publish(&mut self) {
        self.runtime.layout_frame(&mut self.world, self.view);
    }

    fn callback(&mut self, step: u32) { phase(&mut self.world, self.runner, step); }

    fn assert_hit(&self, expected: Option<Entity>) {
        assert_eq!(self.runtime.frame().hit_test(PICK).map(|hit| hit.entity), expected);
    }

    fn assert_texts(&self, t: &str, s: &str) {
        assert_eq!(self.world.get::<UiText>(self.text).unwrap().text, t);
        assert_eq!(self.world.get::<UiText>(self.other).unwrap().text, s);
    }

    fn take_measured_texts(&self) -> Vec<String> { std::mem::take(&mut *self.measurements.target_calls.lock().unwrap()) }

    fn normal_text_height(&self) -> f32 { self.runtime.frame().node(self.text).unwrap().local_rect.size().y }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run_canvas_script_layout_flush() -> String {
    let mut receipts = Vec::new();
    let mut first = Replay::new(false);
    first.callback(10);
    assert_eq!(first.take_measured_texts(), ["A"]);
    assert!(first.runtime.frame().node(first.text).is_none());
    receipts.push("CLF-01 first callback: one candidate batch, no normal frame");

    for (phase, value) in [(20, "A\nA"), (90, "AA AA")] {
        let mut replay = Replay::new(true);
        replay.assert_hit(None);
        replay.take_measured_texts();
        replay.callback(phase);
        assert_eq!(replay.take_measured_texts(), [value]);
        replay.assert_texts(value, "A");
        assert_eq!(replay.normal_text_height(), 20.0);
        replay.assert_hit(None);
        replay.publish();
        assert_eq!(replay.normal_text_height(), 40.0);
        assert_eq!(replay.runtime.frame().text_intrinsic(replay.text).unwrap().line_count, 2);
        replay.assert_hit(Some(replay.text));
        replay.callback(phase + 1);
        assert!(replay.measurements.target_widths.lock().unwrap().iter().all(|&width| width == 76.0));
    }
    receipts.push("CLF-02 explicit lines and wrap: width=76, normal hit none → T after publish");

    let mut replay = Replay::new(true);
    replay.take_measured_texts();
    replay.callback(30);
    assert_eq!(replay.take_measured_texts(), ["A\nA", "A\nA\nA"]);
    receipts.push("CLF-03 repeated refresh: two candidate batches");

    let mut replay = Replay::new(true);
    let target_rect = rect([260.0, 20.0], [16.0, 10.0], [0.0, 1.0], 0.0);
    let stale = child(&mut replay.world, replay.canvas, "stale", target_rect);
    let disabled = child(&mut replay.world, replay.canvas, "disabled", target_rect);
    replay.world.entity_mut(disabled).insert(SceneActive(false));
    replay.world.spawn((SceneName("orphan".into()), RectTransform::default()));
    replay.publish();
    replay.callback(40);
    replace_child(&mut replay.world, stale, replay.canvas, "N", target_rect);
    replay.callback(41);
    receipts.push("CLF-04 invalid targets: old generation null, replacement readable");

    let mut replay = Replay::new(true);
    replay.take_measured_texts();
    let source = replay.world.get_resource::<ScriptCanvasLayoutSource>().unwrap().clone();
    let prior = replay.world.get_resource::<ScriptCanvasCoordinates>().unwrap().clone();
    {
        let _guard = source.try_enter().unwrap();
        replay.callback(51);
    }
    *replay.measurements.enter_again.lock().unwrap() = Some((source, prior));
    replay.callback(50);
    assert!(replay.measurements.saw_reentry.load(Ordering::SeqCst));
    assert_eq!(replay.take_measured_texts(), ["A\nA\nA"]);
    receipts.push("CLF-05 vertical measurement: guarded reentry, one candidate batch");

    let mut replay = Replay::new(true);
    replay.callback(60);
    replay.assert_texts("A\nA", "A\nA\nA");
    assert_eq!(replay.normal_text_height(), 20.0);
    replay.callback(61);
    replay.publish();
    replay.callback(62);
    assert_eq!(replay.normal_text_height(), 40.0);
    let mut replay = Replay::new(true);
    // The runtime disables a faulted slot. Read the post-rollback layout from the healthy slot.
    me_script::call_canvas_entity_click(&mut replay.world, replay.rollback_runner, 63);
    let logs = replay.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert_eq!(logs.len(), 1);
    assert!(logs[0].formatted_message().contains("CLF-06 intentional rollback"));
    assert_eq!(replay.world.get::<LocalTransform>(replay.rollback_runner).unwrap().translation_vec().x, 0.0);
    replay.assert_texts("A", "A");
    replay.callback(64);
    replay.publish();
    replay.callback(65);
    assert_eq!(replay.normal_text_height(), 20.0);
    receipts.push("CLF-06 two roots: commit and rollback verified before and after normal frames");

    let mut replay = Replay::new(true);
    replay.measurements.inject_failure.store(true, Ordering::SeqCst);
    replay.take_measured_texts();
    replay.callback(70);
    assert!(!replay.measurements.inject_failure.load(Ordering::SeqCst));
    let measured = replay.take_measured_texts();
    assert!(!measured.is_empty() && measured.iter().all(|text| text == "A\nA"));
    let mut invalid = replay.view;
    invalid.viewport.window_slot.width = 0.0;
    replay.prepare(invalid);
    replay.callback(71);
    replay.prepare(replay.view);
    replay.callback(72);
    receipts.push("CLF-07 injected failure: retained baseline, retried and recovered view");

    let mut replay = Replay::new(true);
    replay.take_measured_texts();
    replay.callback(80);
    assert!(replay.take_measured_texts().is_empty());
    replay.callback(81);
    replay.publish();
    assert!(replay.runtime.frame().node(replay.footer).is_none());
    receipts.push("CLF-08 setActive: baseline in originating callback, disabled subtree in next callback and frame");
    receipts.join("\n")
}
