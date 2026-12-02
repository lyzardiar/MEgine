//! Loopback DAP transport. The Editor owns the engine endpoint and services it
//! both during normal updates and from the debugger's paused event loop.
//!
//! The engine owns pending source breakpoints, execution state and its local
//! frame/variable handles. The adapter translates variable references and
//! invalidates its mappings at execution transitions. On `PlayStopped` the
//! engine drops runtime handles and keeps the client's source breakpoints. On
//! `ClientDisconnected` it clears client state and resumes paused execution.
//! Reply before publishing events caused by a request, and tag asynchronous
//! events with their session ID.
//!
//! - Editor service: `DapServer::start(port)` returns the server and engine
//!   endpoint. Use `port()` for connection metadata, `connected_client()`
//!   to detect an occupied TCP slot, `disconnect_client()` to free it and
//!   `stop()` to disable the listener. `DapServer::start_with_wake` also
//!   signals the main-thread bridge after each successful engine enqueue.
//! - Main-thread bridge: use `try_recv()` in normal updates and
//!   `recv_timeout()` in the paused loop. Handle `ClientAttached`,
//!   `ClientConfigured`, typed `Request` and `ClientDisconnected`. Return
//!   each result with its `RequestId` and publish events with `SessionId`.
//! - Editor Stop and `Request::Terminate` share the Play teardown path.
//!   Publish `PlayStopped` after teardown, then `PlayStarted` and
//!   `BreakpointChanged` on the next Play. An explicit client detach or
//!   socket loss goes through `ClientDisconnected`, which resumes Play.

mod protocol;
mod server;
mod session;

pub use server::{DapError, DapServer, EngineEndpoint, SendError};
use serde::{Deserialize, Serialize};

pub const DEFAULT_PORT: u16 = 9229;
pub const THREAD_ID: u32 = 1;
pub const THREAD_NAME: &str = "MEngine Script Main";
pub const DEFAULT_INDEXED_PAGE_SIZE: u32 = 100;
pub const MAX_NAMED_VARIABLES: u32 = 256;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SessionId(u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RequestId {
    session: SessionId,
    serial: u64,
}

impl RequestId {
    pub fn session(self) -> SessionId {
        self.session
    }
}

#[derive(Debug)]
pub enum EngineMessage {
    ClientAttached { session: SessionId, client_name: Option<String>, local_root: Option<String> },
    ClientConfigured { session: SessionId },
    Request { id: RequestId, command: Request },
    ClientDisconnected { session: SessionId, reason: DisconnectReason },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisconnectReason {
    Requested,
    Editor,
    ConnectionLost,
    ServerStopped,
}

#[derive(Debug)]
pub enum Request {
    SetBreakpoints { source: Source, breakpoints: Vec<SourceBreakpoint> },
    SetExceptionBreakpoints { filters: Vec<ExceptionFilter> },
    StackTrace { start_frame: u32, levels: Option<u32> },
    Scopes { frame_id: u32 },
    /// The reference is the engine-local handle returned earlier in a scope,
    /// variable or evaluation result. For indexed handles, omitted count
    /// defaults to 100. DAP uses 0 for all, subject to engine page limits.
    Variables { reference: u32, filter: Option<VariableFilter>, start: u32, count: Option<u32> },
    /// Evaluate within the frame (or the top frame when omitted), with the
    /// engine's read-only guard and debugger evaluation time budget.
    Evaluate { expression: String, frame_id: Option<u32>, context: Option<String> },
    ExceptionInfo,
    Resume(ResumeAction),
    Pause,
    /// End the current Play run, retain Edit breakpoints and emit PlayStopped.
    Terminate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResumeAction {
    Continue,
    StepOver,
    StepIn,
    StepOut,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum VariableFilter {
    Indexed,
    Named,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ExceptionFilter {
    All,
    Uncaught,
}

pub type EngineResult = Result<Response, String>;

#[derive(Debug)]
pub enum Response {
    Ack,
    Breakpoints(Vec<Breakpoint>),
    ExceptionBreakpoints(Vec<Breakpoint>),
    StackTrace { frames: Vec<StackFrame>, total_frames: Option<u32> },
    Scopes(Vec<Scope>),
    Variables(Vec<Variable>),
    Evaluate(Evaluation),
    ExceptionInfo(ExceptionInfo),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Source {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub path: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceBreakpoint {
    pub line: u32,
    pub column: Option<u32>,
    pub condition: Option<String>,
    pub hit_condition: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Breakpoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StackFrame {
    pub id: u32,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub name: String,
    pub variables_reference: u32,
    pub expensive: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    pub name: String,
    pub value: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluate_name: Option<String>,
    pub variables_reference: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_variables: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_variables: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub result: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    pub variables_reference: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_variables: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_variables: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExceptionInfo {
    pub exception_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub break_mode: ExceptionBreakMode,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExceptionBreakMode {
    Always,
    Unhandled,
}

#[derive(Debug)]
pub enum DebugEvent {
    PlayStarted,
    PlayStopped,
    Stopped { reason: StopReason, description: Option<String>, hit_breakpoint_ids: Vec<u32> },
    Continued,
    BreakpointChanged(Breakpoint),
    Output { category: OutputCategory, output: String },
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StopReason {
    Breakpoint,
    Step,
    Pause,
    Exception,
    /// VS Code displays the accompanying description for a debugger statement.
    #[serde(rename = "debugger statement")]
    DebuggerStatement,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputCategory {
    Console,
    Stdout,
    Stderr,
}
