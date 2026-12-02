use crate::{DebugModule, DebugResumeAction, ScriptDebugHook, SourceLocation};
use std::{sync::{Arc, Mutex, mpsc}, time::{Duration, Instant}};

pub type DebugRequestId = u64;
pub type DebugFrameId = u64;
pub type DebugVariablesId = u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VmExecutionMode { Uninstrumented, DebugInstrumented }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugHitCondition { Equal(u64), AtLeast(u64), MultipleOf(u64) }

impl DebugHitCondition {
    pub(crate) fn matches(self, count: u64) -> bool {
        match self {
            Self::Equal(n) => count == n,
            Self::AtLeast(n) => count >= n,
            Self::MultipleOf(n) => n != 0 && count.is_multiple_of(n),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DebugBreakpoint {
    pub line: u32,
    pub column: Option<u32>,
    pub condition: Option<String>,
    pub hit_condition: Option<DebugHitCondition>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DebugBreakpointBinding {
    pub requested: DebugBreakpoint,
    pub site_id: Option<u32>,
    pub location: Option<SourceLocation>,
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DebugExceptionMode { #[default] None, Uncaught, All }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugStopReason { Breakpoint, Step, Pause, Debugger, Exception }

#[derive(Clone, Debug)]
pub struct DebugStop {
    pub pause_id: u64,
    pub reason: DebugStopReason,
    pub location: SourceLocation,
    pub hit_at: Instant,
    pub emitted_at: Instant,
    pub function: String,
    pub entity: Option<me_ecs::Entity>,
    pub site_id: Option<u32>,
    pub exception: Option<String>,
    pub uncaught: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DebugStackFrame {
    pub id: DebugFrameId,
    pub name: String,
    pub location: SourceLocation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DebugScope {
    pub name: &'static str,
    pub variables_reference: DebugVariablesId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub type_name: &'static str,
    pub variables_reference: Option<DebugVariablesId>,
    pub indexed_variables: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum ScriptDebugCommand {
    /// Enable stops again after a Disconnect on the same endpoint.
    Attach,
    SetBreakpoints { path: String, breakpoints: Vec<DebugBreakpoint> },
    SetExceptionBreakpoints(DebugExceptionMode),
    Pause,
    Resume(DebugResumeAction),
    Disconnect,
    Stop,
    StackTrace { start: usize, count: Option<usize> },
    Scopes { frame: DebugFrameId },
    Variables { reference: DebugVariablesId, start: usize, count: Option<usize> },
    Evaluate { frame: DebugFrameId, expression: String },
}

#[derive(Clone, Debug)]
pub struct DebugRequest {
    pub id: DebugRequestId,
    pub command: ScriptDebugCommand,
}

#[derive(Clone, Debug)]
pub enum DebugResponse {
    Ack,
    Breakpoints(Vec<DebugBreakpointBinding>),
    StackTrace { frames: Vec<DebugStackFrame>, total: usize },
    Scopes(Vec<DebugScope>),
    Variables(Vec<DebugVariable>),
    Evaluated(DebugVariable),
}

#[derive(Clone, Debug)]
pub enum ScriptDebugEvent {
    Response { id: DebugRequestId, result: Result<DebugResponse, String> },
    ModuleDeclared(Arc<DebugModule>),
    ModuleRemoved { path: String },
    BreakpointsChanged { path: String, bindings: Vec<DebugBreakpointBinding> },
    Stopped(DebugStop),
    Resumed { pause_id: u64, action: DebugResumeAction },
    /// The VM has unwound JavaScript. The play owner can tear down the session and restore its snapshot.
    SessionStopped,
    Output(String),
}

/// VM-side endpoint, cloneable for successive Play sessions.
#[derive(Clone)]
pub struct DebugTransport {
    requests: Arc<Mutex<mpsc::Receiver<DebugRequest>>>,
    events: mpsc::Sender<ScriptDebugEvent>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl DebugTransport {
    /// Notify the event consumer after a successful enqueue. The callback runs on the VM thread and must not block.
    pub fn with_event_wake(mut self, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.wake = Some(wake);
        self
    }

    pub(crate) fn try_recv(&self) -> Result<DebugRequest, mpsc::TryRecvError> {
        self.requests.lock().expect("debug receiver lock").try_recv()
    }

    pub(crate) fn recv_timeout(&self, timeout: Duration) -> Result<DebugRequest, mpsc::RecvTimeoutError> {
        self.requests.lock().expect("debug receiver lock").recv_timeout(timeout)
    }

    pub(crate) fn send(&self, event: ScriptDebugEvent) {
        if self.events.send(event).is_ok() && let Some(wake) = &self.wake { wake(); }
    }
}

pub struct DebugClient {
    pub requests: mpsc::Sender<DebugRequest>,
    pub events: mpsc::Receiver<ScriptDebugEvent>,
}

pub fn script_debug_channel() -> (DebugTransport, DebugClient) {
    let (requests, request_rx) = mpsc::channel();
    let (events, event_rx) = mpsc::channel();
    (DebugTransport { requests: Arc::new(Mutex::new(request_rx)), events, wake: None }, DebugClient { requests, events: event_rx })
}

/// A channel-backed hook with an optional main-thread keep-alive callback.
pub struct ScriptDebugChannelHook {
    transport: DebugTransport,
    paused: Option<Box<dyn FnMut()>>,
    keep_alive: Option<Box<dyn FnMut(&DebugStop) -> Option<DebugResumeAction>>>,
}

impl ScriptDebugChannelHook {
    pub fn new(transport: DebugTransport) -> Self { Self { transport, paused: None, keep_alive: None } }

    /// A lightweight, synchronous notification before sending the stopped event.
    pub fn with_pause_notice(mut self, call: impl FnMut() + 'static) -> Self {
        self.paused = Some(Box::new(call));
        self
    }

    /// Runs on the VM thread during pauses. The callback may pump restricted UI events.
    /// It must never reenter the simulation or call QuickJS.
    pub fn with_keep_alive(mut self, call: impl FnMut(&DebugStop) -> Option<DebugResumeAction> + 'static) -> Self {
        self.keep_alive = Some(Box::new(call));
        self
    }
}

impl ScriptDebugHook for ScriptDebugChannelHook {
    fn transport(&self) -> Option<DebugTransport> { Some(self.transport.clone()) }

    fn on_paused(&mut self) { if let Some(call) = &mut self.paused { call(); } }

    fn on_keep_alive(&mut self, stop: &DebugStop) -> Option<DebugResumeAction> {
        self.keep_alive.as_mut().and_then(|call| call(stop))
    }
}
