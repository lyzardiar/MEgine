use me_script_dap::*;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(3);
const SOURCE: &str = "C:/mengine/场景/DebugMover.ts";

struct Client {
    socket: BufReader<TcpStream>,
    next_request: u64,
    next_message: u64,
}

impl Client {
    fn connect(server: &DapServer) -> Self {
        let stream = TcpStream::connect(server.local_addr()).unwrap();
        stream.set_nodelay(true).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        stream.set_write_timeout(Some(WAIT)).unwrap();
        Self { socket: BufReader::new(stream), next_request: 1, next_message: 1 }
    }

    fn packet(&mut self, command: &str, arguments: Value) -> (u64, Vec<u8>) {
        let seq = self.next_request;
        self.next_request += 1;
        let body = serde_json::to_vec(&json!({ "type": "request", "seq": seq, "command": command, "arguments": arguments })).unwrap();
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend(body);
        (seq, frame)
    }

    fn write(&mut self, bytes: &[u8]) {
        self.socket.get_mut().write_all(bytes).unwrap();
    }

    fn request(&mut self, command: &str, args: Value) -> u64 {
        let (seq, bytes) = self.packet(command, args);
        self.write(&bytes);
        seq
    }

    fn read(&mut self) -> Value {
        let mut header = String::new();
        self.socket.read_line(&mut header).unwrap();
        let length = header.strip_prefix("Content-Length: ").unwrap_or_else(|| panic!("missing DAP header: {header:?}")).trim().parse().unwrap();
        header.clear();
        self.socket.read_line(&mut header).unwrap();
        assert_eq!(header, "\r\n");
        let mut bytes = vec![0; length];
        self.socket.read_exact(&mut bytes).unwrap();
        let message: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(message["seq"], self.next_message);
        self.next_message += 1;
        message
    }

    fn reply(&mut self, seq: u64, command: &str, success: bool) -> Value {
        let reply = self.read();
        assert_eq!(reply["type"], "response");
        assert_eq!(reply["request_seq"], seq);
        assert_eq!(reply["command"], command);
        assert_eq!(reply["success"], success, "{reply}");
        reply
    }

    fn event(&mut self, event: &str) -> Value {
        let packet = self.read();
        assert_eq!(packet["type"], "event");
        assert_eq!(packet["event"], event);
        packet["body"].clone()
    }

    fn closed(&mut self) {
        match self.socket.read(&mut [0]) {
            Ok(0) => {}
            Err(err) if matches!(err.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted) => {}
            other => panic!("expected a closed socket, got {other:?}"),
        }
    }
}

fn receive(engine: &EngineEndpoint) -> EngineMessage {
    engine.recv_timeout(WAIT).unwrap()
}

fn attach(client: &mut Client, engine: &EngineEndpoint) -> SessionId {
    let (init, bytes) = client.packet("initialize", json!({
        "adapterID": "mengine-js", "clientName": "Fake VS Code · 调试器", "linesStartAt1": true, "columnsStartAt1": true, "pathFormat": "path"
    }));
    let (attach, attach_bytes) = client.packet("attach", json!({ "localRoot": "C:/mengine" }));
    let split = bytes.len() - 7;
    client.write(&bytes[..split.min(12)]);
    thread::sleep(Duration::from_millis(15));
    client.write(&bytes[split.min(12)..split]);
    thread::sleep(Duration::from_millis(15));
    client.write(&[&bytes[split..], &attach_bytes].concat());
    let reply = client.reply(init, "initialize", true);
    assert_eq!(reply["body"]["supportsConditionalBreakpoints"], true);
    assert_eq!(reply["body"]["supportsTerminateRequest"], true);
    assert_eq!(reply["body"]["supportsConfigurationDoneRequest"], true);
    client.reply(attach, "attach", true);
    client.event("initialized");
    match receive(engine) {
        EngineMessage::ClientAttached { session, client_name, local_root } => {
            assert_eq!(client_name.as_deref(), Some("Fake VS Code · 调试器"));
            assert_eq!(local_root.as_deref(), Some("C:/mengine"));
            session
        }
        value => panic!("unexpected engine message: {value:?}"),
    }
}

