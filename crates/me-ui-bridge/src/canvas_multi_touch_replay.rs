//! Headless replay of the Canvas multi-touch contract using the host input queue.

use crate::{ButtonState, CanvasCancelReason, CanvasDragEvent, CanvasDragPhase, CanvasGameTouches, CanvasNavInput, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime,
    CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasView, CanvasViewport, MOUSE_POINTER_ID, PointerAction, SelectableVisualState,
    begin_game_touches, publish_game_touch};
use me_ecs::{Entity, ParentEntity, Resource, SiblingIndex, World};
use me_platform::{InputState, KeyCode, Modifiers, MouseButton::Left};
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, SceneName, ScrollRect, UiButton, UiCanvas, UiDragSource, UiImage, UiInputField, UiSlider};
use me_ui::{UiRect, rect_layout::contains_pixel};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
mod ue;

const WINDOW: u64 = 1;
const VIEW: u64 = 1;
const TOLERANCE: f64 = 1e-4;

#[derive(Deserialize)]
struct Fixture {
    version: u32,
    viewport: [f32; 7],
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    #[serde(default)]
    layout: Layout,
    input: Vec<Vec<Value>>,
    expect: Vec<Vec<Value>>,
    checks: Vec<Vec<Value>>,
    #[serde(default)]
    captures: Vec<usize>,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Layout { #[default] Route, Ue, UeNestedSlider }

#[derive(Serialize)]
pub struct CanvasMultiTouchReplayReport {
    pub fixture_blake3: String,
    pub passed: usize,
    pub failed: usize,
    pub cases: Vec<CanvasMultiTouchReplayCase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offscreen: Option<Value>,
}

#[derive(Serialize)]
pub struct CanvasMultiTouchReplayCase {
    pub id: String,
    pub errors: Vec<String>,
    pub route: Vec<Vec<Value>>,
    pub boundaries: Vec<Value>,
}

pub fn verify_canvas_multi_touch_replay(fixture: &str) -> Result<CanvasMultiTouchReplayReport, String> {
    run(fixture, |_, _, _| Ok(None))
}

fn run(fixture: &str, mut capture: impl FnMut(&Replay, &str, usize) -> Result<Option<Value>, String>) -> Result<CanvasMultiTouchReplayReport, String> {
    let fixture_blake3 = blake3::hash(fixture.as_bytes()).to_hex().to_string();
    let fixture: Fixture = serde_json::from_str(fixture).map_err(|error| error.to_string())?;
    if fixture.version != 1 || fixture.cases.is_empty() { return Err("Expected a nonempty Canvas multi-touch v1 fixture".into()); }
    let mut report = CanvasMultiTouchReplayReport { fixture_blake3, passed: 0, failed: 0, cases: Vec::new(), offscreen: None };
    for case in fixture.cases {
        if !case.captures.is_empty() && (case.id.is_empty() || !case.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            || case.captures.windows(2).any(|steps| steps[0] >= steps[1]) || case.captures.last() > Some(&case.input.len())
            || report.cases.iter().any(|prior| prior.id.eq_ignore_ascii_case(&case.id))) {
            return Err(format!("{}: expected a unique capture-safe case ID and increasing capture steps in 0..={}", case.id, case.input.len()));
        }
        let mut replay = Replay::new(fixture.viewport, case.layout)?;
        let mut errors = Vec::new();
        if case.captures.first() == Some(&0) { replay.record(0, "initial", Value::Null); }
        let mut capture_boundary = |replay: &mut Replay, step: usize, errors: &mut Vec<String>| {
            if case.captures.binary_search(&step).is_err() { return; }
            match capture(replay, &case.id, step) {
                Ok(Some(frame)) => replay.boundaries.last_mut().unwrap()["capture"] = frame,
                Ok(None) => {},
                Err(error) => errors.push(format!("step {step} capture: {error}")),
            }
        };
        capture_boundary(&mut replay, 0, &mut errors);
        for (step, input) in case.input.iter().enumerate() {
            let step = step + 1;
            if let Err(error) = replay.apply(step, input) { errors.push(format!("step {step}: {error}")); break; }
            for check in case.checks.iter().filter(|check| check.first().and_then(Value::as_u64) == Some(step as u64)) {
                if let Err(error) = replay.check(check) { errors.push(format!("step {step}: {error}")); }
            }
            capture_boundary(&mut replay, step, &mut errors);
        }
        for check in &case.checks {
            if !check.first().and_then(Value::as_u64).is_some_and(|step| (1..=case.input.len() as u64).contains(&step)) {
                errors.push(format!("check references an invalid step: {check:?}"));
            }
        }
        if replay.rows != case.expect {
            let index = replay.rows.iter().zip(&case.expect).position(|(actual, expected)| actual != expected).unwrap_or(replay.rows.len().min(case.expect.len()));
            errors.push(format!("route row {}: expected {:?}, got {:?} (expected {} rows, got {})", index + 1,
                case.expect.get(index), replay.rows.get(index), case.expect.len(), replay.rows.len()));
        }
        replay.verify_finished(&case, &mut errors);
        if errors.is_empty() { report.passed += 1; } else { report.failed += 1; }
        report.cases.push(CanvasMultiTouchReplayCase { id: case.id, errors, route: replay.rows, boundaries: replay.boundaries });
    }
    Ok(report)
}

pub fn write_canvas_multi_touch_report(fixture: &Path, report_dir: &Path) -> Result<(), String> {
    let input = std::fs::read_to_string(fixture).map_err(|error| format!("{}: {error}", fixture.display()))?;
    #[cfg(not(target_arch = "wasm32"))]
    let report = offscreen::run(&input, report_dir)?;
    #[cfg(target_arch = "wasm32")]
    let report = verify_canvas_multi_touch_replay(&input)?;
    std::fs::create_dir_all(report_dir).map_err(|error| format!("{}: {error}", report_dir.display()))?;
    let path = report_dir.join("canvas-multi-touch.json");
    let output = std::fs::File::create(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::to_writer_pretty(output, &report).map_err(|error| error.to_string())?;
    println!("Canvas multi-touch: {} passed, {} failed ({})", report.passed, report.failed, path.display());
    if report.failed > 0 { return Err(format!("Canvas multi-touch failed {} cases", report.failed)); }
    Ok(())
}

#[derive(Default, Resource)]
struct DragEvents(Vec<CanvasDragEvent>);

fn record_drag(world: &mut World, event: &CanvasDragEvent) -> bool {
    world.resource_mut::<DragEvents>().0.push(event.clone());
    true
}

struct Replay {
    world: World,
    runtime: CanvasRuntime,
    touch: CanvasTouchInput<u8>,
    mouse: InputState,
    mouse_press: bool,
    mouse_edges_since_touch_down: usize,
    focused: bool,
    viewport: CanvasViewport,
    layout: Layout,
    nodes: BTreeMap<&'static str, Entity>,
    sliders: BTreeMap<&'static str, ue::SliderGraphics>,
    ids: BTreeMap<u64, String>,
    rows: Vec<Vec<Value>>,
    boundaries: Vec<Value>,
    last_event: Option<CanvasPointerEvent>,
}

impl Replay {
    fn new(viewport: [f32; 7], layout: Layout) -> Result<Self, String> {
        let viewport = parse_viewport(viewport)?;
        let mut world = World::new();
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize,
            reference_resolution: viewport.target_size.map(|size| size as f32), ..Default::default() })).id();
        let mut nodes = BTreeMap::new();
        let sliders = if layout != Layout::Route {
            ue::spawn(&mut world, root, layout, &mut nodes)
        } else {
            Self::spawn_route_controls(&mut world, root, &mut nodes);
            BTreeMap::new()
        };
        world.insert_resource(DragEvents::default());
        let mut runtime = CanvasRuntime::default();
        runtime.set_canvas_drag_dispatch(Some(record_drag));
        runtime.begin_play(&mut world);
        let mut replay = Self { world, runtime, touch: CanvasTouchInput::default(), mouse: InputState::default(), mouse_press: false,
            mouse_edges_since_touch_down: 0, focused: true,
            viewport, layout, nodes, sliders, ids: BTreeMap::new(), rows: Vec::new(), boundaries: Vec::new(), last_event: None };
        replay.layout();
        Ok(replay)
    }

