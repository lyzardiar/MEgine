//! Replay the real Editor, QuickJS and TCP DAP lifecycle against the fixed script fixture.

pub(crate) mod client;
mod checks;

use crate::{controls_ctx::find_named_rect, script_debug_ui as ui, state::{EditorLayout, EditorState}};
use client::{Client, DEADLINE, MessageTiming, TimedResponse};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog, UiText};
use serde_json::{Value, json};
use std::{
    fs, path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc}, thread, time::{Duration, Instant},
};

const PACK: &str = "assets/script-debugger-mvp";
const SCENE: &str = "assets/script-debugger-mvp/scenes/Main.mscene.ron";
const MOVER: &str = "assets/script-debugger-mvp/Scripts/DebugMover.ts";
const HELPER: &str = "assets/script-debugger-mvp/Scripts/MathHelper.js";

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-script-debugger") else { return false; };
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-script-debugger requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("debugger output directory");
    let output = Path::new(output);
    let project = prepare(output).expect("copy script debugger fixture");
    if args.iter().any(|arg| arg == "--vscode-dap-probe") {
        checks::vscode(&project);
    } else {
        verify(output, &project);
    }
    true
}

fn prepare(output: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(output)?;
    let project = output.canonicalize()?.join("project");
    for file in [SCENE, MOVER, HELPER] {
        fs::create_dir_all(project.join(Path::new(file).parent().unwrap()))?;
        fs::copy(file, project.join(file))?;
        fs::copy(format!("{file}.meta"), project.join(format!("{file}.meta")))?;
    }
    fs::copy(Path::new(PACK).join("meproject.ron"), project.join("meproject.ron"))?;
    Ok(project)
}

fn open(project: &Path) -> (EditorState, App) {
    let mut state = EditorState::default();
    state.project_root = project.into();
    state.open_project_assets_dir(project.join("assets"));
    state.apply_layout(EditorLayout::TwoByThree);
    state.game_maximize_on_play = false;
    state.console_auto_clear.play = true;
    let mut app = crate::build_editor_app(true);
    state.open_scene_document(Path::new(SCENE), &mut app).expect("open debugger scene");
    state.select_by_name(&mut app, "DebugActor");
    (state, app)
}

