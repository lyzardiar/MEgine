//! Authoritative server session state machine.

use std::collections::HashMap;

use super::{ReliableOutbox, SeqDedup, tokens_equal_ct};
use crate::protocol::{
    ClientInputFrame, MAX_CLIENTS, MAX_PACKET_BYTES, MAX_SNAPSHOT_ENTITIES, NET_PROTOCOL_VERSION,
    NetError, NetId, NetPacket, NetPeerId, NetRpcMessage, NetRpcTarget, ReplicatedEntityState,
    ReplicatedPropValue, decode_packet, encode_packet, seq_le, validate_rpc_bounds,
};
use crate::transport::NetTransport;

const MAX_PACKETS_PER_POLL: usize = 1024;
const MAX_TICKS_PER_POLL: u32 = 16;

#[derive(Clone, Debug)]
pub struct NetServerConfig {
    pub max_clients: usize,
    pub tick_rate_hz: f32,
    pub snapshot_rate_hz: f32,
    pub peer_timeout_secs: f32,
    pub reconnect_window_secs: f32,
    pub reliable_resend_secs: f32,
}

impl Default for NetServerConfig {
    fn default() -> Self {
        Self {
            max_clients: MAX_CLIENTS,
            tick_rate_hz: 60.0,
            snapshot_rate_hz: 20.0,
            peer_timeout_secs: 5.0,
            reconnect_window_secs: 15.0,
            reliable_resend_secs: 0.1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerEvent {
    PeerConnected { peer_id: NetPeerId, addr: String },
    PeerReconnected { peer_id: NetPeerId, addr: String },
    PeerDisconnected { peer_id: NetPeerId },
    InputReceived { peer_id: NetPeerId, input: ClientInputFrame },
    RpcReceived { rpc: NetRpcMessage },
}

struct ServerPeer {
    peer_id: NetPeerId,
    addr: String,
    session_token: u64,
    connected: bool,
    time_since_recv: f32,
    disconnect_elapsed: f32,
    last_processed_input: u32,
    has_received_input: bool,
    outbox: ReliableOutbox,
    recv_dedup: SeqDedup,
}

/// Authoritative multiplayer server session generic over [`NetTransport`].
pub struct NetServerSession<T: NetTransport> {
    transport: T,
    config: NetServerConfig,
    peers: HashMap<NetPeerId, ServerPeer>,
    addr_to_peer: HashMap<String, NetPeerId>,
    entity_owners: HashMap<NetId, NetPeerId>,
    next_peer_id: u32,
    server_tick: u32,
    tick_accum: f32,
}

impl<T: NetTransport> NetServerSession<T> {
    pub fn new(transport: T, config: NetServerConfig) -> Self {
        Self {
            transport,
            config,
            peers: HashMap::new(),
            addr_to_peer: HashMap::new(),
            entity_owners: HashMap::new(),
            next_peer_id: 1,
            server_tick: 0,
            tick_accum: 0.0,
        }
    }

    pub fn server_tick(&self) -> u32 {
        self.server_tick
    }

    pub fn peer_count(&self) -> usize {
        self.peers.values().filter(|p| p.connected).count()
    }

    pub fn connected_peers(&self) -> Vec<NetPeerId> {
        let mut ids: Vec<NetPeerId> = self
            .peers
            .values()
            .filter(|p| p.connected)
            .map(|p| p.peer_id)
            .collect();
        ids.sort();
        ids
    }

    pub fn local_addr(&self) -> String {
        self.transport.local_addr()
    }

    /// Removes the ownership record for a despawned network entity.
    pub fn remove_entity_owner(&mut self, net_id: NetId) {
        self.entity_owners.remove(&net_id);
    }

    /// Removes ownership records for entities not present in `live_ids`.
    pub fn prune_entity_owners(&mut self, live_ids: &[u64]) {
        if live_ids.is_empty() {
            self.entity_owners.clear();
            return;
        }
        if live_ids.len() <= 16 {
            self.entity_owners.retain(|id, _| live_ids.contains(&id.0));
        } else {
            let live: std::collections::HashSet<u64> = live_ids.iter().copied().collect();
            self.entity_owners.retain(|id, _| live.contains(&id.0));
        }
    }

    pub fn send_rpc(&mut self, rpc: NetRpcMessage) -> Result<(), NetError> {
        self.send_rpc_filtered(rpc, None)
    }

    fn send_rpc_filtered(
        &mut self,
        rpc: NetRpcMessage,
        exclude_peer: Option<NetPeerId>,
    ) -> Result<(), NetError> {
        validate_rpc_bounds(&rpc)?;
        let targets = match rpc.target {
            NetRpcTarget::Server => return Ok(()),
            NetRpcTarget::All => self.connected_peers(),
            NetRpcTarget::Peer(pid) => {
                if self.peers.get(&pid).is_some_and(|p| p.connected) {
                    vec![pid]
                } else {
                    Vec::new()
                }
            }
            NetRpcTarget::Owner => match self.entity_owners.get(&rpc.net_id).copied() {
                Some(pid)
                    if pid != NetPeerId::SERVER
                        && self.peers.get(&pid).is_some_and(|p| p.connected) =>
                {
                    vec![pid]
                }
                _ => Vec::new(),
            },
        };
        for peer_id in targets {
            if Some(peer_id) == exclude_peer {
                continue;
            }
            if let Err(err) = self.queue_peer_rpc(peer_id, rpc.clone()) {
                tracing::warn!(target: "me_net::server", ?peer_id, error = %err, "failed to send RPC to peer");
            }
        }
        Ok(())
    }

    pub fn publish_snapshot(&mut self, states: &[ReplicatedEntityState]) -> Result<(), NetError> {
        for state in states {
            self.entity_owners.insert(state.net_id, state.owner_peer);
        }
        let mut targets_by_input: Vec<(u32, Vec<NetPeerId>)> = Vec::new();
        for peer in self.peers.values().filter(|p| p.connected) {
            if let Some((_, peer_ids)) = targets_by_input
                .iter_mut()
                .find(|(last, _)| *last == peer.last_processed_input)
            {
                peer_ids.push(peer.peer_id);
            } else {
                targets_by_input.push((peer.last_processed_input, vec![peer.peer_id]));
            }
        }
        if targets_by_input.is_empty() {
            return Ok(());
        }
        let tick = self.server_tick;
        let chunk_ranges = plan_snapshot_chunks(states)?;
        for (last_processed_input, peer_ids) in targets_by_input {
            let encoded_chunks = encode_snapshot_chunks(tick, last_processed_input, states, &chunk_ranges)?;
            for peer_id in peer_ids {
                let Some(peer) = self.peers.get(&peer_id) else {
                    continue;
                };
                for bytes in &encoded_chunks {
                    if let Err(err) = self.transport.send(&peer.addr, bytes) {
                        tracing::warn!(target: "me_net::server", addr = %peer.addr, error = %err, "failed to send snapshot");
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn poll(&mut self, dt: f32) -> Vec<ServerEvent> {
        let mut events = Vec::new();
        let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };

        let mut recv_count = 0usize;
        while recv_count < MAX_PACKETS_PER_POLL {
            let Some((addr, raw)) = self.transport.recv() else { break; };
            recv_count += 1;
            match decode_packet(&raw) {
                Ok(packet) => self.handle_packet(addr, packet, &mut events),
                Err(err) => {
                    tracing::debug!(target: "me_net::server", error = %err, "dropped invalid packet");
                }
            }
        }

        let resend_secs = self.config.reliable_resend_secs;
        let timeout_secs = self.config.peer_timeout_secs;

        for peer in self.peers.values_mut() {
            if peer.connected {
                peer.time_since_recv += dt;
                for bytes in peer.outbox.collect_resends(dt, resend_secs) {
                    let _ = self.transport.send(&peer.addr, &bytes);
                }
                if peer.time_since_recv >= timeout_secs {
                    peer.connected = false;
                    peer.disconnect_elapsed = 0.0;
                    events.push(ServerEvent::PeerDisconnected {
                        peer_id: peer.peer_id,
                    });
                }
            } else {
                peer.disconnect_elapsed += dt;
            }
        }
        self.prune_expired_peers();

        let tick_step = 1.0 / self.config.tick_rate_hz.max(1.0);
        self.tick_accum += dt;
        let mut ticks = 0u32;
        while self.tick_accum >= tick_step && ticks < MAX_TICKS_PER_POLL {
            self.tick_accum -= tick_step;
            self.server_tick = self.server_tick.wrapping_add(1);
            ticks += 1;
        }
        if self.tick_accum >= tick_step {
            self.tick_accum %= tick_step;
        }

        events
    }

    fn prune_expired_peers(&mut self) {
        let reconnect_window_secs = self.config.reconnect_window_secs;
        let mut to_remove = Vec::new();
        for peer in self.peers.values() {
            if !peer.connected && peer.disconnect_elapsed >= reconnect_window_secs {
                to_remove.push((peer.peer_id, peer.addr.clone()));
            }
        }
        for (pid, addr) in to_remove {
            self.peers.remove(&pid);
            if self.addr_to_peer.get(&addr) == Some(&pid) {
                self.addr_to_peer.remove(&addr);
            }
        }
    }

    fn queue_peer_rpc(&mut self, peer_id: NetPeerId, rpc: NetRpcMessage) -> Result<(), NetError> {
        let Some(peer) = self.peers.get_mut(&peer_id) else {
            return Ok(());
        };
        if !peer.connected {
            return Ok(());
        }
        let seq = peer.outbox.alloc_seq();
        let bytes = peer.outbox.enqueue(peer_id, seq, rpc)?;
        self.transport.send(&peer.addr, &bytes)
    }

    fn send_packet_to(&mut self, addr: &str, packet: &NetPacket) {
        if let Ok(bytes) = encode_packet(packet) {
            let _ = self.transport.send(addr, &bytes);
        }
    }

    fn reject(&mut self, addr: &str, reason: impl Into<String>) {
        self.send_packet_to(addr, &NetPacket::ConnectReject { reason: reason.into() });
    }

    fn handle_packet(&mut self, addr: String, packet: NetPacket, events: &mut Vec<ServerEvent>) {
        match packet {
            NetPacket::ConnectRequest {
                protocol,
                session_token,
                reconnect_peer,
            } => self.handle_connect(addr, protocol, session_token, reconnect_peer, events),
            NetPacket::Disconnect { peer_id } => {
                if self.peers.get(&peer_id).is_some_and(|p| p.addr == addr)
                    && let Some(peer) = self.peers.remove(&peer_id)
                {
                    if self.addr_to_peer.get(&peer.addr) == Some(&peer_id) {
                        self.addr_to_peer.remove(&peer.addr);
                    }
                    if peer.connected {
                        events.push(ServerEvent::PeerDisconnected { peer_id });
                    }
                }
            }
            NetPacket::Heartbeat { peer_id, client_time_ms } => {
                if let Some(peer) = self.peers.get_mut(&peer_id) && peer.connected && peer.addr == addr {
                    peer.time_since_recv = 0.0;
                    let tick = self.server_tick;
                    self.send_packet_to(&addr, &NetPacket::HeartbeatAck { server_tick: tick, echoed_time_ms: client_time_ms });
                }
            }
            NetPacket::InputBatch { peer_id, inputs, .. } => {
                let Some(peer) = self.peers.get_mut(&peer_id) else {
                    return;
                };
                if !peer.connected || peer.addr != addr {
                    return;
                }
                peer.time_since_recv = 0.0;
                for input in inputs {
                    if peer.has_received_input && seq_le(input.input_seq, peer.last_processed_input) {
                        continue;
                    }
                    peer.last_processed_input = input.input_seq;
                    peer.has_received_input = true;
                    events.push(ServerEvent::InputReceived { peer_id, input });
                }
            }
            NetPacket::Rpc { reliable_seq, rpc } => self.handle_rpc(addr, reliable_seq, rpc, events),
            NetPacket::ReliableAck { reliable_seq } => {
                if let Some(&peer_id) = self.addr_to_peer.get(&addr)
                    && let Some(peer) = self.peers.get_mut(&peer_id)
                    && peer.connected
                    && peer.addr == addr
                {
                    peer.time_since_recv = 0.0;
                    peer.outbox.ack(reliable_seq);
                }
            }
            _ => {}
        }
    }

    fn handle_connect(
        &mut self,
        addr: String,
        protocol: u16,
        session_token: u64,
        reconnect_peer: Option<NetPeerId>,
        events: &mut Vec<ServerEvent>,
    ) {
        if protocol != NET_PROTOCOL_VERSION {
            self.reject(&addr, format!("protocol mismatch: expected {NET_PROTOCOL_VERSION}, got {protocol}"));
            return;
        }
        if session_token == 0 {
            self.reject(&addr, "invalid session token");
            return;
        }
        if let Some(pid) = reconnect_peer {
            let addr_taken_by_other = self.addr_to_peer.get(&addr).is_some_and(|&other| {
                other != pid && self.peers.get(&other).is_some_and(|p| p.connected)
            });
            let can_reconnect = !addr_taken_by_other
                && self
                    .peers
                    .get(&pid)
                    .is_some_and(|p| !p.connected && tokens_equal_ct(p.session_token, session_token));
            if !can_reconnect {
                self.reject(&addr, "reconnect rejected");
                return;
            }
            let peer = self.peers.get_mut(&pid).expect("checked peer");
            let old_addr = peer.addr.clone();
            peer.addr = addr.clone();
            peer.connected = true;
            peer.time_since_recv = 0.0;
            peer.disconnect_elapsed = 0.0;
            if old_addr != addr && self.addr_to_peer.get(&old_addr) == Some(&pid) {
                self.addr_to_peer.remove(&old_addr);
            }
            self.addr_to_peer.insert(addr.clone(), pid);
            let tick = self.server_tick;
            self.send_packet_to(&addr, &NetPacket::ConnectAccept { peer_id: pid, session_token, server_tick: tick });
            events.push(ServerEvent::PeerReconnected { peer_id: pid, addr });
            return;
        }
        if let Some(&existing_id) = self.addr_to_peer.get(&addr)
            && let Some(peer) = self.peers.get_mut(&existing_id)
            && peer.connected
        {
            if tokens_equal_ct(peer.session_token, session_token) {
                peer.time_since_recv = 0.0;
                let tick = self.server_tick;
                self.send_packet_to(&addr, &NetPacket::ConnectAccept { peer_id: existing_id, session_token, server_tick: tick });
            } else {
                self.reject(&addr, "address already connected");
            }
            return;
        }
        self.prune_expired_peers();
        if self.peers.len() >= self.config.max_clients.min(MAX_CLIENTS) {
            self.reject(&addr, "server full");
            return;
        }
        let peer_id = NetPeerId(self.next_peer_id);
        self.next_peer_id = self.next_peer_id.wrapping_add(1).max(1);
        self.addr_to_peer.insert(addr.clone(), peer_id);
        self.peers.insert(
            peer_id,
            ServerPeer {
                peer_id,
                addr: addr.clone(),
                session_token,
                connected: true,
                time_since_recv: 0.0,
                disconnect_elapsed: 0.0,
                last_processed_input: 0,
                has_received_input: false,
                outbox: ReliableOutbox::new(),
                recv_dedup: SeqDedup::default(),
            },
        );
        let tick = self.server_tick;
        self.send_packet_to(&addr, &NetPacket::ConnectAccept { peer_id, session_token, server_tick: tick });
        events.push(ServerEvent::PeerConnected { peer_id, addr });
    }

    fn handle_rpc(
        &mut self,
        addr: String,
        reliable_seq: u32,
        mut rpc: NetRpcMessage,
        events: &mut Vec<ServerEvent>,
    ) {
        let Some(&peer_id) = self.addr_to_peer.get(&addr) else {
            return;
        };
        let is_new = {
            let Some(peer) = self.peers.get_mut(&peer_id) else {
                return;
            };
            if !peer.connected || peer.addr != addr {
                return;
            }
            peer.time_since_recv = 0.0;
            peer.recv_dedup.mark_seen(reliable_seq)
        };
        self.send_packet_to(&addr, &NetPacket::ReliableAck { reliable_seq });
        if !is_new {
            return;
        }
        rpc.sender = peer_id;
        match rpc.target {
            NetRpcTarget::Server | NetRpcTarget::Peer(NetPeerId::SERVER) => {
                events.push(ServerEvent::RpcReceived { rpc });
            }
            NetRpcTarget::All | NetRpcTarget::Owner | NetRpcTarget::Peer(_) => {
                if self.entity_owners.get(&rpc.net_id) != Some(&peer_id) {
                    tracing::debug!(
                        target: "me_net::server",
                        ?peer_id,
                        net_id = ?rpc.net_id,
                        target = ?rpc.target,
                        "rejected unauthorized client RPC relay"
                    );
                    return;
                }
                if rpc.target == NetRpcTarget::All {
                    events.push(ServerEvent::RpcReceived { rpc: rpc.clone() });
                    let _ = self.send_rpc_filtered(rpc, Some(peer_id));
                } else {
                    let _ = self.send_rpc_filtered(rpc, None);
                }
            }
        }
    }
}

/// Conservative O(1) upper bound on the `rkyv`-archived size of a `ReplicatedEntityState`.
/// Avoids per-entity serialization and heap allocation when planning snapshot chunks;
/// `encode_snapshot_chunks` retains its `PacketTooLarge` split fallback for rare edge cases.
#[inline]
fn estimate_entity_state_bytes(state: &ReplicatedEntityState) -> usize {
    // ArchivedReplicatedEntityState inline layout (rkyv 0.8 little-endian):
    // NetId(8) + NetPeerId(4) + Option<NetTransformSample>(56) + ArchivedVec(8) + pad(4) = 80 bytes.
    let mut bytes = 80;
    if !state.props.is_empty() {
        // Alignment slack before out-of-line align-8 prop elements.
        bytes += 7;
        for (key, value) in &state.props {
            // Tuple (ArchivedString(8), ArchivedReplicatedPropValue(16)) = 24 bytes.
            bytes += 24;
            if key.len() > 8 {
                bytes += key.len() + 7;
            }
            if let ReplicatedPropValue::String(s) = value && s.len() > 8 {
                bytes += s.len() + 7;
            }
        }
    }
    bytes
}

fn empty_snapshot_overhead_bytes() -> Result<usize, NetError> {
    static OVERHEAD: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    if let Some(&cached) = OVERHEAD.get() { return Ok(cached); }
    let measured = encode_packet(&NetPacket::Snapshot { server_tick: 0, last_processed_input: 0, states: Vec::new() })?.len();
    let _ = OVERHEAD.set(measured);
    Ok(measured)
}

/// Plans snapshot chunk boundaries once per tick using allocation-free conservative estimates.
fn plan_snapshot_chunks(
    states: &[ReplicatedEntityState],
) -> Result<Vec<std::ops::Range<usize>>, NetError> {
    if states.is_empty() {
        return Ok(vec![0..0]);
    }
    let overhead = empty_snapshot_overhead_bytes()?;
    let mut ranges = Vec::new();
    let mut chunk_start = 0usize;
    let mut chunk_bytes = overhead;
    for (idx, state) in states.iter().enumerate() {
        let entry_bytes = estimate_entity_state_bytes(state);
        let chunk_len = idx - chunk_start;
        // Reserve up to 7 bytes alignment slack per entry during estimation.
        let estimated = chunk_bytes + entry_bytes + 7;
        if chunk_len > 0 && (chunk_len >= MAX_SNAPSHOT_ENTITIES || estimated > MAX_PACKET_BYTES) {
            ranges.push(chunk_start..idx);
            chunk_start = idx;
            chunk_bytes = overhead + entry_bytes;
        } else {
            chunk_bytes += entry_bytes;
        }
    }
    if chunk_start < states.len() {
        ranges.push(chunk_start..states.len());
    }
    Ok(ranges)
}

/// Encodes planned snapshot chunks once per unique `last_processed_input`, binary-splitting on overflow.
pub(crate) fn encode_snapshot_chunks(
    server_tick: u32,
    last_processed_input: u32,
    states: &[ReplicatedEntityState],
    ranges: &[std::ops::Range<usize>],
) -> Result<Vec<Vec<u8>>, NetError> {
    let mut out = Vec::with_capacity(ranges.len());
    let mut scratch = NetPacket::Snapshot {
        server_tick,
        last_processed_input,
        states: Vec::new(),
    };
    let encode_range = |packet: &mut NetPacket, slice: &[ReplicatedEntityState]| -> Result<Vec<u8>, NetError> {
        if let NetPacket::Snapshot { states: buf, .. } = packet {
            buf.clear();
            buf.extend(slice.iter().cloned());
        }
        encode_packet(packet)
    };
    for range in ranges {
        let mut start = range.start;
        let end = range.end;
        if start == end {
            out.push(encode_range(&mut scratch, &[])?);
            continue;
        }
        while start < end {
            match encode_range(&mut scratch, &states[start..end]) {
                Ok(bytes) => {
                    out.push(bytes);
                    break;
                }
                Err(NetError::PacketTooLarge { .. }) if end - start > 1 => {
                    let mut lo = 1usize;
                    let mut hi = end - start - 1;
                    let mut best: Option<(usize, Vec<u8>)> = None;
                    while lo <= hi {
                        let mid = lo + (hi - lo) / 2;
                        match encode_range(&mut scratch, &states[start..start + mid]) {
                            Ok(bytes) => {
                                best = Some((mid, bytes));
                                lo = mid + 1;
                            }
                            Err(NetError::PacketTooLarge { .. }) => {
                                hi = mid - 1;
                            }
                            Err(err) => return Err(err),
                        }
                    }
                    let Some((fit_len, bytes)) = best else {
                        return Err(NetError::InvalidPayload(
                            "single entity state exceeds MAX_PACKET_BYTES".into(),
                        ));
                    };
                    out.push(bytes);
                    start += fit_len;
                }
                Err(NetError::PacketTooLarge { .. }) => {
                    return Err(NetError::InvalidPayload(
                        "single entity state exceeds MAX_PACKET_BYTES".into(),
                    ));
                }
                Err(err) => return Err(err),
            }
        }
    }
    Ok(out)
}
