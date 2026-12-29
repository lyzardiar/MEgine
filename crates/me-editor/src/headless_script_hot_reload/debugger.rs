use super::*;
use crate::headless_script_debugger::client::{Client, DEADLINE as DAP_DEADLINE};
use me_scene::{SceneOp, TransactionBatch};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};

const ORIGINAL_LINE: u32 = 14;
const MOVED_LINE: u32 = 16;

pub(super) fn verify(report: &mut Report, stop: bool) {
    let mut replay = Replay::open(report, if stop { "HR06-dap-stop" } else { "HR06-dap-resume" });
    let authored = author_state(&mut replay);
    let port = replay.state.code.debugger.enable(&replay.project, 0).expect("bind loopback DAP");
    let b = replay.path("B.ts");
    let step = replay.path("step.ts");
    let requested = Arc::new(AtomicBool::new(false));
    let queued = Arc::new(AtomicBool::new(false));
    let (ready, attached) = mpsc::channel();
    let (baseline, baseline_done) = mpsc::channel();
    let (paused, observed) = mpsc::channel();
    let (driver_requested, driver_queued) = (requested.clone(), queued.clone());
    let client = thread::spawn(move || {
        let mut client = Client::connect(port);
        let breakpoint = client.breakpoints(&b, &[ORIGINAL_LINE]);
        assert_eq!(breakpoint[0]["verified"], true);
        assert_eq!(breakpoint[0]["line"], ORIGINAL_LINE);
        client.request("configurationDone", json!({}));
        ready.send(()).unwrap();
        assert_eq!(client.event("thread")["reason"], "started");
        let initial_binding = client.event("breakpoint");
        assert_eq!(initial_binding["breakpoint"]["line"], ORIGINAL_LINE);
        assert_eq!(client.event("stopped")["reason"], "breakpoint");
        client.resume("continue");
        baseline_done.recv_timeout(DAP_DEADLINE).unwrap();

        assert_eq!(client.event("stopped")["reason"], "breakpoint");
        let old = frame(&mut client, ORIGINAL_LINE);
        assert_eq!(variable(&mut client, &old, "Instance (this)", "counter"), "1");
        assert_eq!(variable(&mut client, &old, "Instance (this)", "speed"), "7");
        let source = fs::read_to_string(&b).unwrap();
        let new = source.replacen("    const before:", "    const activeRevision: number = revision;\n    const sharedDelta: number = delta;\n    const before:", 1)
            .replacen("rev=${revision} counter=${this.counter} delta=${delta}", "rev=${activeRevision} counter=${this.counter} delta=${sharedDelta}", 1);
        edit(&b, new);
        edit(&step, "export const revision: number = 2;\nexport const delta: number = 10;\n");
        driver_requested.store(true, Ordering::Release);
        let started = Instant::now();
        while !driver_queued.load(Ordering::Acquire) {
            assert!(started.elapsed() < DEADLINE, "DAP did not receive frozen revision while owning the old stack");
            thread::sleep(Duration::from_millis(10));
        }
        let pending_frame = frame(&mut client, ORIGINAL_LINE);
        assert_eq!(pending_frame["source"], old["source"]);
        let counter = variable(&mut client, &pending_frame, "Instance (this)", "counter");
        assert_eq!(counter, "1");
        paused.send(json!({"status": "Pending", "frame": pending_frame, "counter": counter, "speed": 7})).unwrap();
        if stop {
            client.request("terminate", json!({}));
            assert_eq!(client.event("thread")["reason"], "exited");
            client.request("disconnect", json!({}));
            return None;
        }

        client.resume("next");
        assert_eq!(client.event("stopped")["reason"], "step");
        let stepped = frame(&mut client, ORIGINAL_LINE + 1);
        assert_eq!(variable(&mut client, &stepped, "Instance (this)", "counter"), "1");
        assert_eq!(variable(&mut client, &stepped, "Locals", "before"), "1");
        client.resume("continue");

        let rebound = client.event("breakpoint");
        assert_eq!(rebound["breakpoint"]["verified"], true);
        assert_eq!(rebound["breakpoint"]["line"], ORIGINAL_LINE);
        assert_eq!(rebound["breakpoint"]["id"], breakpoint[0]["id"]);
        assert_eq!(client.event("stopped")["reason"], "breakpoint");
        let new = frame(&mut client, ORIGINAL_LINE);
        assert_eq!(variable(&mut client, &new, "Instance (this)", "counter"), "2");
        let moved = client.breakpoints(&b, &[MOVED_LINE]);
        assert_eq!(moved[0]["verified"], true);
        assert_eq!(moved[0]["line"], MOVED_LINE);
        client.resume("continue");
        assert_eq!(client.event("stopped")["reason"], "breakpoint");
        let marker = frame(&mut client, MOVED_LINE);
        assert_eq!(variable(&mut client, &marker, "Locals", "activeRevision"), "2");
        assert_eq!(variable(&mut client, &marker, "Locals", "sharedDelta"), "10");
        client.breakpoints(&b, &[]);
        client.resume("continue");
        client.request("disconnect", json!({}));
        Some(json!({"stepped": stepped, "rebound": rebound, "new_frame": new, "moved_marker": marker, "activeRevision": 2, "sharedDelta": 10}))
    });

    attached.recv_timeout(DAP_DEADLINE).unwrap();
    replay.play();
    let ticket = me_script::script_reload_watch(&replay.app.world).unwrap();
    replay.tick_with(|state, site| dap::keep_alive_with(state, site, |_| {}));
    report.checkpoint(&mut replay, "cold_rev1_f1");
    let generations = replay.generations();
    replay.quiet();
    baseline.send(()).unwrap();
    replay.tick_with(|state, site| dap::keep_alive_with(state, site, |state| {
        if requested.load(Ordering::Acquire) && state.code.hot_reload.has_queued_observation() {
            assert_eq!(state.code.debugger.reload_gate(), Some(me_script::ScriptReloadGate::DebuggerPaused));
            queued.store(true, Ordering::Release);
        }
    }));
    report.write(json!({"case": replay.case, "checkpoint": "dap-pending", "observation": observed.recv_timeout(DAP_DEADLINE).unwrap(), "generation": generations, "commits": 0}));

    if stop {
        assert!(client.join().unwrap().is_none());
        assert!(!replay.state.is_playing);
        assert!(ticket.next_observation().is_none() && replay.status().is_empty());
        assert!(!replay.logs("HR life ").iter().any(|line| line.contains("rev=2")), "unexpected candidate lifecycle before Stop");
        let restored = snapshot(&mut replay);
        report.write(json!({"case": replay.case, "checkpoint": "stop-restored", "author": restored, "commits": 0}));
        assert_eq!(restored, authored);
        replay.play();
        assert_ne!(me_script::script_reload_watch(&replay.app.world).unwrap().session, ticket.session);
        replay.tick();
        report.checkpoint(&mut replay, "replay_rev2_f1");
        for (name, revision) in [("A", 2), ("B", 2), ("U", 1)] {
            assert_eq!(replay.logs(&format!("HR life {name} ")).iter().filter(|line| line.ends_with(&format!("rev={revision} Awake counter=0"))).count(), 1);
        }
    } else {
        report.checkpoint(&mut replay, "initial_f2");
        assert_eq!(replay.generations(), generations);
        let pending = replay.pending();
        replay.tick_with(|state, site| dap::keep_alive_with(state, site, |_| {}));
        report.checkpoint(&mut replay, "applied_f3");
        let current = applied(&mut replay, generations, &pending, 3, false);
        let dap = client.join().unwrap().unwrap();
        report.write(json!({"case": replay.case, "checkpoint": "dap-rebound", "commits": 1, "dap": dap, "generations": current}));
        replay.tick();
        assert_eq!(replay.generations(), current, "F4 must not republish the same revision");
    }
    replay.state.exit_play_mode(&mut replay.app);
}

