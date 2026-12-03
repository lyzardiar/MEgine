//! Shared Alpha-hit fixture replay and raw evidence for Editor Game and native Player.

mod fixture;

pub use fixture::{Fixture, Scenario, Truth, fingerprint};
use fixture::{Sandbox, Signal};
use crate::{CanvasControlDiagnostic, CanvasRuntime, MOUSE_POINTER_ID, canvas_replay::CanvasEvent, canvas_text_overflow_report::TextOverflowEventTrace};
use me_ecs::{Entity, World, bevy_ecs::prelude::Resource};
use me_render::sprite_assets::{SpriteReference, SpriteSampling, sprite_filter};
use me_scene::UiImage;
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::OsString, fs, path::{Path, PathBuf}};

pub type ReplayResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
pub const EDITOR_PROJECT: &str = "assets/canvas-image-alpha-hit";
const TOLERANCE: f32 = 1e-6;

pub fn path_after(args: &[OsString], index: usize) -> Option<PathBuf> {
    args.get(index + 1).filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with('-')).map(PathBuf::from)
}

pub fn parse_args<'a>(args: &'a [OsString], flag: &str) -> ReplayResult<(Option<PathBuf>, Option<&'a str>)> {
    let mut nographics = false;
    let mut report = false;
    let mut project = None;
    let mut case = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].to_str() {
            Some("--nographics") if !nographics => nographics = true,
            Some("--project") if project.is_none() => {
                project = Some(path_after(args, index).ok_or("missing --project path")?);
                index += 1;
            }
            Some("--canvas-image-alpha-hit-case") if case.is_none() => {
                case = Some(args.get(index + 1).and_then(|arg| arg.to_str()).ok_or("missing Alpha case ID")?);
                index += 1;
            }
            Some(value) if value == flag && !report => {
                path_after(args, index).ok_or("missing Alpha report directory")?;
                report = true;
                index += 1;
            }
            _ => return Err(format!("invalid or duplicate Alpha replay argument {:?}", args[index]).into()),
        }
        index += 1;
    }
    if !nographics { return Err(format!("{flag} requires --nographics").into()); }
    Ok((project, case))
}

pub trait Host: Sized {
    const NAME: &'static str;
    fn world(&mut self) -> &mut World;
    fn refresh(&mut self, files_changed: bool) -> ReplayResult;
    fn dispatch(&mut self, event: CanvasEvent) -> ReplayResult;
    fn scene_evidence(&self) -> &Value;
    fn authoring(&mut self, _operation: &str, _scenario: &Scenario, _truth: &Truth, _output: &Path) -> ReplayResult<Option<Value>> { Ok(None) }
    fn capture_step(&mut self, _scenario: &Scenario, _step: usize, _output: &Path) -> ReplayResult<Option<Value>> { Ok(None) }
    fn set_atlas_draw_filter(&mut self, reference: &SpriteReference, filter: me_asset::SpriteFilterMode) -> ReplayResult<me_gpu::QuadFilter>;
}

fn verify_atlas_draw_filter(host: &mut impl Host, scenario: &Scenario, value: &str) -> ReplayResult<Value> {
    let filter = match value {
        "Point" => me_asset::SpriteFilterMode::Nearest,
        "Bilinear" => me_asset::SpriteFilterMode::Linear,
        _ => return Err(format!("invalid atlas draw filter {value}").into()),
    };
    let entity = scenario.entity(host.world(), "Top")?;
    let image = host.world().get::<UiImage>(entity).ok_or("atlas filter target has no UiImage")?;
    let reference = SpriteReference { guid: image.sprite_guid, path: image.sprite_path.clone(), slice_id: image.sprite_slice_id };
    let actual = host.set_atlas_draw_filter(&reference, filter)?;
    host.refresh(false)?;
    let runtime = host.world().resource::<CanvasRuntime>();
    let sample = runtime.frame().image_alpha_source(entity).ok_or("missing overridden Atlas Alpha sample")?
        .map_err(|error| format!("invalid overridden Atlas Alpha sample: {error:?}"))?;
    if !matches!(sample.sampling, SpriteSampling::Atlas(_)) || actual != sprite_filter(filter) || sample.backing.filter != actual
        || sprite_filter(sample.source.filter_mode) == actual {
        return Err("draw filter override did not change both native draw and Alpha backing while retaining the source filter".into());
    }
    Ok(json!({"atlas_draw_filter": format!("{actual:?}"), "source_filter": format!("{:?}", sample.source.filter_mode), "resource_version": sample.version}))
}

