//! Predicting multiplayer client session state machine.

use std::net::{SocketAddr, ToSocketAddrs};

use super::{ReliableOutbox, SeqDedup, next_session_token};
use crate::prediction::{PredictionBuffer, SnapshotInterpolator};
use crate::protocol::{
    ClientInputFrame, NET_PROTOCOL_VERSION, NetConnectionState, NetError, NetId, NetPacket,
    NetPeerId, NetRpcMessage, NetRpcTarget, ReplicatedEntityState, decode_packet, encode_packet,
    seq_gt, seq_max,
};
use crate::transport::NetTransport;

const REDUNDANT_INPUT_COUNT: usize = 4;
const MAX_PACKETS_PER_POLL: usize = 1024;

#[derive(Clone, Debug)]
pub struct NetClientConfig {
    pub server_addr: String,
    pub tick_rate_hz: f32,
    pub heartbeat_interval_secs: f32,
    pub timeout_secs: f32,
    pub reconnect_backoff_secs: f32,
    pub max_reconnect_attempts: u32,
    pub interpolation_delay_secs: f32,
    pub reliable_resend_secs: f32,
}

impl Default for NetClientConfig {
    fn default() -> Self {
        Self {
            server_addr: String::new(),
            tick_rate_hz: 60.0,
            heartbeat_interval_secs: 0.5,
            timeout_secs: 3.0,
            reconnect_backoff_secs: 0.5,
            max_reconnect_attempts: 8,
            interpolation_delay_secs: 0.10,
            reliable_resend_secs: 0.1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientEvent {
    Connected { peer_id: NetPeerId, server_tick: u32 },
    Reconnected { peer_id: NetPeerId, server_tick: u32 },
    Disconnected { reason: String },
    SnapshotReceived {
        server_tick: u32,
        last_processed_input: u32,
        states: Vec<ReplicatedEntityState>,
    },
    RpcReceived { rpc: NetRpcMessage },
}

/// Predicting multiplayer client session generic over [`NetTransport`].
pub struct NetClientSession<T: NetTransport> {
    transport: T,
    config: NetClientConfig,
    expected_server_addr: Option<SocketAddr>,
    state: NetConnectionState,
    peer_id: Option<NetPeerId>,
    session_token: u64,
    server_tick: u32,
    last_ack_snapshot_tick: u32,
    next_input_seq: u32,
    rtt_ms: f32,
    has_rtt: bool,
    clock_secs: f64,
    time_since_recv: f32,
    heartbeat_timer: f32,
    reconnect_timer: f32,
    reconnect_attempts: u32,
    prediction: PredictionBuffer,
    interpolator: SnapshotInterpolator,
    outbox: ReliableOutbox,
    recv_dedup: SeqDedup,
}

impl<T: NetTransport> NetClientSession<T> {
    pub fn new(mut transport: T, config: NetClientConfig) -> Self {
        let expected_server_addr = resolve_expected_addr(&config.server_addr);
        let session_token = next_session_token(&transport.local_addr(), &config.server_addr);
        if let Ok(bytes) = encode_packet(&NetPacket::ConnectRequest {
            protocol: NET_PROTOCOL_VERSION,
            session_token,
            reconnect_peer: None,
        }) {
            let _ = transport.send(&config.server_addr, &bytes);
        }
        Self {
            transport,
            config,
            expected_server_addr,
            state: NetConnectionState::Connecting,
            peer_id: None,
            session_token,
            server_tick: 0,
            last_ack_snapshot_tick: 0,
            next_input_seq: 1,
            rtt_ms: 0.0,
            has_rtt: false,
            clock_secs: 0.0,
            time_since_recv: 0.0,
            heartbeat_timer: 0.0,
            reconnect_timer: 0.0,
            reconnect_attempts: 0,
            prediction: PredictionBuffer::default(),
            interpolator: SnapshotInterpolator::default(),
            outbox: ReliableOutbox::new(),
            recv_dedup: SeqDedup::default(),
        }
    }

    pub fn state(&self) -> NetConnectionState {
        self.state
    }

    pub fn peer_id(&self) -> Option<NetPeerId> {
        self.peer_id
    }

    pub fn session_token(&self) -> u64 {
        self.session_token
    }

    pub fn rtt_ms(&self) -> f32 {
        self.rtt_ms
    }

    pub fn server_tick(&self) -> u32 {
        self.server_tick
    }

    pub fn interpolator(&self) -> &SnapshotInterpolator {
        &self.interpolator
    }

    pub fn prediction_mut(&mut self) -> &mut PredictionBuffer {
        &mut self.prediction
    }

    pub fn local_addr(&self) -> String {
        self.transport.local_addr()
    }

    pub fn interpolation_render_time(&self) -> Option<f64> {
        self.interpolator
            .latest_time()
            .map(|latest| (latest - f64::from(self.config.interpolation_delay_secs)).max(0.0))
    }

    pub fn disconnect(&mut self) {
        if let Some(peer_id) = self.peer_id {
            self.send_packet(&NetPacket::Disconnect { peer_id });
        }
        self.state = NetConnectionState::Disconnected;
    }

    pub fn submit_input(
        &mut self,
        move_axis: [f32; 3],
        look_yaw: f32,
        buttons: u32,
        predicted_pos: [f32; 3],
    ) -> Result<ClientInputFrame, NetError> {
        let input_seq = self.next_input_seq;
        self.next_input_seq = self.next_input_seq.wrapping_add(1).max(1);
        let frame = ClientInputFrame {
            input_seq,
            tick: self.server_tick,
            move_axis,
            look_yaw,
            buttons,
        };
        self.prediction.push(frame, predicted_pos);
        if self.state == NetConnectionState::Connected
            && let Some(peer_id) = self.peer_id
        {
            let batch = NetPacket::InputBatch {
                peer_id,
                ack_snapshot_tick: self.last_ack_snapshot_tick,
                inputs: self.prediction.recent_inputs(REDUNDANT_INPUT_COUNT),
            };
            let bytes = encode_packet(&batch)?;
            self.transport.send(&self.config.server_addr, &bytes)?;
        }
        Ok(frame)
    }

    pub fn send_rpc(
        &mut self,
        net_id: NetId,
        method: String,
        payload: String,
        target: NetRpcTarget,
    ) -> Result<u32, NetError> {
        let seq = self.outbox.alloc_seq();
        let rpc = NetRpcMessage {
            seq,
            net_id,
            method,
            payload,
            target,
            sender: self.peer_id.unwrap_or(NetPeerId::SERVER),
        };
        let bytes = self.outbox.enqueue(NetPeerId::SERVER, seq, rpc)?;
        if self.state == NetConnectionState::Connected {
            self.transport.send(&self.config.server_addr, &bytes)?;
        }
        Ok(seq)
    }

    pub fn poll(&mut self, dt: f32) -> Vec<ClientEvent> {
        let mut events = Vec::new();
        let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        self.clock_secs += f64::from(dt);

        let mut recv_count = 0usize;
        while recv_count < MAX_PACKETS_PER_POLL {
            let Some((addr, raw)) = self.transport.recv() else { break; };
            recv_count += 1;
            if !self.matches_server_addr(&addr) {
                tracing::debug!(target: "me_net::client", src = %addr, "dropped packet from unexpected address");
                continue;
            }
            match decode_packet(&raw) {
                Ok(packet) => self.handle_packet(packet, &mut events),
                Err(err) => {
                    tracing::debug!(target: "me_net::client", error = %err, "dropped invalid packet");
                }
            }
        }

        match self.state {
            NetConnectionState::Connecting | NetConnectionState::Reconnecting => {
                self.reconnect_timer += dt;
                if self.reconnect_timer >= self.config.reconnect_backoff_secs {
                    self.reconnect_timer = 0.0;
                    if self.reconnect_attempts >= self.config.max_reconnect_attempts {
                        let reason = if self.state == NetConnectionState::Reconnecting {
                            "reconnect failed"
                        } else {
                            "connect timeout"
                        };
                        self.state = NetConnectionState::Disconnected;
                        events.push(ClientEvent::Disconnected {
                            reason: reason.into(),
                        });
                    } else {
                        self.reconnect_attempts += 1;
                        self.send_connect_request();
                    }
                }
            }
            NetConnectionState::Connected => {
                self.time_since_recv += dt;
                self.heartbeat_timer += dt;
                if self.heartbeat_timer >= self.config.heartbeat_interval_secs {
                    self.heartbeat_timer = 0.0;
                    if let Some(peer_id) = self.peer_id {
                        self.send_packet(&NetPacket::Heartbeat {
                            peer_id,
                            client_time_ms: self.clock_ms(),
                        });
                    }
                }
                for bytes in self.outbox.collect_resends(dt, self.config.reliable_resend_secs) {
                    let _ = self.transport.send(&self.config.server_addr, &bytes);
                }
                if self.time_since_recv >= self.config.timeout_secs {
                    self.state = NetConnectionState::Reconnecting;
                    self.reconnect_timer = 0.0;
                    self.reconnect_attempts = 0;
                    self.send_connect_request();
                }
            }
            NetConnectionState::Disconnected => {}
        }

        events
    }

    fn clock_ms(&self) -> u32 {
        ((self.clock_secs * 1000.0) as u64) as u32
    }

    fn send_packet(&mut self, packet: &NetPacket) {
        if let Ok(bytes) = encode_packet(packet) {
            let _ = self.transport.send(&self.config.server_addr, &bytes);
        }
    }

    fn send_connect_request(&mut self) {
        let packet = NetPacket::ConnectRequest {
            protocol: NET_PROTOCOL_VERSION,
            session_token: self.session_token,
            reconnect_peer: if self.state == NetConnectionState::Reconnecting {
                self.peer_id
            } else {
                None
            },
        };
        self.send_packet(&packet);
    }

    fn matches_server_addr(&self, src: &str) -> bool {
        if let Some(expected) = self.expected_server_addr
            && let Ok(parsed) = src.parse::<SocketAddr>()
        {
            return canonical_socket_addr(parsed) == expected;
        }
        src == self.config.server_addr
    }

    fn handle_packet(&mut self, packet: NetPacket, events: &mut Vec<ClientEvent>) {
        if self.state == NetConnectionState::Disconnected {
            return;
        }
        match packet {
            NetPacket::ConnectAccept {
                peer_id,
                session_token,
                server_tick,
            } => {
                if session_token != self.session_token {
                    return;
                }
                let was_connecting = self.state == NetConnectionState::Connecting;
                let was_reconnecting = self.state == NetConnectionState::Reconnecting;
                let server_restarted = seq_gt(self.server_tick, server_tick);
                self.state = NetConnectionState::Connected;
                self.peer_id = Some(peer_id);
                if was_connecting || server_restarted {
                    self.server_tick = server_tick;
                    self.last_ack_snapshot_tick = server_tick;
                    self.interpolator.clear();
                    self.prediction.clear();
                } else {
                    self.server_tick = server_tick;
                }
                self.time_since_recv = 0.0;
                self.reconnect_attempts = 0;
                self.reconnect_timer = 0.0;
                self.heartbeat_timer = 0.0;
                if was_reconnecting {
                    events.push(ClientEvent::Reconnected {
                        peer_id,
                        server_tick,
                    });
                } else {
                    events.push(ClientEvent::Connected {
                        peer_id,
                        server_tick,
                    });
                }
                for entry in &self.outbox.queue {
                    let _ = self.transport.send(&self.config.server_addr, &entry.encoded);
                }
            }
            NetPacket::ConnectReject { reason } => {
                self.state = NetConnectionState::Disconnected;
                self.peer_id = None;
                events.push(ClientEvent::Disconnected { reason });
            }
            NetPacket::Disconnect { .. } => {
                self.state = NetConnectionState::Disconnected;
                events.push(ClientEvent::Disconnected {
                    reason: "server disconnect".into(),
                });
            }
            NetPacket::HeartbeatAck {
                server_tick,
                echoed_time_ms,
            } => {
                self.server_tick = seq_max(self.server_tick, server_tick);
                self.time_since_recv = 0.0;
                let delta = self.clock_ms().wrapping_sub(echoed_time_ms);
                if delta < (1u32 << 31) {
                    let sample = delta as f32;
                    self.rtt_ms = if self.has_rtt {
                        self.rtt_ms * 0.8 + sample * 0.2
                    } else {
                        self.has_rtt = true;
                        sample
                    };
                }
            }
            NetPacket::Snapshot {
                server_tick,
                last_processed_input,
                states,
            } => {
                self.server_tick = seq_max(self.server_tick, server_tick);
                self.last_ack_snapshot_tick = seq_max(self.last_ack_snapshot_tick, server_tick);
                self.time_since_recv = 0.0;
                self.interpolator
                    .push_snapshot(server_tick, self.config.tick_rate_hz, &states);
                events.push(ClientEvent::SnapshotReceived {
                    server_tick,
                    last_processed_input,
                    states,
                });
            }
            NetPacket::Rpc { reliable_seq, rpc } => {
                self.time_since_recv = 0.0;
                self.send_packet(&NetPacket::ReliableAck { reliable_seq });
                if self.recv_dedup.mark_seen(reliable_seq) {
                    events.push(ClientEvent::RpcReceived { rpc });
                }
            }
            NetPacket::ReliableAck { reliable_seq } => {
                self.time_since_recv = 0.0;
                self.outbox.ack(reliable_seq);
            }
            _ => {}
        }
    }
}

fn canonical_socket_addr(addr: SocketAddr) -> SocketAddr {
    SocketAddr::new(addr.ip().to_canonical(), addr.port())
}

fn resolve_expected_addr(addr: &str) -> Option<SocketAddr> {
    addr.parse::<SocketAddr>()
        .ok()
        .or_else(|| addr.to_socket_addrs().ok().and_then(|mut it| it.next()))
        .map(canonical_socket_addr)
}
