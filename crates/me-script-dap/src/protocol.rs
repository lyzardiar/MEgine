use crate::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io::{self, Write};

const MAX_HEADER: usize = 4096;
pub(crate) const MAX_BODY: usize = 1024 * 1024;
pub(crate) const LAUNCH_ERROR: &str = "MEngine scripts run inside me-editor; use request: \"attach\" with debugServer";

#[derive(Default)]
pub(crate) struct Decoder {
    input: Vec<u8>,
    cursor: usize,
    body_len: Option<usize>,
}

impl Decoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        if self.cursor != 0 {
            self.input.drain(..self.cursor);
            self.cursor = 0;
        }
        self.input.extend_from_slice(bytes);
    }

    pub(crate) fn next(&mut self) -> io::Result<Option<Packet>> {
        if self.body_len.is_none() {
            let bytes = &self.input[self.cursor..];
            let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
                if bytes.len() >= MAX_HEADER {
                    return Err(invalid("DAP header exceeds the size limit"));
                }
                return Ok(None);
            };
            if end + 4 > MAX_HEADER {
                return Err(invalid("DAP header exceeds the size limit"));
            }
            self.body_len = Some(content_length(&bytes[..end])?);
            self.cursor += end + 4;
        }

        let len = self.body_len.expect("header parsed");
        let end = self.cursor + len;
        if self.input.len() < end {
            return Ok(None);
        }
        let packet = serde_json::from_slice::<Packet>(&self.input[self.cursor..end])?;
        if packet.kind != "request" || packet.seq == 0 || packet.command.is_empty() || packet.command.len() > 128 {
            return Err(invalid("expected a DAP request with positive seq and command"));
        }
        self.cursor = end;
        self.body_len = None;
        Ok(Some(packet))
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn content_length(bytes: &[u8]) -> io::Result<usize> {
    let header = std::str::from_utf8(bytes).map_err(|_| invalid("invalid DAP header"))?;
    let mut length = None;
    for line in header.split("\r\n") {
        let Some((name, value)) = line.split_once(':') else {
            return Err(invalid("invalid DAP header field"));
        };
        if !name.eq_ignore_ascii_case("Content-Length") {
            continue;
        }
        let value = value.trim_ascii();
        if length.is_some() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid("invalid or repeated DAP Content-Length"));
        }
        length = Some(value.parse::<usize>().map_err(|_| invalid("invalid DAP Content-Length"))?);
    }
    length.filter(|&len| (1..=MAX_BODY).contains(&len)).ok_or_else(|| invalid("missing or out-of-range DAP Content-Length"))
}

struct LimitedBody(Vec<u8>);

