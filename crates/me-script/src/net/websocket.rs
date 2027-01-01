//! Non-blocking RFC 6455 WebSocket client (`ws://` and `wss://` via `rustls`).

use super::{
    ParsedUrl, validate_headers,
    ws_frame::{
        DecodedFrame, FrameDecoder, MAX_CONTROL_PAYLOAD_BYTES, MAX_WS_MESSAGE_BYTES, OP_BINARY,
        OP_PONG, OP_TEXT, is_valid_app_close_code, is_valid_send_close_code,
    },
    ws_handshake::{
        CLOSE_WRITE_TIMEOUT, WsStream, is_cancelled, open_stream, perform_handshake, send_masked,
        try_send_close,
    },
};
use std::{
    collections::BTreeMap,
    io::{ErrorKind, Read},
    net::{Shutdown, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) const MAX_WS_CONNECTIONS: usize = 8;
pub(crate) const MAX_RETAINED_CLOSED_SOCKETS: usize = 16;
pub(crate) const WS_QUEUE_CAPACITY: usize = 64;
pub(crate) const MAX_WS_POLL_BATCH: usize = 32;
pub(crate) const DEFAULT_WS_TIMEOUT_MS: u64 = 10_000;
pub(crate) const MIN_WS_TIMEOUT_MS: u64 = 100;
pub(crate) const MAX_WS_TIMEOUT_MS: u64 = 60_000;
const CLOSE_GRACE_PERIOD: Duration = Duration::from_secs(2);
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

const STATE_CONNECTING: u8 = 0;
const STATE_OPEN: u8 = 1;
const STATE_CLOSING: u8 = 2;
const STATE_CLOSED: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WsState {
    Connecting,
    Open,
    Closing,
    Closed,
}

impl WsState {
    fn from_u8(v: u8) -> Self {
        match v {
            STATE_CONNECTING => Self::Connecting,
            STATE_OPEN => Self::Open,
            STATE_CLOSING => Self::Closing,
            _ => Self::Closed,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Open => "open",
            Self::Closing => "closing",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug)]
pub(crate) enum WsEventKind {
    Open,
    Message { data: Vec<u8>, is_binary: bool },
    Close { code: u16, reason: String },
    Error(String),
}

#[derive(Debug)]
pub(crate) struct WsEvent {
    pub(crate) socket_id: u64,
    pub(crate) kind: WsEventKind,
}

enum WsOutbound {
    Text(String),
    Binary(Vec<u8>),
}

struct SocketHandle {
    cancel: Arc<AtomicBool>,
    state: Arc<AtomicU8>,
    close_req: Arc<Mutex<Option<(u16, String)>>>,
    active_tcp: Arc<Mutex<Option<TcpStream>>>,
    terminal_event: Arc<Mutex<Option<WsEvent>>>,
    out_tx: SyncSender<WsOutbound>,
    in_rx: Receiver<WsEvent>,
    disconnected: bool,
    closed_seq: Option<u64>,
}

impl SocketHandle {
    fn lock_opt<T>(slot: &Mutex<Option<T>>) -> std::sync::MutexGuard<'_, Option<T>> {
        slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn has_terminal(&self) -> bool {
        Self::lock_opt(&self.terminal_event).is_some()
    }

    fn try_recv_event(&mut self) -> Option<WsEvent> {
        if !self.disconnected {
            match self.in_rx.try_recv() {
                Ok(event) => return Some(event),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => self.disconnected = true,
            }
        }
        Self::lock_opt(&self.terminal_event).take()
    }
}

pub(crate) struct WebSocketClient {
    next_id: u64,
    next_closed_seq: u64,
    poll_cursor: u64,
    loopback_only: bool,
    global_cancel: Arc<AtomicBool>,
    sockets: BTreeMap<u64, SocketHandle>,
}

impl WebSocketClient {
    pub(crate) fn with_loopback_only(loopback_only: bool) -> Self {
        Self {
            next_id: 1,
            next_closed_seq: 1,
            poll_cursor: 0,
            loopback_only,
            global_cancel: Arc::new(AtomicBool::new(false)),
            sockets: BTreeMap::new(),
        }
    }

    pub(crate) fn connect(
        &mut self,
        url: &str,
        headers: Vec<(String, String)>,
        timeout_ms: Option<u64>,
    ) -> Result<u64, String> {
        self.prune_closed();
        if self.active_count() >= MAX_WS_CONNECTIONS {
            return Err(format!(
                "Maximum concurrent WebSocket connections reached ({MAX_WS_CONNECTIONS})"
            ));
        }
        let parsed = ParsedUrl::parse(url, &["ws", "wss"], true)?;
        parsed.check_loopback(self.loopback_only)?;
        validate_headers(&headers)?;
        for (name, _) in &headers {
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "host"
                    | "upgrade"
                    | "connection"
                    | "sec-websocket-key"
                    | "sec-websocket-version"
                    | "sec-websocket-extensions"
            ) {
                return Err(format!("Header {name} is managed by the WebSocket client"));
            }
        }
        let timeout_ms = match timeout_ms {
            Some(ms) if (MIN_WS_TIMEOUT_MS..=MAX_WS_TIMEOUT_MS).contains(&ms) => ms,
            Some(_) => {
                return Err(format!(
                    "WebSocket timeoutMs must be between {MIN_WS_TIMEOUT_MS} and {MAX_WS_TIMEOUT_MS}"
                ));
            }
            None => DEFAULT_WS_TIMEOUT_MS,
        };

        let socket_id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let state = Arc::new(AtomicU8::new(STATE_CONNECTING));
        let close_req = Arc::new(Mutex::new(None));
        let active_tcp = Arc::new(Mutex::new(None));
        let terminal_event = Arc::new(Mutex::new(None));
        let (out_tx, out_rx) = mpsc::sync_channel(WS_QUEUE_CAPACITY);
        let (in_tx, in_rx) = mpsc::sync_channel(WS_QUEUE_CAPACITY);
        let ctx = WorkerCtx {
            socket_id,
            parsed,
            headers,
            timeout: Duration::from_millis(timeout_ms),
            loopback_only: self.loopback_only,
            cancel: Arc::clone(&cancel),
            global_cancel: Arc::clone(&self.global_cancel),
            state: Arc::clone(&state),
            close_req: Arc::clone(&close_req),
            active_tcp: Arc::clone(&active_tcp),
            terminal_event: Arc::clone(&terminal_event),
        };
        thread::Builder::new()
            .name("me-net-ws".into())
            .spawn(move || run_worker(ctx, out_rx, in_tx))
            .map_err(|err| format!("Failed to spawn WebSocket worker thread: {err}"))?;
        let handle = SocketHandle {
            cancel, state, close_req, active_tcp, terminal_event, out_tx, in_rx,
            disconnected: false, closed_seq: None,
        };
        self.sockets.insert(socket_id, handle);
        Ok(socket_id)
    }

    pub(crate) fn send_text(&self, socket_id: u64, text: String) -> Result<bool, String> {
        if text.len() > MAX_WS_MESSAGE_BYTES {
            return Err("WebSocket message exceeds 1 MiB limit".into());
        }
        self.enqueue(socket_id, WsOutbound::Text(text))
    }

    pub(crate) fn send_binary(&self, socket_id: u64, data: Vec<u8>) -> Result<bool, String> {
        if data.len() > MAX_WS_MESSAGE_BYTES {
            return Err("WebSocket message exceeds 1 MiB limit".into());
        }
        self.enqueue(socket_id, WsOutbound::Binary(data))
    }

    pub(crate) fn close(&self, socket_id: u64, code: u16, reason: String) -> Result<bool, String> {
        if !is_valid_app_close_code(code) {
            return Err(format!("Invalid WebSocket close code: {code}"));
        }
        if 2 + reason.len() > MAX_CONTROL_PAYLOAD_BYTES {
            return Err("WebSocket close reason exceeds 123 bytes".into());
        }
        let Some(handle) = self.sockets.get(&socket_id) else {
            return Ok(false);
        };
        loop {
            let cur = handle.state.load(Ordering::Acquire);
            if cur != STATE_CONNECTING && cur != STATE_OPEN {
                return Ok(false);
            }
            if handle
                .state
                .compare_exchange(cur, STATE_CLOSING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                *SocketHandle::lock_opt(&handle.close_req) = Some((code, reason));
                if cur == STATE_CONNECTING {
                    handle.cancel.store(true, Ordering::Release);
                    if let Some(tcp) = SocketHandle::lock_opt(&handle.active_tcp).as_ref() {
                        let _ = tcp.shutdown(Shutdown::Both);
                    }
                }
                return Ok(true);
            }
        }
    }

    fn enqueue(&self, socket_id: u64, msg: WsOutbound) -> Result<bool, String> {
        let Some(handle) = self.sockets.get(&socket_id) else {
            return Ok(false);
        };
        if WsState::from_u8(handle.state.load(Ordering::Acquire)) != WsState::Open {
            return Ok(false);
        }
        match handle.out_tx.try_send(msg) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => Err("WebSocket outbound queue is full".into()),
            Err(TrySendError::Disconnected(_)) => Ok(false),
        }
    }

    pub(crate) fn poll(&mut self, socket_id: Option<u64>) -> Vec<WsEvent> {
        let mut events = Vec::new();
        if let Some(id) = socket_id {
            if let Some(handle) = self.sockets.get_mut(&id) {
                while events.len() < MAX_WS_POLL_BATCH {
                    match handle.try_recv_event() {
                        Some(event) => events.push(event),
                        None => break,
                    }
                }
            }
        } else {
            let mut ids: Vec<u64> = self.sockets.keys().copied().collect();
            if let Some(start) = ids.iter().position(|&id| id > self.poll_cursor) {
                ids.rotate_left(start);
            }
            let mut progress = true;
            while progress && events.len() < MAX_WS_POLL_BATCH {
                progress = false;
                for &id in &ids {
                    if events.len() >= MAX_WS_POLL_BATCH {
                        break;
                    }
                    let Some(handle) = self.sockets.get_mut(&id) else {
                        continue;
                    };
                    if let Some(event) = handle.try_recv_event() {
                        self.poll_cursor = id;
                        events.push(event);
                        progress = true;
                    }
                }
            }
        }
        self.prune_closed();
        events
    }

    pub(crate) fn state(&self, socket_id: u64) -> WsState {
        self.sockets
            .get(&socket_id)
            .map_or(WsState::Closed, |h| WsState::from_u8(h.state.load(Ordering::Acquire)))
    }

    pub(crate) fn active_count(&self) -> usize {
        self.sockets
            .values()
            .filter(|h| WsState::from_u8(h.state.load(Ordering::Acquire)) != WsState::Closed)
            .count()
    }

    fn prune_closed(&mut self) {
        let next_seq = &mut self.next_closed_seq;
        for handle in self.sockets.values_mut() {
            if handle.closed_seq.is_none() && handle.state.load(Ordering::Acquire) == STATE_CLOSED {
                handle.closed_seq = Some(*next_seq);
                *next_seq = next_seq.wrapping_add(1).max(1);
            }
        }
        self.sockets.retain(|_, h| {
            !(h.state.load(Ordering::Acquire) == STATE_CLOSED && h.disconnected && !h.has_terminal())
        });
        let mut closed: Vec<(u64, u64)> = self
            .sockets
            .iter()
            .filter_map(|(&id, h)| h.closed_seq.map(|seq| (seq, id)))
            .collect();
        if closed.len() > MAX_RETAINED_CLOSED_SOCKETS {
            closed.sort_unstable();
            let excess = closed.len() - MAX_RETAINED_CLOSED_SOCKETS;
            for (_, id) in closed.into_iter().take(excess) {
                self.sockets.remove(&id);
            }
        }
    }
}

