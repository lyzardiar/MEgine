use super::{ClientStatus, DebugAction, DebugService, Disconnect, PausedSite};
use me_script::{
    CachedTsTranspileLoader, DebugBreakpoint, DebugBreakpointBinding, DebugClient, DebugExceptionMode, DebugHitCondition,
    DebugRequest, DebugResponse, DebugResumeAction, DebugStop, DebugStopReason, DebugTransport, ScriptDebugChannelHook,
    ScriptDebugCommand, ScriptDebugEvent, ScriptSessionOptions, ScriptSourceLoader,
    rewrite_script_module, script_debug_channel,
};
use me_script_dap as dap;
use std::{
    cell::{Cell, RefCell}, collections::{HashMap, HashSet}, io, path::{Path, PathBuf}, rc::Rc,
    sync::{Arc, Mutex, mpsc}, thread::{self, JoinHandle}, time::Instant,
};

pub(crate) type HitClock = Arc<Mutex<Option<Instant>>>;
type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(serde::Serialize)]
pub(crate) struct BridgeTiming {
    hit_to_emit_ms: f64,
    stop_emit_to_bridge_ms: f64,
    variables_forward_to_bridge_ms: f64,
}

#[derive(Default)]
struct Status {
    client: ClientStatus,
    disconnect: Option<Disconnect>,
    hit: HitClock,
    timings: Option<mpsc::Sender<BridgeTiming>>,
}

enum Play {
    Prepare(DebugClient, mpsc::SyncSender<()>),
    Started,
    Stopped,
    Shutdown,
}

struct Service {
    server: dap::DapServer,
    status: Arc<Mutex<Status>>,
    play: mpsc::Sender<Play>,
    wake: Wake,
    worker: Option<JoinHandle<()>>,
}

fn bridge_wake() -> (Wake, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::sync_channel(1);
    // The token survives the gap between checking the queues and blocking. One token covers all queued work.
    (Arc::new(move || { let _ = tx.try_send(()); }), rx)
}

pub(super) fn bind(root: &Path, port: u16) -> io::Result<Box<dyn DebugService>> {
    let root = root.canonicalize()?;
    let (wake, notified) = bridge_wake();
    let (server, endpoint) = dap::DapServer::start_with_wake(port, wake.clone()).map_err(|error| match error {
        dap::DapError::PortInUse(_) => io::Error::new(io::ErrorKind::AddrInUse, error),
        dap::DapError::Io(error) => error,
        error => io::Error::other(error),
    })?;
    let status = Arc::new(Mutex::new(Status::default()));
    let (play, rx) = mpsc::channel();
    let mut bridge = Bridge::new(root, endpoint, status.clone());
    let worker = thread::Builder::new().name("me-editor-script-debug".into()).spawn(move || bridge.run(rx, notified))?;
    Ok(Box::new(Service { server, status, play, wake, worker: Some(worker) }))
}

