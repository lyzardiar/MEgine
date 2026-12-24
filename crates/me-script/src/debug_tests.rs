use super::*;
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{LocalTransform, SceneActive};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::{Arc, atomic::{AtomicUsize, Ordering}}, thread, time::{Duration, Instant}};

const MAIN: &str = "assets/DebugMover.ts";
const HELPER: &str = "assets/MathHelper.js";

const DRIVER: &str = "import { clampStep } from './MathHelper.js';
export default {
  speed: 30,
  frame: 0,
  onUpdate(ctx) {
    // TypeScript-only declaration stripped upstream.
    this.frame += 1;
    const raw = this.speed / 60;
    const applied = clampStep(raw, 0.25);
    const stats = { frame: this.frame, appliedDelta: applied, get trap() { ctx.setPosition([99,0,0]); return 0; } };
    const data = new Float32Array(305);
    data[101] = applied;
    const map = new Map([[1, stats]]);
    const proxy = new Proxy({}, {getOwnPropertyDescriptor() { ctx.setPosition([88,0,0]); return undefined; }});
    ctx.setPosition([applied * this.frame,0,0]);
  }
};
";
const CLAMP: &str = "export function clampStep(raw, max) {
  const clamped = Math.min(raw, max);
  return clamped;
}
";

struct MemoryLoader(HashMap<&'static str, &'static str>);
impl ScriptSourceLoader for MemoryLoader {
    fn load(&self, _: Option<AssetGuid>, rel: &str) -> Result<LoadedScriptModule, ScriptError> {
        let source = self.0.get(rel).ok_or_else(|| ScriptFault::new(ScriptFaultKind::ScriptAssetMissing, rel, "test module missing"))?;
        Ok(LoadedScriptModule {
            module_specifier: rel.into(), executable_js: (*source).into(),
            source_map_v3: (rel == MAIN).then(|| r#"{"version":3,"sources":["DebugMover.ts"],"names":[],"mappings":"AAUA"}"#.into()),
            content_blake3: *blake3::hash(source.as_bytes()).as_bytes(),
        })
    }
}

struct Mapped;
impl StackFrameMapper for Mapped {
    fn map_location(&self, path: &str, line: u32, col: u32) -> SourceLocation {
        SourceLocation { script_path: path.into(), line: if path == MAIN { line + 10 } else { line }, col }
    }

    fn map_module_location(&self, module: &LoadedScriptModule, line: u32, col: u32) -> SourceLocation {
        if module.module_specifier == MAIN {
            assert!(module.source_map_v3.as_deref().unwrap().contains("AAUA"));
        }
        self.map_location(&module.module_specifier, line, col)
    }
}

struct Client { wire: DebugClient, next: u64 }
impl Client {
    fn new(wire: DebugClient) -> Self { Self { wire, next: 1 } }
    fn event(&self) -> ScriptDebugEvent {
        self.wire.events.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|error| panic!("debug event: {error}"))
    }
    fn send(&mut self, command: ScriptDebugCommand) -> u64 {
        let id = self.next;
        self.next += 1;
        self.wire.requests.send(DebugRequest { id, command }).unwrap();
        id
    }
    fn result(&self, id: u64) -> Result<DebugResponse, String> {
        loop {
            match self.event() {
                ScriptDebugEvent::Response { id: got, result } => { assert_eq!(id, got); return result; }
                ScriptDebugEvent::Stopped(stop) => panic!("unexpected stop waiting for response {id}: {stop:?}"),
                _ => {}
            }
        }
    }
    fn call(&mut self, command: ScriptDebugCommand) -> DebugResponse {
        let id = self.send(command);
        self.result(id).unwrap_or_else(|err| panic!("response {id}: {err}"))
    }
    fn stop(&self, path: &str, line: u32, reason: DebugStopReason) -> DebugStop {
        loop {
            if let ScriptDebugEvent::Stopped(stop) = self.event() {
                assert_eq!((&*stop.location.script_path, stop.location.line, stop.reason), (path, line, reason));
                assert!(stop.location.col > 0);
                assert!(stop.hit_at <= Instant::now());
                return stop;
            }
        }
    }
    fn stack(&mut self) -> Vec<DebugStackFrame> {
        let DebugResponse::StackTrace { frames, total } = self.call(ScriptDebugCommand::StackTrace { start: 0, count: None }) else { panic!() };
        assert_eq!(total, frames.len());
        frames
    }
    fn scopes(&mut self, frame: DebugFrameId) -> Vec<DebugScope> {
        let DebugResponse::Scopes(scopes) = self.call(ScriptDebugCommand::Scopes { frame }) else { panic!() };
        scopes
    }
    fn values(&mut self, reference: u64, start: usize, count: Option<usize>) -> Vec<DebugVariable> {
        let DebugResponse::Variables(values) = self.call(ScriptDebugCommand::Variables { reference, start, count }) else { panic!() };
        values
    }
    fn locals(&mut self, frame: DebugFrameId) -> Vec<DebugVariable> {
        let locals = self.scopes(frame)[0].variables_reference;
        self.values(locals, 0, None)
    }
    fn evaluate(&mut self, frame: DebugFrameId, expression: &str) -> Result<DebugVariable, String> {
        let id = self.send(ScriptDebugCommand::Evaluate { frame, expression: expression.into() });
        self.result(id).map(|response| match response { DebugResponse::Evaluated(value) => value, _ => panic!() })
    }
    fn resume(&mut self, action: DebugResumeAction) { self.call(ScriptDebugCommand::Resume(action)); }
    fn breakpoints(&mut self, path: &str, lines: &[u32]) -> Vec<DebugBreakpointBinding> {
        let DebugResponse::Breakpoints(bindings) = self.call(breakpoints(path, lines)) else { panic!() };
        bindings
    }
}