impl Drop for WebSocketClient {
    fn drop(&mut self) {
        self.global_cancel.store(true, Ordering::Release);
        for handle in self.sockets.values() {
            handle.cancel.store(true, Ordering::Release);
            let is_connecting = handle.state.load(Ordering::Acquire) == STATE_CONNECTING;
            if let Some(tcp) = SocketHandle::lock_opt(&handle.active_tcp).as_ref() {
                let _ = tcp.set_write_timeout(Some(CLOSE_WRITE_TIMEOUT));
                if is_connecting {
                    let _ = tcp.shutdown(Shutdown::Both);
                }
            }
        }
    }
}

struct WorkerCtx {
    socket_id: u64,
    parsed: ParsedUrl,
    headers: Vec<(String, String)>,
    timeout: Duration,
    loopback_only: bool,
    cancel: Arc<AtomicBool>,
    global_cancel: Arc<AtomicBool>,
    state: Arc<AtomicU8>,
    close_req: Arc<Mutex<Option<(u16, String)>>>,
    active_tcp: Arc<Mutex<Option<TcpStream>>>,
    terminal_event: Arc<Mutex<Option<WsEvent>>>,
}

fn store_terminal(slot: &Mutex<Option<WsEvent>>, socket_id: u64, kind: WsEventKind) {
    let mut guard = SocketHandle::lock_opt(slot);
    if guard.is_none() {
        *guard = Some(WsEvent { socket_id, kind });
    }
}

