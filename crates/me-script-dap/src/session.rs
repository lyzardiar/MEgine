use crate::{protocol::{self, Packet}, server::Inbox, *};
use serde_json::{Value, json};
use std::{collections::HashMap, time::{Duration, Instant}};

const MAX_PENDING: usize = 32;
const MAX_VARIABLE_HANDLES: usize = 16_384;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
enum Phase {
    #[default]
    New,
    Initialized(Option<String>),
    Configuring,
    Configured,
}

pub(crate) struct Session {
    pub(crate) id: SessionId,
    pub(crate) closing: bool,
    phase: Phase,
    accepted_at: Instant,
    next_seq: u64,
    next_request: u64,
    pending: HashMap<u64, PendingRequest>,
    pause_generation: u64,
    handles: VariableHandles,
    deferred_stop: Option<DebugEvent>,
}

struct PendingRequest {
    seq: u64,
    command: String,
    pause_generation: Option<u64>,
}

#[derive(Default)]
struct VariableHandles {
    next_reference: u32,
    engine_to_wire: HashMap<u32, u32>,
    wire_to_engine: HashMap<u32, u32>,
}

impl VariableHandles {
    fn expose(&mut self, reference: &mut u32) -> Result<(), String> {
        let engine_ref = *reference;
        if engine_ref == 0 {
            return Ok(());
        }
        if let Some(wire_ref) = self.engine_to_wire.get(&engine_ref) {
            *reference = *wire_ref;
            return Ok(());
        }
        if self.engine_to_wire.len() >= MAX_VARIABLE_HANDLES {
            return Err("Too many DAP variable handles in this pause".into());
        }
        self.next_reference = self.next_reference.checked_add(1).ok_or("DAP variable references exhausted")?;
        *reference = self.next_reference;
        self.engine_to_wire.insert(engine_ref, *reference);
        self.wire_to_engine.insert(*reference, engine_ref);
        Ok(())
    }

    fn clear(&mut self) {
        self.engine_to_wire.clear();
        self.wire_to_engine.clear();
    }
}

impl Session {
    pub(crate) fn new(id: SessionId) -> Self {
        Self {
            id,
            closing: false,
            phase: Phase::New,
            accepted_at: Instant::now(),
            next_seq: 1,
            next_request: 1,
            pending: HashMap::new(),
            pause_generation: 0,
            handles: VariableHandles::default(),
            deferred_stop: None,
        }
    }

    pub(crate) fn attached(&self) -> bool {
        matches!(self.phase, Phase::Configuring | Phase::Configured)
    }

    pub(crate) fn handshake_deadline(&self) -> Option<Instant> {
        (!matches!(self.phase, Phase::Configured)).then_some(self.accepted_at + HANDSHAKE_TIMEOUT)
    }

    pub(crate) fn handle(&mut self, packet: Packet, engine: &Inbox) -> Vec<Value> {
        let mut ready = Vec::new();
        let result = match packet.command.as_str() {
            "initialize" => self.initialize(&packet),
            "attach" => self.attach(&packet, engine),
            "launch" => Err(protocol::LAUNCH_ERROR.into()),
            "disconnect" => {
                self.closing = true;
                Ok(None)
            }
            _ if !self.attached() => Err("Attach to MEngine before sending this request".into()),
            "configurationDone" => self.configure(engine),
            "threads" => Ok(Some(json!({ "threads": [{ "id": THREAD_ID, "name": THREAD_NAME }] }))),
            _ => match self.forward(&packet, engine) {
                Ok(()) => return ready,
                Err(error) => Err(error),
            },
        };
        let success = result.is_ok();
        ready.push(self.reply(packet.seq, &packet.command, result));
        if success && packet.command == "attach" {
            ready.push(self.event("initialized", None));
        }
        if success && packet.command == "configurationDone" && let Some(event) = self.deferred_stop.take() {
            ready.push(self.encode_event(event));
        }
        ready
    }

    pub(crate) fn complete(&mut self, id: RequestId, result: EngineResult) -> Option<Value> {
        if id.session != self.id || self.closing {
            return None;
        }
        let pending = self.pending.remove(&id.serial)?;
        let result = if pending.pause_generation.is_some_and(|generation| generation != self.pause_generation) {
            Err("Script execution changed before inspection completed".into())
        } else {
            self.translate_response(result)
        };
        let body = protocol::response_body(&pending.command, result);
        Some(self.reply(pending.seq, &pending.command, body))
    }