fn breakpoints(path: &str, lines: &[u32]) -> ScriptDebugCommand {
    ScriptDebugCommand::SetBreakpoints { path: path.into(), breakpoints: lines.iter().map(|line| DebugBreakpoint { line: *line, ..Default::default() }).collect() }
}

fn value<'a>(values: &'a [DebugVariable], name: &str) -> &'a DebugVariable {
    values.iter().find(|var| var.name == name).unwrap_or_else(|| panic!("missing {name}: {values:?}"))
}

fn play(source: &'static str, hook: ScriptDebugChannelHook, mapper: Option<Rc<dyn StackFrameMapper>>) -> (App, Entity) {
    let mut app = App::new();
    let entity = app.world.spawn((LocalTransform::default(), SceneActive::default(), ScriptComponents { slots: vec![ScriptSlot {
        slot_id: 1, script_path: MAIN.into(), ..Default::default()
    }], ..Default::default() })).id();
    let mut options = ScriptSessionOptions::editor(".", None);
    options.loader = Some(Arc::new(MemoryLoader(HashMap::from([(MAIN, source), (HELPER, CLAMP)]))));
    options.stack_mapper = mapper;
    options.debug_hook = Some(Rc::new(RefCell::new(hook)));
    begin_play_session(&mut app.world, options).unwrap();
    assert_eq!(app.world.non_send::<ScriptHost>().vm.execution_mode(), VmExecutionMode::DebugInstrumented);
    (app, entity)
}

fn x(app: &App, entity: Entity) -> f32 { app.world.get::<LocalTransform>(entity).unwrap().translation[0] }

