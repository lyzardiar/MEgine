use std::{cell::RefCell, rc::{Rc, Weak}, sync::{Arc, Mutex}};
#[cfg(feature = "ui")]
use std::time::Duration;
#[cfg(feature = "ui")]
mod browser_gamepads;

use js_sys::{Object, Promise, Reflect};
use me_base::rect_layout::CanvasViewport;
use me_ecs::World;
#[cfg(feature = "ui")]
use me_ecs::{bevy_ecs, Mut, Resource};
#[cfg(feature = "ui")]
use me_platform::{InputState, KeyCode, Modifiers, MouseButton, input::InputEdge};
#[cfg(all(feature = "ui", feature = "script"))]
use me_script::ScriptGameInput;
#[cfg(feature = "ui")]
use me_ui_bridge::{CanvasNavInput, CanvasPointerSample, CanvasRuntime, CanvasTouchPhase, CanvasView, PointerAction, begin_game_touches, cancel_game_touches, publish_game_touch};
#[cfg(feature = "ui")]
use me_ui_bridge::canvas_replay::{CanvasEvent, KeyPhase};
#[cfg(feature = "ui")]
use me_ui_bridge::input_actions::{CanvasActionFeedback, GameActionRuntime};
use serde_json::json;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::future_to_promise;
#[cfg(feature = "ui")]
use web_sys::{KeyboardEvent, MouseEvent, PointerEvent};
use web_sys::{CustomEvent, CustomEventInit, Event, EventTarget, HtmlCanvasElement, Window};

#[cfg(feature = "ui")]
use crate::pointer_input::{DomPointerSample, PointerQueue, QueuedInput, WEB_VIEW, css_pointer_position, mouse_neutral_edges};
#[cfg(not(feature = "ui"))]
#[derive(Default)]
pub(super) struct PointerQueue;
#[cfg(all(feature = "ui", feature = "script"))]
use super::input_actions::evaluator;
use super::{BootFailure, Runner, Tick, capture, function, gpu, js};

const CAPTURE_RGBA: &str = "__MENGINE_CAPTURE_RGBA8__";
#[cfg(feature = "png-capture")]
const CAPTURE_PNG: &str = "__MENGINE_CAPTURE_PNG__";
const ADVANCE: &str = "__MENGINE_ADVANCE_FRAMES__";
const FIRST_FRAME: &str = "__MENGINE_FIRST_FRAME_METRICS__";

pub(super) fn install(player: &Rc<RefCell<Runner>>) -> Result<(), JsValue> {
    let window = player.borrow().window.clone();
    let canvas = player.borrow().canvas.clone();
    let mut listeners = InputListeners::default();
    #[cfg(feature = "audio")]
    let audio_player = player.borrow().audio.is_some().then(|| Rc::downgrade(player));
    #[cfg(not(feature = "audio"))]
    let audio_player: Option<Weak<RefCell<Runner>>> = None;
    install_pointer_queue(&player.borrow().input, &window, &canvas, &mut listeners, audio_player.as_ref())?;
    let page_hide = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if Reflect::get(event.as_ref(), &"persisted".into()).ok().and_then(|value| value.as_bool()) == Some(true) { return; }
        super::stop_web_player();
    });
    listeners.listen(&window, "pagehide", page_hide.into_js_value())?;
    let weak = Rc::downgrade(player);
    let rgba = Closure::<dyn FnMut() -> Promise>::new(move || {
        let runner = weak.upgrade();
        future_to_promise(async move { capture::rgba(runner.ok_or_else(not_running)?).await })
    });
    #[cfg(feature = "png-capture")]
    let png = {
        let weak = Rc::downgrade(player);
        Closure::<dyn FnMut() -> Promise>::new(move || {
            let runner = weak.upgrade();
            future_to_promise(async move { capture::png(runner.ok_or_else(not_running)?).await })
        })
    };
    let weak = Rc::downgrade(player);
    let advance = Closure::<dyn FnMut(f64) -> Promise>::new(move |count| {
        let runner = weak.upgrade();
        future_to_promise(async move { advance_frames(runner.ok_or_else(not_running)?, count).await })
    });
    define(window.as_ref(), CAPTURE_RGBA, &rgba.into_js_value())?;
    #[cfg(feature = "png-capture")]
    define(window.as_ref(), CAPTURE_PNG, &png.into_js_value())?;
    define(window.as_ref(), ADVANCE, &advance.into_js_value())?;
    define(window.as_ref(), FIRST_FRAME, &freeze(&js(&player.borrow().report["canvas_font_first_frame"])))?;
    #[cfg(feature = "devtools-probes")]
    if player.borrow().options.physics_read_replay {
        let weak = Rc::downgrade(player);
        let mut ran = false;
        let replay = Closure::<dyn FnMut() -> Result<JsValue, JsValue>>::new(move || {
            let player = weak.upgrade().ok_or_else(not_running)?;
            let mut player = player.try_borrow_mut().map_err(|_| JsValue::from_str("Player is rendering"))?;
            if player.stopped || player.busy || std::mem::replace(&mut ran, true) {
                return Err(JsValue::from_str("Physics read replay requires an idle, fresh player"));
            }
            let report = me_scene::physics_read_2d_replay::run(&mut player.frame.app, "browser-web-player", |app, fixed| {
                if fixed { app.tick_fixed_once(); } else { app.tick(0.0); }
            });
            Ok(freeze(&js(&report)))
        });
        define(window.as_ref(), "__MENGINE_PHYSICS_READ_2D_REPLAY__", &replay.into_js_value())?;
    }
    if player.borrow().options.frames.is_none() { schedule(player)?; }
    player.borrow_mut().input_listeners = Some(listeners);
    Ok(())
}

