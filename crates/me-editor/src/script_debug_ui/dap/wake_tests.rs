use super::*;
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn debugger_bridge_retains_and_coalesces_wakes_before_wait() {
    let (wake, notified) = bridge_wake();
    assert_eq!(notified.try_recv(), Err(mpsc::TryRecvError::Empty));
    wake();
    wake();
    notified.recv_timeout(DEADLINE).unwrap();
    assert_eq!(notified.try_recv(), Err(mpsc::TryRecvError::Empty));
}

#[test]
fn debugger_bridge_wakes_for_idle_play_and_service_shutdown() {
    let (go, run) = mpsc::sync_channel(0);
    let (progress, done) = mpsc::channel();
    let worker = thread::spawn(move || {
        let service = bind(Path::new("."), 0).unwrap();
        progress.send(()).unwrap();
        run.recv().unwrap();
        let options = service.configure(ScriptSessionOptions::editor(".", None), Rc::default());
        assert!(options.debug_hook.is_some());
        service.on_play(true);
        service.on_play(false);
        progress.send(()).unwrap();
        run.recv().unwrap();
        drop(service);
        progress.send(()).unwrap();
    });
    done.recv_timeout(DEADLINE).unwrap();
    thread::sleep(Duration::from_millis(20));
    // Send separate commands after the Bridge has had a chance to return to its wait.
    go.send(()).unwrap();
    done.recv_timeout(DEADLINE).expect("Play Prepare woke the Bridge");
    thread::sleep(Duration::from_millis(20));
    go.send(()).unwrap();
    done.recv_timeout(DEADLINE).expect("Shutdown woke and joined the Bridge");
    worker.join().unwrap();
}

#[test]
fn debugger_bridge_wakes_when_idle_engine_sender_closes() {
    let (wake, notified) = bridge_wake();
    let (mut server, endpoint) = dap::DapServer::start_with_wake(0, wake).unwrap();
    let (_play, changes) = mpsc::channel();
    let (done, finished) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut bridge = Bridge::new(PathBuf::from("."), endpoint, Arc::default());
        bridge.run(changes, notified);
        done.send(()).unwrap();
    });
    thread::sleep(Duration::from_millis(20));
    server.stop();
    finished.recv_timeout(DEADLINE).expect("Engine closure woke the Bridge");
    worker.join().unwrap();
}

#[test]
fn debugger_bridge_keeps_preview_until_module_binding() {
    let (_server, endpoint) = dap::DapServer::start_with_wake(0, bridge_wake().0).unwrap();
    let mut bridge = Bridge::new(PathBuf::from("."), endpoint, Arc::default());
    let path = "assets/Breakpoint.js";
    let requested = DebugBreakpoint { line: 1, ..Default::default() };
    let point = Point { id: 1, point: requested.clone(), error: None };
    bridge.points.insert(path.into(), vec![point.clone()]);
    bridge.local_points.insert(path.into(), vec![requested.clone()]);

    let source = me_script::LoadedScriptModule { module_specifier: path.into(), executable_js: "function run() {\n  let value = 1;\n}".into(), source_map_v3: None, content_blake3: [0; 32] };
    let module = rewrite_script_module(&source, None, 1).unwrap().module;
    let site = module.resolve(requested.line, requested.column).unwrap();
    assert_eq!(site.location.line, 2);
    let bound = DebugBreakpointBinding { requested: requested.clone(), site_id: Some(site.id), location: Some(site.location.clone()), message: None };
    let preview = DebugBreakpointBinding { site_id: None, ..bound.clone() };
    assert!(bridge.bindings(path, &[point], &[preview])[0].verified);
    let waiting = DebugBreakpointBinding { requested, site_id: None, location: None, message: Some("Module has not been declared yet".into()) };
    let response = |id, binding| ScriptDebugEvent::Response { id, result: Ok(DebugResponse::Breakpoints(vec![binding])) };

    bridge.pending_points.insert(1, path.into());
    bridge.vm_event(response(1, waiting.clone()));
    assert!(bridge.pending_points.is_empty());
    assert_eq!(bridge.status.lock().unwrap().client.breakpoints, 1);
    assert!(!bridge.status.lock().unwrap().local_bindings.contains_key(path));

    bridge.pending_points.insert(2, path.into());
    bridge.vm_event(ScriptDebugEvent::ModuleDeclared(Arc::new(module)));
    bridge.vm_event(response(2, bound.clone()));
    assert_eq!(bridge.site_points[path][&bound.site_id.unwrap()], vec![1]);
    assert_eq!(bridge.status.lock().unwrap().local_bindings[path], vec![bound]);

    bridge.vm_event(ScriptDebugEvent::ModuleRemoved { path: path.into() });
    bridge.vm_event(ScriptDebugEvent::BreakpointsChanged { path: path.into(), bindings: vec![waiting.clone()] });
    assert_eq!(bridge.status.lock().unwrap().client.breakpoints, 0);
    assert_eq!(bridge.status.lock().unwrap().local_bindings[path], vec![waiting]);
    assert!(!bridge.site_points.contains_key(path));
}
