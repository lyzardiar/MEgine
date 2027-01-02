//! Versioned binary wire protocol for `me-net` with BLAKE3 integrity tags.

use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const NET_PROTOCOL_MAGIC: [u8; 8] = *b"MENET001";
pub const NET_PROTOCOL_VERSION: u16 = 1;
pub const MAX_PACKET_BYTES: usize = 1200;
pub const MAX_RPC_METHOD_BYTES: usize = 64;
pub const MAX_RPC_PAYLOAD_BYTES: usize = 512;
pub const MAX_SNAPSHOT_ENTITIES: usize = 128;
pub const MAX_ENTITY_PROPS: usize = 32;
pub const MAX_CLIENTS: usize = 32;

const MAX_INPUT_BATCH_FRAMES: usize = 32;
const MAX_PROP_KEY_BYTES: usize = 64;
const MAX_REASON_BYTES: usize = 256;
const CHECKSUM_TAG_BYTES: usize = 4;
pub const PACKET_HEADER_BYTES: usize = NET_PROTOCOL_MAGIC.len() + CHECKSUM_TAG_BYTES;

/// Wrapping RFC-1982 comparison: returns `true` if `a` is strictly ahead of `b`.
#[inline]
pub(crate) fn seq_gt(a: u32, b: u32) -> bool {
    a != b && a.wrapping_sub(b) < (1u32 << 31)
}

/// Wrapping RFC-1982 comparison: returns `true` if `a` is behind or equal to `b`.
#[inline]
pub(crate) fn seq_le(a: u32, b: u32) -> bool {
    !seq_gt(a, b)
}

/// Wrapping RFC-1982 maximum of two sequence or tick counters.
#[inline]
pub(crate) fn seq_max(a: u32, b: u32) -> u32 {
    if seq_gt(a, b) { a } else { b }
}

/// Logical peer identifier assigned by the authoritative server.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct NetPeerId(pub u32);

impl NetPeerId {
    pub const SERVER: Self = Self(0);
}

/// Stable network entity identifier independent of any ECS representation.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct NetId(pub u64);