fn define(owner: &JsValue, name: &str, value: &JsValue) -> Result<(), JsValue> {
    let descriptor = Object::new();
    Reflect::set(&descriptor, &"value".into(), value)?;
    Reflect::set(&descriptor, &"configurable".into(), &JsValue::TRUE)?;
    if !Reflect::define_property(owner.unchecked_ref::<Object>(), &name.into(), &descriptor)? {
        return Err(JsValue::from_str(&format!("Cannot install {name}")));
    }
    Ok(())
}

pub(super) fn freeze(value: &JsValue) -> JsValue {
    if let Some(object) = value.dyn_ref::<Object>() {
        for child in Object::values(object).iter() { freeze(&child); }
        Object::freeze(object);
    }
    value.clone()
}

fn not_running() -> JsValue { JsValue::from_str("Web Player has stopped") }

async fn advance_frames(runner: Rc<RefCell<Runner>>, count: f64) -> Result<JsValue, JsValue> {
    if !count.is_finite() || count < 0.0 || count > f64::from(u32::MAX) || count.fract() != 0.0 {
        return Err(JsValue::from_str("Expected a nonnegative integer frame count"));
    }
    let gpu = {
        let mut player = runner.try_borrow_mut().map_err(|_| JsValue::from_str("Player is rendering"))?;
        if player.stopped { return Err(not_running()); }
        if player.busy { return Err(JsValue::from_str("A frame advance is already pending")); }
        player.busy = true;
        for _ in 0..count as u32 {
            if let Err(error) = player.tick(Tick::Fixed(1)) {
                player.busy = false;
                return Err(fail(&mut player, error));
            }
        }
        Arc::clone(&player.browser.gpu)
    };
    let submitted = gpu::submitted(&gpu).await;
    let mut player = runner.borrow_mut();
    player.busy = false;
    if player.stopped { return Err(not_running()); }
    if let Err(error) = submitted.and_then(|()| player.check_device()) { return Err(fail(&mut player, error)); }
    player.sync_report();
    player.sync_animation_report();
    Ok(freeze(&js(&player.report)))
}

