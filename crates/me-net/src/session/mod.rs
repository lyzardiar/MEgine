//! Authoritative server and predicting client session state machines.

mod client;
mod server;

use std::collections::hash_map::RandomState;
use std::collections::{HashSet, VecDeque};
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::protocol::{NetError, NetPacket, NetPeerId, NetRpcMessage, encode_packet};

pub use client::{ClientEvent, NetClientConfig, NetClientSession};
pub use server::{NetServerConfig, NetServerSession, ServerEvent};
#[cfg(test)]
pub(crate) use server::encode_snapshot_chunks;

const MAX_RELIABLE_QUEUE: usize = 64;
const RELIABLE_DEDUP_WINDOW: usize = 128;

static SESSION_TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_session_token(local_addr: &str, server_addr: &str) -> u64 {
    let seq = SESSION_TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let s1 = RandomState::new().hash_one((seq, local_addr));
    let s2 = RandomState::new().hash_one((server_addr, seq.rotate_left(17)));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&s1.to_le_bytes());
    hasher.update(&s2.to_le_bytes());
    hasher.update(&nanos.to_le_bytes());
    hasher.update(&pid.to_le_bytes());
    hasher.update(&seq.to_le_bytes());
    hasher.update(local_addr.as_bytes());
    hasher.update(b"->");
    hasher.update(server_addr.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 8];
    out.copy_from_slice(&digest.as_bytes()[..8]);
    let token = u64::from_le_bytes(out);
    if token == 0 { 1 } else { token }
}

pub(super) fn tokens_equal_ct(a: u64, b: u64) -> bool {
    let mut acc = 0u8;
    for byte in (a ^ b).to_le_bytes() {
        acc |= byte;
    }
    std::hint::black_box(acc) == 0
}

pub(super) struct PendingReliable {
    seq: u32,
    pub(super) encoded: Vec<u8>,
    elapsed: f32,
}

#[derive(Default)]
pub(super) struct ReliableOutbox {
    pub(super) queue: VecDeque<PendingReliable>,
    next_seq: u32,
}

impl ReliableOutbox {
    pub(super) fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            next_seq: 1,
        }
    }

    pub(super) fn alloc_seq(&mut self) -> u32 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        seq
    }

    pub(super) fn enqueue(
        &mut self,
        peer_id: NetPeerId,
        seq: u32,
        rpc: NetRpcMessage,
    ) -> Result<Vec<u8>, NetError> {
        if self.queue.len() >= MAX_RELIABLE_QUEUE {
            return Err(NetError::ReliableQueueFull { peer_id });
        }
        let encoded = encode_packet(&NetPacket::Rpc {
            reliable_seq: seq,
            rpc,
        })?;
        self.queue.push_back(PendingReliable {
            seq,
            encoded: encoded.clone(),
            elapsed: 0.0,
        });
        Ok(encoded)
    }

    pub(super) fn ack(&mut self, seq: u32) {
        self.queue.retain(|entry| entry.seq != seq);
    }

    pub(super) fn collect_resends(&mut self, dt: f32, resend_secs: f32) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for entry in &mut self.queue {
            entry.elapsed += dt;
            if entry.elapsed >= resend_secs {
                entry.elapsed = 0.0;
                out.push(entry.encoded.clone());
            }
        }
        out
    }
}

#[derive(Default)]
pub(super) struct SeqDedup {
    seen: HashSet<u32>,
    order: VecDeque<u32>,
}

impl SeqDedup {
    pub(super) fn mark_seen(&mut self, seq: u32) -> bool {
        if !self.seen.insert(seq) {
            return false;
        }
        self.order.push_back(seq);
        while self.order.len() > RELIABLE_DEDUP_WINDOW {
            if let Some(oldest) = self.order.pop_front() {
                self.seen.remove(&oldest);
            }
        }
        true
    }
}
