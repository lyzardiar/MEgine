use rquickjs::{Array, Ctx, Function, IntoJs, Object, Value, function::Opt, object::Property};
use std::{
    cell::RefCell,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const MIN_PORT: u16 = 1024;
const MAX_PEERS: usize = 16;
const MAX_MESSAGE: usize = 4096;
const MAX_PENDING: usize = 64 * 1024;
const POLL_FRAMES: usize = 16;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const ACCEPT: u8 = 1;
const FULL: u8 = 2;

type Event = (&'static str, usize, String);

pub(super) fn install<'js>(ctx: &Ctx<'js>, guard: impl Fn(&Ctx<'js>) -> rquickjs::Result<()> + 'js) -> rquickjs::Result<()> {
    install_transport(ctx, guard, Transport::default())
}

fn install_transport<'js>(ctx: &Ctx<'js>, guard: impl Fn(&Ctx<'js>) -> rquickjs::Result<()> + 'js, transport: Transport) -> rquickjs::Result<()> {
    let state = RefCell::new(transport);
    let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>| {
        if op == "address" { return state.borrow().address.to_string().into_js(&ctx); }
        guard(&ctx)?;
        let string = |arg: Opt<Value<'js>>| arg.0.and_then(|value| value.into_string()).map(|value| value.to_string()).transpose();
        let port = |arg: Opt<Value<'js>>| integer(arg, MIN_PORT as u32, u16::MAX as u32).map(|port| port as u16);
        match op.as_str() {
            "host" => match (port(a), integer(b, 1, MAX_PEERS as u32)) {
                (Some(port), Some(max_peers)) => result(state.borrow_mut().host(port, max_peers as usize)),
                _ => format!("Expected a TCP port from {MIN_PORT} to {} and a peer limit from 1 to {MAX_PEERS}", u16::MAX),
            }.into_js(&ctx),
            "join" => {
                let Some(port) = port(b) else { return format!("Expected a TCP port from {MIN_PORT} to {}", u16::MAX).into_js(&ctx); };
                let ip = string(a)?.unwrap_or_default();
                result(state.borrow_mut().join(&ip, port)).into_js(&ctx)
            }
            "send" => {
                let peer = integer(a, 0, MAX_PEERS as u32).map(|peer| peer as usize);
                let data = string(b)?;
                let status = match (peer, data) {
                    (Some(peer), Some(data)) => result(state.borrow_mut().send(peer, &data)),
                    _ => "Expected a peer ID and a string".into(),
                };
                status.into_js(&ctx)
            }
            "close" => {
                state.borrow_mut().close();
                Ok(Value::new_undefined(ctx))
            }
            "poll" => {
                let events = state.borrow_mut().poll();
                let array = Array::new(ctx.clone())?;
                for (index, (kind, peer, data)) in events.into_iter().enumerate() {
                    let row = Array::new(ctx.clone())?;
                    row.set(0, kind)?;
                    row.set(1, peer as u32)?;
                    row.set(2, data)?;
                    array.set(index, row)?;
                }
                Ok(array.into_value())
            }
            _ => unreachable!("LAN function operation is fixed by its wrapper"),
        }
    })?;
    let factory: Function = ctx.eval(r#"(call) => {
        const stringify = JSON.stringify;
        return Object.freeze({
            host: (port, maxPeers) => call("host", port, maxPeers), join: (ip, port) => call("join", ip, port),
            poll: () => stringify(call("poll")), send: (peer, data) => call("send", peer, data),
            close: () => call("close"), address: () => call("address"),
        });
    }"#)?;
    let api: Object = factory.call((call,))?;
    ctx.globals().prop("MELan", Property::from(api))
}

fn result(value: Result<(), String>) -> String { value.err().unwrap_or_default() }

fn integer(arg: Opt<Value<'_>>, min: u32, max: u32) -> Option<u32> {
    let number = arg.0?.as_number()?;
    ((min as f64..=max as f64).contains(&number) && number.fract() == 0.0).then_some(number as u32)
}

fn lan_ip(ip: Ipv4Addr) -> bool { ip.is_loopback() || ip.is_private() }

fn local_address() -> Ipv4Addr {
    let route = || -> io::Result<Ipv4Addr> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        // Select the local route without sending a packet.
        socket.connect((Ipv4Addr::new(192, 168, 255, 254), MIN_PORT))?;
        match socket.local_addr()? {
            SocketAddr::V4(address) if address.ip().is_private() => Ok(*address.ip()),
            _ => Ok(Ipv4Addr::LOCALHOST),
        }
    };
    route().unwrap_or(Ipv4Addr::LOCALHOST)
}

