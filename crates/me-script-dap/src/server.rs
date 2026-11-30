use crate::{protocol::{self, Decoder}, session::Session, *};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle, Thread},
    time::{Duration, Instant},
};

const INBOX_CAPACITY: usize = 48;
const OUTBOX_CAPACITY: usize = 32;
const MAX_WRITE_QUEUE: usize = 2 * protocol::MAX_BODY;
const MAX_WRITE_FRAMES: usize = 128;
const POLL_INTERVAL: Duration = Duration::from_millis(1);
const LISTEN_INTERVAL: Duration = Duration::from_millis(8);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const DISCONNECT_FLUSH: Duration = Duration::from_millis(250);
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, thiserror::Error)]
pub enum DapError {
    #[error("DAP must bind to 127.0.0.1")]
    NonLoopbackForbidden,
    #[error("DAP port {0} is already in use")]
    PortInUse(u16),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SendError {
    #[error("DAP output queue is full")]
    Full,
    #[error("DAP server has stopped")]
    Closed,
}

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    connected: AtomicU64,
    detach: AtomicU64,
    overflow: AtomicU64,
}

/// Owns the loopback listener and I/O thread for an enabled Editor service.
pub struct DapServer {
    address: SocketAddr,
    control: Arc<Control>,
    worker: Option<JoinHandle<()>>,
}

impl DapServer {
    /// Pass zero to request a free port from the OS.
    pub fn start(port: u16) -> Result<(Self, EngineEndpoint), DapError> {
        Self::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
    }