fn verify(output: &Path, project: &Path) {
    let (mut state, mut app) = open(project);
    let port = checks::launch(&mut state, project);
    let hit = state.code.debugger.last_hit().unwrap();
    let paused = Arc::new(AtomicBool::new(false));
    let can_stop = Arc::new(AtomicBool::new(false));
    let (ready, received) = mpsc::channel();
    let (verified, observed) = mpsc::channel();
    let (start_latency, latency_ready) = mpsc::channel();
    let root = project.to_owned();
    let ui_seen = paused.clone();
    let inspected = can_stop.clone();
    let driver = thread::spawn(move || {
        let mut client = Client::connect(port);
        let points = client.breakpoints(&root.join(MOVER), &[18, 21]);
        assert_eq!(points[0]["verified"], true);
        assert_eq!(points[0]["line"], 19);
        assert_eq!(points[1]["line"], 21);
        assert_eq!(points[1]["verified"], true);
        client.request("configurationDone", json!({}));
        ready.send(()).unwrap();
        scenario(&mut client, &ui_seen, points[0]["id"].as_u64().expect("breakpoint id"));
        drop(client.event("stopped"));
        assert_site(&client.frames()[0], "DebugMover.ts", 21);
        drop(client);
        ready.send(()).unwrap();

        let mut client = Client::connect(port);
        assert_eq!(client.breakpoints(&root.join(MOVER), &[21])[0]["verified"], true);
        client.request("configurationDone", json!({}));
        assert_eq!(client.event("thread")["reason"], "started");
        ready.send(()).unwrap();
        client.event("stopped");
        let frame = client.frames();
        assert_site(&frame[0], "DebugMover.ts", 21);
        assert_eq!(local(&mut client, &frame[0], "rawDelta")["value"], "0.5");
        inspected.store(true, Ordering::Release);
        assert_eq!(client.event("thread")["reason"], "exited");
        assert_eq!(client.request("threads", json!({}))["threads"][0]["id"], 1);
        ready.send(()).unwrap();
        client.event("thread");
        client.event("stopped");
        assert_site(&client.frames()[0], "DebugMover.ts", 21);
        client.request("terminate", json!({}));
        assert_eq!(client.event("thread")["reason"], "exited");
        verified.send(()).unwrap();

        let path = root.join(MOVER);
        assert_eq!(client.breakpoints(&path, &[21])[0]["verified"], true);
        start_latency.send(()).unwrap();
        let samples = latency(&mut client, &hit);
        client.request("disconnect", json!({}));
        samples
    });

    assert!(received.recv_timeout(DEADLINE).is_ok());
    assert_eq!(state.code.debugger.phase(false), ui::SessionPhase::AttachedEdit);
    state.enter_play_mode(&mut app);
    let mut shell = crate::build_editor_shell_app(true);
    state.game_input.captured = true;
    tick(&mut state, &mut app, |state, site| ui::keep_alive_with(state, site, |state| {
        if !paused.load(Ordering::Acquire) {
            assert_eq!(site.reason, "Breakpoint");
            assert_eq!(site.location.line, 19);
            assert!(site.entity.is_some());
            checks::geometry(&mut shell, state);
            paused.store(true, Ordering::Release);
        }
    }));
    assert_frame(&mut app, 1);
    assert!(state.console_logs.iter().all(|log| log.level != "ERR"), "unexpected first-frame script fault");
    tick(&mut state, &mut app, |_, _| None);
    assert_frame(&mut app, 2);
    await_client(&mut state, &mut app, &received);
    await_client(&mut state, &mut app, &received);
    assert_eq!(state.console_logs.iter().filter(|log| log.level == "WARN" && log.message.contains("Connection lost; cleared VS Code breakpoints and resumed Play")).count(), 1);
    let mut stopped_at = None;
    tick(&mut state, &mut app, |state, site| ui::keep_alive_with(state, site, |state| {
        if stopped_at.is_none() && can_stop.load(Ordering::Acquire) {
            stopped_at = Some(Instant::now());
            ui::paused_click(state, "DbgStopPlayBtn", false);
        }
    }));
    let stop_ms = stopped_at.expect("Editor received paused Stop").elapsed().as_secs_f64() * 1000.0;
    assert!(stop_ms < 50.0, "Editor paused Stop took {stop_ms:.3} ms");
    assert!(!state.is_playing && !state.scene_dirty);
    assert_frame(&mut app, 0);
    assert!(received.recv_timeout(DEADLINE).is_ok());

    let authored = seed_history(&mut state, &mut app);
    state.enter_play_mode(&mut app);
    tick(&mut state, &mut app, |_, _| None);
    assert!(observed.recv_timeout(DEADLINE).is_ok());
    assert!(!state.is_playing && state.scene_dirty);
    assert_eq!(history(&app), authored);
    assert_frame(&mut app, 0);

    assert!(latency_ready.recv_timeout(DEADLINE).is_ok());
    let bridge_timings = state.code.debugger.measure_bridge_latency().unwrap();
    state.enter_play_mode(&mut app);
    for _ in 0..21 { tick(&mut state, &mut app, |_, _| None); }
    let samples = driver.join().expect("DAP verification client");
    state.exit_play_mode(&mut app);
    let bridge_samples: Vec<ui::BridgeTiming> = bridge_timings.try_iter().collect();
    assert_eq!(bridge_samples.len(), samples.len());
    fs::write(output.join("bridge-latency-report.ron"), ron::ser::to_string_pretty(&bridge_samples, Default::default()).unwrap()).unwrap();
    checks::write_latency(output, samples, stop_ms, checks::hook_probe(project));
    checks::faults(project, &mut state, &mut app);
    println!("Script debugger verified S1-S9, paused Editor geometry at three widths, and uninstrumented TS playback");
}

fn await_client(state: &mut EditorState, app: &mut App, received: &mpsc::Receiver<()>) {
    let started = Instant::now();
    loop {
        match received.try_recv() {
            Ok(()) => return,
            Err(mpsc::TryRecvError::Disconnected) => panic!("DAP client ended early"),
            Err(mpsc::TryRecvError::Empty) => {}
        }
        assert!(started.elapsed() < DEADLINE, "DAP client deadline");
        ui::frame_unwound(state, app);
        thread::sleep(Duration::from_millis(1));
    }
}