fn finish_worker(ctx: &WorkerCtx, stream: Option<&mut WsStream>) {
    *SocketHandle::lock_opt(&ctx.active_tcp) = None;
    if let Some(s) = stream {
        s.shutdown();
    }
    ctx.state.store(STATE_CLOSED, Ordering::Release);
}

fn handle_connecting_abort(ctx: &WorkerCtx, err: String) {
    if let Some((code, reason)) = SocketHandle::lock_opt(&ctx.close_req).take() {
        store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Close { code, reason });
    } else if !is_cancelled(&ctx.cancel, &ctx.global_cancel) {
        store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Error(err));
    }
}

fn run_worker(ctx: WorkerCtx, out_rx: Receiver<WsOutbound>, in_tx: SyncSender<WsEvent>) {
    let deadline = Instant::now() + ctx.timeout;
    let mut stream = match open_stream(
        &ctx.parsed, ctx.loopback_only, deadline, &ctx.cancel, &ctx.global_cancel, &ctx.active_tcp,
    ) {
        Ok(s) => s,
        Err(err) => {
            handle_connecting_abort(&ctx, err);
            return finish_worker(&ctx, None);
        }
    };
    let mut read_buf = match perform_handshake(
        &mut stream, &ctx.parsed, &ctx.headers, deadline, &ctx.cancel, &ctx.global_cancel,
    ) {
        Ok(rest) => rest,
        Err(err) => {
            handle_connecting_abort(&ctx, err);
            return finish_worker(&ctx, Some(&mut stream));
        }
    };
    if is_cancelled(&ctx.cancel, &ctx.global_cancel)
        || ctx.state.compare_exchange(STATE_CONNECTING, STATE_OPEN, Ordering::AcqRel, Ordering::Acquire).is_err()
    {
        handle_connecting_abort(&ctx, "WebSocket connection cancelled".into());
        return finish_worker(&ctx, Some(&mut stream));
    }
    if in_tx.try_send(WsEvent { socket_id: ctx.socket_id, kind: WsEventKind::Open }).is_err() {
        return finish_worker(&ctx, Some(&mut stream));
    }

    let mut decoder = FrameDecoder::new();
    let mut temp = [0u8; 8192];
    let mut close_sent = false;
    let mut close_deadline: Option<Instant> = None;
    let mut pending_inbound: Option<WsEvent> = None;

    'main: loop {
        if is_cancelled(&ctx.cancel, &ctx.global_cancel) {
            if !close_sent {
                let no_cancel = AtomicBool::new(false);
                try_send_close(&mut stream, 1001, "going away", &no_cancel, &no_cancel);
            }
            break;
        }
        if !close_sent
            && let Some((code, reason)) = SocketHandle::lock_opt(&ctx.close_req).take()
        {
            ctx.state.store(STATE_CLOSING, Ordering::Release);
            try_send_close(&mut stream, code, &reason, &ctx.cancel, &ctx.global_cancel);
            close_sent = true;
            close_deadline = Some(Instant::now() + CLOSE_GRACE_PERIOD);
        }

        loop {
            let (op, bytes) = match out_rx.try_recv() {
                Ok(WsOutbound::Text(t)) if !close_sent => (OP_TEXT, t.into_bytes()),
                Ok(WsOutbound::Binary(d)) if !close_sent => (OP_BINARY, d),
                Ok(_) => continue,
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            };
            if let Err(err) = send_masked(&mut stream, op, &bytes, WS_WRITE_TIMEOUT, &ctx.cancel, &ctx.global_cancel) {
                store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Error(err));
                break 'main;
            }
        }
        if close_deadline.is_some_and(|d| Instant::now() >= d) {
            store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Close { code: 1000, reason: String::new() });
            break;
        }
        if let Some(ev) = pending_inbound.take() {
            match in_tx.try_send(ev) {
                Ok(()) => {}
                Err(TrySendError::Full(returned)) => {
                    pending_inbound = Some(returned);
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                Err(TrySendError::Disconnected(_)) => break 'main,
            }
        }
        while pending_inbound.is_none() {
            match decoder.parse_one(&mut read_buf) {
                Ok(Some(DecodedFrame::Text(t))) => {
                    let kind = WsEventKind::Message { data: t.into_bytes(), is_binary: false };
                    match in_tx.try_send(WsEvent { socket_id: ctx.socket_id, kind }) {
                        Ok(()) => {}
                        Err(TrySendError::Full(ev)) => pending_inbound = Some(ev),
                        Err(TrySendError::Disconnected(_)) => break 'main,
                    }
                }
                Ok(Some(DecodedFrame::Binary(data))) => {
                    let kind = WsEventKind::Message { data, is_binary: true };
                    match in_tx.try_send(WsEvent { socket_id: ctx.socket_id, kind }) {
                        Ok(()) => {}
                        Err(TrySendError::Full(ev)) => pending_inbound = Some(ev),
                        Err(TrySendError::Disconnected(_)) => break 'main,
                    }
                }
                Ok(Some(DecodedFrame::Ping(payload))) => {
                    if let Err(err) = send_masked(&mut stream, OP_PONG, &payload, WS_WRITE_TIMEOUT, &ctx.cancel, &ctx.global_cancel) {
                        store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Error(err));
                        break 'main;
                    }
                }
                Ok(Some(DecodedFrame::Pong(_))) => {}
                Ok(Some(DecodedFrame::Close { code, reason })) => {
                    if !close_sent {
                        let reply = if is_valid_send_close_code(code) { code } else { 1000 };
                        try_send_close(&mut stream, reply, "", &ctx.cancel, &ctx.global_cancel);
                    }
                    store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Close { code, reason });
                    break 'main;
                }
                Ok(None) => break,
                Err(err) => {
                    store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Error(err.message));
                    if !close_sent {
                        try_send_close(&mut stream, err.close_code, "", &ctx.cancel, &ctx.global_cancel);
                    }
                    break 'main;
                }
            }
        }
        if pending_inbound.is_some() {
            thread::sleep(Duration::from_millis(2));
            continue;
        }
        match stream.read(&mut temp) {
            Ok(0) => {
                let (code, reason) = if close_sent { (1000, String::new()) } else { (1006, "connection closed unexpectedly".into()) };
                store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Close { code, reason });
                break;
            }
            Ok(n) => read_buf.extend_from_slice(&temp[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            Err(e) => {
                if !is_cancelled(&ctx.cancel, &ctx.global_cancel) {
                    let _ = in_tx.try_send(WsEvent { socket_id: ctx.socket_id, kind: WsEventKind::Error(format!("WebSocket read failed: {e}")) });
                    store_terminal(&ctx.terminal_event, ctx.socket_id, WsEventKind::Close { code: 1006, reason: String::new() });
                }
                break;
            }
        }
    }
    finish_worker(&ctx, Some(&mut stream));
}