#[test]
fn debug_cross_module_steps_scopes_safe_pages_and_pause_budget() {
    let (transport, wire) = script_debug_channel();
    let beats = Arc::new(AtomicUsize::new(0));
    let count = beats.clone();
    let observed = beats.clone();
    let hook = ScriptDebugChannelHook::new(transport).with_keep_alive(move |_| { count.fetch_add(1, Ordering::Relaxed); None });
    let mut client = Client::new(wire);
    client.send(breakpoints(MAIN, &[16, 19, 26]));
    let driver = thread::spawn(move || {
        let DebugResponse::Breakpoints(pending) = client.result(1).unwrap() else { panic!() };
        assert!(pending.iter().all(|b| b.site_id.is_none()));
        loop {
            if let ScriptDebugEvent::BreakpointsChanged { bindings, .. } = client.event() {
                assert_eq!(bindings[0].location.as_ref().unwrap().line, 17);
                assert_eq!(bindings[1].location.as_ref().unwrap().line, 19);
                assert!(bindings[2].site_id.is_none());
                break;
            }
        }
        client.stop(MAIN, 17, DebugStopReason::Breakpoint);
        let frame = client.stack().pop().unwrap().id;
        let scopes = client.scopes(frame);
        let values = client.values(scopes[0].variables_reference, 0, None);
        assert_eq!(value(&values, "raw").value, "<uninitialized (TDZ)>");
        let instance = client.values(scopes[1].variables_reference, 0, None);
        assert_eq!(value(&instance, "speed").value, "30");
        assert_eq!(value(&instance, "frame").value, "0");
        let global = client.values(scopes[2].variables_reference, 0, None);
        assert!(value(&global, "ME").variables_reference.is_some());
        assert!(value(&global, "time").variables_reference.is_some());
        client.resume(DebugResumeAction::Continue);

        client.stop(MAIN, 19, DebugStopReason::Breakpoint);
        let before_call = client.stack()[0].id;
        assert_eq!(value(&client.locals(before_call), "raw").value, "0.5");
        client.resume(DebugResumeAction::StepInto);

        client.stop(HELPER, 2, DebugStopReason::Step);
        let frames = client.stack();
        assert_eq!(frames.iter().map(|frame| (frame.name.as_str(), frame.location.line)).collect::<Vec<_>>(), [("clampStep", 2), ("onUpdate", 19)]);
        assert!(client.evaluate(before_call, "raw").unwrap_err().contains("Unknown stack frame"));
        assert_eq!(value(&client.locals(frames[0].id), "clamped").value, "<uninitialized (TDZ)>");
        assert_eq!(value(&client.locals(frames[1].id), "raw").value, "0.5");
        assert_eq!(client.evaluate(frames[1].id, "this.frame").unwrap().value, "1");
        client.resume(DebugResumeAction::StepOver);

        client.stop(HELPER, 3, DebugStopReason::Step);
        let frame = client.stack()[0].id;
        assert_eq!(value(&client.locals(frame), "clamped").value, "0.25");
        client.resume(DebugResumeAction::StepOut);

        client.stop(MAIN, 20, DebugStopReason::Step);
        let frame = client.stack()[0].id;
        assert_eq!(value(&client.locals(frame), "applied").value, "0.25");
        client.breakpoints(MAIN, &[25]);
        client.resume(DebugResumeAction::Continue);

        let stopped = client.stop(MAIN, 25, DebugStopReason::Breakpoint);
        let frame = client.stack()[0].id;
        let values = client.locals(frame);
        let stats = value(&values, "stats").variables_reference.unwrap();
        let props = client.values(stats, 0, None);
        assert_eq!(value(&props, "appliedDelta").value, "0.25");
        assert_eq!(value(&props, "trap").value, "<accessor>");
        let data = value(&values, "data");
        assert_eq!(data.indexed_variables, Some(305));
        let page = client.values(data.variables_reference.unwrap(), 100, None);
        assert_eq!(page.len(), 100);
        assert_eq!(page[1].value, "0.25");
        assert_eq!(page[1].name, "101");
        let map = value(&values, "map");
        assert_eq!(map.indexed_variables, Some(1));
        let entries = client.values(map.variables_reference.unwrap(), 0, Some(1));
        assert_eq!(entries[0].indexed_variables, Some(2));
        assert_eq!(value(&values, "proxy").value, "<proxy>");
        assert_eq!(client.evaluate(frame, "stats.appliedDelta * 4").unwrap().value, "1");
        assert_eq!(client.evaluate(frame, "ctx.setPosition([99,0,0])").unwrap_err(), "Error: World mutation is disabled during debugger evaluation");
        for expression in ["this.frame = 10", "stats.trap", "proxy.anything", "stats + 1"] {
            assert!(client.evaluate(frame, expression).is_err(), "{expression}");
        }
        let start = Instant::now();
        assert_eq!(client.evaluate(frame, "while (true) {}").unwrap_err(), "Debugger evaluation timed out");
        let eval_elapsed = start.elapsed();
        assert!(eval_elapsed >= Duration::from_millis(25));
        assert_eq!(client.evaluate(frame, "data[101]").unwrap().value, "0.25");
        println!("debugger evaluation interrupted after {:.2} ms; the same frame remains readable", eval_elapsed.as_secs_f64() * 1000.0);
        // A 16 ms timeout can take two timer ticks on Windows. Check actual
        // progress during this pause instead of assuming a fixed scheduling rate.
        let start_count = observed.load(Ordering::Relaxed);
        let deadline = Instant::now() + Duration::from_secs(2);
        thread::sleep(Duration::from_millis(250));
        while observed.load(Ordering::Relaxed) - start_count < 10 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let during_pause = observed.load(Ordering::Relaxed) - start_count;
        assert!(stopped.hit_at.elapsed() >= Duration::from_millis(250));
        client.breakpoints(MAIN, &[]);
        client.resume(DebugResumeAction::Continue);
        assert!(during_pause >= 10, "only {during_pause} keep-alives during the final pause");
    });
    let (mut app, entity) = play(DRIVER, hook, Some(Rc::new(Mapped)));
    script_update_system(&mut app.world);
    driver.join().unwrap();
    let heartbeats = beats.load(Ordering::Relaxed);
    assert!(heartbeats >= 10);
    println!("debugger keep-alive called {heartbeats} times while paused");
    assert_eq!(x(&app, entity), 0.25);
    assert!(app.world.non_send_mut::<ScriptHost>().drain_logs().is_empty());
}