fn schedule(runner: &Rc<RefCell<Runner>>) -> Result<(), JsValue> {
    let window = runner.borrow().window.clone();
    let weak = Rc::downgrade(runner);
    let next = Closure::once_into_js(move |now: f64| {
        let Some(runner) = weak.upgrade() else { return; };
        {
            let mut player = runner.borrow_mut();
            if player.stopped { return; }
            let seconds = player.last_ms.replace(now).map_or(0.0, |previous| ((now - previous) * 0.001).clamp(0.0, 0.25)) as f32;
            if !player.busy && let Err(error) = player.tick(Tick::Realtime(seconds)) {
                let _ = fail(&mut player, error);
                return;
            }
        }
        if let Err(error) = schedule(&runner) {
            let problem = BootFailure::gpu("DeviceRequestFailed", "running", format!("Schedule runtime frame: {error:?}"));
            let _ = fail(&mut runner.borrow_mut(), problem);
        }
    });
    window.request_animation_frame(function(&next))?;
    Ok(())
}

pub(super) fn on_gpu_event(issues: &Arc<Mutex<gpu::DeviceIssues>>) {
    let Some(runner) = super::ACTIVE.with(|active| active.borrow().clone()) else { return; };
    let Ok(mut player) = runner.try_borrow_mut() else { return; };
    if player.stopped || !Arc::ptr_eq(issues, &player.browser.issues) { return; }
    if let Err(error) = player.check_device() {
        let _ = fail(&mut player, error);
    } else {
        player.sync_report();
    }
}

fn fail(player: &mut Runner, problem: BootFailure) -> JsValue {
    player.stop();
    player.sync_report();
    player.report["status"] = json!("Failed");
    player.report["boot_stage"] = json!("running");
    player.report["error_code"] = json!(problem.code);
    player.report["message"] = json!(problem.message);
    player.report["failed_asset"] = problem.detail["asset_path"].clone();
    player.report["error_detail"] = problem.detail.clone();
    let snapshot = freeze(&js(&player.report));
    publish_failure(&player.window, &snapshot);
    problem.into_js()
}

fn publish_failure(window: &Window, snapshot: &JsValue) {
    let _ = define(window.as_ref(), "__MENGINE_LAUNCH_REPORT__", snapshot);
    let event = CustomEventInit::new();
    event.set_detail(snapshot);
    if let Ok(event) = CustomEvent::new_with_event_init_dict("mengine:launch-report", &event) { let _ = window.dispatch_event(&event); }
    if let Ok(value) = js_sys::JSON::stringify(snapshot) {
        let value = value.as_string().unwrap_or_default();
        web_sys::console::error_1(&format!("[MENGINE_WEB_REPORT] {value}").into());
    }
}

#[cfg(not(feature = "ui"))]
pub(super) fn stop_input(_input: &RefCell<PointerQueue>, _world: &mut World, _canvas: &HtmlCanvasElement) {}

#[cfg(not(feature = "ui"))]
pub(super) fn drain_pointer_queue(_input: &RefCell<PointerQueue>, _world: &mut World, _viewport: CanvasViewport, _max_texture_side: u32) {}

#[cfg(feature = "ui")]
#[derive(Resource, Default)]
struct WebInputRuntime {
    actions: GameActionRuntime,
    keys: InputState,
    mouse: InputState,
    mouse_position: Option<[f32; 2]>,
    gamepads: browser_gamepads::BrowserGamepads,
    frame: u64,
    last_ms: Option<f64>,
}

#[cfg(all(feature = "ui", not(feature = "script")))]
fn evaluator(_world: &mut World) -> Option<&mut me_platform::action_eval::ActionEvaluator> { None }

#[cfg(feature = "ui")]
pub(super) fn stop_input(input: &RefCell<PointerQueue>, world: &mut World, canvas: &HtmlCanvasElement) {
    release_captures(canvas, input.borrow_mut().stop());
    if let Some(mut runtime) = world.remove_resource::<WebInputRuntime>() {
        runtime.actions.set_enabled(world, evaluator, false, |_| {});
        runtime.gamepads.stop();
    }
    #[cfg(feature = "script")]
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { *input = ScriptGameInput::default(); }
    world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
    begin_game_touches(world);
    cancel_game_touches(world, 0);
}

