use super::*;
use me_script::{DebugBreakpoint, DebugRequest, DebugResponse, DebugResumeAction, ScriptDebugChannelHook, ScriptDebugCommand, ScriptDebugEvent, ScriptFaultKind};
use std::{cell::RefCell, net::{Ipv4Addr, TcpListener}, rc::Rc};

pub(super) fn launch(state: &mut EditorState, project: &Path) -> u16 {
    let conflict = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let occupied = conflict.local_addr().unwrap().port();
    assert_eq!(state.code.debugger.phase(false), ui::SessionPhase::Disabled);
    assert_eq!(state.code.debugger.enable(project, occupied).unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
    assert_eq!(state.code.debugger.phase(false), ui::SessionPhase::PortConflict);
    assert!(ui::command(state, "DbgBindDynamicPortBtn"));
    let port = state.code.debugger.port().unwrap();
    assert_ne!(port, occupied);
    assert_eq!(state.code.debugger.phase(false), ui::SessionPhase::ListeningIdle);
    let session = fs::read_to_string(project.join("Library/Temp/dap-session.json")).unwrap();
    let metadata: Value = serde_json::from_str(&session).unwrap();
    assert_eq!(metadata["host"], "127.0.0.1");
    assert_eq!(metadata["port"], port);
    let path = project.join(".vscode/launch.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let unrelated = r#"{ "name": "Other", "type": "node", "request": "launch" }"#;
    let old = format!("{{\n  // Kept\n  \"version\": \"0.2.0\",\n  \"configurations\": [{unrelated}],\n}}\n");
    fs::write(&path, &old).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    assert!(ui::command(state, "DbgWriteLaunchJsonBtn"));
    let updated = fs::read_to_string(&path).unwrap();
    assert!(updated.contains(unrelated) && updated.contains("// Kept"));
    assert!(updated.split_whitespace().collect::<String>().contains(&format!("\"debugServer\":{port},")));
    assert_eq!(updated.matches("Attach to MEngine Editor").count(), 1);
    port
}

pub(super) fn geometry(shell: &mut App, state: &mut EditorState) {
    assert!(!state.game_input.captured);
    assert_eq!(state.code.debugger.phase(true), ui::SessionPhase::PausedAtSite);
    ui::paused_click(state, "InspectorWriteProbe", false);
    assert!(state.status_message.contains("Continue or Stop"));
    let old_dock = state.dock.clone();
    let old_layout = state.layout.clone();
    for (width, height, layout) in [(1600.0, 900.0, EditorLayout::TwoByThree), (1024.0, 720.0, EditorLayout::Default), (880.0, 640.0, EditorLayout::Default)] {
        state.apply_layout(layout);
        state.open_dock_panel("game_view", "Game", &["scene_view"]);
        let build = |shell: &mut App, state: &EditorState| crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), shell, state, width, height);
        let mut tree = build(shell, state);
        if width == 880.0 {
            let inspector = find_named_rect(&tree, "InspectorOuter").unwrap();
            let (split, split_width) = state.dock_split_rects.borrow().iter()
                .filter(|(_, axis, rect)| *axis == me_ui::SplitAxis::Horizontal && rect.x < inspector.x && rect.x + rect.width >= inspector.x + inspector.width - 1.0)
                .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, rect)| (path.clone(), rect.width)).expect("Inspector split");
            let ratio = state.dock.get_split_ratio(&split).unwrap();
            state.dock.set_split_ratio(&split, ratio + (inspector.width - 200.0) / split_width);
            tree = build(shell, state);
            let actual = find_named_rect(&tree, "InspectorOuter").unwrap().width;
            assert!((actual - 200.0).abs() <= 2.0, "Inspector width was {actual}px");
        }
        let game_node = tree.iter().map(|(_, node)| node).find(|node| node.name == "GamePane").unwrap();
        let game = game_node.computed_rect;
        let stage = find_named_rect(&tree, "GameViewportStage").unwrap();
        let bar_node = game_node.children.iter().filter_map(|&id| tree.get(id)).find(|node| node.name == "GameDebugPausedBar").unwrap();
        let bar = bar_node.computed_rect;
        let reload = bar_node.children.iter().filter_map(|&id| tree.get(id)).find(|node| node.name == "GameDebugPausedBar::reload").map(|node| node.computed_rect);
        let action_bottom = reload.map_or(bar.y + bar.height, |row| {
            assert_eq!(row.height, 20.0);
            assert!(row.y >= bar.y && row.y + row.height <= bar.y + bar.height);
            row.y
        });
        assert!(bar.x >= game.x && bar.x + bar.width <= game.x + game.width + 0.2);
        assert!(bar.y + bar.height <= stage.y);
        assert_eq!(bar.height, (if game.width < 420.0 { 48.0 } else { 28.0 }) + reload.map_or(0.0, |row| row.height));
        assert!(find_named_rect(&tree, "InspectorScriptDebugLock").is_some());
        for id in ["StatusDebugPill", "DbgResumeBtn", "DbgStepIntoBtn", "DbgStepOverBtn", "DbgStepOutBtn", "DbgStopPlayBtn"] {
            let hit = tree.iter().filter(|(_, node)| node.name == id).map(|(_, node)| node.computed_rect)
                .find(|rect| id == "StatusDebugPill" || (rect.x >= bar.x && rect.x + rect.width <= bar.x + bar.width + 0.2 && rect.y >= bar.y && rect.y + rect.height <= action_bottom + 0.2))
                .unwrap_or_else(|| panic!("{id} outside pause bar at {width}"));
            assert!(hit.width >= 20.0 && hit.x + hit.width <= width);
            assert_eq!(crate::controls_ctx::hover_name(&tree, hit.x + hit.width / 2.0, hit.y + hit.height / 2.0), id);
        }
    }
    state.layout = old_layout;
    state.dock = old_dock;
}

