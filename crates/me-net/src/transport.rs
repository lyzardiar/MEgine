//! Transport abstractions: non-blocking UDP socket and deterministic in-memory hub.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Mutex};

use crate::protocol::{MAX_PACKET_BYTES, NetError};

/// Packet-oriented non-blocking network transport.
pub trait NetTransport: Send {
    fn local_addr(&self) -> String;
    fn send(&mut self, addr: &str, bytes: &[u8]) -> Result<(), NetError>;
    fn recv(&mut self) -> Option<(String, Vec<u8>)>;
}

/// Returns whether `MENGINE_NET_LOOPBACK_ONLY=1` is set in the process environment.
pub fn is_loopback_only_env() -> bool {
    std::env::var("MENGINE_NET_LOOPBACK_ONLY").ok().as_deref() == Some("1")
}

/// Non-blocking `std::net::UdpSocket` transport with optional loopback-only policy.
pub struct UdpTransport {
    socket: UdpSocket,
    local_addr: String,
    loopback_only: bool,
}

impl UdpTransport {
    pub fn bind(addr: &str) -> Result<Self, NetError> {
        Self::bind_with_loopback_policy(addr, is_loopback_only_env())
    }

    pub fn bind_with_loopback_policy(addr: &str, loopback_only: bool) -> Result<Self, NetError> {
        let resolved = resolve_socket_addr(addr, loopback_only)?;
        let socket =
            UdpSocket::bind(resolved).map_err(|err| NetError::Transport(err.to_string()))?;
        socket
            .set_nonblocking(true)
            .map_err(|err| NetError::Transport(err.to_string()))?;
        let local_addr = socket
            .local_addr()
            .map_err(|err| NetError::Transport(err.to_string()))?
            .to_string();
        Ok(Self {
            socket,
            local_addr,
            loopback_only,
        })
    }

    pub fn loopback_only(&self) -> bool {
        self.loopback_only
    }
}

impl NetTransport for UdpTransport {
    fn local_addr(&self) -> String {
        self.local_addr.clone()
    }

    fn send(&mut self, addr: &str, bytes: &[u8]) -> Result<(), NetError> {
        let target = resolve_socket_addr(addr, self.loopback_only)?;
        self.socket
            .send_to(bytes, target)
            .map_err(|err| NetError::Transport(err.to_string()))?;
        Ok(())
    }

    fn recv(&mut self) -> Option<(String, Vec<u8>)> {
        let mut buf = [0u8; MAX_PACKET_BYTES + 64];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((len, src)) => {
                    if self.loopback_only && !src.ip().is_loopback() {
                        tracing::debug!(target: "me_net::udp", src = %src, "dropped non-loopback packet");
                        continue;
                    }
                    return Some((src.to_string(), buf[..len].to_vec()));
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => return None,
                // Windows UDP sockets return ConnectionReset after an ICMP port-unreachable reply
                // and WSAEMSGSIZE (10040) when a datagram exceeds the receive buffer.
                Err(err)
                    if err.kind() == ErrorKind::ConnectionReset
                        || err.raw_os_error() == Some(10040) =>
                {
                    continue;
                }
                Err(err) => {
                    tracing::debug!(target: "me_net::udp", error = %err, "UDP recv error");
                    return None;
                }
            }
        }
    }
}

fn resolve_socket_addr(addr: &str, loopback_only: bool) -> Result<SocketAddr, NetError> {
    let mut addrs = addr
        .to_socket_addrs()
        .map_err(|err| NetError::Transport(format!("invalid address '{addr}': {err}")))?;
    let first = addrs
        .next()
        .ok_or_else(|| NetError::Transport(format!("address resolved empty: '{addr}'")))?;
    if loopback_only && !first.ip().is_loopback() {
        return Err(NetError::LoopbackOnlyRejected(addr.to_owned()));
    }
    Ok(first)
}

#[derive(Default)]
struct HubState {
    inboxes: HashMap<String, VecDeque<(String, Vec<u8>)>>,
    in_flight: VecDeque<(String, String, Vec<u8>)>,
    down_links: HashSet<(String, String)>,
    drop_every_n: Option<u32>,
    send_counter: u32,
}

impl HubState {
    fn link_key(a: &str, b: &str) -> (String, String) {
        if a <= b {
            (a.to_owned(), b.to_owned())
        } else {
            (b.to_owned(), a.to_owned())
        }
    }

    fn is_link_down(&self, a: &str, b: &str) -> bool {
        self.down_links.contains(&Self::link_key(a, b))
    }

    fn should_drop(&mut self) -> bool {
        self.send_counter = self.send_counter.wrapping_add(1);
        match self.drop_every_n {
            Some(n) if n > 0 => self.send_counter % n == 0,
            _ => false,
        }
    }
}

/// Deterministic in-memory packet router supporting controlled loss and link outages.
#[derive(Clone, Default)]
pub struct MemoryNetworkHub {
    state: Arc<Mutex<HubState>>,
}

impl MemoryNetworkHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, addr: &str) -> MemoryTransport {
        let mut guard = self.state.lock().expect("memory hub lock poisoned");
        guard.inboxes.entry(addr.to_owned()).or_default();
        MemoryTransport {
            addr: addr.to_owned(),
            hub: Arc::clone(&self.state),
        }
    }

    pub fn set_packet_loss_pattern(&self, drop_every_n: Option<u32>) {
        let mut guard = self.state.lock().expect("memory hub lock poisoned");
        guard.drop_every_n = drop_every_n;
        guard.send_counter = 0;
    }

    pub fn set_link_down(&self, addr_a: &str, addr_b: &str, down: bool) {
        let mut guard = self.state.lock().expect("memory hub lock poisoned");
        let key = HubState::link_key(addr_a, addr_b);
        if down {
            guard.down_links.insert(key);
        } else {
            guard.down_links.remove(&key);
        }
    }

    /// Delivers all currently queued packets whose link is up into recipient inboxes.
    pub fn step_deliver(&self) {
        let mut guard = self.state.lock().expect("memory hub lock poisoned");
        let pending = std::mem::take(&mut guard.in_flight);
        for (src, dst, bytes) in pending {
            if guard.is_link_down(&src, &dst) {
                continue;
            }
            if let Some(inbox) = guard.inboxes.get_mut(&dst) {
                inbox.push_back((src, bytes));
            }
        }
    }

    pub fn in_flight_count(&self) -> usize {
        self.state
            .lock()
            .expect("memory hub lock poisoned")
            .in_flight
            .len()
    }
}

/// Endpoint attached to a [`MemoryNetworkHub`].
pub struct MemoryTransport {
    addr: String,
    hub: Arc<Mutex<HubState>>,
}

impl NetTransport for MemoryTransport {
    fn local_addr(&self) -> String {
        self.addr.clone()
    }

    fn send(&mut self, addr: &str, bytes: &[u8]) -> Result<(), NetError> {
        let mut guard = self.hub.lock().expect("memory hub lock poisoned");
        if guard.is_link_down(&self.addr, addr) || guard.should_drop() {
            return Ok(());
        }
        guard
            .in_flight
            .push_back((self.addr.clone(), addr.to_owned(), bytes.to_vec()));
        Ok(())
    }

    fn recv(&mut self) -> Option<(String, Vec<u8>)> {
        let mut guard = self.hub.lock().expect("memory hub lock poisoned");
        guard
            .inboxes
            .get_mut(&self.addr)
            .and_then(VecDeque::pop_front)
    }
}
