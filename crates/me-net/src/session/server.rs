//! Authoritative server session state machine.

use std::collections::HashMap;

use super::{ReliableOutbox, SeqDedup, tokens_equal_ct};
use crate::protocol::{
    ClientInputFrame, MAX_CLIENTS, MAX_PACKET_BYTES, MAX_SNAPSHOT_ENTITIES, NET_PROTOCOL_VERSION,
    NetError, NetId, NetPacket, NetPeerId, NetRpcMessage, NetRpcTarget, ReplicatedEntityState,
    decode_packet, encode_packet, validate_rpc_bounds,
};
use crate::transport::NetTransport;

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
        let targets: Vec<(String, u32)> = self
            .peers
            .values()
            .filter(|p| p.connected)
            .map(|p| (p.addr.clone(), p.last_processed_input))
            .collect();
        let tick = self.server_tick;
        for (addr, last_processed_input) in targets {
            let packets = chunk_snapshot_packets(tick, last_processed_input, states)?;
            for packet in packets {
                match encode_packet(&packet) {
                    Ok(bytes) => {
                        if let Err(err) = self.transport.send(&addr, &bytes) {
                            tracing::warn!(target: "me_net::server", %addr, error = %err, "failed to send snapshot");
                            break;
                        }
                    }
                    Err(err) => {
                        tracing::warn!(target: "me_net::server", %addr, error = %err, "failed to encode snapshot");
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn poll(&mut self, dt: f32) -> Vec<ServerEvent> {
        let mut events = Vec::new();
        let dt = dt.max(0.0);

        while let Some((addr, raw)) = self.transport.recv() {
            match decode_packet(&raw) {
                Ok(packet) => self.handle_packet(addr, packet, &mut events),
                Err(err) => {
                    tracing::debug!(target: "me_net::server", error = %err, "dropped invalid packet");
                }
            }
        }

        let resend_secs = self.config.reliable_resend_secs;
        let timeout_secs = self.config.peer_timeout_secs;
        let reconnect_window_secs = self.config.reconnect_window_secs;
        let mut to_remove = Vec::new();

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
                if peer.disconnect_elapsed >= reconnect_window_secs {
                    to_remove.push((peer.peer_id, peer.addr.clone()));
                }
            }
        }

        for (pid, addr) in to_remove {
            self.peers.remove(&pid);
            if self.addr_to_peer.get(&addr) == Some(&pid) {
                self.addr_to_peer.remove(&addr);
            }
        }

        let tick_step = 1.0 / self.config.tick_rate_hz.max(1.0);
        self.tick_accum += dt;
        while self.tick_accum >= tick_step {
            self.tick_accum -= tick_step;
            self.server_tick = self.server_tick.wrapping_add(1);
        }

        events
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
        let packet = NetPacket::ConnectReject {
            reason: reason.into(),
        };
        self.send_packet_to(addr, &packet);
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
            NetPacket::Heartbeat {
                peer_id,
                client_time_ms,
            } => {
                if let Some(peer) = self.peers.get_mut(&peer_id)
                    && peer.connected
                    && peer.addr == addr
                {
                    peer.time_since_recv = 0.0;
                    let tick = self.server_tick;
                    self.send_packet_to(
                        &addr,
                        &NetPacket::HeartbeatAck {
                            server_tick: tick,
                            echoed_time_ms: client_time_ms,
                        },
                    );
                }
            }
            NetPacket::InputBatch {
                peer_id, inputs, ..
            } => {
                let Some(peer) = self.peers.get_mut(&peer_id) else {
                    return;
                };
                if !peer.connected || peer.addr != addr {
                    return;
                }
                peer.time_since_recv = 0.0;
                for input in inputs {
                    if peer.has_received_input && input.input_seq <= peer.last_processed_input {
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
        self.send_packet_to(
            &addr,
            &NetPacket::ConnectAccept {
                peer_id,
                session_token,
                server_tick: tick,
            },
        );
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

fn chunk_snapshot_packets(
    server_tick: u32,
    last_processed_input: u32,
    states: &[ReplicatedEntityState],
) -> Result<Vec<NetPacket>, NetError> {
    if states.is_empty() {
        return Ok(vec![NetPacket::Snapshot {
            server_tick,
            last_processed_input,
            states: Vec::new(),
        }]);
    }
    let mut packets = Vec::new();
    let mut chunk = Vec::new();
    for state in states {
        chunk.push(state.clone());
        let fits = chunk.len() <= MAX_SNAPSHOT_ENTITIES
            && encode_packet(&NetPacket::Snapshot {
                server_tick,
                last_processed_input,
                states: chunk.clone(),
            })
            .map(|bytes| bytes.len() <= MAX_PACKET_BYTES)
            .unwrap_or(false);
        if !fits {
            let overflow = chunk.pop().expect("non-empty chunk");
            if chunk.is_empty() {
                return Err(NetError::InvalidPayload(
                    "single entity state exceeds MAX_PACKET_BYTES".into(),
                ));
            }
            packets.push(NetPacket::Snapshot {
                server_tick,
                last_processed_input,
                states: std::mem::take(&mut chunk),
            });
            chunk.push(overflow);
        }
    }
    if !chunk.is_empty() {
        packets.push(NetPacket::Snapshot {
            server_tick,
            last_processed_input,
            states: chunk,
        });
    }
    Ok(packets)
}