#[derive(Default)]
enum Mode {
    #[default]
    Idle,
    Hosting { listeners: Vec<TcpListener>, peers: Vec<Option<Peer>> },
    Joined(Peer),
}

struct Transport {
    address: Ipv4Addr,
    loopback_only: bool,
    mode: Mode,
    connecting: Option<Receiver<io::Result<TcpStream>>>,
    joining: bool,
}

impl Default for Transport {
    fn default() -> Self {
        if std::env::var_os("MENGINE_LAN_LOOPBACK_ONLY").is_some_and(|value| value == "1") {
            Self::loopback()
        } else {
            Self::new(local_address())
        }
    }
}

impl Transport {
    fn new(address: Ipv4Addr) -> Self {
        Self { address, loopback_only: false, mode: Mode::Idle, connecting: None, joining: false }
    }

    fn loopback() -> Self { Self { loopback_only: true, ..Self::new(Ipv4Addr::LOCALHOST) } }

    fn host(&mut self, port: u16, max_peers: usize) -> Result<(), String> {
        if self.joining || !matches!(self.mode, Mode::Idle) { return Err("LAN session is already active".into()); }
        let bind = |ip| -> io::Result<TcpListener> {
            let listener = TcpListener::bind((ip, port))?;
            listener.set_nonblocking(true)?;
            Ok(listener)
        };
        let mut listeners = vec![bind(Ipv4Addr::LOCALHOST).map_err(|error| format!("Cannot listen on TCP {port}: {error}"))?];
        if self.address != Ipv4Addr::LOCALHOST {
            listeners.push(bind(self.address).map_err(|error| format!("Cannot listen on {}:{port}: {error}", self.address))?);
        }
        self.mode = Mode::Hosting { listeners, peers: (0..max_peers).map(|_| None).collect() };
        Ok(())
    }

    fn join(&mut self, ip: &str, port: u16) -> Result<(), String> {
        let ip = ip.trim().parse::<Ipv4Addr>().ok().filter(|ip| lan_ip(*ip)).ok_or_else(|| "Expected a private or loopback IPv4 address".to_owned())?;
        if self.loopback_only && !ip.is_loopback() { return Err("LAN replay requires a loopback IPv4 address".into()); }
        if !matches!(self.mode, Mode::Idle) || self.joining { return Err("LAN session is already active".into()); }
        self.reap_cancelled();
        if self.connecting.is_some() { return Err("Previous LAN connection is still closing".into()); }
        let address = SocketAddrV4::new(ip, port).into();
        let (send, receive) = mpsc::sync_channel(1);
        thread::Builder::new().name("me-lan-connect".into()).spawn(move || {
            let _ = send.send(TcpStream::connect_timeout(&address, CONNECT_TIMEOUT));
        }).map_err(|error| format!("Cannot start LAN connection: {error}"))?;
        self.connecting = Some(receive);
        self.joining = true;
        Ok(())
    }

    fn close(&mut self) {
        self.mode = Mode::Idle;
        self.joining = false;
        self.reap_cancelled();
    }

    fn reap_cancelled(&mut self) {
        if !self.joining && self.connecting.as_ref().is_some_and(|receiver| !matches!(receiver.try_recv(), Err(TryRecvError::Empty))) {
            self.connecting = None;
        }
    }

    fn send(&mut self, id: usize, data: &str) -> Result<(), String> {
        let peer = match &mut self.mode {
            Mode::Hosting { peers, .. } => id.checked_sub(1).and_then(|index| peers.get_mut(index)).and_then(Option::as_mut),
            Mode::Joined(peer) if id == 0 && peer.deadline.is_none() => Some(peer),
            _ => None,
        };
        peer.ok_or_else(|| "LAN peer is unavailable".to_owned())?.queue(data)
    }

    fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(receiver) = &self.connecting {
            let arrival = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(io::Error::other("Connection worker stopped"))),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(arrival) = arrival {
                self.connecting = None;
                if std::mem::take(&mut self.joining) {
                    match arrival.and_then(|stream| Peer::new(stream, true)) {
                        Ok(peer) => self.mode = Mode::Joined(peer),
                        Err(error) => events.push(("error", 0, format!("Cannot join LAN room: {error}"))),
                    }
                }
            }
        }
        match &mut self.mode {
            Mode::Hosting { listeners, peers } => {
                for (index, slot) in peers.iter_mut().enumerate() {
                    if let Some(peer) = slot && !peer.poll(index + 1, &mut events) { *slot = None; }
                }
                for listener in listeners { Self::accept(listener, peers, &mut events, self.loopback_only); }
            }
            Mode::Joined(peer) => {
                if !peer.poll(0, &mut events) { self.mode = Mode::Idle; }
            }
            Mode::Idle => {}
        }
        events
    }

    fn accept(listener: &TcpListener, peers: &mut [Option<Peer>], events: &mut Vec<Event>, loopback_only: bool) {
        for _ in 0..8 {
            let (mut stream, address) = match listener.accept() {
                Ok(connection) => connection,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => { events.push(("error", 0, format!("Cannot accept LAN peer: {error}"))); break; }
            };
            if !matches!(address, SocketAddr::V4(address) if lan_ip(*address.ip()) && (!loopback_only || address.ip().is_loopback())) { continue; }
            let Some(index) = peers.iter().position(Option::is_none) else {
                if stream.set_nonblocking(true).is_ok() { let _ = stream.write(&[FULL]); }
                continue;
            };
            match Peer::new(stream, false) {
                Ok(peer) => { peers[index] = Some(peer); events.push(("open", index + 1, String::new())); }
                Err(error) => events.push(("error", index + 1, format!("Cannot initialize LAN peer: {error}"))),
            }
        }
    }
}

struct Peer {
    stream: TcpStream,
    input: Vec<u8>,
    output: Vec<u8>,
    sent: usize,
    deadline: Option<Instant>,
    overflow: bool,
}