fn configure(client: &mut Client, engine: &EngineEndpoint, session: SessionId) {
    let seq = client.request("configurationDone", json!({}));
    client.reply(seq, "configurationDone", true);
    assert!(matches!(receive(engine), EngineMessage::ClientConfigured { session: id } if id == session));
}

fn request(engine: &EngineEndpoint, session: SessionId) -> (RequestId, Request) {
    match receive(engine) {
        EngineMessage::Request { id, command } => {
            assert_eq!(id.session(), session);
            (id, command)
        }
        value => panic!("unexpected engine message: {value:?}"),
    }
}

fn detached(engine: &EngineEndpoint, session: SessionId, reason: DisconnectReason) {
    assert!(matches!(receive(engine), EngineMessage::ClientDisconnected { session: id, reason: why } if id == session && why == reason));
}

fn stopped(reason: StopReason) -> DebugEvent {
    DebugEvent::Stopped { reason, description: None, hit_breakpoint_ids: vec![7] }
}

#[test]
fn fake_engine_breakpoints_frames_variables_and_execution_lifecycle() {
    let (server, engine) = DapServer::start(0).unwrap();
    let mut client = Client::connect(&server);
    let session = attach(&mut client, &engine);
    let seq = client.request("setExceptionBreakpoints", json!({ "filters": ["all", "uncaught"] }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::SetExceptionBreakpoints { filters } if filters == [ExceptionFilter::All, ExceptionFilter::Uncaught]));
    engine.respond(id, Ok(Response::Ack)).unwrap();
    client.reply(seq, "setExceptionBreakpoints", true);

    let seq = client.request("setBreakpoints", json!({
        "source": { "path": SOURCE },
        "breakpoints": [{ "line": 18, "condition": "this.frameCount > 2" }, { "line": 21 }]
    }));
    let (id, command) = request(&engine, session);
    let Request::SetBreakpoints { source, breakpoints } = command else { panic!("{command:?}") };
    assert_eq!(source.path, SOURCE);
    assert_eq!(breakpoints[0].condition.as_deref(), Some("this.frameCount > 2"));
    assert_eq!(breakpoints.iter().map(|point| point.line).collect::<Vec<_>>(), [18, 21]);
    let mut breakpoint = Breakpoint { id: Some(7), line: Some(18), source: Some(source.clone()), ..Default::default() };
    engine.respond(id, Ok(Response::Breakpoints(vec![breakpoint.clone(), Breakpoint { line: Some(21), ..Default::default() }]))).unwrap();
    assert_eq!(client.reply(seq, "setBreakpoints", true)["body"]["breakpoints"][0]["verified"], false);

    engine.emit(session, DebugEvent::PlayStarted).unwrap();
    assert_eq!(client.event("thread"), json!({ "reason": "started", "threadId": 1 }));
    breakpoint.line = Some(19);
    breakpoint.verified = true;
    engine.emit(session, DebugEvent::BreakpointChanged(breakpoint.clone())).unwrap();
    assert_eq!(client.event("breakpoint")["breakpoint"]["line"], 19);
    engine.emit(session, stopped(StopReason::Breakpoint)).unwrap();
    configure(&mut client, &engine, session);
    assert_eq!(client.event("stopped")["hitBreakpointIds"], json!([7]));

    let threads = client.request("threads", json!({}));
    assert_eq!(client.reply(threads, "threads", true)["body"]["threads"], json!([{ "id": 1, "name": THREAD_NAME }]));

    let seq = client.request("stackTrace", json!({ "threadId": 1, "startFrame": 1, "levels": 1 }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::StackTrace { start_frame: 1, levels: Some(1) }));
    let frame = StackFrame { id: 23, name: "onUpdate".into(), source: Some(source), line: 19, column: 3 };
    engine.respond(id, Ok(Response::StackTrace { frames: vec![frame], total_frames: Some(2) })).unwrap();
    let trace = client.reply(seq, "stackTrace", true);
    assert_eq!(trace["body"]["stackFrames"][0]["source"]["path"], SOURCE);
    assert_eq!(trace["body"]["totalFrames"], 2);

    let seq = client.request("scopes", json!({ "frameId": 23 }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::Scopes { frame_id: 23 }));
    let scopes = ["Locals", "Instance (this)", "Global (ME)"].into_iter().enumerate()
        .map(|(index, name)| Scope { name: name.into(), variables_reference: 100 + index as u32, expensive: false }).collect();
    engine.respond(id, Ok(Response::Scopes(scopes))).unwrap();
    let locals = client.reply(seq, "scopes", true)["body"]["scopes"][0]["variablesReference"].as_u64().unwrap();
    assert_ne!(locals, 100);

    let seq = client.request("variables", json!({ "variablesReference": locals }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::Variables { reference: 100, filter: None, start: 0, count: None }));
    let variables = vec![
        Variable { name: "rawDelta".into(), value: "<uninitialized (TDZ)>".into(), ..Default::default() },
        Variable { name: "stats".into(), value: "Float32Array(256)".into(), variables_reference: 104, indexed_variables: Some(256), ..Default::default() },
    ];
    engine.respond(id, Ok(Response::Variables(variables))).unwrap();
    let variables = client.reply(seq, "variables", true);
    assert_eq!(variables["body"]["variables"][0]["value"], "<uninitialized (TDZ)>");
    assert_eq!(variables["body"]["variables"][1]["indexedVariables"], 256);
    let indexed = variables["body"]["variables"][1]["variablesReference"].as_u64().unwrap();

    let seq = client.request("variables", json!({ "variablesReference": indexed, "filter": "indexed", "start": 100, "count": 100 }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::Variables { reference: 104, filter: Some(VariableFilter::Indexed), start: 100, count: Some(100) }));
    engine.respond(id, Ok(Response::Variables(vec![Variable { name: "100".into(), value: "0.25".into(), type_name: Some("number".into()), ..Default::default() }]))).unwrap();
    assert_eq!(client.reply(seq, "variables", true)["body"]["variables"][0]["type"], "number");

    for (expression, result) in [
        ("stats.appliedDelta * 4", Ok(Response::Evaluate(Evaluation { result: "1".into(), ..Default::default() }))),
        ("ctx.setText(this.hudLabel, 'HACK')", Err("Error: World mutation is disabled during debugger evaluation".into())),
    ] {
        let seq = client.request("evaluate", json!({ "expression": expression, "frameId": 23, "context": "watch" }));
        let (id, command) = request(&engine, session);
        assert!(matches!(command, Request::Evaluate { expression: received, frame_id: Some(23), context } if received == expression && context.as_deref() == Some("watch")));
        let success = result.is_ok();
        engine.respond(id, result).unwrap();
        let reply = client.reply(seq, "evaluate", success);
        if success {
            assert_eq!(reply["body"]["result"], "1");
        } else {
            assert!(reply["message"].as_str().unwrap().contains("World mutation is disabled"));
        }
    }

    for (name, action) in [("continue", ResumeAction::Continue), ("next", ResumeAction::StepOver), ("stepIn", ResumeAction::StepIn), ("stepOut", ResumeAction::StepOut)] {
        let seq = client.request(name, json!({ "threadId": 1 }));
        let (id, command) = request(&engine, session);
        assert!(matches!(command, Request::Resume(received) if received == action));
        engine.respond(id, Ok(Response::Ack)).unwrap();
        engine.emit(session, DebugEvent::Continued).unwrap();
        engine.emit(session, stopped(StopReason::Step)).unwrap();
        let reply = client.reply(seq, name, true);
        if action == ResumeAction::Continue {
            assert_eq!(reply["body"]["allThreadsContinued"], true);
        }
        assert_eq!(client.event("continued")["threadId"], 1);
        assert_eq!(client.event("stopped")["reason"], "step");
    }

    let seq = client.request("pause", json!({ "threadId": 1 }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::Pause));
    engine.respond(id, Ok(Response::Ack)).unwrap();
    engine.emit(session, stopped(StopReason::Pause)).unwrap();
    client.reply(seq, "pause", true);
    assert_eq!(client.event("stopped")["reason"], "pause");

    engine.emit(session, stopped(StopReason::Exception)).unwrap();
    assert_eq!(client.event("stopped")["reason"], "exception");
    let seq = client.request("exceptionInfo", json!({ "threadId": 1 }));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::ExceptionInfo));
    engine.respond(id, Ok(Response::ExceptionInfo(ExceptionInfo {
        exception_id: "TypeError".into(), description: Some("fixture".into()), break_mode: ExceptionBreakMode::Unhandled,
    }))).unwrap();
    assert_eq!(client.reply(seq, "exceptionInfo", true)["body"]["breakMode"], "unhandled");

    let seq = client.request("terminate", json!({}));
    let (id, command) = request(&engine, session);
    assert!(matches!(command, Request::Terminate));
    engine.respond(id, Ok(Response::Ack)).unwrap();
    engine.emit(session, DebugEvent::PlayStopped).unwrap();
    client.reply(seq, "terminate", true);
    assert_eq!(client.event("thread")["reason"], "exited");
    assert_eq!(server.connected_client(), Some(session));

    engine.emit(session, DebugEvent::PlayStarted).unwrap();
    assert_eq!(client.event("thread")["reason"], "started");
    engine.emit(session, DebugEvent::BreakpointChanged(breakpoint)).unwrap();
    assert_eq!(client.event("breakpoint")["breakpoint"]["id"], 7);
    engine.emit(session, stopped(StopReason::Breakpoint)).unwrap();
    assert_eq!(client.event("stopped")["reason"], "breakpoint");
    let seq = client.request("variables", json!({ "variablesReference": locals }));
    assert!(client.reply(seq, "variables", false)["message"].as_str().unwrap().contains("expired"));
    let seq = client.request("scopes", json!({ "frameId": 23 }));
    let (id, _) = request(&engine, session);
    let scope = Scope { name: "Locals".into(), variables_reference: 100, expensive: false };
    engine.respond(id, Ok(Response::Scopes(vec![scope]))).unwrap();
    assert_ne!(client.reply(seq, "scopes", true)["body"]["scopes"][0]["variablesReference"], locals);

    let seq = client.request("disconnect", json!({ "terminateDebuggee": true }));
    client.reply(seq, "disconnect", true);
    client.closed();
    detached(&engine, session, DisconnectReason::Requested);
    assert!(engine.try_recv().is_err());
}