#[test]
fn debug_conditions_throw_modes_pause_and_disconnect() {
    const SOURCE: &str = "export default {
  onUpdate(ctx) {
    for (let i = 0; i < 4; ++i) {
      ctx.setPosition([i,0,0]);
    }
    try { throw new Error('caught'); } catch (error) { const handled = error; }
    debugger;
    ctx.setPosition([8,0,0]);
  }
};";
    let (transport, wire) = script_debug_channel();
    let hook = ScriptDebugChannelHook::new(transport);
    let mut client = Client::new(wire);
    client.send(ScriptDebugCommand::SetExceptionBreakpoints(DebugExceptionMode::Uncaught));
    client.send(ScriptDebugCommand::SetBreakpoints { path: MAIN.into(), breakpoints: vec![DebugBreakpoint {
        line: 4, condition: Some("i === 2".into()), hit_condition: Some(DebugHitCondition::AtLeast(2)), ..Default::default()
    }] });
    let (ready, ready_rx) = std::sync::mpsc::channel();
    let driver = thread::spawn(move || {
        client.result(1).unwrap();
        client.result(2).unwrap();
        client.stop(MAIN, 4, DebugStopReason::Breakpoint);
        let frame = client.stack()[0].id;
        assert_eq!(value(&client.locals(frame), "i").value, "2");
        client.call(ScriptDebugCommand::SetExceptionBreakpoints(DebugExceptionMode::All));
        client.resume(DebugResumeAction::Continue);
        let error = client.stop(MAIN, 6, DebugStopReason::Exception);
        assert_eq!(error.exception.as_deref(), Some("caught"));
        assert!(!error.uncaught);
        client.resume(DebugResumeAction::Continue);
        client.stop(MAIN, 7, DebugStopReason::Debugger);
        client.resume(DebugResumeAction::Continue);
        let request = client.send(ScriptDebugCommand::Pause);
        ready.send(()).unwrap();
        client.result(request).unwrap();
        client.stop(MAIN, 3, DebugStopReason::Pause);
        // Dropping the sender models EOF without an explicit disconnect packet.
    });
    let (mut app, entity) = play(SOURCE, hook, None);
    script_update_system(&mut app.world);
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    script_update_system(&mut app.world);
    driver.join().unwrap();
    script_update_system(&mut app.world);
    assert_eq!(x(&app, entity), 8.0);
    assert!(!app.world.non_send::<ScriptHost>().debugger_stopped());
}

#[test]
fn debug_stop_discards_staged_writes_and_skips_catch_finally_and_hooks() {
    const SOURCE: &str = "export default {
  onUpdate(ctx) {
    ctx.setPosition([1,0,0]);
    try { debugger; globalThis.afterStop = 2; ctx.setPosition([2,0,0]); } catch (_) { globalThis.afterStop = 3; ctx.setPosition([3,0,0]); }
    finally { globalThis.afterStop = 4; ctx.setPosition([4,0,0]); }
  },
  onDisable(ctx) { ctx.setPosition([5,0,0]); },
  onDestroy(ctx) { ctx.setPosition([6,0,0]); },
};";
    let (transport, wire) = script_debug_channel();
    let hook = ScriptDebugChannelHook::new(transport);
    let (mut app, entity) = play(SOURCE, hook, None);
    let later = app.world.spawn((LocalTransform::default(), SceneActive::default(), ScriptComponents { slots: vec![ScriptSlot {
        slot_id: 2, script_path: MAIN.into(), ..Default::default()
    }], ..Default::default() })).id();
    let client = Client::new(wire);
    let driver = thread::spawn(move || {
        client.stop(MAIN, 4, DebugStopReason::Debugger);
        let mut client = client;
        let start = Instant::now();
        client.call(ScriptDebugCommand::Stop);
        loop { if let ScriptDebugEvent::SessionStopped = client.event() { break; } }
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_millis(50));
        println!("debugger Stop unwound QuickJS after {:.2} ms", elapsed.as_secs_f64() * 1000.0);
    });
    script_update_system(&mut app.world);
    driver.join().unwrap();
    let host = app.world.non_send::<ScriptHost>();
    assert!(host.debugger_stopped());
    assert!(host.vm.context().with(|ctx| ctx.globals().get::<_, rquickjs::Value>("afterStop").unwrap().is_undefined()));
    assert_eq!(x(&app, entity), 0.0);
    assert_eq!(x(&app, later), 0.0);
    assert!(app.world.non_send_mut::<ScriptHost>().drain_logs().is_empty());
    end_play_session(&mut app.world);
    assert_eq!(x(&app, entity), 0.0);
    assert_eq!(x(&app, later), 0.0);
    assert_eq!(app.world.non_send::<ScriptHost>().vm.execution_mode(), VmExecutionMode::Uninstrumented);
}