fn tick(state: &mut EditorState, app: &mut App, mut paused: impl FnMut(&mut EditorState, &ui::PausedSite) -> Option<ui::DebugAction>) {
    state.step_play_frame_with(app, |state, app| ui::with_pause_callback(|site| paused(state, site), || app.tick_fixed_once()));
    ui::frame_unwound(state, app);
}

fn entity(app: &mut App, name: &str) -> Entity {
    app.world.query::<(Entity, &SceneName)>().iter(&app.world).find(|(_, label)| label.0 == name).expect("fixture entity").0
}

fn assert_frame(app: &mut App, frame: u32) {
    let actor = entity(app, "DebugActor");
    let hud = entity(app, "HudStatusText");
    let expected = if frame == 0 { "TS:Edit".into() } else { format!("TS:F{frame}:D0.25") };
    assert_eq!(app.world.get::<UiText>(hud).unwrap().text, expected);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [-2.0 + 0.25 * frame as f32, 0.0, 0.0]);
}

fn seed_history(state: &mut EditorState, app: &mut App) -> (usize, usize) {
    let camera = entity(app, "MainCamera2D").to_bits();
    app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| {
        for name in ["AuthoredCamera2D", "EditedCamera2D"] {
            log.apply(world, TransactionBatch { label: name.into(), ops: vec![SceneOp::SetName { entity_bits: camera, name: name.into() }] }).unwrap();
        }
        log.undo(world).unwrap();
    });
    state.scene_dirty = true;
    assert_eq!(history(app), (1, 1));
    history(app)
}

fn history(app: &App) -> (usize, usize) {
    let log = app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

fn scenario(client: &mut Client, ui_seen: &AtomicBool, first_id: u64) {
    assert_eq!(client.event("thread")["reason"], "started");
    let first = client.event("breakpoint");
    assert_eq!(first["breakpoint"]["id"], first_id);
    assert_eq!(first["breakpoint"]["line"], 19);
    assert_eq!(first["breakpoint"]["verified"], true);
    assert_eq!(client.event("stopped")["reason"], "breakpoint");
    let frame = client.frames()[0].clone();
    assert_site(&frame, "DebugMover.ts", 19);
    assert_eq!(local(client, &frame, "rawDelta")["value"], "<uninitialized (TDZ)>");
    assert_eq!(instance(client, &frame, "frameCount"), "0");
    assert_eq!(instance(client, &frame, "speed"), "30");
    assert_eq!(instance(client, &frame, "maxStep"), "0.25");
    let started = Instant::now();
    while !ui_seen.load(Ordering::Acquire) {
        assert!(started.elapsed() < DEADLINE, "paused UI did not pump");
        thread::sleep(Duration::from_millis(1));
    }
    client.resume("continue");
    client.event("stopped");
    let frame = client.frames()[0].clone();
    assert_site(&frame, "DebugMover.ts", 21);
    assert_eq!(local(client, &frame, "rawDelta")["value"], "0.5");
    assert_eq!(local(client, &frame, "applied")["value"], "<uninitialized (TDZ)>");
    client.resume("stepIn");
    client.event("stopped");
    let frames = client.frames();
    assert_eq!(frames.as_array().unwrap().len(), 2);
    assert_site(&frames[0], "MathHelper.js", 2);
    assert_site(&frames[1], "DebugMover.ts", 21);
    assert_eq!(local(client, &frames[0], "clamped")["value"], "<uninitialized (TDZ)>");
    assert_eq!(local(client, &frames[0], "rawDelta")["value"], "0.5");
    assert_eq!(local(client, &frames[0], "maxStep")["value"], "0.25");
    assert_eq!(local(client, &frames[1], "rawDelta")["value"], "0.5");
    assert_eq!(instance(client, &frames[1], "frameCount"), "1");
    client.resume("next");
    client.event("stopped");
    let frame = client.frames()[0].clone();
    assert_site(&frame, "MathHelper.js", 3);
    assert_eq!(local(client, &frame, "clamped")["value"], "0.25");
    client.resume("stepOut");
    client.event("stopped");
    let frame = client.frames()[0].clone();
    assert_site(&frame, "DebugMover.ts", 22);
    assert_eq!(local(client, &frame, "applied")["value"], "0.25");
    assert_eq!(local(client, &frame, "stats")["value"], "<uninitialized (TDZ)>");
    client.resume("next");
    client.event("stopped");
    let frame = client.frames()[0].clone();
    assert_site(&frame, "DebugMover.ts", 23);
    let stats = local(client, &frame, "stats");
    let values = client.vars(&stats["variablesReference"]);
    assert_eq!(named(&values, "frame")["value"], "1");
    assert_eq!(named(&values, "appliedDelta")["value"], "0.25");
    assert_eq!(client.request("evaluate", json!({"expression": "stats.appliedDelta * 4", "frameId": frame["id"]}))["result"], "1");
    client.rejected("evaluate", json!({"expression": "ctx.setText(this.hudLabel, 'HACK')", "frameId": frame["id"]}));
    client.rejected("evaluate", json!({"expression": "while(true){}"}));
    thread::sleep(Duration::from_millis(250));
    let source = frame["source"]["path"].as_str().unwrap();
    client.breakpoints(Path::new(source), &[21]);
    client.resume("continue");
}

fn assert_site(frame: &Value, source: &str, line: u32) {
    assert_eq!(frame["line"], line, "{frame}");
    assert!(frame["source"]["path"].as_str().unwrap().ends_with(source), "{frame}");
}

fn named<'a>(values: &'a Value, name: &str) -> &'a Value {
    values.as_array().unwrap().iter().find(|value| value["name"] == name).unwrap_or_else(|| panic!("missing {name} in {values}"))
}