pub(super) fn hook_probe(project: &Path) -> f64 {
    let (mut state, mut app) = open(project);
    let (transport, client) = me_script::script_debug_channel();
    client.requests.send(DebugRequest { id: 1, command: ScriptDebugCommand::SetBreakpoints {
        path: MOVER.into(), breakpoints: vec![DebugBreakpoint { line: 21, ..Default::default() }],
    } }).unwrap();
    let driver = thread::spawn(move || {
        let query = |id, command| {
            client.requests.send(DebugRequest { id, command }).unwrap();
            loop {
                if let ScriptDebugEvent::Response { id: reply, result } = client.events.recv_timeout(DEADLINE).unwrap() && reply == id {
                    return result.unwrap();
                }
            }
        };
        let stop = loop {
            if let ScriptDebugEvent::Stopped(stop) = client.events.recv_timeout(DEADLINE).unwrap() { break stop; }
        };
        let DebugResponse::StackTrace { frames, .. } = query(2, ScriptDebugCommand::StackTrace { start: 0, count: Some(1) }) else { unreachable!() };
        let DebugResponse::Scopes(scopes) = query(3, ScriptDebugCommand::Scopes { frame: frames[0].id }) else { unreachable!() };
        let DebugResponse::Variables(vars) = query(4, ScriptDebugCommand::Variables { reference: scopes[0].variables_reference, start: 0, count: None }) else { unreachable!() };
        let ms = stop.hit_at.elapsed().as_secs_f64() * 1000.0;
        assert!(vars.iter().any(|var| var.name == "rawDelta" && var.value == "0.5"));
        query(5, ScriptDebugCommand::Resume(DebugResumeAction::Continue));
        ms
    });
    state.enter_play_mode_with(&mut app, |_, app, mut options| {
        options.debug_hook = Some(Rc::new(RefCell::new(ScriptDebugChannelHook::new(transport))));
        me_script::begin_play_session(&mut app.world, options)
    });
    state.step_play_frame(&mut app);
    let ms = driver.join().unwrap();
    state.exit_play_mode(&mut app);
    ms
}

pub(super) fn write_latency(output: &Path, mut samples: Vec<LatencySample>, stop_ms: f64, vm_hook_probe_ms: f64) {
    #[derive(serde::Serialize)]
    struct Report {
        vm_hook_probe_ms: f64,
        dap_roundtrip_ms: Vec<f64>,
        first_ms: f64, min_ms: f64, median_ms: f64, p95_ms: f64, max_ms: f64,
        editor_stop_ms: f64,
        first_sample: LatencySample,
        dap_samples: Vec<LatencySample>,
    }
    assert_eq!(samples.len(), 21);
    let first_sample = samples.remove(0);
    let mut sorted: Vec<_> = samples.iter().map(|sample| sample.total_ms).collect();
    sorted.sort_by(f64::total_cmp);
    let report = Report {
        vm_hook_probe_ms, dap_roundtrip_ms: samples.iter().map(|sample| sample.total_ms).collect(), first_ms: first_sample.total_ms, min_ms: sorted[0],
        median_ms: (sorted[9] + sorted[10]) / 2.0, p95_ms: sorted[18], max_ms: sorted[19],
        editor_stop_ms: stop_ms, first_sample, dap_samples: samples,
    };
    fs::write(output.join("latency-report.ron"), ron::ser::to_string_pretty(&report, Default::default()).unwrap()).unwrap();
    assert!(report.p95_ms < 50.0, "DAP p95 {:.3} ms", report.p95_ms);
    println!("Script debugger latency at 20 samples: VM hook {:.3} ms, DAP p95 {:.3} ms, Editor Stop {:.3} ms", report.vm_hook_probe_ms, report.p95_ms, stop_ms);
}