    fn spawn_route_controls(world: &mut World, root: Entity, nodes: &mut BTreeMap<&'static str, Entity>) {
        for (index, (name, rect)) in [("A", [80.0, 80.0, 80.0, 80.0]), ("B", [480.0, 80.0, 80.0, 80.0]),
            ("I", [80.0, 240.0, 120.0, 80.0]), ("J", [480.0, 240.0, 120.0, 80.0]), ("L", [280.0, 240.0, 160.0, 80.0])].into_iter().enumerate()
        {
            let entity = world.spawn((ParentEntity(root), SiblingIndex(index as u32), rect_transform(rect), SceneName(name.into()), UiImage::default())).id();
            match name {
                "A" => { world.entity_mut(entity).insert((UiButton::default(), UiDragSource { drag_threshold_px: Some(6.0), ..Default::default() })); }
                "B" => { world.entity_mut(entity).insert(UiButton::default()); }
                "I" | "J" => { world.entity_mut(entity).insert(UiInputField::default()); }
                "L" => { world.entity_mut(entity).insert(UiSlider { value: 0.5, ..Default::default() }); }
                _ => unreachable!(),
            }
            nodes.insert(name, entity);
        }
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, CanvasView::new(VIEW, self.viewport, None)); }

    fn name(&self, entity: Entity) -> Option<&'static str> {
        self.nodes.iter().find_map(|(&name, &node)| (node == entity).then_some(name))
    }

    fn pointer(&self, id: u64) -> Option<&str> {
        if id == MOUSE_POINTER_ID { Some("m") } else { self.ids.get(&id).map(String::as_str) }
    }

    fn apply(&mut self, step: usize, input: &[Value]) -> Result<(), String> {
        let kind = string(input, 0)?;
        let time = step as u64;
        let mut metadata = Value::Null;
        self.last_event = None;
        self.mouse.begin_frame();
        begin_game_touches(&mut self.world);
        match kind {
            "down" | "move" | "up" | "cancel" => {
                let raw = value(input, 1)?;
                let raw = raw.as_i64().map(i128::from).or_else(|| raw.as_u64().map(i128::from)).ok_or("Invalid raw touch ID")?;
                let generation = input.get(2).and_then(Value::as_u64).ok_or("Missing touch generation")?;
                let phase = match kind { "down" => CanvasTouchPhase::Down, "move" => CanvasTouchPhase::Move,
                    "up" => CanvasTouchPhase::Up, _ => CanvasTouchPhase::Cancel };
                let position = if kind == "cancel" && input.len() == 3 { None } else { Some(self.physical(input, 3)?) };
                let view = position.filter(|&position| contains_pixel(self.viewport.window_slot, position)).map(|_| VIEW);
                let key = CanvasTouchKey { window: WINDOW, device: 0, raw_id: raw };
                metadata = json!({"rawId": raw, "generation": generation, "position": position, "accepted": false});
                if self.focused && let Some(event) = self.touch.ingest_tagged(key, generation, phase, position, time, view) {
                    if event.sample.pointer_id == MOUSE_POINTER_ID { return Err("Touch used the reserved mouse ID".into()); }
                    if phase == CanvasTouchPhase::Down {
                        self.mouse_edges_since_touch_down = 0;
                        self.ids.insert(event.sample.pointer_id, format!("{raw}.{generation}"));
                    }
                    metadata = json!({"window": event.window, "device": event.device_id, "rawId": raw, "id": event.sample.pointer_id,
                        "generation": event.generation, "sequence": event.sequence, "position": position, "view": event.view_id, "accepted": true});
                    if event.view_id == Some(VIEW) { self.route(event.sample); }
                    let consumed = self.last_event.as_ref().is_some_and(|event| event.consumed);
                    publish_game_touch(&mut self.world, event, consumed);
                }
            }
            "mouseDown" | "mouseMove" | "mouseUp" => {
                let position = Some(self.physical(input, 1)?);
                let action = match kind { "mouseDown" => PointerAction::Press(Left), "mouseUp" => PointerAction::Release(Left), _ => PointerAction::Move };
                if self.focused && (kind != "mouseUp" || self.mouse_press) {
                    if kind != "mouseMove" {
                        self.mouse_press = kind == "mouseDown";
                        self.mouse.set_mouse_button(Left, self.mouse_press);
                    }
                    self.route(CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time });
                }
            }
            "blur" => {
                self.focused = false;
                let cancelled = self.touch.cancel_window(WINDOW, time);
                metadata = json!({"cancelled": cancelled.iter().map(|event| event.sample.pointer_id).collect::<Vec<_>>()});
                for event in cancelled { publish_game_touch(&mut self.world, event, false); }
                self.mouse_press = false;
                self.mouse.clear_all_holds();
                self.runtime.focus_lost_with_drag(&mut self.world);
            }
            "focus" => self.focused = true,
            "view" => {
                let values = input.get(1..).ok_or("Missing viewport")?;
                let values: [f32; 7] = serde_json::from_value(Value::Array(values.to_vec())).map_err(|error| error.to_string())?;
                self.viewport = parse_viewport(values)?;
                self.layout();
            }
            "disable" | "enable" => self.set_enabled(self.node(input, 1)?, kind == "enable"),
            "tab" | "shiftTab" | "enterDown" | "enterHeld" | "enterUp" | "tick" if self.layout != Layout::Route => {
                let mut nav = CanvasNavInput { unscaled_dt_sec: 1.0 / 60.0, ..Default::default() };
                match kind {
                    "tab" | "shiftTab" => {
                        nav.keys_just_pressed.push(KeyCode::Tab);
                        nav.modifiers = Modifiers { shift: kind == "shiftTab", ..Default::default() };
                    }
                    "enterDown" => { nav.keys_down.push(KeyCode::Enter); nav.keys_just_pressed.push(KeyCode::Enter); }
                    "enterHeld" => nav.keys_down.push(KeyCode::Enter),
                    "enterUp" => nav.keys_just_released.push(KeyCode::Enter),
                    _ => {},
                }
                if self.focused {
                    let output = self.runtime.route_nav_input(&mut self.world, &nav);
                    for click in output.clicks { self.rows.push(vec![json!(step), json!("click"), json!("key"), Value::Null, json!(self.name(click.button))]); }
                }
            }
            _ => return Err(format!("Unknown replay input {kind}")),
        }
        if self.layout != Layout::Route && self.runtime.flush_standard_values(&mut self.world) { self.layout(); }
        self.mouse_edges_since_touch_down += self.mouse.edges().len();
        self.record(step, kind, metadata);
        Ok(())
    }

    fn route(&mut self, sample: CanvasPointerSample) {
        self.last_event = Some(self.runtime.route_pointer_in_view(&mut self.world, CanvasView::new(VIEW, self.viewport, None), sample));
    }

    fn physical(&self, input: &[Value], index: usize) -> Result<[f32; 2], String> {
        let scale = f64::from(self.viewport.dpi_scale);
        let position = [(number(input, index)? * scale) as f32, (number(input, index + 1)? * scale) as f32];
        if position.into_iter().all(f32::is_finite) { Ok(position) } else { Err("Non-finite physical input position".into()) }
    }

    fn node(&self, row: &[Value], index: usize) -> Result<Entity, String> {
        let name = string(row, index)?;
        self.nodes.get(name).copied().ok_or_else(|| format!("Unknown node {name}"))
    }

    fn set_enabled(&mut self, entity: Entity, enabled: bool) {
        if let Some(mut button) = self.world.get_mut::<UiButton>(entity) { button.interactable = enabled; }
        if let Some(mut drag) = self.world.get_mut::<UiDragSource>(entity) { drag.enabled = enabled; drag.interactable = enabled; }
        if let Some(mut slider) = self.world.get_mut::<UiSlider>(entity) { slider.interactable = enabled; }
        if let Some(mut input) = self.world.get_mut::<UiInputField>(entity) { input.interactable = enabled; }
        self.layout();
    }

    fn record(&mut self, step: usize, kind: &str, metadata: Value) {
        let drag_events = std::mem::take(&mut self.world.resource_mut::<DragEvents>().0);
        let cancels = self.runtime.take_pointer_cancels();
        let mut diagnostics: Vec<_> = cancels.iter().map(|event| self.event_details(event)).collect();
        for event in &cancels {
            if matches!(event.cancel_reason, Some(CanvasCancelReason::DragCapture | CanvasCancelReason::ScrollCapture)) { continue; }
            if event.receiver.is_some() || event.capture.is_some() { self.push_cancel(step, kind, event); }
        }
        if let Some(event) = self.last_event.take() {
            diagnostics.push(self.event_details(&event));
            let hit = event.hit.and_then(|hit| self.name(hit.entity));
            let receiver = event.receiver.and_then(|receiver| self.name(receiver.entity));
            let pointer = event.sample.pointer_id;
            match event.sample.action {
                PointerAction::Cancel if !cancels.iter().any(|cancel| cancel.sample.pointer_id == pointer) && (receiver.is_some() || event.capture.is_some()) => {
                    self.push_cancel(step, kind, &event);
                }
                PointerAction::Press(Left) if receiver.is_none() && hit.is_some() && event.consumed => self.push(step, "deny", pointer, hit, None, Some("Busy")),
                PointerAction::Press(Left) if receiver.is_some() || hit.is_some() => self.push(step, "down", pointer, hit, receiver, None),
                PointerAction::Move if event.receiver.is_some() && (pointer != MOUSE_POINTER_ID || self.mouse_press) => {
                    self.push(step, "move", pointer, hit, receiver, None);
                }
                PointerAction::Release(Left) if event.receiver.is_some() => self.push(step, "up", pointer, hit, receiver, None),
                _ => {}
            }
            if let Some(click) = &event.click { self.push(step, "click", pointer, hit, self.name(click.button), None); }
            self.last_event = Some(event);
        }
        for event in drag_events {
            let hit = self.last_event.as_ref().filter(|routed| routed.sample.pointer_id == event.pointer_id)
                .and_then(|routed| routed.hit).and_then(|hit| self.name(hit.entity));
            let outcome = event.outcome.map(|outcome| format!("{outcome:?}"));
            let (phase, hit, detail) = match event.phase {
                CanvasDragPhase::BeginDrag => ("begin", hit, None),
                CanvasDragPhase::Drag => ("drag", hit, None),
                CanvasDragPhase::EndDrag => ("end", hit, outcome.as_deref()),
                CanvasDragPhase::DragCancel => ("dragCancel", None, None),
                phase => { self.push(step, &format!("{phase:?}"), event.pointer_id, hit, self.name(event.source.entity), outcome.as_deref()); continue; }
            };
            self.push(step, phase, event.pointer_id, hit, self.name(event.source.entity), detail);
        }
        let mut boundary = json!({"step": step, "input": kind, "contact": metadata, "events": diagnostics,
            "focused": self.runtime.focused_entity().and_then(|entity| self.name(entity)), "ime": self.runtime.ime_cursor_area(&self.world).is_some(),
            "pressed": self.nodes.iter().filter_map(|(name, entity)| (self.runtime.selectable_visual_state(&self.world, *entity) == SelectableVisualState::Pressed).then_some(name)).collect::<Vec<_>>(),
            "slider": self.world.get::<UiSlider>(self.nodes["L"]).map(|slider| slider.value),
            "writer": self.runtime.slider_writer(self.nodes["L"]), "activeContacts": self.touch.active_count(),
            "gameEdges": self.world.get_resource::<CanvasGameTouches>().map(|state| state.edges().iter().map(|event| (event.sample.pointer_id, format!("{:?}", event.phase))).collect::<Vec<_>>())});
        if self.layout != Layout::Route { boundary["controls"] = ue::observe(self); }
        self.boundaries.push(boundary);
    }

    fn event_details(&self, event: &CanvasPointerEvent) -> Value {
        json!({"id": event.sample.pointer_id, "pointer": self.pointer(event.sample.pointer_id), "view": event.view_id, "action": format!("{:?}", event.sample.action),
            "hit": event.hit.and_then(|hit| self.name(hit.entity)), "receiver": event.receiver.and_then(|receiver| self.name(receiver.entity)),
            "capture": event.capture.and_then(|capture| self.name(capture.entity)), "consumed": event.consumed, "position": event.sample.position,
            "target": event.point.map(|point| point.target), "local": event.point.map(|point| point.local),
            "previousLocal": event.previous_point.map(|point| point.local), "cancel": event.cancel_reason.map(|reason| format!("{reason:?}"))})
    }

    fn push_cancel(&mut self, step: usize, kind: &str, event: &CanvasPointerEvent) {
        let receiver = event.receiver.or(event.capture).and_then(|receiver| self.name(receiver.entity));
        let reason = match (kind, event.cancel_reason) {
            ("blur", Some(CanvasCancelReason::Host) | None) => "Host/FocusLost".into(),
            ("cancel", Some(CanvasCancelReason::Host) | None) => "Host/TouchCancelled".into(),
            (_, Some(reason)) => format!("{reason:?}"),
            _ => "Unknown".into(),
        };
        self.push(step, "cancel", event.sample.pointer_id, None, receiver, Some(&reason));
    }

    fn push(&mut self, step: usize, phase: &str, id: u64, hit: Option<&'static str>, receiver: Option<&'static str>, detail: Option<&str>) {
        let mut row = vec![json!(step), json!(phase), json!(self.pointer(id)), json!(hit), json!(receiver)];
        row.extend(detail.map(|detail| json!(detail)));
        self.rows.push(row);
    }

    fn id(&self, row: &[Value], index: usize) -> Result<u64, String> {
        let key = string(row, index)?;
        if key == "m" { return Ok(MOUSE_POINTER_ID); }
        self.ids.iter().find_map(|(&id, name)| (name == key).then_some(id)).ok_or_else(|| format!("Unknown contact {key}"))
    }

    fn check(&self, row: &[Value]) -> Result<(), String> {
        let kind = string(row, 1)?;
        let (actual, expected_at) = match kind {
            "points" => {
                let id = self.id(row, 2)?;
                let event = self.last_event.as_ref().filter(|event| event.sample.pointer_id == id).ok_or("Missing pointer event")?;
                let point = event.point.ok_or("Missing receiver point")?;
                let previous = event.previous_point.ok_or("Missing previous receiver point")?;
                for (index, point) in [point.target, point.local, previous.local].into_iter().enumerate() {
                    let expected: [f32; 2] = serde_json::from_value(value(row, 3 + index)?.clone()).map_err(|error| error.to_string())?;
                    if point.into_iter().zip(expected).any(|(actual, expected)| !close(f64::from(actual), f64::from(expected))) {
                        return Err(format!("points[{index}]: expected {expected:?}, got {point:?}"));
                    }
                }
                return Ok(());
            }
            "pressed" => (json!(self.runtime.selectable_visual_state(&self.world, self.node(row, 2)?) == SelectableVisualState::Pressed), 3),
            "visual" => (json!(format!("{:?}", self.runtime.selectable_visual_state(&self.world, self.node(row, 2)?))), 3),
            "captured" => (json!(self.runtime.pointer_capture(self.id(row, 2)?).and_then(|capture| self.name(capture.entity))), 3),
            "suppressed" => (json!(self.runtime.pointer_suppressed(self.id(row, 2)?)), 3),
            "focused" => (json!(self.runtime.focused_entity().and_then(|entity| self.name(entity))), 2),
            "ime" => (json!(self.runtime.ime_cursor_area(&self.world).is_some()), 2),
            "submit" => (json!(self.runtime.nav.submit.and_then(|submit| self.name(submit.entity))), 2),
            "mouseEdges" => (json!(self.mouse_edges_since_touch_down), 2),
            "gameTouchEdges" => (json!(self.world.get_resource::<CanvasGameTouches>().map_or_else(Vec::new, |state| state.edges().iter()
                .map(|event| (self.pointer(event.sample.pointer_id), format!("{:?}", event.phase))).collect())), 2),
            "mouseHover" => (json!(self.nodes.iter().find_map(|(&name, &entity)| (self.world.get::<UiButton>(entity).is_some()
                && self.runtime.button_state(entity, true) == ButtonState::Hovered).then_some(name))), 2),
            "distinctIds" => {
                let ids = (2..row.len()).map(|index| self.id(row, index)).collect::<Result<Vec<_>, _>>()?;
                if ids.len() < 2 || ids.iter().any(|id| *id == MOUSE_POINTER_ID || *id > (1_u64 << 53) - 1)
                    || ids.windows(2).any(|pair| pair[0] >= pair[1]) { return Err(format!("Invalid contact IDs: {ids:?}")); }
                return Ok(());
            }
            "writer" => (json!(self.runtime.slider_writer(self.node(row, 2)?).and_then(|id| self.pointer(id))), 3),
            "scrollDrag" => (json!(self.runtime.active_scroll_drag(self.id(row, 2)?).and_then(|receiver| self.name(receiver.entity))), 3),
            "sliderChanges" => (json!(self.runtime.standard.slider_and_toggle_counts().0), 2),
            "readout" => (json!(self.sliders.get(string(row, 2)?).and_then(|parts| parts.readout(&self.world))), 3),
            "slider" | "scrollY" => {
                let entity = self.node(row, 2)?;
                let actual = if kind == "slider" { self.world.get::<UiSlider>(entity).ok_or("Expected a Slider")?.value }
                    else { self.runtime.scroll_status(&self.world, entity).ok_or("Expected a ScrollRect")?.offset[1] };
                let expected = number(row, 3)?;
                return if close(f64::from(actual), expected) { Ok(()) } else { Err(format!("{kind}: expected {expected}, got {actual}")) };
            }
            _ => return Err(format!("Unknown replay check {kind}")),
        };
        let expected = value(row, expected_at)?;
        if actual == *expected { Ok(()) } else { Err(format!("{kind}: expected {expected}, got {actual}")) }
    }

    fn verify_finished(&self, case: &Case, errors: &mut Vec<String>) {
        if self.touch.active_count() != 0 { errors.push(format!("{} raw contacts remain", self.touch.active_count())); }
        if self.world.get_resource::<CanvasGameTouches>().is_some_and(|state| state.held().next().is_some()) { errors.push("Game touch state remains held".into()); }
        for &id in self.ids.keys() {
            if self.runtime.pointer_capture(id).is_some() || self.runtime.pointer_suppressed(id) || self.runtime.active_scroll_drag(id).is_some() {
                errors.push(format!("{} retains capture, suppression or scroll ownership", self.pointer(id).unwrap()));
            }
        }
        if self.runtime.pointer_capture(MOUSE_POINTER_ID).is_some() || self.runtime.nav.submit.is_some() {
            errors.push("Mouse capture or confirmation latch remains".into());
        }
        for (&name, &entity) in &self.nodes {
            if self.runtime.slider_writer(entity).is_some() { errors.push(format!("{name} retains Slider ownership")); }
            if self.world.get::<UiButton>(entity).is_some() {
                let expected = case.expect.iter().filter(|row| row.get(1).and_then(Value::as_str) == Some("click") && row.get(4).and_then(Value::as_str) == Some(name)).count();
                let actual = self.runtime.click_count(entity);
                if actual as usize != expected { errors.push(format!("{name} click count: expected {expected}, got {actual}")); }
            }
            if self.runtime.selectable_visual_state(&self.world, entity) == SelectableVisualState::Pressed {
                errors.push(format!("{name} remains pressed"));
            }
        }
    }
}