#[derive(Default, Resource)]
pub struct AlphaDiagnostics(Vec<(Entity, String)>);

impl AlphaDiagnostics {
    pub fn record(world: &mut World, diagnostics: &[CanvasControlDiagnostic]) {
        if let Some(mut trace) = world.get_resource_mut::<Self>() {
            trace.0.extend(diagnostics.iter().map(|item| (item.entity, format!("{:?}", item.issue)))
                .filter(|(_, issue)| issue.starts_with("ImageAlphaUnavailable(") || issue == "InvalidImageAlphaThreshold"));
        }
    }
}

pub fn start_trace(world: &mut World) {
    world.init_resource::<AlphaDiagnostics>();
    world.init_resource::<TextOverflowEventTrace>();
}

#[derive(Default)]
pub struct Report {
    pub fixture: Value,
    pub cases: Vec<Value>,
    pub errors: Vec<String>,
}

pub fn replay<H: Host>(fixture_root: &Path, project: &Path, output: &Path, report: &mut Report, selected_case: Option<&str>,
    mut open: impl FnMut(&Path, &Scenario) -> ReplayResult<H>) -> ReplayResult
{
    let (fixture, metadata) = Fixture::load(fixture_root)?;
    report.fixture = metadata;
    if let Some(id) = selected_case && !fixture.cases.iter().any(|case| case.id == id) { return Err(format!("unknown Alpha fixture case {id}").into()); }
    for case in fixture.cases.into_iter().filter(|case| selected_case.is_none_or(|id| case.id == id)) {
        let (events, truth, hashes) = case.load(fixture_root)?;
        let mut scenarios = Vec::new();
        for scenario in case.scenarios {
            let mut steps = Vec::new();
            let mut setup = Vec::new();
            let mut scene = Value::Null;
            let label = format!("{}/{}", case.id, scenario.id);
            let result = (|| -> ReplayResult {
                let mut sandbox = Sandbox::new(project, output)?;
                let mut host = open(sandbox.root(), &scenario)?;
                scene = host.scene_evidence().clone();
                for edit in &scenario.setup {
                    setup.push(json!({"operation": format!("{:?}", edit.op), "result": edit.apply(&mut sandbox, &mut host, &scenario)?}));
                }
                let mut history = History::default();
                let sequence = events.get(&scenario.id).ok_or("missing events after manifest validation")?;
                let checks = truth.get(&scenario.id).ok_or("missing truth after manifest validation")?;
                for (event, check) in sequence.iter().zip(checks) {
                    let outcome = (|| -> ReplayResult {
                        let operation = format!("{:?}", event.operation.op);
                        let mut edit = Value::Null;
                        if let Some(scope) = &event.host {
                            if scope != H::NAME {
                                steps.push(json!({"step": event.step, "operation": operation, "scope": scope, "status": "other_host"}));
                                return Ok(());
                            }
                            let actual = host.authoring(&operation, &scenario, check, output)?;
                            let status = match (operation.as_str(), actual.is_some()) {
                                (_, true) => "checked",
                                ("CookReopenedScene", false) => "shared_cook_required",
                                _ => "authoring_receipt_required",
                            };
                            steps.push(json!({"step": event.step, "operation": operation, "status": status, "authoring": actual}));
                            return Ok(());
                        }
                        if let Some(pointer) = event.pointer() {
                            if event.window_xy.is_none() { return Err("pointer step has no physical window point".into()); }
                            host.dispatch(pointer)?;
                        } else {
                            edit = event.operation.apply(&mut sandbox, &mut host, &scenario)?;
                        }
                        let world = host.world();
                        let entity = scenario.entity(world, "Top")?;
                        let clicks = check.clicks.keys().map(|role| {
                            let button = scenario.entity(world, role)?;
                            Ok((role.clone(), world.resource::<CanvasRuntime>().click_count(button)))
                        }).collect::<ReplayResult<BTreeMap<_, _>>>()?;
                        if let Some(point) = event.window_xy { history.window = Some(point); }
                        let trace = TextOverflowEventTrace::take(world);
                        let mut diagnostics = std::mem::take(&mut world.resource_mut::<AlphaDiagnostics>().0);
                        for (_, issue) in diagnostics.drain(..).filter(|(target, _)| *target == entity) {
                            let reason = diagnostic_label(&issue).unwrap_or(&issue);
                            *history.diagnostics.entry(reason.to_owned()).or_insert(0) += 1;
                        }
                        let (observation, errors) = observe(world, &scenario, check, entity, &mut history, clicks, trace)?;
                        let mut step = json!({"step": event.step, "operation": operation, "edit": edit, "evidence": observation, "errors": errors});
                        if case.id == "AH-05" && event.step == 2 && matches!(event.operation.op, fixture::Operation::Release) {
                            if let Some(capture) = host.capture_step(&scenario, event.step, output)? { step["capture_frame"] = capture; }
                        }
                        steps.push(step);
                        for error in errors { report.errors.push(format!("{label}/{}: {error}", event.step)); }
                        Ok(())
                    })();
                    if let Err(error) = outcome {
                        steps.push(json!({"step": event.step, "error": error.to_string()}));
                        return Err(error);
                    }
                }
                scene = host.scene_evidence().clone();
                Ok(())
            })();
            if let Err(error) = result { report.errors.push(format!("{label}: {error}")); }
            scenarios.push(json!({"id": scenario.id, "size": scenario.target_size, "entities": scenario.entities, "scene": scene, "setup": setup, "steps": steps}));
        }
        report.cases.push(json!({"id": case.id, "fixture": hashes, "scenarios": scenarios}));
    }
    Ok(())
}

