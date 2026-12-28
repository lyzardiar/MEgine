use super::*;
use crate::{CanvasCancelReason, CanvasPointerEvent, CanvasPointerSample, CanvasWheelSample, MOUSE_POINTER_ID};
use me_platform::{GamepadId, GamepadState, MouseButton};
use me_script::{ScriptSessionOptions, begin_play_session, end_play_session};
use serde::Deserialize;
use std::path::PathBuf;

const MUSIC: [f32; 2] = [80.0, 120.0];

#[derive(Deserialize)]
struct PlayerReplay { frames: Vec<HostFrame> }

#[derive(Deserialize)]
struct HostFrame {
    #[serde(default)]
    before_input: String,
    input: String,
}

fn pointer(runtime: &mut CanvasRuntime, world: &mut World, action: PointerAction, position: [f32; 2]) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: 0 })
}

fn no_target(event: CanvasPointerEvent) {
    assert!(event.consumed && event.receiver.is_none() && event.hit.is_none() && event.click.is_none(), "{event:?}");
}

fn frame_input(source: &str, file: &Path) -> crate::canvas_replay::CanvasA11yReplayFrame {
    if source.is_empty() { return Default::default(); }
    let mut frames = parse_a11y_event_script(source, file).unwrap();
    assert_eq!(frames.len(), 1);
    frames.pop().unwrap()
}

#[test]
#[ignore = "requires the SR-05 dynamic fixtures from the frozen Editor/Player receipts"]
fn sr05_frozen_pointer_and_gamepad_replays() {
    let root = PathBuf::from(std::env::var_os("ME_SR05_DYNAMIC_FIXTURES").expect("frozen SR-05 fixture directory"));
    for (case, next_focus, next_click) in [("transparent", "音量", "开始"), ("modal", "确认", "确认")] {
        for track in ["pointer", "gamepad"] {
            let project = root.join(case);
            let script = project.join(format!("{track}.ron"));
            let replay: PlayerReplay = ron::from_str(&std::fs::read_to_string(&script).unwrap()).unwrap();
            let scene = me_scene_importer::load_scene_ron(&project.join("assets/canvas-screen-reader/scenes/Dynamic.mscene.ron")).unwrap();
            let mut world = World::new();
            let ids = me_scene::format::try_restore_scene_snapshot(&mut world, &scene).unwrap();
            begin_play_session(&mut world, ScriptSessionOptions::editor(&project, None).with_adapter(me_scene::SceneScriptHost)).unwrap();
            world.init_resource::<super::replay::CanvasA11yCallbackTrace>();
            let mut runtime = CanvasRuntime::default();
            runtime.begin_play(&mut world);
            runtime.layout_frame(&mut world, CanvasView::new(2, CanvasViewport::from_target(640, 360, 1.0), None));
            let mut a11y = CanvasA11y::default();
            let mut playback = CanvasA11yReplay::default();
            let mut pad = GamepadState { connected: true, ..Default::default() };
            for (index, frame) in replay.frames.into_iter().enumerate() {
                let before = frame_input(&frame.before_input, &script);
                assert!(before.input.is_empty());
                playback.apply(&mut a11y, &mut runtime, &mut world, LIVE, before.accessibility);
                pad.begin_frame();
                let frame = frame_input(&frame.input, &script);
                for event in frame.input {
                    match event {
                        CanvasEvent::Pointer(action, Some(position)) => {
                            let event = pointer(&mut runtime, &mut world, action, position);
                            if action == PointerAction::Release(Left) { no_target(event); }
                            else { assert_eq!(event.capture.unwrap().entity, ids[&21]); }
                        }
                        CanvasEvent::GamepadButton(button, true) => { pad.pressed.insert(button); pad.just_pressed.insert(button); }
                        CanvasEvent::GamepadButton(button, false) => { pad.pressed.remove(button); pad.just_released.insert(button); }
                        _ => panic!("unexpected input in the SR-05 replay"),
                    }
                }
                runtime.route_nav_input_with_a11y(&mut world, &CanvasNavInput { gamepads: vec![(GamepadId(0), pad)], ..Default::default() }, |runtime, world, _| {
                    playback.apply(&mut a11y, runtime, world, LIVE, frame.accessibility);
                });
                let cancels = runtime.take_pointer_cancels();
                if track == "pointer" && index == 2 {
                    assert_eq!(cancels.len(), 1, "{case} must cancel in the mutation frame");
                    assert_eq!(cancels[0].receiver.unwrap().entity, ids[&21]);
                    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::ReceiverInvalid));
                } else { assert!(cancels.is_empty(), "{case} {track} frame {} {cancels:?}", index + 1); }
                let snapshot = a11y.sync(&runtime, &world, LIVE);
                let report = playback.finish_frame(snapshot, &runtime);
                let focus = report.nodes.iter().find(|node| Some(node.id) == report.focus).unwrap();
                assert_eq!(focus.label, if index < 2 { "音乐" } else { next_focus });
                if index == 3 { assert_eq!(report.receipts[0].outcome, CanvasA11yReplayOutcome::Dispatched(CanvasA11yDispatch::Stale)); }
                let callbacks = world.resource_mut::<super::replay::CanvasA11yCallbackTrace>().take();
                if track == "gamepad" && index == 1 {
                    assert_eq!(serde_json::to_value(callbacks).unwrap(), serde_json::json!([
                        { "entity": ids[&21].to_bits(), "kind": "toggle_value_changed", "value": true }
                    ]), "{case}: South press must retain its original Toggle callback");
                } else { assert!(callbacks.is_empty(), "{case} {track}: unexpected callback in frame {}", index + 1); }
            }
            let report = playback.finish_frame(a11y.snapshot(), &runtime);
            let [x, y, w, h] = report.nodes.iter().find(|node| node.label == next_click).unwrap().bounds;
            let point = [(x + w * 0.5) as f32, (y + h * 0.5) as f32];
            pointer(&mut runtime, &mut world, PointerAction::Press(Left), point);
            assert!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), point).click.is_some());
            assert!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), point).click.is_none());
            assert_eq!(world.resource_mut::<super::replay::CanvasA11yCallbackTrace>().take().len(), 1);
            println!("SR-05 {case}/{track}: focus={next_focus}, old request=stale, late release=0, fresh click=1");
            if track == "pointer" && case == "transparent" { scroll_and_hot_zone_controls(&mut runtime, &mut world, ids[&21]); }
            end_play_session(&mut world);
        }
    }
}