    pub(crate) fn publish(&mut self, id: SessionId, event: DebugEvent) -> Option<Value> {
        if id != self.id || !self.attached() || self.closing {
            return None;
        }
        if matches!(event, DebugEvent::PlayStarted | DebugEvent::PlayStopped | DebugEvent::Stopped { .. } | DebugEvent::Continued) {
            self.pause_generation += 1;
            self.handles.clear();
        }
        if matches!(self.phase, Phase::Configuring) {
            match event {
                DebugEvent::Stopped { .. } => {
                    self.deferred_stop = Some(event);
                    return None;
                }
                DebugEvent::Continued | DebugEvent::PlayStopped => self.deferred_stop = None,
                _ => {}
            }
        }
        Some(self.encode_event(event))
    }

    fn initialize(&mut self, packet: &Packet) -> Result<Option<Value>, String> {
        if !matches!(self.phase, Phase::New) {
            return Err("DAP session is already initialized".into());
        }
        let args: protocol::Initialize = packet.arguments()?;
        if args.path_format.as_deref().is_some_and(|format| format != "path")
            || args.lines_start_at1 == Some(false) || args.columns_start_at1 == Some(false) {
            return Err("MEngine DAP requires native paths and 1-based lines and columns".into());
        }
        self.phase = Phase::Initialized(args.client_name.or(args.client_id));
        Ok(Some(protocol::capabilities()))
    }

    fn attach(&mut self, packet: &Packet, engine: &Inbox) -> Result<Option<Value>, String> {
        let Phase::Initialized(client_name) = &self.phase else {
            return Err("Attach requires an initialized, unattached DAP session".into());
        };
        let args: protocol::Attach = packet.arguments()?;
        engine.offer(EngineMessage::ClientAttached { session: self.id, client_name: client_name.clone(), local_root: args.local_root })?;
        self.phase = Phase::Configuring;
        Ok(None)
    }

    fn configure(&mut self, engine: &Inbox) -> Result<Option<Value>, String> {
        if !matches!(self.phase, Phase::Configuring) {
            return Err("DAP configuration is already complete".into());
        }
        engine.offer(EngineMessage::ClientConfigured { session: self.id })?;
        self.phase = Phase::Configured;
        Ok(None)
    }

    fn forward(&mut self, packet: &Packet, engine: &Inbox) -> Result<(), String> {
        if self.pending.len() >= MAX_PENDING {
            return Err("Too many pending DAP requests".into());
        }
        if self.pending.values().any(|pending| pending.seq == packet.seq) {
            return Err("Duplicate pending DAP request seq".into());
        }
        let mut command = protocol::request(packet)?;
        if let Request::Variables { reference, .. } = &mut command {
            *reference = *self.handles.wire_to_engine.get(reference).ok_or("Unknown or expired DAP variablesReference")?;
        }
        let inspection = matches!(command, Request::StackTrace { .. } | Request::Scopes { .. } | Request::Variables { .. } | Request::Evaluate { .. } | Request::ExceptionInfo);
        let id = RequestId { session: self.id, serial: self.next_request };
        engine.offer(EngineMessage::Request { id, command })?;
        self.pending.insert(id.serial, PendingRequest { seq: packet.seq, command: packet.command.clone(), pause_generation: inspection.then_some(self.pause_generation) });
        self.next_request += 1;
        Ok(())
    }

    fn translate_response(&mut self, result: EngineResult) -> EngineResult {
        let mut response = result?;
        match &mut response {
            Response::Scopes(scopes) => {
                for scope in scopes {
                    self.handles.expose(&mut scope.variables_reference)?;
                }
            }
            Response::Variables(variables) => {
                for variable in variables {
                    self.handles.expose(&mut variable.variables_reference)?;
                }
            }
            Response::Evaluate(evaluation) => self.handles.expose(&mut evaluation.variables_reference)?,
            _ => {}
        }
        Ok(response)
    }

    fn reply(&mut self, request_seq: u64, command: &str, result: Result<Option<Value>, String>) -> Value {
        let seq = self.next_seq;
        self.next_seq += 1;
        protocol::response(seq, request_seq, command, result)
    }

    fn event(&mut self, name: &str, body: Option<Value>) -> Value {
        let seq = self.next_seq;
        self.next_seq += 1;
        protocol::event(seq, name, body)
    }

    fn encode_event(&mut self, event: DebugEvent) -> Value {
        let (name, body) = protocol::event_body(event);
        self.event(name, Some(body))
    }
}