#[derive(Default)]
struct History {
    window: Option<[f32; 2]>,
    cancels: usize,
    diagnostics: BTreeMap<String, u32>,
    scroll_offset: Option<f32>,
}

fn diagnostic_label(issue: &str) -> Option<&'static str> {
    Some(match issue {
        "ImageAlphaUnavailable(EmptyBinding)" => "empty_binding",
        "ImageAlphaUnavailable(InvalidSlice)" => "invalid_slice",
        "ImageAlphaUnavailable(MissingSource)" => "source_unavailable",
        _ => return None,
    })
}

fn observe(world: &World, scenario: &Scenario, expected: &Truth, entity: Entity, history: &mut History,
    clicks: BTreeMap<String, u32>, trace: Vec<Value>) -> ReplayResult<(Value, Vec<String>)>
{
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    let image = world.get::<UiImage>(entity).ok_or("probe entity has no UiImage")?;
    let window = history.window;
    let point = window.and_then(|p| frame.window_to_local(entity, p));
    let local = point.zip(frame.node(entity)).map(|(point, node)| {
        [point.local[0] - node.local_rect.min[0], node.local_rect.max[1] - point.local[1]]
    });
    let probe = window.and_then(|position| frame.image_alpha_hit_probe(entity, position));
    let failure = probe.as_ref().and_then(|sample| sample.failure);
    let diagnostic = failure.map(|failure| format!("{failure:?}"));
    let source_route = match (diagnostic.as_deref(), probe.as_ref().and_then(|sample| sample.sampling)) {
        (Some("Source(EmptyBinding)"), _) => "empty_binding",
        (Some("Source(InvalidSlice)"), _) => "invalid_slice",
        (Some("Source(MissingSource)"), _) => "source_unavailable",
        (Some("RaycastBlocked"), _) => "group_blocked",
        (Some("Clipped"), _) if scenario.id == "AncestorRect" => "rect_clipped",
        (Some("Clipped"), _) => "mask_clipped",
        (_, Some(SpriteSampling::Source { .. })) => "loose_source",
        (_, Some(SpriteSampling::Atlas(_))) => "atlas_page",
        (_, Some(SpriteSampling::SourceFallback { .. })) => "source_fallback",
        _ if probe.is_some() => "unavailable",
        _ if !image.raycast_target => "raycast_disabled",
        _ if image.draw_mode == me_base::SpriteDrawMode::Filled => "filled_rectangle",
        _ if image.alpha_hit_threshold.is_none() => "rectangle",
        _ => "missing_probe",
    };
    let role = |id: u64| {
        ["Input", "Link"].into_iter().find(|role| scenario.entities.get(*role) == Some(&id)).map(str::to_owned)
            .or_else(|| scenario.entities.iter().find_map(|(role, &key)| (key == id).then(|| role.clone())))
    };
    let entity_role = |entity| me_scene::scene_record_id(world, entity).and_then(role);
    let from_trace = |value: &Value| value["id"].as_u64().map(|id| role(id).unwrap_or_else(|| format!("#{id}")));
    let hit = window.and_then(|p| frame.hit_test_detail(p));
    let hit_role = hit.and_then(|hit| entity_role(hit.entity));
    let capture = runtime.pointer_capture(MOUSE_POINTER_ID);
    let capture_role = capture.and_then(|receiver| entity_role(receiver.entity));
    let pressed = runtime.button_state(entity, true) == crate::ButtonState::Pressed;
    let threshold = probe.as_ref().map(|sample| sample.threshold).or(image.alpha_hit_threshold);
    let alpha = probe.as_ref().and_then(|sample| sample.alpha);
    let filter = probe.as_ref().and_then(|sample| sample.filter).map(|filter| match filter {
        me_asset::SpriteFilterMode::Nearest => "Point", me_asset::SpriteFilterMode::Linear => "Bilinear",
    });
    let mut signals = Vec::new();
    let mut link_activation = None;
    // A queued cancellation happens during arbitration, before the routed event completes.
    for row in trace.iter().filter(|row| row["queued"] == true).chain(trace.iter().filter(|row| row["queued"] != true)) {
        let receiver = from_trace(&row["receiver"]);
        let action = match row["action"].as_str() {
            Some("Press(Left)") => Some("press"), Some("Release(Left)") => Some("release"), Some("Move") => Some("move"), _ => None,
        };
        if let (Some(kind), Some(receiver)) = (action, from_trace(&row["capture"])) {
            signals.push(Signal { kind: kind.into(), receiver, reason: None });
        }
        if let Some(reason) = row["cancel_reason"].as_str() {
            history.cancels += 1;
            if let Some(receiver) = receiver { signals.push(Signal { kind: "cancel".into(), receiver, reason: Some(reason.into()) }); }
        }
        if let Some(receiver) = from_trace(&row["button_click"]["entity"]) {
            signals.push(Signal { kind: "click".into(), receiver, reason: None });
        }
        if let Some(link) = row["link_click"]["link_id"].as_str() { link_activation = Some(link); }
    }
    let scroll = scenario.entities.get("Scroll").and_then(|id| {
        frame.nodes.iter().find(|node| me_scene::scene_record_id(world, node.entity) == Some(*id))
            .and_then(|node| runtime.scroll_status(world, node.entity))
    });
    let scroll_moved_up = scroll.zip(history.scroll_offset).is_some_and(|(status, old)| status.offset[1] > old);
    history.scroll_offset = scroll.map(|status| status.offset[1]);
    let focus = runtime.focused_input().and_then(entity_role);
    let mut errors = Vec::new();
    macro_rules! same {
        ($name:literal, $actual:expr, $expected:expr) => {
            if $actual != $expected { errors.push(format!("{}: expected {:?}, got {:?}", $name, $expected, $actual)); }
        };
    }
    if expected.window_xy.is_some() {
        same!("hit", hit_role, expected.hit);
        same!("capture", capture_role, expected.capture);
        same!("pressed", pressed, expected.pressed);
        same!("source route", Some(source_route), expected.source_route.as_deref());
        let equal = |a: Option<f32>, b: Option<f32>| match (a, b) { (Some(a), Some(b)) => (a - b).abs() <= TOLERANCE, _ => a == b };
        if !equal(alpha, expected.alpha) { errors.push(format!("alpha: expected {:?}, got {alpha:?}", expected.alpha)); }
        if !equal(threshold, expected.threshold) { errors.push(format!("threshold: expected {:?}, got {threshold:?}", expected.threshold)); }
        if local.is_none() || scroll.is_none() && local.zip(expected.local_xy).is_none_or(|(a, b)| a.into_iter().zip(b).any(|(a, b)| (a - b).abs() > 0.01)) {
            errors.push(format!("local point: expected {:?}, got {local:?}", expected.local_xy));
        }
        if matches!(source_route, "loose_source" | "atlas_page" | "source_fallback") {
            same!("source filter", filter, expected.source_filter.as_deref());
            if alpha.is_none() && failure.is_none() { errors.push("production probe emitted neither Alpha nor a failure".into()); }
        }
    }
    same!("click counts", clicks, expected.clicks);
    same!("Cancel count", history.cancels, expected.cancels);
    same!("routed signals", signals, expected.signals);
    if let Some(check) = &expected.diagnostics_since_setup { same!("deduplicated diagnostics", &history.diagnostics, check); }
    if let Some(check) = &expected.control_result {
        if let Some(value) = check["focused"].as_str() { same!("focused input", focus.as_deref(), Some(value)); }
        if let Some(value) = check["link_activated"].as_str() { same!("activated link", link_activation, Some(value)); }
    }
    if expected.scroll_result.as_ref().is_some_and(|check| check["content_moved_up"] == true) && !scroll_moved_up {
        errors.push("scroll content did not move up".into());
    }
    Ok((json!({
        "window_px": window, "target_px": point.map(|p| p.target), "local_top_down": local, "local_y_up": point.map(|p| p.local),
        "candidate": scenario.entities["Top"], "hit": hit_role, "hit_id": hit.and_then(|hit| me_scene::scene_record_id(world, hit.entity)),
        "button_candidate": hit.and_then(|hit| hit.button).and_then(|button| me_scene::scene_record_id(world, button)),
        "capture": capture_role, "capture_id": capture.and_then(|receiver| me_scene::scene_record_id(world, receiver.entity)), "pressed": pressed,
        "source_route": source_route, "source_filter": filter, "alpha": alpha, "failure": diagnostic, "threshold": threshold, "authored_threshold": image.alpha_hit_threshold,
        "sampling": probe.as_ref().and_then(|sample| sample.sampling), "resource_version": probe.as_ref().and_then(|sample| sample.version),
        "clicks": clicks, "cancels": history.cancels, "signals": signals, "event_trace": trace, "diagnostics": history.diagnostics,
        "control": {"focused": focus, "link_activated": link_activation}, "scroll_offset": history.scroll_offset,
    }), errors))
}