#[test]
fn busy_conflict_editor_detach_and_stale_replies_after_reconnect() {
    let (mut server, engine) = DapServer::start(0).unwrap();
    assert_ne!(server.port(), 0);
    assert_eq!(server.local_addr().ip(), Ipv4Addr::LOCALHOST);
    assert!(matches!(DapServer::start(server.port()), Err(DapError::PortInUse(port)) if port == server.port()));
    for address in ["0.0.0.0:0", "127.0.0.2:0", "[::1]:0"] {
        assert!(matches!(DapServer::bind(address.parse().unwrap()), Err(DapError::NonLoopbackForbidden)));
    }

    let mut first = Client::connect(&server);
    let first_id = attach(&mut first, &engine);
    configure(&mut first, &engine, first_id);
    let mut second = Client::connect(&server);
    second.request("initialize", json!({}));
    assert!(second.event("output")["output"].as_str().unwrap().contains("busy"));
    second.closed();
    assert_eq!(server.connected_client(), Some(first_id));

    first.request("scopes", json!({ "frameId": 23 }));
    let (stale, _) = request(&engine, first_id);
    assert!(server.disconnect_client());
    first.closed();
    detached(&engine, first_id, DisconnectReason::Editor);
    assert!(!server.disconnect_client());

    let mut third = Client::connect(&server);
    let third_id = attach(&mut third, &engine);
    configure(&mut third, &engine, third_id);
    assert_ne!(first_id, third_id);
    let seq = third.request("scopes", json!({ "frameId": 23 }));
    let (fresh, _) = request(&engine, third_id);
    engine.respond(stale, Err("stale request".into())).unwrap();
    engine.emit(first_id, DebugEvent::PlayStopped).unwrap();
    engine.respond(fresh, Ok(Response::Scopes(Vec::new()))).unwrap();
    assert_eq!(third.reply(seq, "scopes", true)["body"]["scopes"], json!([]));

    engine.emit(third_id, stopped(StopReason::Breakpoint)).unwrap();
    third.event("stopped");
    third.socket.get_mut().shutdown(Shutdown::Both).unwrap();
    detached(&engine, third_id, DisconnectReason::ConnectionLost);
    let mut fourth = Client::connect(&server);
    let fourth_id = attach(&mut fourth, &engine);
    configure(&mut fourth, &engine, fourth_id);
    let address = server.local_addr();
    server.stop();
    fourth.closed();
    detached(&engine, fourth_id, DisconnectReason::ServerStopped);
    assert!(server.connected_client().is_none());
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn bridge_wake_observes_enqueued_messages_and_endpoint_drop_closes_idle_transport() {
    let (wake, signals) = mpsc::channel();
    let (mut server, engine) = DapServer::start_with_wake(0, Arc::new(move || { let _ = wake.send(()); })).unwrap();
    let mut client = Client::connect(&server);
    let session = attach(&mut client, &engine);
    signals.recv_timeout(WAIT).unwrap();
    configure(&mut client, &engine, session);
    signals.recv_timeout(WAIT).unwrap();
    let seq = client.request("scopes", json!({ "frameId": 23 }));
    signals.recv_timeout(WAIT).unwrap();
    let EngineMessage::Request { id, command: Request::Scopes { .. } } = engine.try_recv().unwrap() else {
        panic!("bridge wake did not publish the scopes request");
    };
    assert_eq!(id.session(), session);
    engine.respond(id, Ok(Response::Scopes(Vec::new()))).unwrap();
    client.reply(seq, "scopes", true);
    engine.emit(session, stopped(StopReason::Breakpoint)).unwrap();
    client.event("stopped");
    assert!(signals.try_recv().is_err());

    assert!(server.disconnect_client());
    signals.recv_timeout(WAIT).unwrap();
    assert!(matches!(engine.try_recv(), Ok(EngineMessage::ClientDisconnected { session: id, reason: DisconnectReason::Editor }) if id == session));
    client.closed();
    let mut idle = Client::connect(&server);
    let session = attach(&mut idle, &engine);
    signals.recv_timeout(WAIT).unwrap();
    configure(&mut idle, &engine, session);
    signals.recv_timeout(WAIT).unwrap();
    drop(engine);
    idle.closed();
    server.stop();
    assert!(TcpStream::connect(server.local_addr()).is_err());
}

#[test]
fn malformed_frames_release_slot_and_invalid_requests_keep_session() {
    let (server, engine) = DapServer::start(0).unwrap();
    let invalid_frames = [
        b"Content-Length: 1048577\r\n\r\n".to_vec(),
        b"Content-Length: 9\r\ncontent-length: 9\r\n\r\n".to_vec(),
        b"Content-Length: 1\r\n\r\n{".to_vec(),
        vec![b'x'; 4096],
    ];
    for frame in invalid_frames {
        let mut client = Client::connect(&server);
        client.write(&frame);
        client.closed();
    }
    let mut client = Client::connect(&server);
    let seq = client.request("attach", json!({}));
    client.reply(seq, "attach", false);
    let seq = client.request("initialize", json!({ "linesStartAt1": false }));
    assert!(client.reply(seq, "initialize", false)["message"].as_str().unwrap().contains("1-based"));
    let seq = client.request("launch", json!({}));
    assert_eq!(client.reply(seq, "launch", false)["message"], "MEngine scripts run inside me-editor; use request: \"attach\" with debugServer");
    let session = attach(&mut client, &engine);
    configure(&mut client, &engine, session);
    for (name, args) in [("unknown", json!({})), ("stackTrace", json!({ "threadId": 2 })), ("variables", json!({ "variablesReference": 0 }))] {
        let seq = client.request(name, args);
        client.reply(seq, name, false);
    }
    let seq = client.request("evaluate", json!({ "expression": "huge" }));
    let (id, _) = request(&engine, session);
    engine.respond(id, Ok(Response::Evaluate(Evaluation { result: "a".repeat(1_048_576), ..Default::default() }))).unwrap();
    assert!(client.reply(seq, "evaluate", false)["message"].as_str().unwrap().contains("size limit"));
    let seq = client.request("threads", json!({}));
    client.reply(seq, "threads", true);
    assert!(engine.try_recv().is_err());
}

#[test]
fn pending_request_limit_does_not_block_disconnect() {
    let (server, engine) = DapServer::start(0).unwrap();
    let mut client = Client::connect(&server);
    let session = attach(&mut client, &engine);
    configure(&mut client, &engine, session);
    let mut packets = Vec::new();
    let mut last = 0;
    for _ in 0..33 {
        let (seq, frame) = client.packet("scopes", json!({ "frameId": 1 }));
        packets.extend(frame);
        last = seq;
    }
    client.write(&packets);
    assert!(client.reply(last, "scopes", false)["message"].as_str().unwrap().contains("pending"));
    let seq = client.request("disconnect", json!({}));
    client.reply(seq, "disconnect", true);
    client.closed();
    for _ in 0..32 {
        assert!(matches!(request(&engine, session).1, Request::Scopes { frame_id: 1 }));
    }
    detached(&engine, session, DisconnectReason::Requested);
}

#[test]
fn late_inspection_response_cannot_reintroduce_handles_after_resume() {
    let (server, engine) = DapServer::start(0).unwrap();
    let mut client = Client::connect(&server);
    let session = attach(&mut client, &engine);
    configure(&mut client, &engine, session);
    engine.emit(session, stopped(StopReason::Breakpoint)).unwrap();
    client.event("stopped");

    let seq = client.request("scopes", json!({ "frameId": 1 }));
    let (id, _) = request(&engine, session);
    engine.emit(session, DebugEvent::Continued).unwrap();
    let scope = Scope { name: "Locals".into(), variables_reference: 100, expensive: false };
    engine.respond(id, Ok(Response::Scopes(vec![scope]))).unwrap();
    client.event("continued");
    assert!(client.reply(seq, "scopes", false)["message"].as_str().unwrap().contains("execution changed"));
}

#[test]
fn fake_engine_four_step_latency() {
    let (server, engine) = DapServer::start(0).unwrap();
    let mut client = Client::connect(&server);
    let session = attach(&mut client, &engine);
    configure(&mut client, &engine, session);
    let mut times = Vec::new();
    for _ in 0..20 {
        let hit = Instant::now();
        engine.emit(session, stopped(StopReason::Breakpoint)).unwrap();
        client.event("stopped");
        let seq = client.request("stackTrace", json!({ "threadId": 1 }));
        let (id, _) = request(&engine, session);
        let frame = StackFrame { id: 23, name: "onUpdate".into(), source: None, line: 19, column: 1 };
        engine.respond(id, Ok(Response::StackTrace { frames: vec![frame], total_frames: Some(1) })).unwrap();
        let frame = client.reply(seq, "stackTrace", true)["body"]["stackFrames"][0]["id"].clone();
        let seq = client.request("scopes", json!({ "frameId": frame }));
        let (id, _) = request(&engine, session);
        let scope = Scope { name: "Locals".into(), variables_reference: 100, expensive: false };
        engine.respond(id, Ok(Response::Scopes(vec![scope]))).unwrap();
        let reference = client.reply(seq, "scopes", true)["body"]["scopes"][0]["variablesReference"].clone();
        let seq = client.request("variables", json!({ "variablesReference": reference }));
        let (id, _) = request(&engine, session);
        let value = Variable { name: "rawDelta".into(), value: "0.5".into(), ..Default::default() };
        engine.respond(id, Ok(Response::Variables(vec![value]))).unwrap();
        assert_eq!(client.reply(seq, "variables", true)["body"]["variables"][0]["value"], "0.5");
        times.push(hit.elapsed().as_secs_f64() * 1000.0);
        let seq = client.request("continue", json!({ "threadId": 1 }));
        let (id, _) = request(&engine, session);
        engine.respond(id, Ok(Response::Ack)).unwrap();
        client.reply(seq, "continue", true);
    }
    let first = times[0];
    times.sort_by(f64::total_cmp);
    println!("fake engine TCP, 20 rounds: first={first:.2} min={:.2} median={:.2} p95={:.2} max={:.2} ms",
        times[0], (times[9] + times[10]) / 2.0, times[18], times[19]);
}