#[cfg(feature = "ui")]
pub(super) fn drain_pointer_queue(input: &RefCell<PointerQueue>, world: &mut World, viewport: CanvasViewport, max_texture_side: u32) {
    let pending = input.borrow_mut().take(viewport);
    if !world.contains_resource::<WebInputRuntime>() {
        let mut runtime = WebInputRuntime::default();
        route_action(&mut runtime.actions, world, CanvasEvent::FocusLost, false, |_, _| CanvasActionFeedback::default());
        runtime.actions.set_enabled(world, evaluator, true, |_| {});
        world.insert_resource(runtime);
    }
    begin_game_touches(world);
    let now_ms = web_sys::window().and_then(|window| window.performance()).map_or(0.0, |clock| clock.now());
    world.resource_scope(|world, mut runtime: Mut<WebInputRuntime>| {
        let elapsed = runtime.last_ms.replace(now_ms).map_or(0.0, |previous| ((now_ms - previous) * 0.001).clamp(0.0, 0.25)) as f32;
        runtime.frame = runtime.frame.wrapping_add(1);
        runtime.actions.begin_frame(world, evaluator, runtime.frame, Duration::from_secs_f64(now_ms * 0.001));
        world.resource_mut::<CanvasRuntime>().begin_nav_frame();
        for entry in pending {
            match entry {
                QueuedInput::Mouse(sample, viewport, modifiers) => {
                    route_modifiers(&mut runtime, world, modifiers);
                    route_mouse(&mut runtime, world, sample, viewport, max_texture_side);
                }
                QueuedInput::MouseCancelled(sample, viewport, buttons) => {
                    route_mouse(&mut runtime, world, sample, viewport, max_texture_side);
                    for edge in mouse_neutral_edges(buttons) { route_neutral(&mut runtime.actions, world, edge); }
                }
                QueuedInput::Wheel(sample, viewport) if runtime.actions.is_active() => {
                    sync_view(world, viewport, max_texture_side);
                    let result = world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_wheel(world, sample));
                    if !result.consumed {
                        let axes = match sample.delta { me_ui_bridge::CanvasWheelDelta::Lines(axes) | me_ui_bridge::CanvasWheelDelta::PhysicalPixels(axes) => axes };
                        runtime.mouse.scroll_delta += me_base::Vec2::from_array(axes);
                    }
                }
                QueuedInput::Wheel(..) => {}
                QueuedInput::MouseLeft => { runtime.mouse_position = None; }
                QueuedInput::Contact(event, viewport) => {
                    let consumed = event.view_id.is_some() && route_sample(world, event.sample, viewport, max_texture_side);
                    publish_game_touch(world, event, consumed);
                }
                QueuedInput::Key { key, pressed, modifiers } => {
                    sync_view(world, viewport, max_texture_side);
                    route_key(&mut runtime, world, key, pressed, modifiers);
                }
                QueuedInput::Modifiers(modifiers) => route_modifiers(&mut runtime, world, modifiers),
                QueuedInput::FocusLost(cancels, releases) => {
                    route_action(&mut runtime.actions, world, CanvasEvent::FocusLost, false, |world, _| {
                        world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
                        CanvasActionFeedback::default()
                    });
                    for edge in releases { route_neutral(&mut runtime.actions, world, edge); }
                    runtime.keys.clear_all_holds();
                    runtime.mouse.clear_all_holds();
                    runtime.mouse_position = None;
                    runtime.gamepads.stop();
                    #[cfg(feature = "script")]
                    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() { *input = ScriptGameInput::default(); }
                    for event in cancels { publish_game_touch(world, event, false); }
                }
                QueuedInput::FocusGained => {
                    route_action(&mut runtime.actions, world, CanvasEvent::FocusGained, false, |_, _| CanvasActionFeedback::default());
                }
            }
        }
        sync_view(world, viewport, max_texture_side);
        if runtime.actions.is_active() {
            let pointer = me_ui_bridge::ScriptPointerInput::from_state(&runtime.mouse, runtime.mouse_position, |_| true);
            let pads = runtime.gamepads.poll();
            let feedback = route_nav(world, &runtime.keys, elapsed, Some((pointer, pads)));
            runtime.actions.sync_canvas(world, evaluator, &feedback);
        }
        runtime.mouse.begin_frame();
        world.resource_mut::<CanvasRuntime>().end_nav_frame();
    });
}