impl Write for LimitedBody {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_BODY - self.0.len() {
            return Err(invalid("DAP body exceeds the size limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn encode(message: &Value) -> io::Result<Vec<u8>> {
    let mut body = LimitedBody(Vec::new());
    serde_json::to_writer(&mut body, message)?;
    let mut frame = format!("Content-Length: {}\r\n\r\n", body.0.len()).into_bytes();
    frame.append(&mut body.0);
    Ok(frame)
}

#[derive(Deserialize)]
pub(crate) struct Packet {
    pub(crate) seq: u64,
    #[serde(rename = "type")]
    kind: String,
    pub(crate) command: String,
    #[serde(default = "empty_arguments")]
    arguments: Value,
}

fn empty_arguments() -> Value {
    json!({})
}

impl Packet {
    pub(crate) fn arguments<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_value(self.arguments.clone()).map_err(|err| format!("Invalid {} arguments: {err}", self.command))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Initialize {
    pub(crate) client_id: Option<String>,
    pub(crate) client_name: Option<String>,
    pub(crate) path_format: Option<String>,
    pub(crate) lines_start_at1: Option<bool>,
    pub(crate) columns_start_at1: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Attach {
    pub(crate) local_root: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetBreakpoints {
    source: Source,
    breakpoints: Option<Vec<SourceBreakpoint>>,
    lines: Option<Vec<u32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetExceptionBreakpoints {
    filters: Vec<ExceptionFilter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadArgs {
    thread_id: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StackTrace {
    thread_id: u32,
    #[serde(default)]
    start_frame: u32,
    levels: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Scopes {
    frame_id: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Variables {
    variables_reference: u32,
    filter: Option<VariableFilter>,
    #[serde(default)]
    start: u32,
    count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Evaluate {
    expression: String,
    frame_id: Option<u32>,
    context: Option<String>,
}

fn check_thread(thread_id: u32) -> Result<(), String> {
    if thread_id == THREAD_ID { Ok(()) } else { Err(format!("Unknown script thread {thread_id}")) }
}

pub(crate) fn request(packet: &Packet) -> Result<Request, String> {
    let command = match packet.command.as_str() {
        "setBreakpoints" => {
            let args: SetBreakpoints = packet.arguments()?;
            let breakpoints = args.breakpoints.unwrap_or_else(|| args.lines.unwrap_or_default().into_iter()
                .map(|line| SourceBreakpoint { line, column: None, condition: None, hit_condition: None }).collect());
            if args.source.path.is_empty() || breakpoints.iter().any(|point| point.line == 0 || point.column == Some(0)) {
                return Err("Source breakpoints require a path and 1-based positions".into());
            }
            Request::SetBreakpoints { source: args.source, breakpoints }
        }
        "setExceptionBreakpoints" => {
            let args: SetExceptionBreakpoints = packet.arguments()?;
            Request::SetExceptionBreakpoints { filters: args.filters }
        }
        "stackTrace" => {
            let args: StackTrace = packet.arguments()?;
            check_thread(args.thread_id)?;
            Request::StackTrace { start_frame: args.start_frame, levels: args.levels }
        }
        "scopes" => {
            let args: Scopes = packet.arguments()?;
            Request::Scopes { frame_id: args.frame_id }
        }
        "variables" => {
            let args: Variables = packet.arguments()?;
            if args.variables_reference == 0 {
                return Err("variablesReference must identify an expandable value".into());
            }
            Request::Variables { reference: args.variables_reference, filter: args.filter, start: args.start, count: args.count }
        }
        "evaluate" => {
            let args: Evaluate = packet.arguments()?;
            Request::Evaluate { expression: args.expression, frame_id: args.frame_id, context: args.context }
        }
        "exceptionInfo" | "pause" | "continue" | "next" | "stepIn" | "stepOut" => {
            check_thread(packet.arguments::<ThreadArgs>()?.thread_id)?;
            match packet.command.as_str() {
                "exceptionInfo" => Request::ExceptionInfo,
                "pause" => Request::Pause,
                "continue" => Request::Resume(ResumeAction::Continue),
                "next" => Request::Resume(ResumeAction::StepOver),
                "stepIn" => Request::Resume(ResumeAction::StepIn),
                _ => Request::Resume(ResumeAction::StepOut),
            }
        }
        "terminate" => Request::Terminate,
        _ => return Err(format!("Unsupported DAP request: {}", packet.command)),
    };
    Ok(command)
}

pub(crate) fn capabilities() -> Value {
    json!({
        "supportsConfigurationDoneRequest": true,
        "supportsConditionalBreakpoints": true,
        "supportsHitConditionalBreakpoints": true,
        "supportsEvaluateForHovers": true,
        "supportsTerminateRequest": true,
        "supportsExceptionInfoRequest": true,
        "exceptionBreakpointFilters": [
            { "filter": "all", "label": "All Exceptions" },
            { "filter": "uncaught", "label": "Uncaught Exceptions" }
        ]
    })
}

pub(crate) fn response_body(command: &str, result: EngineResult) -> Result<Option<Value>, String> {
    let body = match (command, result?) {
        ("continue", Response::Ack) => json!({ "allThreadsContinued": true }),
        ("pause" | "next" | "stepIn" | "stepOut" | "terminate" | "setExceptionBreakpoints", Response::Ack) => return Ok(None),
        ("setBreakpoints", Response::Breakpoints(breakpoints)) |
        ("setExceptionBreakpoints", Response::ExceptionBreakpoints(breakpoints)) => json!({ "breakpoints": breakpoints }),
        ("stackTrace", Response::StackTrace { frames, total_frames }) => {
            let mut body = json!({ "stackFrames": frames });
            if let Some(total) = total_frames {
                body["totalFrames"] = json!(total);
            }
            body
        }
        ("scopes", Response::Scopes(scopes)) => json!({ "scopes": scopes }),
        ("variables", Response::Variables(variables)) => json!({ "variables": variables }),
        ("evaluate", Response::Evaluate(value)) => json!(value),
        ("exceptionInfo", Response::ExceptionInfo(info)) => json!(info),
        _ => return Err(format!("Engine supplied an incompatible response for {command}")),
    };
    Ok(Some(body))
}

pub(crate) fn response(seq: u64, request_seq: u64, command: &str, result: Result<Option<Value>, String>) -> Value {
    let mut packet = json!({
        "seq": seq,
        "type": "response",
        "request_seq": request_seq,
        "command": command,
        "success": result.is_ok(),
    });
    match result {
        Ok(Some(body)) => packet["body"] = body,
        Ok(None) => {}
        Err(message) => packet["message"] = json!(message),
    }
    packet
}

pub(crate) fn event(seq: u64, event: &str, body: Option<Value>) -> Value {
    let mut packet = json!({ "seq": seq, "type": "event", "event": event });
    if let Some(body) = body {
        packet["body"] = body;
    }
    packet
}

pub(crate) fn event_body(event: DebugEvent) -> (&'static str, Value) {
    match event {
        DebugEvent::PlayStarted => ("thread", json!({ "reason": "started", "threadId": THREAD_ID })),
        DebugEvent::PlayStopped => ("thread", json!({ "reason": "exited", "threadId": THREAD_ID })),
        DebugEvent::Stopped { reason, description, hit_breakpoint_ids } => {
            let mut body = json!({ "reason": reason, "threadId": THREAD_ID, "allThreadsStopped": true });
            if let Some(description) = description {
                body["description"] = json!(description);
            }
            if !hit_breakpoint_ids.is_empty() {
                body["hitBreakpointIds"] = json!(hit_breakpoint_ids);
            }
            ("stopped", body)
        }
        DebugEvent::Continued => ("continued", json!({ "threadId": THREAD_ID, "allThreadsContinued": true })),
        DebugEvent::BreakpointChanged(breakpoint) => ("breakpoint", json!({ "reason": "changed", "breakpoint": breakpoint })),
        DebugEvent::Output { category, output } => ("output", json!({ "category": category, "output": output })),
    }
}