/// Persist startup and assertion failures with their original launch arguments.
pub fn run_report(host: &str, output: &Path, args: &[OsString], run: impl FnOnce(&Path, &mut Report) -> ReplayResult) -> ReplayResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let path = output.join(format!("{host}-alpha-hit.json"));
    let rerun = json!({"executable": std::env::current_exe()?.display().to_string(),
        "working_directory": std::env::current_dir()?.display().to_string(), "args": args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>()});
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    // Keep the launch evidence even if a driver terminates the host before unwinding.
    fs::write(&path, serde_json::to_vec_pretty(&json!({"schema_version": 1, "host": host, "profile": profile,
        "exit_code": 1, "rerun": rerun, "cases": [], "errors": ["Alpha replay did not finish"]}))?)?;
    let mut report = Report::default();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&output, &mut report))) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => report.errors.push(error.to_string()),
        Err(payload) => {
            let message = payload.downcast_ref::<String>().map(String::as_str).or_else(|| payload.downcast_ref::<&str>().copied());
            report.errors.push(format!("Alpha replay panicked: {}", message.unwrap_or("no text")));
        }
    }
    let exit_code = u8::from(!report.errors.is_empty());
    fs::write(&path, serde_json::to_vec_pretty(&json!({
        "schema_version": 1, "host": host, "profile": profile, "exit_code": exit_code, "rerun": rerun,
        "fixture": report.fixture, "cases": report.cases, "errors": report.errors,
    }))?)?;
    println!("Canvas Image Alpha {host}: {} cases, {} failures, {}", report.cases.len(), report.errors.len(), path.display());
    if exit_code == 0 { Ok(()) } else { Err(format!("{} failure(s); see {}", report.errors.len(), path.display()).into()) }
}
