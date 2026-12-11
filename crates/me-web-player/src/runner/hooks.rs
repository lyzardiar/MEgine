use std::{cell::RefCell, rc::Rc, sync::{Arc, Mutex}};

use js_sys::{Object, Promise, Reflect};
use me_ui_bridge::{CanvasPointerSample, CanvasRuntime, CanvasTouchPhase, CanvasView, CanvasViewport, begin_game_touches, publish_game_touch};
use serde_json::json;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::future_to_promise;
use web_sys::{CustomEvent, CustomEventInit, Event, HtmlCanvasElement, PointerEvent, Window};

use crate::pointer_input::{DomPointerSample, PointerQueue, QueuedInput, WEB_VIEW, css_pointer_position};
use super::{BootFailure, Runner, Tick, capture, function, gpu, js};

const CAPTURE_RGBA: &str = "__MENGINE_CAPTURE_RGBA8__";
const CAPTURE_PNG: &str = "__MENGINE_CAPTURE_PNG__";
const ADVANCE: &str = "__MENGINE_ADVANCE_FRAMES__";
const FIRST_FRAME: &str = "__MENGINE_FIRST_FRAME_METRICS__";

pub(super) fn install(player: &Rc<RefCell<Runner>>) -> Result<(), JsValue> {
    let window = player.borrow().window.clone();
    let canvas = player.borrow().canvas.clone();
    install_pointer_queue(&player.borrow().input, &window, &canvas)?;
    let weak = Rc::downgrade(player);
    let rgba = Closure::<dyn FnMut() -> Promise>::new(move || {
        let runner = weak.upgrade();
        future_to_promise(async move { capture::rgba(runner.ok_or_else(not_running)?).await })
    });
    let weak = Rc::downgrade(player);
    let png = Closure::<dyn FnMut() -> Promise>::new(move || {
        let runner = weak.upgrade();
        future_to_promise(async move { capture::png(runner.ok_or_else(not_running)?).await })
    });
    let weak = Rc::downgrade(player);
    let advance = Closure::<dyn FnMut(f64) -> Promise>::new(move |count| {
        let runner = weak.upgrade();
        future_to_promise(async move { advance_frames(runner.ok_or_else(not_running)?, count).await })
    });
    define(window.as_ref(), CAPTURE_RGBA, &rgba.into_js_value())?;
    define(window.as_ref(), CAPTURE_PNG, &png.into_js_value())?;
    define(window.as_ref(), ADVANCE, &advance.into_js_value())?;
    define(window.as_ref(), FIRST_FRAME, &freeze(&js(&player.borrow().report["canvas_font_first_frame"])))?;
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
        if let Err(error) = schedule(&runner) { web_sys::console::error_1(&error); }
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
    player.stopped = true;
    player.frame.stop();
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

pub(super) fn drain_pointer_queue(input: &RefCell<PointerQueue>, world: &mut me_ecs::World, viewport: CanvasViewport, max_texture_side: u32) {
    let pending = input.borrow_mut().take(viewport);
    begin_game_touches(world);
    for entry in pending {
        match entry {
            QueuedInput::Mouse(sample, viewport) => { route_sample(world, sample, viewport, max_texture_side); }
            QueuedInput::Contact(event, viewport) => {
                let consumed = event.view_id.is_some() && route_sample(world, event.sample, viewport, max_texture_side);
                publish_game_touch(world, event, consumed);
            }
            QueuedInput::FocusLost(cancels) => {
                world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.focus_lost(world));
                for event in cancels { publish_game_touch(world, event, false); }
            }
        }
    }
    let view = input_view(world, viewport, max_texture_side);
    world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| sync_input_view(world, &mut canvas, view));
}

fn input_view(world: &me_ecs::World, viewport: CanvasViewport, max_texture_side: u32) -> CanvasView {
    CanvasView::from_extracted(WEB_VIEW, viewport, world.resource::<me_render::ExtractedScene>(), max_texture_side)
}

fn sync_input_view(world: &mut me_ecs::World, canvas: &mut CanvasRuntime, view: CanvasView) {
    if canvas.frame().view() == Some(view) { return; }
    canvas.prepare_script_view(world, view, None);
    canvas.layout_frame(world, view);
}

fn route_sample(world: &mut me_ecs::World, sample: CanvasPointerSample, viewport: CanvasViewport, max_texture_side: u32) -> bool {
    let view = input_view(world, viewport, max_texture_side);
    world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
        sync_input_view(world, &mut canvas, view);
        canvas.route_pointer(world, sample).consumed
    })
}

fn pointer_position(canvas: &HtmlCanvasElement, event: &PointerEvent) -> Option<[f32; 2]> {
    let rect = canvas.get_bounding_client_rect();
    let client = |key: &str| Reflect::get(event.as_ref(), &key.into()).ok()?.as_f64();
    css_pointer_position([client("clientX")?, client("clientY")?], [rect.x(), rect.y(), rect.width(), rect.height()], [canvas.width(), canvas.height()])
}

fn release_captures(canvas: &HtmlCanvasElement, contacts: Vec<i32>) {
    for raw_id in contacts {
        if canvas.has_pointer_capture(raw_id) { let _ = canvas.release_pointer_capture(raw_id); }
    }
}

fn install_pointer_queue(input: &Rc<RefCell<PointerQueue>>, window: &Window, canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
    canvas.style().set_property("touch-action", "none")?;
    for (name, phase) in [("pointermove", CanvasTouchPhase::Move), ("pointerdown", CanvasTouchPhase::Down),
        ("pointerup", CanvasTouchPhase::Up), ("pointercancel", CanvasTouchPhase::Cancel), ("lostpointercapture", CanvasTouchPhase::Cancel)] {
        let receiver = canvas.clone();
        let input = Rc::downgrade(input);
        let lost_capture = name == "lostpointercapture";
        let callback = Closure::<dyn FnMut(PointerEvent)>::new(move |event: PointerEvent| {
            if matches!(phase, CanvasTouchPhase::Down | CanvasTouchPhase::Up) && event.button() != 0 { return; }
            let Some(input) = input.upgrade() else { return; };
            let position = if lost_capture { None } else { pointer_position(&receiver, &event) };
            let raw_id = event.pointer_id();
            let source = event.pointer_type();
            let sample = DomPointerSample { source: &source, raw_id, phase, position, time: event.time_stamp() as u64, lost_capture };
            let capture = input.borrow_mut().push(sample);
            if capture { let _ = receiver.set_pointer_capture(raw_id); }
        });
        canvas.add_event_listener_with_callback(name, function(callback.as_ref()))?;
        callback.into_js_value();
    }
    for (name, focused) in [("blur", false), ("focus", true)] {
        let input = Rc::downgrade(input);
        let canvas = canvas.clone();
        let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(input) = input.upgrade() else { return; };
            let captures = input.borrow_mut().update_host(Some(focused), None, event.time_stamp() as u64);
            release_captures(&canvas, captures);
        });
        window.add_event_listener_with_callback(name, function(callback.as_ref()))?;
        callback.into_js_value();
    }
    if let Some(document) = window.document() {
        input.borrow_mut().update_host(None, Some(!document.hidden()), 0);
        let input = Rc::downgrade(input);
        let canvas = canvas.clone();
        let owner = document.clone();
        let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(input) = input.upgrade() else { return; };
            let captures = input.borrow_mut().update_host(None, Some(!owner.hidden()), event.time_stamp() as u64);
            release_captures(&canvas, captures);
        });
        document.add_event_listener_with_callback("visibilitychange", function(callback.as_ref()))?;
        callback.into_js_value();
    }
    Ok(())
}