impl Peer {
    fn new(stream: TcpStream, joining: bool) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream, input: Vec::new(), output: if joining { Vec::new() } else { vec![ACCEPT] }, sent: 0,
            deadline: joining.then(|| Instant::now() + CONNECT_TIMEOUT), overflow: false,
        })
    }

    fn is_open(&self) -> bool { self.deadline.is_none() }

    fn queue(&mut self, data: &str) -> Result<(), String> {
        if data.len() > MAX_MESSAGE { return Err(format!("LAN message exceeds {MAX_MESSAGE} bytes")); }
        if self.overflow || self.output.len() - self.sent + 2 + data.len() > MAX_PENDING {
            self.overflow = true;
            return Err("LAN peer send queue is full".into());
        }
        if self.sent != 0 {
            self.output.drain(..self.sent);
            self.sent = 0;
        }
        self.output.extend_from_slice(&(data.len() as u16).to_be_bytes());
        self.output.extend_from_slice(data.as_bytes());
        Ok(())
    }

    fn poll(&mut self, id: usize, events: &mut Vec<Event>) -> bool {
        match self.step(id, events) {
            Ok(true) => true,
            status => {
                if let Err(error) = status { events.push(("error", id, error.to_string())); }
                if self.is_open() { events.push(("close", id, String::new())); }
                false
            }
        }
    }

    fn step(&mut self, id: usize, events: &mut Vec<Event>) -> io::Result<bool> {
        if self.overflow { return Err(io::Error::other("LAN peer send queue is full")); }
        if self.deadline.is_some_and(|deadline| Instant::now() >= deadline) { return Err(io::Error::other("LAN room did not reply")); }
        if self.sent < self.output.len() {
            match self.stream.write(&self.output[self.sent..]) {
                Ok(0) => return Ok(false),
                Ok(count) => self.sent += count,
                Err(error) if retry(&error) => {},
                Err(error) => return Err(error),
            }
            if self.sent == self.output.len() { self.output.clear(); self.sent = 0; }
        }
        let mut budget = POLL_FRAMES;
        self.decode(id, events, &mut budget)?;
        if budget == 0 { return Ok(true); }
        let mut bytes = [0; MAX_MESSAGE + 2];
        match self.stream.read(&mut bytes) {
            Ok(0) if !self.is_open() => Err(io::Error::other("LAN room closed before accepting the connection")),
            Ok(0) if !self.input.is_empty() => Err(io::Error::other("Incomplete LAN message")),
            Ok(0) => Ok(false),
            Ok(count) => {
                self.input.extend_from_slice(&bytes[..count]);
                self.decode(id, events, &mut budget)?;
                Ok(true)
            }
            Err(error) if retry(&error) => Ok(true),
            Err(error) => Err(error),
        }
    }

    fn decode(&mut self, id: usize, events: &mut Vec<Event>, budget: &mut usize) -> io::Result<()> {
        let mut consumed = 0;
        if !self.is_open() && let Some(&status) = self.input.first() {
            match status {
                ACCEPT => { self.deadline = None; events.push(("open", id, String::new())); consumed = 1; }
                FULL => return Err(io::Error::other("Room is full")),
                _ => return Err(io::Error::other("Invalid LAN room response")),
            }
        }
        while *budget > 0 && let Some(header) = self.input.get(consumed..consumed + 2) {
            let len = u16::from_be_bytes([header[0], header[1]]) as usize;
            if len > MAX_MESSAGE { return Err(io::Error::other("Oversized LAN message")); }
            let end = consumed + 2 + len;
            let Some(data) = self.input.get(consumed + 2..end) else { break; };
            let text = std::str::from_utf8(data).map_err(|_| io::Error::other("Invalid UTF-8 LAN message"))?;
            events.push(("data", id, text.to_owned()));
            consumed = end;
            *budget -= 1;
        }
        self.input.drain(..consumed);
        Ok(())
    }
}

fn retry(error: &io::Error) -> bool { matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) }

#[cfg(test)]
mod tests {
    use super::*;

    fn room(max_peers: usize) -> (Transport, u16) {
        let mut host = Transport::new(Ipv4Addr::LOCALHOST);
        host.host(0, max_peers).unwrap();
        let Mode::Hosting { listeners, .. } = &host.mode else { unreachable!() };
        let port = listeners[0].local_addr().unwrap().port();
        (host, port)
    }