#[cfg(all(feature = "ui", feature = "script"))]
pub(super) fn flush_gamepad_vibration(world: &mut World) {
    let active = world.get_resource::<WebInputRuntime>().is_some_and(|runtime| runtime.actions.is_active());
    if let Some(mut input) = world.get_resource_mut::<ScriptGameInput>() {
        for command in input.take_gamepad_vibration().filter(|_| active) { browser_gamepads::vibrate(command); }
    }
}

#[cfg(feature = "ui")]
fn route_action(actions: &mut GameActionRuntime, world: &mut World, event: CanvasEvent, host_reserved: bool,
    mut route: impl FnMut(&mut World, CanvasEvent) -> CanvasActionFeedback,
) {
    actions.route_event(world, evaluator, event, host_reserved, |world, event| Ok::<_, std::convert::Infallible>(route(world, event))).unwrap();
}

#[cfg(feature = "ui")]
fn route_neutral(actions: &mut GameActionRuntime, world: &mut World, edge: InputEdge) {
    let event = match edge {
        InputEdge::Key { key, pressed } => CanvasEvent::Key { key, phase: if pressed { KeyPhase::Down } else { KeyPhase::Up }, modifiers: Modifiers::default() },
        InputEdge::Mouse { button, pressed } => CanvasEvent::MouseButton(button, pressed),
    };
    route_action(actions, world, event, true, |_, _| CanvasActionFeedback::default());
}

#[cfg(feature = "ui")]
fn route_modifiers(runtime: &mut WebInputRuntime, world: &mut World, modifiers: Modifiers) {
    let WebInputRuntime { actions, keys, .. } = runtime;
    if actions.is_active() && keys.modifiers != modifiers {
        keys.modifiers = modifiers;
        route_action(actions, world, CanvasEvent::Modifiers(modifiers), false, |world, _| {
            CanvasActionFeedback::from_canvas(world.resource::<CanvasRuntime>(), false, Default::default())
        });
    }
}

#[cfg(feature = "ui")]
fn route_key(runtime: &mut WebInputRuntime, world: &mut World, key: KeyCode, pressed: bool, modifiers: Modifiers) {
    route_modifiers(runtime, world, modifiers);
    let WebInputRuntime { actions, keys, .. } = runtime;
    let phase = if pressed { KeyPhase::Down } else { KeyPhase::Up };
    route_action(actions, world, CanvasEvent::Key { key, phase, modifiers }, false, |world, _| {
        keys.set_key(key, pressed);
        let feedback = route_nav(world, keys, 0.0, None);
        keys.begin_frame();
        feedback
    });
    // Rebinding can divert an up after Canvas received its down.
    if !pressed && keys.is_key_down(key) {
        keys.set_key(key, false);
        keys.begin_frame();
    }
}

#[cfg(feature = "ui")]
type FrameDevices = (me_ui_bridge::ScriptPointerInput, Vec<(me_platform::GamepadId, me_platform::GamepadState)>);

#[cfg(feature = "ui")]
fn route_nav(world: &mut World, keys: &InputState, elapsed: f32, devices: Option<FrameDevices>) -> CanvasActionFeedback {
    let publish_devices = devices.is_some();
    let (pointer, gamepads) = devices.map_or((None, Vec::new()), |(pointer, pads)| (Some(pointer), pads));
    let input = CanvasNavInput { unscaled_dt_sec: elapsed, modifiers: keys.modifiers, keys_down: keys.keys_down().collect(),
        keys_just_pressed: keys.keys_just_pressed().collect(), keys_just_released: keys.keys_just_released().collect(),
        pointer, gamepads, publish_devices, ..Default::default() };
    world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
        let output = canvas.route_nav_samples(world, &input, |_, _, _| {});
        CanvasActionFeedback::from_canvas(&canvas, false, output.consumption)
    })
}