#[test]
fn debug_pause_arrives_during_running_javascript() {
    const SOURCE: &str = "export default {
  onUpdate() {
    debugger;
    while (true) { ; }
  }
};";
    let (transport, wire) = script_debug_channel();
    let hook = ScriptDebugChannelHook::new(transport);
    let mut client = Client::new(wire);
    let driver = thread::spawn(move || {
        let first = client.stop(MAIN, 3, DebugStopReason::Debugger);
        client.resume(DebugResumeAction::Continue);
        loop {
            if let ScriptDebugEvent::Resumed { pause_id, .. } = client.event() {
                assert_eq!(pause_id, first.pause_id);
                break;
            }
        }
        client.call(ScriptDebugCommand::Pause);
        client.stop(MAIN, 4, DebugStopReason::Pause);
        client.call(ScriptDebugCommand::Stop);
    });
    let (mut app, _) = play(SOURCE, hook, None);
    script_update_system(&mut app.world);
    driver.join().unwrap();
    assert!(app.world.non_send::<ScriptHost>().debugger_stopped());
}

#[test]
fn debug_player_keeps_uninstrumented_mode_even_with_a_hook() {
    const SOURCE: &str = "export default { onUpdate(ctx) { debugger; ctx.setPosition([9,0,0]); } };";
    let (transport, client) = script_debug_channel();
    let mut app = App::new();
    let entity = app.world.spawn((LocalTransform::default(), SceneActive::default(), ScriptComponents { slots: vec![ScriptSlot {
        slot_id: 1, script_path: MAIN.into(), ..Default::default()
    }], ..Default::default() })).id();
    let mut options = ScriptSessionOptions::player(".", None);
    options.loader = Some(Arc::new(MemoryLoader(HashMap::from([(MAIN, SOURCE)]))));
    options.debug_hook = Some(Rc::new(RefCell::new(ScriptDebugChannelHook::new(transport))));
    begin_play_session(&mut app.world, options).unwrap();
    script_update_system(&mut app.world);
    assert_eq!(app.world.non_send::<ScriptHost>().vm.execution_mode(), VmExecutionMode::Uninstrumented);
    assert_eq!(x(&app, entity), 9.0);
    assert!(client.events.try_recv().is_err());
}

#[test]
fn debug_watchdog_and_uncaught_exception_keep_transaction_semantics() {
    const SOURCE: &str = "export default { onUpdate(ctx) { ctx.setPosition([42,0,0]); while(true) {} } };";
    let (transport, _wire) = script_debug_channel();
    let (mut app, entity) = play(SOURCE, ScriptDebugChannelHook::new(transport), None);
    let start = Instant::now();
    script_update_system(&mut app.world);
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_millis(50));
    println!("execution watchdog interrupted after {:.2} ms", elapsed.as_secs_f64() * 1000.0);
    assert_eq!(x(&app, entity), 0.0);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert_eq!(logs[0].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));

    const THROW: &str = "export default {
  onUpdate(ctx) {
    ctx.setPosition([7,0,0]);
    bad();
  }
};
function bad() {
  const info = 3;
  throw new Error('bad');
}";
    let (transport, wire) = script_debug_channel();
    let hook = ScriptDebugChannelHook::new(transport);
    let mut client = Client::new(wire);
    client.send(ScriptDebugCommand::SetExceptionBreakpoints(DebugExceptionMode::Uncaught));
    let driver = thread::spawn(move || {
        client.result(1).unwrap();
        let stop = client.stop(MAIN, 9, DebugStopReason::Exception);
        assert!(stop.uncaught);
        assert_eq!(stop.exception.as_deref(), Some("bad"));
        let frames = client.stack();
        assert_eq!(frames.len(), 2);
        assert_eq!(value(&client.locals(frames[0].id), "info").value, "3");
        client.resume(DebugResumeAction::Continue);
    });
    let (mut app, entity) = play(THROW, hook, None);
    script_update_system(&mut app.world);
    driver.join().unwrap();
    assert_eq!(x(&app, entity), 0.0);
    assert_eq!(app.world.non_send_mut::<ScriptHost>().drain_logs()[0].fault_kind, Some(ScriptFaultKind::RuntimeException));
}