    fn until(mut step: impl FnMut() -> bool) {
        let end = Instant::now() + CONNECT_TIMEOUT;
        while !step() {
            assert!(Instant::now() < end, "timed out waiting for LAN event");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn client(host: &mut Transport, port: u16) -> Transport {
        let mut client = Transport::new(Ipv4Addr::LOCALHOST);
        client.join("127.0.0.1", port).unwrap();
        until(|| {
            host.poll();
            client.poll().contains(&("open", 0, String::new()))
        });
        client
    }

    #[test]
    fn lan_replay_never_binds_or_connects_to_the_private_network() {
        let mut host = Transport::loopback();
        host.host(0, 1).unwrap();
        let Mode::Hosting { listeners, .. } = &host.mode else { unreachable!() };
        assert_eq!(listeners.len(), 1);
        let address = listeners[0].local_addr().unwrap();
        assert!(address.ip().is_loopback());
        let mut guest = Transport::loopback();
        assert!(guest.join("192.168.1.2", address.port()).unwrap_err().contains("loopback"));
        assert!(guest.connecting.is_none());
        guest.join("127.0.0.1", address.port()).unwrap();
        until(|| {
            host.poll();
            guest.poll().contains(&("open", 0, String::new()))
        });
    }

    #[test]
    fn lan_loopback_delivers_utf8_frames_and_reuses_closed_slot() {
        let (mut host, port) = room(1);
        let mut client = client(&mut host, port);
        assert!(client.send(0, &"x".repeat(MAX_MESSAGE + 1)).is_err());
        client.send(0, "你好\n\"!").unwrap();
        client.send(0, "").unwrap();
        host.send(1, "ack").unwrap();
        let (mut host_events, mut client_events) = (Vec::new(), Vec::new());
        until(|| {
            host_events.extend(host.poll());
            client_events.extend(client.poll());
            host_events.len() >= 2 && !client_events.is_empty()
        });
        assert_eq!(host_events, [("data", 1, "你好\n\"!".into()), ("data", 1, String::new())]);
        assert_eq!(client_events, [("data", 0, "ack".into())]);
        client.close();
        until(|| host.poll().contains(&("close", 1, String::new())));
        client.join("127.0.0.1", port).unwrap();
        until(|| {
            client.poll();
            host.poll().contains(&("open", 1, String::new()))
        });
    }

    #[test]
    fn lan_full_room_reports_error_and_malformed_frame_closes_peer() {
        let (mut host, port) = room(2);
        let mut first = client(&mut host, port);
        let _second = client(&mut host, port);
        let mut extra = Transport::new(Ipv4Addr::LOCALHOST);
        assert!(extra.join("8.8.8.8", port).is_err());
        assert!(extra.join("127.0.0.1:1", port).is_err());
        extra.join("127.0.0.1", port).unwrap();
        until(|| {
            host.poll();
            extra.poll().contains(&("error", 0, "Room is full".into()))
        });
        let Mode::Joined(peer) = &mut first.mode else { unreachable!() };
        peer.stream.write_all(&[255, 255]).unwrap();
        let mut events = Vec::new();
        until(|| {
            events.extend(host.poll());
            events.contains(&("close", 1, String::new()))
        });
        assert!(events.contains(&("error", 1, "Oversized LAN message".into())));
    }

    #[test]
    fn lan_quickjs_installs_frozen_api_and_honors_operation_guard() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            install(&ctx, |_| Ok(())).unwrap();
            let value: String = ctx.eval(r#"JSON.stringify([Object.isFrozen(MELan), MELan.poll(), MELan.join("8.8.8.8", 1024), MELan.send(0, "test"), typeof MELan.address()])"#).unwrap();
            assert_eq!(value, r#"[true,"[]","Expected a private or loopback IPv4 address","LAN peer is unavailable","string"]"#);
            let invalid: bool = ctx.eval(r#"[MELan.host(1023, 1), MELan.host(1024, 17), MELan.join("127.0.0.1", 65536), MELan.join("127.0.0.1", 1024.5)].every(Boolean)"#).unwrap();
            assert!(invalid);
        });
        let guarded = rquickjs::Context::full(&runtime).unwrap();
        guarded.with(|ctx| {
            install(&ctx, |ctx| Err(rquickjs::Exception::throw_type(ctx, "denied"))).unwrap();
            assert!(ctx.eval::<String, _>("MELan.address()").is_ok());
            assert!(ctx.eval::<String, _>("MELan.poll()").is_err());
        });
    }

    #[test]
    fn lan_quickjs_sends_to_peer_id_from_parsed_open_event() {
        let (host, port) = room(1);
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            install_transport(&ctx, |_| Ok(()), host).unwrap();
            let mut client = Transport::new(Ipv4Addr::LOCALHOST);
            client.join("127.0.0.1", port).unwrap();
            until(|| {
                let status: Option<String> = ctx.eval(r#"(() => {
                    const peer = JSON.parse(MELan.poll()).find(event => event[0] === "open");
                    return peer ? MELan.send(peer[1], JSON.stringify({ready: true})) : undefined;
                })()"#).unwrap();
                if let Some(status) = status { assert_eq!(status, ""); }
                client.poll().contains(&("data", 0, r#"{"ready":true}"#.into()))
            });
            let status: String = ctx.eval(r#"MELan.send(JSON.parse("0"), "test")"#).unwrap();
            assert_eq!(status, "LAN peer is unavailable");
        });
    }
}
