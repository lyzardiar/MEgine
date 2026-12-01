//! Nonblocking timestamp storage. The host owns frame identity and harvest cadence.

use super::{BUFFER_BYTES, BYTES_PER_PASS, MAX_TIMESTAMP_PASSES, QUERIES_PER_PASS, RESOLVE_ALIGNMENT, RESOLVE_BYTES};
use crate::GpuDevice;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

pub const LIVE_RING_SLOTS: usize = 4;
const PENDING: u64 = 1;
const MAPPED: u64 = 2;
const FAILED: u64 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuTimestampRingCounters {
    pub query_sets_created: u64,
    pub buffers_created: u64,
    pub query_writes_encoded: u64,
    pub resolves_encoded: u64,
    pub copies_encoded: u64,
    pub maps_requested: u64,
    pub polls: u64,
    pub waits: u64,
}

pub struct RawGpuTimestamps {
    pairs: [[u64; 2]; MAX_TIMESTAMP_PASSES as usize],
    count: usize,
}

impl RawGpuTimestamps {
    pub fn as_slice(&self) -> &[[u64; 2]] { &self.pairs[..self.count] }

    pub fn from_pairs(pairs: &[[u64; 2]]) -> Option<Self> {
        let mut result = Self { pairs: [[0; 2]; MAX_TIMESTAMP_PASSES as usize], count: pairs.len() };
        result.pairs.get_mut(..pairs.len())?.copy_from_slice(pairs);
        Some(result)
    }
}

struct Slot {
    queries: wgpu::QuerySet,
    readback: wgpu::Buffer,
    state: Arc<AtomicU64>,
    bytes: u64,
}

impl Slot {
    fn cancel(&mut self) {
        if self.bytes == 0 { return; }
        self.state.store(0, Ordering::Release);
        self.readback.unmap();
        self.bytes = 0;
    }
}

pub struct GpuTimestampRing {
    slots: [Slot; LIVE_RING_SLOTS],
    resolve: wgpu::Buffer,
}

fn publish(state: &AtomicU64, pending: u64, result: u64) {
    // The reservation tag and completion state are compared in one atomic transaction.
    let _ = state.compare_exchange(pending, (pending & !3) | result, Ordering::AcqRel, Ordering::Acquire);
}

impl GpuTimestampRing {
    pub fn new(gpu: &GpuDevice) -> Option<Self> {
        if gpu.caps.timestamp_query_disabled_by_config || !gpu.caps.supports_timestamp_query { return None; }
        let buffer = |label, size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label), size, usage, mapped_at_creation: false,
        });
        Some(Self {
            slots: std::array::from_fn(|_| Slot {
                queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("me-live-profiler-timestamps"), ty: wgpu::QueryType::Timestamp,
                    count: MAX_TIMESTAMP_PASSES * QUERIES_PER_PASS,
                }),
                readback: buffer("me-live-profiler-readback", BUFFER_BYTES, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                state: Arc::new(AtomicU64::new(0)),
                bytes: 0,
            }),
            resolve: buffer("me-live-profiler-resolve", RESOLVE_BYTES, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
        })
    }

    pub fn render_writes(&self, slot: usize, index: u32) -> wgpu::RenderPassTimestampWrites<'_> {
        debug_assert!(index < MAX_TIMESTAMP_PASSES);
        let first = index * QUERIES_PER_PASS;
        wgpu::RenderPassTimestampWrites { query_set: &self.slots[slot].queries,
            beginning_of_pass_write_index: Some(first), end_of_pass_write_index: Some(first + 1) }
    }

    pub fn compute_writes(&self, slot: usize, index: u32) -> wgpu::ComputePassTimestampWrites<'_> {
        let writes = self.render_writes(slot, index);
        wgpu::ComputePassTimestampWrites { query_set: writes.query_set,
            beginning_of_pass_write_index: writes.beginning_of_pass_write_index,
            end_of_pass_write_index: writes.end_of_pass_write_index }
    }

    /// Resolve one cumulative range per submission. All ranges in a frame are disjoint.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder, slot: usize, start: u32, end: u32) {
        debug_assert!(start < end && end <= MAX_TIMESTAMP_PASSES);
        encoder.resolve_query_set(&self.slots[slot].queries, start * QUERIES_PER_PASS..end * QUERIES_PER_PASS,
            &self.resolve, u64::from(start) * RESOLVE_ALIGNMENT);
    }

    /// Called after the last measured submission and before any later measured frame.
    pub fn request_readback(&mut self, gpu: &GpuDevice, index: usize, reservation: u64, resolved_ends: &[u8]) {
        let slot = &mut self.slots[index];
        debug_assert_eq!(slot.bytes, 0);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-live-profiler-copy") });
        let mut start = 0;
        for &end in resolved_ends {
            let end = u64::from(end);
            encoder.copy_buffer_to_buffer(&self.resolve, start * RESOLVE_ALIGNMENT, &slot.readback,
                start * BYTES_PER_PASS, (end - start) * BYTES_PER_PASS);
            start = end;
        }
        debug_assert!(start != 0);
        slot.bytes = start * BYTES_PER_PASS;
        let pending = (reservation << 2) | PENDING;
        slot.state.store(pending, Ordering::Release);
        let state = Arc::clone(&slot.state);
        gpu.queue.submit(Some(encoder.finish()));
        slot.readback.slice(..slot.bytes).map_async(wgpu::MapMode::Read, move |result| {
            publish(&state, pending, if result.is_ok() { MAPPED } else { FAILED });
        });
    }

    /// The caller polls once per host tick before scanning every slot.
    pub fn try_take(&mut self, index: usize) -> Option<Result<RawGpuTimestamps, ()>> {
        let slot = &mut self.slots[index];
        let result = match slot.state.load(Ordering::Acquire) & 3 {
            MAPPED => (|| {
                let mapped = slot.readback.slice(..slot.bytes).get_mapped_range().map_err(|_| ())?;
                let (chunks, _) = mapped.as_chunks::<{ BYTES_PER_PASS as usize }>();
                let mut pairs = [[0; 2]; MAX_TIMESTAMP_PASSES as usize];
                for (pair, chunk) in pairs.iter_mut().zip(chunks) {
                    pair[0] = u64::from_ne_bytes(chunk[..8].try_into().unwrap());
                    pair[1] = u64::from_ne_bytes(chunk[8..].try_into().unwrap());
                }
                Ok(RawGpuTimestamps { pairs, count: chunks.len() })
            })(),
            FAILED => Err(()),
            _ => return None,
        };
        slot.cancel();
        Some(result)
    }

    pub fn cancel(&mut self, index: usize) { self.slots[index].cancel(); }
}

impl Drop for GpuTimestampRing {
    fn drop(&mut self) { for slot in &mut self.slots { slot.cancel(); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_timestamp_cancelled_callback_cannot_publish_to_reused_slot() {
        let old = (1 << 2) | PENDING;
        let new = (2 << 2) | PENDING;
        let state = AtomicU64::new(new);
        publish(&state, old, MAPPED);
        assert_eq!(state.load(Ordering::Acquire), new);
        publish(&state, new, FAILED);
        publish(&state, new, MAPPED);
        assert_eq!(state.load(Ordering::Acquire), (2 << 2) | FAILED);
    }
}