    pub fn bind(address: SocketAddr) -> Result<(Self, EngineEndpoint), DapError> {
        if address.ip() != Ipv4Addr::LOCALHOST {
            return Err(DapError::NonLoopbackForbidden);
        }
        let listener = TcpListener::bind(address).map_err(|error| {
            if error.kind() == io::ErrorKind::AddrInUse { DapError::PortInUse(address.port()) } else { error.into() }
        })?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let (in_tx, in_rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::sync_channel(OUTBOX_CAPACITY);
        let control = Arc::new(Control::default());
        let worker_control = Arc::clone(&control);
        let inbox = Inbox { tx: in_tx, count: Arc::default() };
        let worker = thread::Builder::new().name("me-script-dap".into())
            .spawn(move || serve(listener, &worker_control, inbox, out_rx))?;
        let endpoint = EngineEndpoint { rx: in_rx, tx: out_tx, worker: worker.thread().clone(), control: Arc::clone(&control) };
        Ok((Self { address, control, worker: Some(worker) }, endpoint))
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.address
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// The TCP peer occupying the slot, including during its DAP handshake.
    pub fn connected_client(&self) -> Option<SessionId> {
        let id = self.control.connected.load(Ordering::Acquire);
        (id != 0).then_some(SessionId(id))
    }

    /// Detach the current peer, leaving the listener open for another client.
    /// The engine receives ClientDisconnected if the peer had attached.
    pub fn disconnect_client(&self) -> bool {
        let Some(id) = self.connected_client() else { return false };
        self.control.detach.fetch_max(id.0, Ordering::Release);
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
        true
    }

    /// Disable the service and release the port. Also reports client detach to
    /// the engine when applicable, even if its regular message queue is full.
    pub fn stop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.control.stop.store(true, Ordering::Release);
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

impl Drop for DapServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Pure Rust connection to the engine. No ECS or VM objects cross this boundary.
pub struct EngineEndpoint {
    rx: Receiver<QueuedMessage>,
    tx: SyncSender<Output>,
    worker: Thread,
    control: Arc<Control>,
}

impl EngineEndpoint {
    pub fn try_recv(&self) -> Result<EngineMessage, TryRecvError> {
        self.rx.try_recv().map(QueuedMessage::take)
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<EngineMessage, RecvTimeoutError> {
        self.rx.recv_timeout(timeout).map(QueuedMessage::take)
    }

    pub fn respond(&self, id: RequestId, result: EngineResult) -> Result<(), SendError> {
        self.send(Output::Reply(id, result))
    }

    pub fn emit(&self, session: SessionId, event: DebugEvent) -> Result<(), SendError> {
        self.send(Output::Event(session, event))
    }

    fn send(&self, output: Output) -> Result<(), SendError> {
        let result = self.tx.try_send(output).map_err(|error| match error {
            TrySendError::Full(output) => {
                // Close a congested session instead of leaving a client waiting
                // forever for a response or for a state transition.
                let session = match output {
                    Output::Reply(id, _) => id.session(),
                    Output::Event(session, _) => session,
                };
                self.control.overflow.fetch_max(session.0, Ordering::Release);
                SendError::Full
            }
            TrySendError::Disconnected(_) => SendError::Closed,
        });
        self.worker.unpark();
        result
    }
}

impl Drop for EngineEndpoint {
    fn drop(&mut self) {
        self.worker.unpark();
    }
}

enum Output {
    Reply(RequestId, EngineResult),
    Event(SessionId, DebugEvent),
}

struct QueuedMessage {
    message: Option<EngineMessage>,
    count: Arc<AtomicUsize>,
}

impl QueuedMessage {
    fn take(mut self) -> EngineMessage {
        self.message.take().expect("queued engine message")
    }
}

impl Drop for QueuedMessage {
    fn drop(&mut self) {
        self.count.fetch_sub(1, Ordering::Release);
    }
}

pub(crate) struct Inbox {
    tx: Sender<QueuedMessage>,
    count: Arc<AtomicUsize>,
}

impl Inbox {
    pub(crate) fn offer(&self, message: EngineMessage) -> Result<(), String> {
        if self.count.load(Ordering::Acquire) >= INBOX_CAPACITY {
            return Err("MEngine DAP engine queue is busy".into());
        }
        self.send(message)
    }

    fn send(&self, message: EngineMessage) -> Result<(), String> {
        self.count.fetch_add(1, Ordering::AcqRel);
        self.tx.send(QueuedMessage { message: Some(message), count: Arc::clone(&self.count) })
            .map_err(|_| "MEngine debug engine is unavailable".into())
    }
}

fn serve(listener: TcpListener, control: &Control, inbox: Inbox, outbox: Receiver<Output>) {
    let mut active: Option<Connection> = None;
    while !control.stop.load(Ordering::Acquire) {
        if let Some(connection) = &mut active {
            let id = connection.session.id.0;
            if control.detach.load(Ordering::Acquire) == id {
                close(active.take(), control, &inbox, DisconnectReason::Editor);
            } else if control.overflow.load(Ordering::Acquire) == id {
                close(active.take(), control, &inbox, DisconnectReason::ConnectionLost);
            }
        }

        for _ in 0..OUTBOX_CAPACITY {
            match outbox.try_recv() {
                Ok(output) => {
                    if let Some(connection) = &mut active && connection.enqueue_output(output).is_err() {
                        close(active.take(), control, &inbox, DisconnectReason::ConnectionLost);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    close(active.take(), control, &inbox, DisconnectReason::ServerStopped);
                    return;
                }
            }
        }

        if let Some(connection) = &mut active {
            let reason = connection.service(&inbox).err().or_else(|| {
                connection.session.handshake_expired().then_some(DisconnectReason::ConnectionLost)
            });
            if let Some(reason) = reason {
                close(active.take(), control, &inbox, reason);
            } else if connection.session.closing {
                connection.notify_disconnect(&inbox, DisconnectReason::Requested);
            }
        }

        for _ in 0..8 {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    if stream.set_nodelay(true).and_then(|_| stream.set_nonblocking(true)).is_err() {
                        continue;
                    }
                    if active.is_some() {
                        reject_busy(&mut stream);
                    } else {
                        let id = SessionId(NEXT_SESSION.fetch_add(1, Ordering::Relaxed));
                        control.connected.store(id.0, Ordering::Release);
                        active = Some(Connection::new(stream, id));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    close(active.take(), control, &inbox, DisconnectReason::ServerStopped);
                    return;
                }
            }
        }

        if let Some(connection) = &mut active && connection.flush().is_err() {
            close(active.take(), control, &inbox, DisconnectReason::ConnectionLost);
        }
        thread::park_timeout(if active.is_some() { POLL_INTERVAL } else { LISTEN_INTERVAL });
    }
    close(active, control, &inbox, DisconnectReason::ServerStopped);
}

fn close(connection: Option<Connection>, control: &Control, inbox: &Inbox, reason: DisconnectReason) {
    if let Some(mut connection) = connection {
        control.connected.store(0, Ordering::Release);
        let _ = connection.stream.shutdown(Shutdown::Both);
        connection.notify_disconnect(inbox, reason);
    }
}

fn reject_busy(stream: &mut TcpStream) {
    let body = json!({ "category": "stderr", "output": "MEngine DAP server is busy: another client is connected.\n" });
    if let Ok(frame) = protocol::encode(&protocol::event(1, "output", Some(body))) {
        let _ = stream.write_all(&frame);
    }
    let _ = stream.shutdown(Shutdown::Both);
}

struct Connection {
    stream: TcpStream,
    session: Session,
    decoder: Decoder,
    frames: VecDeque<Vec<u8>>,
    written: usize,
    buffered: usize,
    write_progress: Option<Instant>,
    close_started: Option<Instant>,
    detached: bool,
}

impl Connection {
    fn new(stream: TcpStream, id: SessionId) -> Self {
        Self {
            stream, session: Session::new(id), decoder: Decoder::default(), frames: VecDeque::new(),
            written: 0, buffered: 0, write_progress: None, close_started: None, detached: false,
        }
    }

    fn service(&mut self, inbox: &Inbox) -> Result<(), DisconnectReason> {
        if let Some(start) = self.close_started {
            return if self.frames.is_empty() || start.elapsed() >= DISCONNECT_FLUSH {
                Err(DisconnectReason::Requested)
            } else {
                Ok(())
            };
        }
        self.read_requests(inbox).map_err(|_| DisconnectReason::ConnectionLost)?;
        if self.session.closing {
            self.close_started = Some(Instant::now());
        }
        Ok(())
    }

    fn read_requests(&mut self, inbox: &Inbox) -> io::Result<()> {
        let mut bytes = [0; 8192];
        for _ in 0..8 {
            match self.stream.read(&mut bytes) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => self.decoder.push(&bytes[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
            while let Some(packet) = self.decoder.next()? {
                for message in self.session.handle(packet, inbox) {
                    self.enqueue(message)?;
                }
                if self.session.closing {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn notify_disconnect(&mut self, inbox: &Inbox, reason: DisconnectReason) {
        if self.session.attached() && !self.detached {
            self.detached = true;
            // The sole producer can exceed the normal limit by one. A new
            // attach requires normal capacity before it can reserve this slot.
            let _ = inbox.send(EngineMessage::ClientDisconnected { session: self.session.id, reason });
        }
    }

    fn enqueue_output(&mut self, output: Output) -> io::Result<()> {
        let message = match output {
            Output::Reply(id, result) => self.session.complete(id, result),
            Output::Event(id, event) => self.session.publish(id, event),
        };
        if let Some(message) = message {
            self.enqueue(message)?;
        }
        Ok(())
    }

    fn enqueue(&mut self, message: Value) -> io::Result<()> {
        let frame = match protocol::encode(&message) {
            Ok(frame) => frame,
            Err(error) => {
                let (Some(seq), Some(request_seq), Some(command)) =
                    (message["seq"].as_u64(), message["request_seq"].as_u64(), message["command"].as_str()) else {
                    return Err(error);
                };
                protocol::encode(&protocol::response(seq, request_seq, command, Err("DAP response exceeds the size limit".into())))?
            }
        };
        if self.buffered + frame.len() > MAX_WRITE_QUEUE || self.frames.len() >= MAX_WRITE_FRAMES {
            return Err(io::Error::other("DAP client is not draining its output"));
        }
        self.buffered += frame.len();
        self.frames.push_back(frame);
        self.write_progress.get_or_insert_with(Instant::now);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        for _ in 0..MAX_WRITE_FRAMES {
            let Some(frame) = self.frames.front() else {
                self.write_progress = None;
                return Ok(());
            };
            match self.stream.write(&frame[self.written..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => {
                    self.written += count;
                    self.write_progress = Some(Instant::now());
                    if self.written == frame.len() {
                        self.buffered -= frame.len();
                        self.frames.pop_front();
                        self.written = 0;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        if self.write_progress.is_some_and(|progress| progress.elapsed() >= WRITE_TIMEOUT) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }
}