#[cfg(feature = "ui")]
fn route_mouse(runtime: &mut WebInputRuntime, world: &mut World, sample: CanvasPointerSample, viewport: CanvasViewport, max_texture_side: u32) {
    let WebInputRuntime { actions, mouse, mouse_position, .. } = runtime;
    if sample.action == PointerAction::Cancel {
        mouse.clear_all_holds();
        *mouse_position = None;
    }
    let secondary = matches!(sample.action, PointerAction::Press(button) | PointerAction::Release(button) if button != MouseButton::Left);
    if !actions.is_active() {
        if !secondary { route_sample(world, sample, viewport, max_texture_side); }
        return;
    }
    sync_view(world, viewport, max_texture_side);
    route_action(actions, world, CanvasEvent::Pointer(sample.action, sample.position), false, |world, _| {
        world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            let consumed = if secondary {
                // Secondary edges perform a hit test without changing the left pointer's drag or capture.
                sample.position.is_some_and(|point| canvas.frame().hit_test(point).is_some())
            } else {
                canvas.route_pointer(world, sample).consumed
            };
            if sample.action != PointerAction::Cancel {
                if let (Some(old), Some(point)) = (*mouse_position, sample.position) && !consumed {
                    mouse.cursor_delta += me_base::Vec2::from_array(point) - me_base::Vec2::from_array(old);
                }
                *mouse_position = sample.position;
            }
            if let PointerAction::Press(button) = sample.action && !consumed { mouse.set_mouse_button(button, true); }
            CanvasActionFeedback::from_canvas(&canvas, consumed, Default::default())
        })
    });
    if let PointerAction::Release(button) = sample.action { mouse.set_mouse_button(button, false); }
}

#[cfg(feature = "ui")]
fn sync_view(world: &mut World, viewport: CanvasViewport, max_texture_side: u32) {
    let view = input_view(world, viewport, max_texture_side);
    world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| sync_input_view(world, &mut canvas, view));
}

#[cfg(feature = "ui")]
fn input_view(world: &me_ecs::World, viewport: CanvasViewport, max_texture_side: u32) -> CanvasView {
    CanvasView::from_extracted(WEB_VIEW, viewport, world.resource::<me_render::ExtractedScene>(), max_texture_side)
}

#[cfg(feature = "ui")]
fn sync_input_view(world: &mut me_ecs::World, canvas: &mut CanvasRuntime, view: CanvasView) {
    if canvas.frame().view() == Some(view) { return; }
    canvas.prepare_script_view(world, view, None);
    canvas.layout_frame(world, view);
}

#[cfg(feature = "ui")]
fn route_sample(world: &mut me_ecs::World, sample: CanvasPointerSample, viewport: CanvasViewport, max_texture_side: u32) -> bool {
    let view = input_view(world, viewport, max_texture_side);
    world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
        sync_input_view(world, &mut canvas, view);
        canvas.route_pointer(world, sample).consumed
    })
}

#[cfg(feature = "ui")]
fn pointer_position(canvas: &HtmlCanvasElement, event: &MouseEvent) -> Option<[f32; 2]> {
    let rect = canvas.get_bounding_client_rect();
    let client = |key: &str| Reflect::get(event.as_ref(), &key.into()).ok()?.as_f64();
    css_pointer_position([client("clientX")?, client("clientY")?], [rect.x(), rect.y(), rect.width(), rect.height()], [canvas.width(), canvas.height()])
}

#[cfg(feature = "ui")]
fn release_captures(canvas: &HtmlCanvasElement, contacts: Vec<i32>) {
    for raw_id in contacts {
        if canvas.has_pointer_capture(raw_id) { let _ = canvas.release_pointer_capture(raw_id); }
    }
}

#[derive(Default)]
pub(super) struct InputListeners(Vec<InputListener>);

struct InputListener {
    target: EventTarget,
    name: &'static str,
    callback: JsValue,
}

impl InputListeners {
    fn listen(&mut self, target: &EventTarget, name: &'static str, callback: JsValue) -> Result<(), JsValue> {
        target.add_event_listener_with_callback(name, function(&callback))?;
        self.0.push(InputListener { target: target.clone(), name, callback });
        Ok(())
    }
}

impl Drop for InputListener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback(self.name, function(&self.callback));
    }
}