fn rect_transform([x, y, w, h]: [f32; 4]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [w, h], anchored_position: [x, -y], ..Default::default() }
}

fn parse_viewport([dpi, x, y, width, height, tw, th]: [f32; 7]) -> Result<CanvasViewport, String> {
    if dpi <= 0.0 || [tw, th].into_iter().any(|size| !size.is_finite() || size <= 0.0 || size.fract() != 0.0 || f64::from(size) > f64::from(u32::MAX)) {
        return Err("Invalid viewport DPI or target dimensions".into());
    }
    let viewport = CanvasViewport { window_slot: UiRect { x, y, width, height }, target_size: [tw as u32, th as u32], dpi_scale: dpi };
    if viewport.is_valid() { Ok(viewport) } else { Err("Invalid viewport".into()) }
}

fn value(row: &[Value], index: usize) -> Result<&Value, String> { row.get(index).ok_or_else(|| format!("Missing operand {index}: {row:?}")) }
fn string(row: &[Value], index: usize) -> Result<&str, String> { value(row, index)?.as_str().ok_or_else(|| format!("Expected string at operand {index}: {row:?}")) }
fn number(row: &[Value], index: usize) -> Result<f64, String> { value(row, index)?.as_f64().ok_or_else(|| format!("Expected number at operand {index}: {row:?}")) }
fn close(actual: f64, expected: f64) -> bool { (actual - expected).abs() <= TOLERANCE }