fn frame(client: &mut Client, line: u32) -> Value {
    let frame = client.frames()[0].clone();
    assert_eq!(frame["line"], line, "{frame}");
    assert!(frame["source"]["path"].as_str().is_some_and(|file| file.ends_with("B.ts")), "{frame}");
    assert!(frame["name"].as_str().is_some_and(|name| name.contains("onFixedUpdate")), "{frame}");
    frame
}

fn variable(client: &mut Client, frame: &Value, scope: &str, name: &str) -> String {
    let scopes = client.scopes(frame);
    let reference = &scopes.as_array().unwrap().iter().find(|row| row["name"] == scope).unwrap()["variablesReference"];
    let vars = client.vars(reference);
    vars.as_array().unwrap().iter().find(|row| row["name"] == name).unwrap_or_else(|| panic!("missing {scope}.{name} in {vars}")).get("value").and_then(Value::as_str).unwrap().to_owned()
}

fn author_state(replay: &mut Replay) -> Value {
    let camera = replay.entity("Camera").to_bits();
    replay.app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| {
        for name in ["Authored Camera", "Undone Camera"] {
            log.apply(world, TransactionBatch { label: name.into(), ops: vec![SceneOp::SetName { entity_bits: camera, name: name.into() }] }).unwrap();
        }
        log.undo(world).unwrap();
    });
    replay.state.scene_dirty = true;
    let authored = snapshot(replay);
    assert_eq!(authored["position"], json!([0.0, 0.0, 0.0]));
    assert_eq!(authored["speeds"], json!([7.0, 7.0, 7.0]));
    assert_eq!(authored["selected"], "A");
    assert_eq!(authored["dirty"], true);
    assert_eq!(authored["camera_name"], "Authored Camera");
    assert_eq!(authored["undo"].as_array().unwrap().len(), 1);
    assert_eq!(authored["redo"].as_array().unwrap().len(), 1);
    authored
}

fn snapshot(replay: &mut Replay) -> Value {
    let position = replay.position();
    let speeds = SLOTS.map(|(name, _)| replay.speed(name));
    let selected = replay.state.selected.and_then(|entity| replay.app.world.get::<SceneName>(entity)).map(|name| &name.0);
    let history = replay.app.world.resource::<TransactionLog>();
    let camera_name = replay.app.world.iter_entities().filter_map(|entity| entity.get::<SceneName>()).find(|name| name.0.ends_with("Camera")).map(|name| &name.0);
    json!({"position": position, "speeds": speeds, "selected": selected, "dirty": replay.state.scene_dirty,
        "undo": history.undo_labels(), "redo": history.redo_labels(), "camera_name": camera_name})
}