#[cfg(feature = "audio")]
fn resume_audio(player: Option<&Weak<RefCell<Runner>>>, event: &Event) {
    if let Some(player) = player && event.is_trusted() && let Some(player) = player.upgrade()
        && let Ok(mut player) = player.try_borrow_mut() && let Some(audio) = &mut player.audio
    {
        audio.resume();
    }
}

#[cfg(not(feature = "audio"))]
fn resume_audio(_player: Option<&Weak<RefCell<Runner>>>, _event: &Event) {}

#[cfg(not(feature = "ui"))]
fn install_pointer_queue(_input: &Rc<RefCell<PointerQueue>>, window: &Window, canvas: &HtmlCanvasElement, listeners: &mut InputListeners, audio_player: Option<&Weak<RefCell<Runner>>>) -> Result<(), JsValue> {
    if let Some(audio_player) = audio_player {
        for (target, name) in [(canvas.as_ref(), "pointerdown"), (window.as_ref(), "keydown")] {
            let audio_player = audio_player.clone();
            let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| resume_audio(Some(&audio_player), &event));
            listeners.listen(target, name, callback.into_js_value())?;
        }
    }
    Ok(())
}

#[cfg(feature = "ui")]
fn install_pointer_queue(input: &Rc<RefCell<PointerQueue>>, window: &Window, canvas: &HtmlCanvasElement, listeners: &mut InputListeners, audio_player: Option<&Weak<RefCell<Runner>>>) -> Result<(), JsValue> {
    canvas.style().set_property("touch-action", "none")?;
    canvas.set_tab_index(0);
    for (name, phase) in [("pointermove", CanvasTouchPhase::Move), ("pointerdown", CanvasTouchPhase::Down),
        ("pointerup", CanvasTouchPhase::Up), ("pointercancel", CanvasTouchPhase::Cancel), ("lostpointercapture", CanvasTouchPhase::Cancel)] {
        let receiver = canvas.clone();
        let input = Rc::downgrade(input);
        let lost_capture = name == "lostpointercapture";
        let audio_player = audio_player.cloned();
        let callback = Closure::<dyn FnMut(PointerEvent)>::new(move |event: PointerEvent| {
            let Some(input) = input.upgrade() else { return; };
            let source = event.pointer_type();
            let button = event.button();
            if matches!(phase, CanvasTouchPhase::Down | CanvasTouchPhase::Up) {
                match source.as_str() {
                    "mouse" if phase == CanvasTouchPhase::Up || matches!(button, 0..=4) => {}
                    "touch" | "pen" if button == 0 => {}
                    _ => return,
                }
                if phase == CanvasTouchPhase::Down { let _ = receiver.focus(); }
                let activation_phase = if source == "mouse" { CanvasTouchPhase::Down } else { CanvasTouchPhase::Up };
                if phase == activation_phase { resume_audio(audio_player.as_ref(), &event); }
            }
            let position = if lost_capture { None } else { pointer_position(&receiver, &event) };
            let raw_id = event.pointer_id();
            let modifiers = Modifiers { shift: event.shift_key(), ctrl: event.ctrl_key(), alt: event.alt_key(), super_key: event.meta_key() };
            let sample = DomPointerSample { source: &source, raw_id, phase, position, time: event.time_stamp() as u64,
                lost_capture, button, buttons: event.buttons(), modifiers };
            let capture = input.borrow_mut().push(sample);
            if capture { let _ = receiver.set_pointer_capture(raw_id); }
        });
        listeners.listen(canvas, name, callback.into_js_value())?;
    }
    let source = Rc::downgrade(input);
    let receiver = canvas.clone();
    let wheel = Closure::<dyn FnMut(web_sys::WheelEvent)>::new(move |event: web_sys::WheelEvent| {
        let Some(input) = source.upgrade() else { return; };
        let Some(position) = pointer_position(&receiver, &event) else { return; };
        let axes = [-event.delta_x() as f32, -event.delta_y() as f32];
        if axes.iter().any(|axis| !axis.is_finite()) { return; }
        let delta = match event.delta_mode() {
            web_sys::WheelEvent::DOM_DELTA_LINE => me_ui_bridge::CanvasWheelDelta::Lines(axes),
            web_sys::WheelEvent::DOM_DELTA_PAGE => me_ui_bridge::CanvasWheelDelta::PhysicalPixels([axes[0] * receiver.width() as f32, axes[1] * receiver.height() as f32]),
            _ => {
                let rect = receiver.get_bounding_client_rect();
                me_ui_bridge::CanvasWheelDelta::PhysicalPixels([(f64::from(axes[0]) * f64::from(receiver.width()) / rect.width()) as f32,
                    (f64::from(axes[1]) * f64::from(receiver.height()) / rect.height()) as f32])
            }
        };
        input.borrow_mut().push_wheel(me_ui_bridge::CanvasWheelSample { pointer_id: me_ui_bridge::MOUSE_POINTER_ID, position, delta,
            shift: event.shift_key(), time: event.time_stamp() as u64 });
        event.prevent_default();
    });
    listeners.listen(canvas, "wheel", wheel.into_js_value())?;
    let source = Rc::downgrade(input);
    let leave = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Some(input) = source.upgrade() { input.borrow_mut().mouse_left(); }
    });
    listeners.listen(canvas, "pointerleave", leave.into_js_value())?;
    for (name, pressed) in [("keydown", true), ("keyup", false)] {
        let input = Rc::downgrade(input);
        let audio_player = audio_player.cloned();
        let callback = Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
            let Some(input) = input.upgrade() else { return; };
            let mut input = input.borrow_mut();
            if pressed && event.is_composing() { return; }
            let modifiers = Modifiers { shift: event.shift_key(), ctrl: event.ctrl_key(), alt: event.alt_key(), super_key: event.meta_key() };
            let Some(key) = input.push_dom_key(&event.code(), pressed, event.repeat(), modifiers) else { return; };
            if pressed && !modifiers.ctrl && !modifiers.alt && !modifiers.super_key
                && matches!(key, KeyCode::Space | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)
            {
                event.prevent_default();
            }
            if pressed && !event.repeat() { resume_audio(audio_player.as_ref(), &event); }
        });
        listeners.listen(canvas, name, callback.into_js_value())?;
    }
    for name in ["contextmenu", "mousedown", "mouseup", "auxclick"] {
        let callback = Closure::<dyn FnMut(MouseEvent)>::new(move |event: MouseEvent| {
            if matches!((name, event.button()), ("contextmenu", 2) | ("mousedown", 1) | ("mousedown" | "mouseup" | "auxclick", 3 | 4)) {
                event.prevent_default();
            }
        });
        listeners.listen(canvas, name, callback.into_js_value())?;
    }
    for (name, focused) in [("blur", false), ("focus", true)] {
        for (target, host) in [(window.as_ref(), true), (canvas.as_ref(), false)] {
            let target: &EventTarget = target;
            let input = Rc::downgrade(input);
            let canvas = canvas.clone();
            let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
                let Some(input) = input.upgrade() else { return; };
                let time = event.time_stamp() as u64;
                let captures = if host { input.borrow_mut().update_host(Some(focused), None, time) }
                    else { input.borrow_mut().update_canvas_focus(focused, time) };
                release_captures(&canvas, captures);
            });
            listeners.listen(target, name, callback.into_js_value())?;
        }
    }
    if let Some(document) = window.document() {
        input.borrow_mut().update_host(Some(document.has_focus().unwrap_or(false)), Some(!document.hidden()), 0);
        let active = document.active_element().is_some_and(|element| Object::is(element.as_ref(), canvas.as_ref()));
        input.borrow_mut().update_canvas_focus(active, 0);
        let input = Rc::downgrade(input);
        let canvas = canvas.clone();
        let owner = document.clone();
        let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(input) = input.upgrade() else { return; };
            let captures = input.borrow_mut().update_host(None, Some(!owner.hidden()), event.time_stamp() as u64);
            release_captures(&canvas, captures);
        });
        listeners.listen(&document, "visibilitychange", callback.into_js_value())?;
    }
    Ok(())
}