fn local(client: &mut Client, frame: &Value, name: &str) -> Value {
    let scopes = client.scopes(frame);
    named(&client.vars(&named(&scopes, "Locals")["variablesReference"]), name).clone()
}

fn instance(client: &mut Client, frame: &Value, name: &str) -> Value {
    let scopes = client.scopes(frame);
    named(&client.vars(&named(&scopes, "Instance (this)")["variablesReference"]), name)["value"].clone()
}

#[derive(serde::Serialize)]
struct LatencySegment {
    // From the VM hit or request start to the complete TCP payload.
    receive_ms: f64,
    parse_ms: f64,
    total_ms: f64,
}

impl LatencySegment {
    fn new(started_at: Instant, timing: &MessageTiming) -> Self {
        Self {
            receive_ms: timing.received_at.duration_since(started_at).as_secs_f64() * 1000.0,
            parse_ms: timing.parsed_at.duration_since(timing.received_at).as_secs_f64() * 1000.0,
            total_ms: timing.parsed_at.duration_since(started_at).as_secs_f64() * 1000.0,
        }
    }

    fn request(response: &TimedResponse) -> Self {
        Self::new(response.started_at, &response.timing)
    }
}

#[derive(serde::Serialize)]
struct LatencySample {
    total_ms: f64,
    stopped: LatencySegment,
    stack_trace: LatencySegment,
    scopes: LatencySegment,
    variables: LatencySegment,
}

fn latency(client: &mut Client, hit: &Mutex<Option<Instant>>) -> Vec<LatencySample> {
    (0..21).map(|_| {
        let (event, stopped) = client.timed_event("stopped");
        let hit_at = hit.lock().unwrap().expect("VM breakpoint timestamp");
        assert_eq!(event["reason"], "breakpoint");
        let stack_trace = client.timed_frames();
        let frame = &stack_trace.body[0];
        assert_site(frame, "DebugMover.ts", 21);
        let scopes = client.timed_scopes(frame);
        let variables = client.timed_vars(&named(&scopes.body, "Locals")["variablesReference"]);
        assert_eq!(named(&variables.body, "rawDelta")["value"], "0.5");
        client.resume("continue");
        LatencySample {
            total_ms: variables.timing.parsed_at.duration_since(hit_at).as_secs_f64() * 1000.0,
            stopped: LatencySegment::new(hit_at, &stopped),
            stack_trace: LatencySegment::request(&stack_trace),
            scopes: LatencySegment::request(&scopes),
            variables: LatencySegment::request(&variables),
        }
    }).collect()
}