fn scroll_and_hot_zone_controls(runtime: &mut CanvasRuntime, world: &mut World, toggle: Entity) {
    pointer(runtime, world, PointerAction::Press(Left), MUSIC);
    pointer(runtime, world, PointerAction::Release(Left), MUSIC);
    assert!(world.get::<UiToggle>(toggle).unwrap().is_on, "a fresh transparent hot-zone click is valid");
    *world.get_mut::<CanvasGroup>(toggle).unwrap() = CanvasGroup::default();
    runtime.relayout(world, runtime.frame().view().unwrap());
    world.resource_mut::<super::replay::CanvasA11yCallbackTrace>().take();
    pointer(runtime, world, PointerAction::Press(Left), MUSIC);
    let wheel = runtime.route_wheel(world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position: MUSIC,
        delta: crate::CanvasWheelDelta::Lines([0.0, -16.0]), shift: false, time: 0 });
    assert!(wheel.layout_changed && runtime.frame().clipped_screen_rect(toggle).is_none());
    assert_eq!(runtime.take_pointer_cancels()[0].receiver.unwrap().entity, toggle);
    no_target(pointer(runtime, world, PointerAction::Press(MouseButton::Right), [80.0, 70.0]));
    no_target(pointer(runtime, world, PointerAction::Release(Left), [80.0, 70.0]));
    assert!(world.resource_mut::<super::replay::CanvasA11yCallbackTrace>().take().is_empty());
    println!("SR-05 controls: fresh transparent hot-zone click=1, wheel-clipped late release=0");
}