pub(super) fn faults(project: &Path, state: &mut EditorState, app: &mut App) {
    assert!(ui::command(state, "DbgToggleServiceBtn"));
    assert!(!project.join("Library/Temp/dap-session.json").exists());
    state.enter_play_mode(app);
    for frame in 1..=4 {
        state.step_play_frame(app);
        assert_frame(app, frame);
    }
    state.exit_play_mode(app);

    let helper = project.join(HELPER);
    let original = fs::read_to_string(&helper).unwrap();
    let cache = project.join("Library/Cache/scripts");
    let map = fs::read_dir(cache).unwrap().map(Result::unwrap).map(|entry| entry.path())
        .find(|path| path.to_string_lossy().ends_with(".mjs.map")).unwrap();
    fs::write(&map, r#"{"mappings":"!"}"#).unwrap();
    fs::write(&helper, "export function clampStep(rawDelta, maxStep) {\n  throw new Error('MappedProbe');\n}\n").unwrap();
    state.enter_play_mode(app);
    state.step_play_frame(app);
    let origin = state.console_logs.iter().find(|log| log.message.contains("MappedProbe")).and_then(|log| log.origin.as_ref()).expect("mapped exception");
    assert!(origin.stack_trace.contains("MathHelper.js:2:") && origin.stack_trace.contains("DebugMover.ts:21:"), "{}", origin.stack_trace);
    let original_stack = fixture_frames(&origin.stack_trace);
    assert_ne!(fs::read_to_string(&map).unwrap(), r#"{"mappings":"!"}"#);
    assert_frame(app, 0);
    state.exit_play_mode(app);
    state.selected_asset = Some(project.join(MOVER));
    assert!(ui::command(state, "DbgRebuildCacheBtn"));
    assert!(map.exists());

    state.code.debugger.enable(project, 0).unwrap();
    state.enter_play_mode(app);
    state.step_play_frame(app);
    let origin = state.console_logs.iter().find(|log| log.message.contains("MappedProbe")).and_then(|log| log.origin.as_ref()).expect("mapped instrumented exception");
    assert_eq!(fixture_frames(&origin.stack_trace), original_stack);
    state.exit_play_mode(app);
    assert!(ui::command(state, "DbgToggleServiceBtn"));

    fs::write(&helper, "export function clampStep(rawDelta, maxStep) { while (true) {} }\n").unwrap();
    state.enter_play_mode(app);
    state.step_play_frame(app);
    let actor = entity(app, "DebugActor");
    let fault = app.world.non_send::<me_script::ScriptHost>().slot_status(actor, 1).and_then(|slot| slot.fault.as_ref()).expect("watchdog fault");
    assert_eq!(fault.kind, ScriptFaultKind::ExecutionTimeout);
    assert_frame(app, 0);
    state.exit_play_mode(app);
    fs::write(&helper, original).unwrap();

    let source = project.join(MOVER);
    let original = fs::read_to_string(&source).unwrap();
    let actor = entity(app, "DebugActor");
    let saved = app.world.get::<me_script::ScriptComponents>(actor).unwrap().clone();
    fs::write(&source, format!("@decorator\n{original}")).unwrap();
    state.enter_play_mode(app);
    state.step_play_frame(app);
    let actor = entity(app, "DebugActor");
    let fault = app.world.non_send::<me_script::ScriptHost>().slot_status(actor, 1).and_then(|slot| slot.fault.as_ref()).expect("unsupported TS fault");
    assert!(matches!(fault.kind, ScriptFaultKind::TsUnsupportedSyntax { .. }));
    assert_eq!(fault.location.as_ref().map(|loc| (loc.line, loc.col)), Some((1, 1)));
    assert_eq!(app.world.get::<me_script::ScriptComponents>(actor).unwrap(), &saved);
    state.exit_play_mode(app);
    fs::write(source, original).unwrap();
}

fn fixture_frames(stack: &str) -> Vec<String> {
    stack.lines().filter(|line| line.contains("MathHelper.js:2:") || line.contains("DebugMover.ts:21:")).map(str::trim).map(str::to_owned).collect()
}

pub(super) fn vscode(project: &Path) {
    let (mut state, mut app) = open(project);
    let port = launch(&mut state, project);
    println!("MEngine VS Code probe ready at 127.0.0.1:{port}");
    let started = Instant::now();
    while !project.join("Library/Temp/vscode-play").exists() {
        assert!(started.elapsed() < Duration::from_secs(55), "VS Code did not set the fixture breakpoint");
        thread::sleep(Duration::from_millis(10));
    }
    state.enter_play_mode(&mut app);
    tick(&mut state, &mut app, |_, _| None);
    assert!(!state.is_playing, "VS Code did not terminate Play");
    assert_frame(&mut app, 0);
    let disconnected = Instant::now();
    while state.code.debugger.phase(false) == ui::SessionPhase::AttachedEdit {
        assert!(disconnected.elapsed() < DEADLINE, "VS Code did not disconnect after Stop");
        thread::sleep(Duration::from_millis(10));
    }
    println!("MEngine VS Code probe reached a real QuickJS pause and restored the Editor snapshot");
}