impl NetId {
    pub const NONE: Self = Self(0);
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum NetRole {
    #[default]
    Offline,
    Server,
    Client,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum NetConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct NetTransformSample {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub linear_velocity: [f32; 3],
}

impl Default for NetTransformSample {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            linear_velocity: [0.0; 3],
        }
    }
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum ReplicatedPropValue {
    Bool(bool),
    Int(i64),
    Float(f32),
    Vec3([f32; 3]),
    String(String),
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct ReplicatedEntityState {
    pub net_id: NetId,
    pub owner_peer: NetPeerId,
    pub transform: Option<NetTransformSample>,
    pub props: Vec<(String, ReplicatedPropValue)>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum NetRpcTarget {
    Server,
    All,
    Owner,
    Peer(NetPeerId),
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct NetRpcMessage {
    pub seq: u32,
    pub net_id: NetId,
    pub method: String,
    pub payload: String,
    pub target: NetRpcTarget,
    pub sender: NetPeerId,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct ClientInputFrame {
    pub input_seq: u32,
    pub tick: u32,
    pub move_axis: [f32; 3],
    pub look_yaw: f32,
    pub buttons: u32,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum NetPacket {
    ConnectRequest {
        protocol: u16,
        session_token: u64,
        reconnect_peer: Option<NetPeerId>,
    },
    ConnectAccept {
        peer_id: NetPeerId,
        session_token: u64,
        server_tick: u32,
    },
    ConnectReject {
        reason: String,
    },
    Disconnect {
        peer_id: NetPeerId,
    },
    Heartbeat {
        peer_id: NetPeerId,
        client_time_ms: u32,
    },
    HeartbeatAck {
        server_tick: u32,
        echoed_time_ms: u32,
    },
    InputBatch {
        peer_id: NetPeerId,
        ack_snapshot_tick: u32,
        inputs: Vec<ClientInputFrame>,
    },
    Snapshot {
        server_tick: u32,
        last_processed_input: u32,
        states: Vec<ReplicatedEntityState>,
    },
    Rpc {
        reliable_seq: u32,
        rpc: NetRpcMessage,
    },
    ReliableAck {
        reliable_seq: u32,
    },
}

#[derive(Debug, Error)]
pub enum NetError {
    #[error("packet too short: {len} bytes (minimum {PACKET_HEADER_BYTES})")]
    PacketTooShort { len: usize },
    #[error("packet too large: {len} bytes (maximum {max})")]
    PacketTooLarge { len: usize, max: usize },
    #[error("invalid protocol magic")]
    BadMagic,
    #[error("packet checksum mismatch")]
    ChecksumMismatch,
    #[error("wire codec error: {0}")]
    Codec(String),
    #[error("invalid packet payload: {0}")]
    InvalidPayload(String),
    #[error("transport error: {0}")]
    Transport(String),
    #[error("loopback-only policy rejected non-loopback address: {0}")]
    LoopbackOnlyRejected(String),
    #[error("reliable RPC queue full for peer {peer_id:?}")]
    ReliableQueueFull { peer_id: NetPeerId },
}

const MAX_SCRATCH_RETAIN_BYTES: usize = 64 * 1024;

thread_local! {
    static ENCODE_SCRATCH: std::cell::RefCell<Vec<u8>> =
        std::cell::RefCell::new(Vec::with_capacity(MAX_PACKET_BYTES));
    static DECODE_SCRATCH: std::cell::RefCell<AlignedVec<16>> =
        std::cell::RefCell::new(AlignedVec::with_capacity(MAX_PACKET_BYTES));
}

#[cfg(test)]
pub(crate) fn decode_scratch_ptr_and_cap() -> (usize, usize) {
    DECODE_SCRATCH.with(|cell| {
        let buf = cell.borrow();
        (buf.as_ptr() as usize, buf.capacity())
    })
}

/// Serializes a packet using `rkyv` with an 8-byte magic header and 4-byte BLAKE3 tag.
pub fn encode_packet(packet: &NetPacket) -> Result<Vec<u8>, NetError> {
    validate_packet(packet)?;
    ENCODE_SCRATCH.with(|cell| {
        let mut scratch = std::mem::take(&mut *cell.borrow_mut());
        scratch.clear();
        if scratch.capacity() < MAX_PACKET_BYTES {
            scratch.reserve(MAX_PACKET_BYTES - scratch.capacity());
        }
        let filled = rkyv::api::high::to_bytes_in::<_, RkyvError>(packet, scratch)
            .map_err(|err| NetError::Codec(err.to_string()))?;
        let total_len = PACKET_HEADER_BYTES + filled.len();
        let result = if total_len > MAX_PACKET_BYTES {
            Err(NetError::PacketTooLarge {
                len: total_len,
                max: MAX_PACKET_BYTES,
            })
        } else {
            let tag = blake3::hash(&filled);
            let mut out = Vec::with_capacity(total_len);
            out.extend_from_slice(&NET_PROTOCOL_MAGIC);
            out.extend_from_slice(&tag.as_bytes()[..CHECKSUM_TAG_BYTES]);
            out.extend_from_slice(&filled);
            Ok(out)
        };
        *cell.borrow_mut() = if filled.capacity() > MAX_SCRATCH_RETAIN_BYTES {
            Vec::with_capacity(MAX_PACKET_BYTES)
        } else {
            filled
        };
        result
    })
}

/// Validates framing, magic, BLAKE3 checksum, `bytecheck` layout, bounds, and finite floats.
pub fn decode_packet(bytes: &[u8]) -> Result<NetPacket, NetError> {
    if bytes.len() < PACKET_HEADER_BYTES {
        return Err(NetError::PacketTooShort { len: bytes.len() });
    }
    if bytes.len() > MAX_PACKET_BYTES {
        return Err(NetError::PacketTooLarge {
            len: bytes.len(),
            max: MAX_PACKET_BYTES,
        });
    }
    if bytes[..NET_PROTOCOL_MAGIC.len()] != NET_PROTOCOL_MAGIC {
        return Err(NetError::BadMagic);
    }
    let payload = &bytes[PACKET_HEADER_BYTES..];
    let expected = blake3::hash(payload);
    if bytes[NET_PROTOCOL_MAGIC.len()..PACKET_HEADER_BYTES]
        != expected.as_bytes()[..CHECKSUM_TAG_BYTES]
    {
        return Err(NetError::ChecksumMismatch);
    }
    // Copy into an aligned scratch buffer because offset 12 is not 8-byte aligned for u64/i64 fields.
    let packet = DECODE_SCRATCH.with(|cell| {
        let mut aligned = cell.borrow_mut();
        if aligned.capacity() > MAX_SCRATCH_RETAIN_BYTES {
            *aligned = AlignedVec::with_capacity(MAX_PACKET_BYTES);
        }
        aligned.clear();
        aligned.extend_from_slice(payload);
        let result = rkyv::from_bytes::<NetPacket, RkyvError>(&aligned)
            .map_err(|err| NetError::Codec(err.to_string()));
        aligned.clear();
        result
    })?;
    validate_packet(&packet)?;
    Ok(packet)
}

pub fn validate_rpc_bounds(rpc: &NetRpcMessage) -> Result<(), NetError> {
    if rpc.method.is_empty() || rpc.method.len() > MAX_RPC_METHOD_BYTES {
        return Err(NetError::InvalidPayload(format!(
            "RPC method length {} out of bounds (1..={MAX_RPC_METHOD_BYTES})",
            rpc.method.len()
        )));
    }
    if rpc.payload.len() > MAX_RPC_PAYLOAD_BYTES {
        return Err(NetError::InvalidPayload(format!(
            "RPC payload length {} exceeds {MAX_RPC_PAYLOAD_BYTES}",
            rpc.payload.len()
        )));
    }
    Ok(())
}

fn validate_packet(packet: &NetPacket) -> Result<(), NetError> {
    match packet {
        NetPacket::ConnectReject { reason } => {
            if reason.len() > MAX_REASON_BYTES {
                return Err(NetError::InvalidPayload("connect reject reason too long".into()));
            }
        }
        NetPacket::InputBatch { inputs, .. } => {
            if inputs.len() > MAX_INPUT_BATCH_FRAMES {
                return Err(NetError::InvalidPayload(format!(
                    "input batch length {} exceeds {MAX_INPUT_BATCH_FRAMES}",
                    inputs.len()
                )));
            }
            for frame in inputs {
                ensure_finite3(frame.move_axis, "move_axis")?;
                if !frame.look_yaw.is_finite() {
                    return Err(NetError::InvalidPayload("non-finite look_yaw".into()));
                }
            }
        }
        NetPacket::Snapshot { states, .. } => {
            if states.len() > MAX_SNAPSHOT_ENTITIES {
                return Err(NetError::InvalidPayload(format!(
                    "snapshot entity count {} exceeds {MAX_SNAPSHOT_ENTITIES}",
                    states.len()
                )));
            }
            for state in states {
                validate_entity_state(state)?;
            }
        }
        NetPacket::Rpc { rpc, .. } => validate_rpc_bounds(rpc)?,
        NetPacket::ConnectRequest { .. }
        | NetPacket::ConnectAccept { .. }
        | NetPacket::Disconnect { .. }
        | NetPacket::Heartbeat { .. }
        | NetPacket::HeartbeatAck { .. }
        | NetPacket::ReliableAck { .. } => {}
    }
    Ok(())
}

fn validate_entity_state(state: &ReplicatedEntityState) -> Result<(), NetError> {
    if let Some(tf) = &state.transform {
        ensure_finite3(tf.position, "position")?;
        ensure_finite4(tf.rotation, "rotation")?;
        ensure_finite3(tf.scale, "scale")?;
        ensure_finite3(tf.linear_velocity, "linear_velocity")?;
    }
    if state.props.len() > MAX_ENTITY_PROPS {
        return Err(NetError::InvalidPayload(format!(
            "entity prop count {} exceeds {MAX_ENTITY_PROPS}",
            state.props.len()
        )));
    }
    for (key, value) in &state.props {
        if key.len() > MAX_PROP_KEY_BYTES {
            return Err(NetError::InvalidPayload("entity prop key too long".into()));
        }
        match value {
            ReplicatedPropValue::Float(v) if !v.is_finite() => {
                return Err(NetError::InvalidPayload("non-finite float prop".into()));
            }
            ReplicatedPropValue::Vec3(v) => ensure_finite3(*v, "vec3 prop")?,
            ReplicatedPropValue::String(s) if s.len() > MAX_RPC_PAYLOAD_BYTES => {
                return Err(NetError::InvalidPayload("string prop exceeds max bytes".into()));
            }
            _ => {}
        }
    }
    Ok(())
}

fn ensure_finite3(v: [f32; 3], field: &str) -> Result<(), NetError> {
    if v.iter().all(|x| x.is_finite()) {
        Ok(())
    } else {
        Err(NetError::InvalidPayload(format!("non-finite {field}")))
    }
}

fn ensure_finite4(v: [f32; 4], field: &str) -> Result<(), NetError> {
    if v.iter().all(|x| x.is_finite()) {
        Ok(())
    } else {
        Err(NetError::InvalidPayload(format!("non-finite {field}")))
    }
}
