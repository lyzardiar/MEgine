//! Pure-Rust authoritative multiplayer state synchronization engine.

pub mod prediction;
pub mod protocol;
pub mod session;
pub mod transport;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_review;

pub use prediction::{
    DEFAULT_MAX_EXTRAPOLATION_SECS, DEFAULT_PREDICTION_CAPACITY, DEFAULT_SNAPSHOT_HISTORY,
    PredictionBuffer, PredictionEntry, ReconciliationOutcome, SnapshotInterpolator, quat_slerp,
};
pub use protocol::{
    ClientInputFrame, MAX_CLIENTS, MAX_ENTITY_PROPS, MAX_PACKET_BYTES, MAX_RPC_METHOD_BYTES,
    MAX_RPC_PAYLOAD_BYTES, MAX_SNAPSHOT_ENTITIES, NET_PROTOCOL_MAGIC, NET_PROTOCOL_VERSION,
    NetConnectionState, NetError, NetId, NetPacket, NetPeerId, NetRole, NetRpcMessage,
    NetRpcTarget, NetTransformSample, PACKET_HEADER_BYTES, ReplicatedEntityState,
    ReplicatedPropValue, decode_packet, encode_packet,
};
pub use session::{
    ClientEvent, NetClientConfig, NetClientSession, NetServerConfig, NetServerSession, ServerEvent,
};
pub use transport::{
    MemoryNetworkHub, MemoryTransport, NetTransport, UdpTransport, is_loopback_only_env,
};