impl Service {
    fn send_play(&self, change: Play) -> bool {
        if self.play.send(change).is_err() { return false; }
        (self.wake)();
        true
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.send_play(Play::Shutdown);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

impl DebugService for Service {
    fn port(&self) -> u16 { self.server.port() }
    fn status(&self) -> ClientStatus { self.status.lock().expect("debug status").client }
    fn detach(&self) { self.server.disconnect_client(); }
    fn take_disconnect(&self) -> Option<Disconnect> { self.status.lock().expect("debug status").disconnect.take() }
    fn last_hit(&self) -> Option<HitClock> { Some(self.status.lock().expect("debug status").hit.clone()) }
    fn measure_bridge_latency(&self) -> Option<mpsc::Receiver<BridgeTiming>> {
        let (tx, rx) = mpsc::channel();
        self.status.lock().expect("debug status").timings = Some(tx);
        Some(rx)
    }

    fn configure(&self, mut options: ScriptSessionOptions, pause_seen: Rc<Cell<bool>>) -> ScriptSessionOptions {
        let (transport, client) = script_debug_channel();
        let (ready, prepared) = mpsc::sync_channel(0);
        if self.send_play(Play::Prepare(client, ready)) && prepared.recv().is_ok() {
            options.debug_hook = Some(Rc::new(RefCell::new(editor_hook(transport.with_event_wake(self.wake.clone()), pause_seen))));
        }
        options
    }

    fn on_play(&self, playing: bool) {
        self.send_play(if playing { Play::Started } else { Play::Stopped });
    }
}

fn editor_hook(transport: DebugTransport, pause_seen: Rc<Cell<bool>>) -> ScriptDebugChannelHook {
    ScriptDebugChannelHook::new(transport).with_pause_notice(move || pause_seen.set(true)).with_keep_alive(|stop| {
        let reason = match stop.reason {
            DebugStopReason::Breakpoint => "Breakpoint", DebugStopReason::Step => "Step", DebugStopReason::Pause => "Pause",
            DebugStopReason::Debugger => "Debugger Stmt", DebugStopReason::Exception => "Exception",
        };
        let site = PausedSite { location: stop.location.clone(), function: stop.function.clone(), reason, entity: stop.entity };
        Some(match super::keep_alive(&site)? {
            DebugAction::Continue => DebugResumeAction::Continue,
            DebugAction::StepOver => DebugResumeAction::StepOver,
            DebugAction::StepInto => DebugResumeAction::StepInto,
            DebugAction::StepOut => DebugResumeAction::StepOut,
            DebugAction::Stop => DebugResumeAction::Stop,
            // Wait for the transport to clear the VM bitmap before resuming.
            DebugAction::Detach => return None,
        })
    })
}

#[derive(Clone, PartialEq)]
struct Point {
    id: u32,
    point: DebugBreakpoint,
    error: Option<String>,
}

struct Pending {
    request: dap::RequestId,
    source: Option<(String, Vec<Point>)>,
    forwarded_at: Option<Instant>,
}

struct Bridge {
    root: PathBuf,
    endpoint: dap::EngineEndpoint,
    status: Arc<Mutex<Status>>,
    session: Option<dap::SessionId>,
    configured: bool,
    playing: bool,
    vm: Option<DebugClient>,
    attach_ack: Option<u64>,
    pending: HashMap<u64, Pending>,
    next_request: u64,
    next_point: u32,
    points: HashMap<String, Vec<Point>>,
    verified: HashMap<String, usize>,
    site_points: HashMap<String, HashMap<u32, Vec<u32>>>,
    loaded_sources: HashSet<String>,
    exceptions: DebugExceptionMode,
    stopped: Option<DebugStop>,
    stop_consumed_at: Option<Instant>,
}

impl Bridge {
    fn new(root: PathBuf, endpoint: dap::EngineEndpoint, status: Arc<Mutex<Status>>) -> Self {
        Self {
            root, endpoint, status, session: None, configured: false, playing: false, vm: None, attach_ack: None, pending: HashMap::new(),
            next_request: 0, next_point: 0, points: HashMap::new(), verified: HashMap::new(), site_points: HashMap::new(), loaded_sources: HashSet::new(),
            exceptions: DebugExceptionMode::None, stopped: None, stop_consumed_at: None,
        }
    }

    fn run(&mut self, play: mpsc::Receiver<Play>, wake: mpsc::Receiver<()>) {
        loop {
            while let Ok(change) = play.try_recv() {
                match change {
                    Play::Prepare(vm, ready) => {
                        self.vm = Some(vm);
                        self.attach_ack = None;
                        if self.session.is_none() { self.send(ScriptDebugCommand::Disconnect, None); }
                        else {
                            self.send(ScriptDebugCommand::SetExceptionBreakpoints(self.exceptions), None);
                            let commands: Vec<_> = self.points.iter().map(|(path, points)| set_points(path.clone(), points)).collect();
                            for command in commands { self.send(command, None); }
                        }
                        let _ = ready.send(());
                    }
                    Play::Started => {
                        self.playing = true;
                        if self.configured { self.emit(dap::DebugEvent::PlayStarted); }
                    }
                    Play::Stopped => {
                        // Play has unwound, so flush its final replies before releasing the VM client.
                        while self.drain_vm() {}
                        self.vm = None;
                        self.attach_ack = None;
                        self.stopped = None;
                        self.site_points.clear();
                        self.loaded_sources.clear();
                        let verified = std::mem::take(&mut self.verified);
                        let mut status = self.status.lock().expect("debug status");
                        status.client.breakpoints = 0;
                        *status.hit.lock().expect("debug hit clock") = None;
                        drop(status);
                        for pending in std::mem::take(&mut self.pending).into_values() { self.reply(pending.request, Err("Play ended".into())); }
                        self.playing = false;
                        if self.configured {
                            for (path, count) in verified {
                                if count != 0 && let Some(points) = self.points.get(&path).cloned() {
                                    for point in self.bindings(&path, &points, &[]) { self.emit(dap::DebugEvent::BreakpointChanged(point)); }
                                }
                            }
                            self.emit(dap::DebugEvent::PlayStopped);
                        }
                    }
                    Play::Shutdown => return,
                }
            }
            let vm_backlog = self.drain_vm();
            match self.endpoint.try_recv() {
                Ok(message) => self.client_message(message),
                Err(mpsc::TryRecvError::Empty) if vm_backlog => {}
                Err(mpsc::TryRecvError::Empty) => if wake.recv().is_err() { return; },
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
    }

    // Leave a turn for Engine requests even if the VM is continuously producing events.
    fn drain_vm(&mut self) -> bool {
        for _ in 0..128 {
            let Some(event) = self.vm.as_ref().and_then(|vm| vm.events.try_recv().ok()) else { return false; };
            self.vm_event(event);
        }
        true
    }

    fn client_message(&mut self, message: dap::EngineMessage) {
        match message {
            dap::EngineMessage::ClientAttached { session, .. } => {
                self.session = Some(session);
                self.send(ScriptDebugCommand::Attach, None);
                // Stops queued by the previous client precede this acknowledgement on the VM channel.
                self.attach_ack = self.vm.as_ref().map(|_| self.next_request);
                self.status.lock().expect("debug status").client.attached = true;
            }
            dap::EngineMessage::ClientConfigured { session } if self.session == Some(session) => {
                self.configured = true;
                if self.playing { self.emit(dap::DebugEvent::PlayStarted); }
                if let Some(stop) = &self.stopped { self.emit(self.stopped_event(stop)); }
            }
            dap::EngineMessage::ClientDisconnected { session, reason } if self.session == Some(session) => {
                self.session = None;
                self.configured = false;
                self.points.clear();
                self.verified.clear();
                self.pending.clear();
                self.attach_ack = None;
                self.site_points.clear();
                self.stopped = None;
                self.exceptions = DebugExceptionMode::None;
                self.send(ScriptDebugCommand::Disconnect, None);
                let mut status = self.status.lock().expect("debug status");
                status.client.attached = false;
                status.client.breakpoints = 0;
                *status.hit.lock().expect("debug hit clock") = None;
                status.disconnect = Some(if reason == dap::DisconnectReason::ConnectionLost { Disconnect::Lost } else { Disconnect::Requested });
            }
            dap::EngineMessage::Request { id, command } if self.session == Some(id.session()) => self.request(id, command),
            _ => {}
        }
    }

    fn request(&mut self, id: dap::RequestId, request: dap::Request) {
        use dap::Request;
        if self.pending.len() >= 128 {
            self.reply(id, Err("Script debugger request queue is full".into()));
            return;
        }
        let command = match request {
            Request::SetBreakpoints { source, breakpoints } => { self.set_breakpoints(id, source, breakpoints); return; }
            Request::SetExceptionBreakpoints { filters } => {
                self.exceptions = if filters.contains(&dap::ExceptionFilter::All) { DebugExceptionMode::All }
                    else if filters.contains(&dap::ExceptionFilter::Uncaught) { DebugExceptionMode::Uncaught } else { DebugExceptionMode::None };
                self.send(ScriptDebugCommand::SetExceptionBreakpoints(self.exceptions), None);
                self.reply(id, Ok(dap::Response::ExceptionBreakpoints(filters.iter().map(|_| dap::Breakpoint { verified: true, ..Default::default() }).collect())));
                return;
            }
            Request::ExceptionInfo => {
                let info = self.stopped.as_ref().filter(|stop| stop.reason == DebugStopReason::Exception).map(|stop| {
                    dap::Response::ExceptionInfo(dap::ExceptionInfo {
                        exception_id: "JavaScript".into(), description: stop.exception.clone(),
                        break_mode: if stop.uncaught { dap::ExceptionBreakMode::Unhandled } else { dap::ExceptionBreakMode::Always },
                    })
                });
                self.reply(id, info.ok_or_else(|| "Script is not paused on an exception".into()));
                return;
            }
            Request::StackTrace { start_frame, levels } => ScriptDebugCommand::StackTrace { start: start_frame as usize, count: levels.map(|n| n as usize) },
            Request::Scopes { frame_id } => ScriptDebugCommand::Scopes { frame: frame_id.into() },
            Request::Variables { reference, start, count, .. } => ScriptDebugCommand::Variables { reference: reference.into(), start: start as usize, count: count.map(|n| n as usize) },
            Request::Evaluate { expression, frame_id, .. } => ScriptDebugCommand::Evaluate { frame: frame_id.unwrap_or(0).into(), expression },
            Request::Resume(action) => ScriptDebugCommand::Resume(match action {
                dap::ResumeAction::Continue => DebugResumeAction::Continue, dap::ResumeAction::StepOver => DebugResumeAction::StepOver,
                dap::ResumeAction::StepIn => DebugResumeAction::StepInto, dap::ResumeAction::StepOut => DebugResumeAction::StepOut,
            }),
            Request::Pause => ScriptDebugCommand::Pause,
            Request::Terminate if self.vm.is_none() => { self.reply(id, Ok(dap::Response::Ack)); return; }
            Request::Terminate => ScriptDebugCommand::Stop,
        };
        let forwarded_at = (matches!(command, ScriptDebugCommand::Variables { .. })
            && self.status.lock().expect("debug status").timings.is_some()).then(Instant::now);
        self.send(command, Some(Pending { request: id, source: None, forwarded_at }));
    }

    fn set_breakpoints(&mut self, id: dap::RequestId, source: dap::Source, requested: Vec<dap::SourceBreakpoint>) {
        // A save can remove the file while the published generation still owns this source.
        let loaded = self.loaded_sources.iter().find(|path| source.path == path.as_str() || source.path == dap_source(&self.root, path).path);
        let Some(path) = loaded.cloned().or_else(|| project_source(&self.root, &source.path)) else {
            self.reply(id, Ok(dap::Response::Breakpoints(requested.iter().map(|point| dap::Breakpoint {
                line: Some(point.line), message: Some("Source file not found in project".into()), ..Default::default()
            }).collect())));
            return;
        };
        if requested.len() > 512 || (!self.points.contains_key(&path) && self.points.len() >= 256) {
            self.reply(id, Err("Too many script breakpoints or source files".into()));
            return;
        }
        let previous = self.points.remove(&path).unwrap_or_default();
        let points: Vec<_> = requested.into_iter().map(|request| {
            let (hit_condition, error) = match request.hit_condition.as_deref().map(parse_hit).transpose() {
                Ok(hit) => (hit, None),
                Err(error) => (None, Some(error.into())),
            };
            let point = DebugBreakpoint { line: request.line, column: request.column, condition: request.condition, hit_condition };
            let id = previous.iter().find(|old| old.point == point && old.error == error).map_or_else(|| {
                self.next_point += 1;
                self.next_point
            }, |old| old.id);
            Point { id, point, error }
        }).collect();
        let command = set_points(path.clone(), &points);
        if !points.is_empty() { self.points.insert(path.clone(), points.clone()); }
        if self.vm.is_some() {
            self.send(command, Some(Pending { request: id, source: Some((path, points)), forwarded_at: None }));
        } else {
            let bindings = self.preview(&path);
            let points = self.bindings(&path, &points, &bindings);
            self.reply(id, Ok(dap::Response::Breakpoints(points)));
        }
    }

    fn preview(&self, path: &str) -> Vec<DebugBreakpointBinding> {
        let Some(points) = self.points.get(path) else { return Vec::new(); };
        let module = CachedTsTranspileLoader::new(&self.root).and_then(|loader| loader.load(None, path))
            .and_then(|source| rewrite_script_module(&source, None, 1).map(|out| out.module).map_err(Into::into));
        points.iter().filter(|point| point.error.is_none()).map(|point| {
            let site = module.as_ref().ok().and_then(|module| module.resolve(point.point.line, point.point.column));
            let message = if site.is_some() { None } else if let Err(error) = &module { Some(error.to_string()) }
                else { Some(format!("No executable statement at or after line {}", point.point.line)) };
            DebugBreakpointBinding { requested: point.point.clone(), site_id: None, location: site.map(|site| site.location.clone()), message }
        }).collect()
    }

    fn bindings(&mut self, path: &str, points: &[Point], bindings: &[DebugBreakpointBinding]) -> Vec<dap::Breakpoint> {
        let mut sites = HashMap::<u32, Vec<u32>>::new();
        let source = dap_source(&self.root, path);
        let bound: Vec<_> = points.iter().map(|point| {
            let binding = bindings.iter().find(|binding| binding.requested == point.point && point.error.is_none());
            if let Some(site) = binding.and_then(|binding| binding.site_id) { sites.entry(site).or_default().push(point.id); }
            let location = binding.and_then(|binding| binding.location.as_ref());
            dap::Breakpoint {
                id: Some(point.id), verified: location.is_some(), source: Some(source.clone()),
                line: Some(location.map_or(point.point.line, |loc| loc.line)),
                column: location.map(|loc| loc.col).or(point.point.column),
                message: point.error.clone().or_else(|| binding.and_then(|binding| binding.message.clone())),
            }
        }).collect();
        if self.points.get(path).map_or(&[][..], Vec::as_slice) == points {
            if points.is_empty() { self.verified.remove(path); } else {
                self.verified.insert(path.into(), bound.iter().filter(|breakpoint| breakpoint.verified).count());
            }
            if sites.is_empty() { self.site_points.remove(path); }
            else { self.site_points.insert(path.into(), sites); }
            self.status.lock().expect("debug status").client.breakpoints = self.verified.values().sum();
        }
        bound
    }

    fn send(&mut self, command: ScriptDebugCommand, reply: Option<Pending>) {
        self.next_request += 1;
        let id = self.next_request;
        if self.vm.as_ref().is_some_and(|vm| vm.requests.send(DebugRequest { id, command }).is_ok()) {
            if let Some(reply) = reply { self.pending.insert(id, reply); }
        } else if let Some(reply) = reply { self.reply(reply.request, Err("Script is not running".into())); }
    }

    fn vm_event(&mut self, event: ScriptDebugEvent) {
        match event {
            ScriptDebugEvent::Response { id, .. } if self.attach_ack == Some(id) => self.attach_ack = None,
            ScriptDebugEvent::Response { id, result } => if let Some(pending) = self.pending.remove(&id) {
                if let Some(forwarded_at) = pending.forwarded_at && matches!(result, Ok(DebugResponse::Variables(_))) {
                    self.record_variables_timing(forwarded_at);
                }
                let result = result.map(|response| match response {
                    DebugResponse::Breakpoints(bindings) => {
                        let (path, points) = pending.source.expect("breakpoint source");
                        dap::Response::Breakpoints(self.bindings(&path, &points, &bindings))
                    }
                    response => convert::response(&self.root, response),
                });
                self.reply(pending.request, result);
            },
            ScriptDebugEvent::ModuleDeclared(module) => { self.loaded_sources.insert(module.path.clone()); }
            ScriptDebugEvent::ModuleRemoved { path } => { self.loaded_sources.remove(&path); }
            ScriptDebugEvent::BreakpointsChanged { path, bindings } => {
                if let Some(points) = self.points.get(&path).cloned()
                    && points.iter().filter(|point| point.error.is_none()).map(|point| &point.point).eq(bindings.iter().map(|binding| &binding.requested)) {
                    for point in self.bindings(&path, &points, &bindings) { self.emit(dap::DebugEvent::BreakpointChanged(point)); }
                }
            }
            ScriptDebugEvent::Stopped(stop) if self.session.is_some() && self.attach_ack.is_none() => {
                {
                    let status = self.status.lock().expect("debug status");
                    self.stop_consumed_at = status.timings.is_some().then(Instant::now);
                    *status.hit.lock().expect("debug hit clock") = Some(stop.hit_at);
                }
                if self.configured { self.emit(self.stopped_event(&stop)); }
                self.stopped = Some(stop);
            }
            ScriptDebugEvent::Resumed { action, .. } => {
                if self.stopped.take().is_some() && action != DebugResumeAction::Stop { self.emit(dap::DebugEvent::Continued); }
            }
            ScriptDebugEvent::Output(output) => self.emit(dap::DebugEvent::Output { category: dap::OutputCategory::Console, output: format!("{output}\n") }),
            _ => {}
        }
    }

    fn record_variables_timing(&self, forwarded_at: Instant) {
        let returned_at = Instant::now();
        let (Some(stop), Some(consumed_at)) = (&self.stopped, self.stop_consumed_at) else { return; };
        if let Some(timings) = &self.status.lock().expect("debug status").timings {
            let ms = |from: Instant, to: Instant| to.duration_since(from).as_secs_f64() * 1000.0;
            let _ = timings.send(BridgeTiming {
                hit_to_emit_ms: ms(stop.hit_at, stop.emitted_at),
                stop_emit_to_bridge_ms: ms(stop.emitted_at, consumed_at),
                variables_forward_to_bridge_ms: ms(forwarded_at, returned_at),
            });
        }
    }

    fn stopped_event(&self, stop: &DebugStop) -> dap::DebugEvent {
        use dap::StopReason;
        let reason = match stop.reason {
            DebugStopReason::Breakpoint => StopReason::Breakpoint, DebugStopReason::Step => StopReason::Step,
            DebugStopReason::Pause => StopReason::Pause, DebugStopReason::Debugger => StopReason::DebuggerStatement, DebugStopReason::Exception => StopReason::Exception,
        };
        let hit_breakpoint_ids = if stop.reason == DebugStopReason::Breakpoint {
            stop.site_id.and_then(|site| self.site_points.get(&stop.location.script_path)?.get(&site)).cloned().unwrap_or_default()
        } else { Vec::new() };
        dap::DebugEvent::Stopped { reason, description: stop.exception.clone(), hit_breakpoint_ids }
    }

    fn emit(&self, event: dap::DebugEvent) {
        if let Some(session) = self.session { let _ = self.endpoint.emit(session, event); }
    }

    fn reply(&self, id: dap::RequestId, result: dap::EngineResult) { let _ = self.endpoint.respond(id, result); }
}

fn set_points(path: String, points: &[Point]) -> ScriptDebugCommand {
    ScriptDebugCommand::SetBreakpoints { path, breakpoints: points.iter().filter(|point| point.error.is_none()).map(|point| point.point.clone()).collect() }
}

fn parse_hit(condition: &str) -> Result<DebugHitCondition, &'static str> {
    let input = condition.trim();
    let (value, mode): (&str, fn(u64) -> DebugHitCondition) = if let Some(value) = input.strip_prefix(">=") { (value, DebugHitCondition::AtLeast) }
        else if let Some(value) = input.strip_prefix('%') { (value, DebugHitCondition::MultipleOf) }
        else { (input.strip_prefix("==").unwrap_or(input), DebugHitCondition::Equal) };
    value.trim().parse::<u64>().ok().filter(|n| *n != 0).map(mode).ok_or("Hit count must be N, == N, >= N or % N (N > 0)")
}

fn project_source(root: &Path, path: &str) -> Option<String> {
    let path = root.join(path).canonicalize().ok()?;
    let relative = path.strip_prefix(root).ok()?;
    (path.is_file() && me_asset::is_script_asset(relative)).then(|| relative.to_string_lossy().replace('\\', "/"))
}

fn dap_source(root: &Path, path: &str) -> dap::Source {
    let path = root.join(path);
    let absolute = path.to_string_lossy();
    let absolute = absolute.strip_prefix(r"\\?\UNC\").map(|path| format!(r"\\{path}"))
        .unwrap_or_else(|| absolute.strip_prefix(r"\\?\").unwrap_or(&absolute).to_owned());
    dap::Source { name: path.file_name().and_then(|name| name.to_str()).map(str::to_owned), path: absolute }
}

mod convert;
#[cfg(test)]
mod wake_tests;
