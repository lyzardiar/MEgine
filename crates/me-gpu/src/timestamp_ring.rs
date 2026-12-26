//! Nonblocking timestamp storage. The host owns frame identity and harvest cadence.

use super::{BUFFER_BYTES, BYTES_PER_PASS, MAX_TIMESTAMP_PASSES, QUERIES_PER_PASS, RESOLVE_ALIGNMENT, RESOLVE_BYTES};
use crate::GpuDevice;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

#[cfg(not(target_arch = "wasm32"))]
#[path = "timestamp_trace.rs"]
mod trace;
#[cfg(not(target_arch = "wasm32"))]
use wgpu::wgc::readback_trace::{ReadbackTrace, ReadbackTraceBuffer};

pub const LIVE_RING_SLOTS: usize = 16;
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
    #[cfg(not(target_arch = "wasm32"))]
    trace: Option<Arc<ReadbackTraceBuffer>>,
}

impl Slot {
    fn cancel(&mut self) {
        if self.bytes == 0 { return; }
        #[cfg(not(target_arch = "wasm32"))]
        let retired = self.trace.as_ref().map(|trace| (trace, self.state.load(Ordering::Acquire) >> 2));
        self.state.store(0, Ordering::Release);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((trace, reservation)) = retired { trace.retired(reservation); }
        self.readback.unmap();
        self.bytes = 0;
    }
}

pub struct GpuTimestampRing {
    slots: [Slot; LIVE_RING_SLOTS],
    resolve: wgpu::Buffer,
    #[cfg(not(target_arch = "wasm32"))]
    trace_output: Option<trace::TraceOutput>,
}

#[cfg(target_arch = "wasm32")]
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
        let ring = Self {
            slots: std::array::from_fn(|_| Slot {
                queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("me-live-profiler-timestamps"), ty: wgpu::QueryType::Timestamp,
                    count: MAX_TIMESTAMP_PASSES * QUERIES_PER_PASS,
                }),
                readback: buffer("me-live-profiler-readback", BUFFER_BYTES, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                state: Arc::new(AtomicU64::new(0)),
                bytes: 0,
                #[cfg(not(target_arch = "wasm32"))]
                trace: None,
            }),
            resolve: buffer("me-live-profiler-resolve", RESOLVE_BYTES, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            #[cfg(not(target_arch = "wasm32"))]
            trace_output: None,
        };
        #[cfg(not(target_arch = "wasm32"))]
        let ring = {
            let mut ring = ring;
            ring.configure_trace_output();
            ring
        };
        Some(ring)
    }

    /// Tag the ring's native buffers before their first timestamp submission.
    /// The device shares a bounded recorder across all tagged rings.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn enable_readback_trace(&mut self, capacity: usize) -> Option<Arc<ReadbackTrace>> {
        for slot in &mut self.slots {
            slot.trace = slot.readback.enable_readback_trace(capacity);
        }
        self.slots[0].trace.as_ref().map(|buffer| buffer.trace().clone())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn configure_trace_output(&mut self) {
        let Some(directory) = std::env::var_os(trace::OUTPUT_ENV).filter(|path| !path.is_empty()) else { return; };
        if let Some(trace) = self.enable_readback_trace(trace::CAPACITY) {
            self.trace_output = Some(trace::TraceOutput::new(directory.into(), trace));
        }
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

    /// Resolve and copy the newly recorded range in the measured submission itself.
    pub fn resolve_and_copy(&self, encoder: &mut wgpu::CommandEncoder, slot: usize, start: u32, end: u32) {
        debug_assert!(start < end && end <= MAX_TIMESTAMP_PASSES);
        let offset = u64::from(start) * RESOLVE_ALIGNMENT;
        encoder.resolve_query_set(&self.slots[slot].queries, start * QUERIES_PER_PASS..end * QUERIES_PER_PASS,
            &self.resolve, offset);
        encoder.copy_buffer_to_buffer(&self.resolve, offset, &self.slots[slot].readback,
            u64::from(start) * BYTES_PER_PASS, u64::from(end - start) * BYTES_PER_PASS);
    }

    /// Called after the last measured submission and before any later measured frame.
    pub fn request_readback(&mut self, index: usize, reservation: u64, pass_count: u32) {
        debug_assert!(pass_count > 0 && pass_count <= MAX_TIMESTAMP_PASSES);
        let slot = &mut self.slots[index];
        debug_assert_eq!(slot.bytes, 0);
        slot.bytes = u64::from(pass_count) * BYTES_PER_PASS;
        let pending = (reservation << 2) | PENDING;
        slot.state.store(pending, Ordering::Release);
        let state = Arc::clone(&slot.state);
        let readback = slot.readback.slice(..slot.bytes);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let signal = wgpu::wgc::resource::BufferMapSignal::new(state, pending, (pending & !3) | MAPPED, (pending & !3) | FAILED);
            let signal = if let Some(trace) = &slot.trace { signal.with_readback_trace(trace.request(reservation)) } else { signal };
            readback.map_async_with_signal(wgpu::MapMode::Read, signal);
        }
        #[cfg(target_arch = "wasm32")]
        readback.map_async(wgpu::MapMode::Read, move |result| {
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
    fn drop(&mut self) {
        for slot in &mut self.slots { slot.cancel(); }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(output) = &self.trace_output { output.write(); }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn live_timestamp_cancelled_callback_cannot_publish_to_reused_slot() {
        let old = (1 << 2) | PENDING;
        let new = (2 << 2) | PENDING;
        let state = Arc::new(AtomicU64::new(new));
        let signal = |expected| wgpu::wgc::resource::BufferMapSignal::new(
            Arc::clone(&state), expected, (expected & !3) | MAPPED, (expected & !3) | FAILED,
        );
        signal(old).complete(true);
        assert_eq!(state.load(Ordering::Acquire), new);
        signal(new).complete(false);
        signal(new).complete(true);
        assert_eq!(state.load(Ordering::Acquire), (2 << 2) | FAILED);
    }

    #[test]
    fn live_timestamp_readback_matches_later_copy_on_first_use_and_reuse() {
        use crate::{GpuDeviceConfig, GpuError, OffscreenCaptureTarget};
        use std::{sync::mpsc, thread, time::{Duration, Instant}};

        const PASSES: u32 = 6;
        const BYTES: u64 = PASSES as u64 * BYTES_PER_PASS;
        const TIMEOUT: Duration = Duration::from_secs(5);
        let gpu = match GpuDevice::new_headless(GpuDeviceConfig::default()) {
            Ok(gpu) => gpu,
            Err(GpuError::NoAdapter) => { eprintln!("timestamp readback skipped: no GPU adapter"); return; }
            Err(error) => panic!("timestamp adapter initialization: {error}"),
        };
        let Some(mut ring) = GpuTimestampRing::new(&gpu) else {
            eprintln!("timestamp readback skipped on {} ({:?}): timestamp queries unavailable", gpu.caps.adapter_name, gpu.caps.backend);
            return;
        };
        let buffer = |label, size, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label), size, usage, mapped_at_creation: false,
        });
        let sentinel = |tag: u64| std::array::from_fn::<_, { PASSES as usize }, _>(|i| [tag | (2 * i as u64), tag | (2 * i as u64 + 1)]);
        let resolve_seed = sentinel(0x5100_0000_0000_0000);
        let staging_seed = sentinel(0x5200_0000_0000_0000);
        // COPY_DST lets the fixture seed the production resolve range before its first write.
        ring.resolve = buffer("timestamp-test-resolve", RESOLVE_BYTES,
            wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
        gpu.queue.write_buffer(&ring.resolve, 0, bytemuck::cast_slice(&resolve_seed));
        gpu.queue.write_buffer(&ring.slots[0].readback, 0, bytemuck::cast_slice(&staging_seed));
        let upload = gpu.queue.submit(std::iter::empty());
        gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(upload), timeout: Some(TIMEOUT) }).expect("sentinel upload");

        let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
        for generation in 0..3u64 {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            for pass in 0..PASSES {
                drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view, depth_slice: None, resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    timestamp_writes: Some(ring.render_writes(0, pass)),
                    ..Default::default()
                }));
            }
            ring.resolve_and_copy(&mut encoder, 0, 0, PASSES);
            gpu.queue.submit([encoder.finish()]);
            ring.request_readback(0, generation + 1, PASSES);
            let deadline = Instant::now() + TIMEOUT;
            let early = loop {
                gpu.device.poll(wgpu::PollType::Poll).expect("primary readback poll");
                if let Some(result) = ring.try_take(0) { break result.expect("primary timestamp readback"); }
                assert!(Instant::now() < deadline, "primary timestamp readback timed out on generation {generation}");
                thread::sleep(Duration::from_millis(1));
            };

            // Keep the same resolve bytes and take an independent copy after the primary map.
            let late = buffer("timestamp-test-late", BYTES, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
            let late_seed = sentinel(0x5300_0000_0000_0000 | (generation << 8));
            gpu.queue.write_buffer(&late, 0, bytemuck::cast_slice(&late_seed));
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&ring.resolve, 0, &late, 0, BYTES);
            if gpu.caps.backend == wgpu::Backend::Vulkan {
                encoder.transition_resources(std::iter::once(wgpu::BufferTransition { buffer: &late, state: wgpu::BufferUses::MAP_READ }), std::iter::empty());
            }
            let submission = gpu.queue.submit([encoder.finish()]);
            let slice = late.slice(..BYTES);
            let (sender, receiver) = mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
            gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(TIMEOUT) }).expect("late timestamp copy");
            receiver.recv_timeout(TIMEOUT).expect("late timestamp map callback").expect("late timestamp readback");
            let mapped = slice.get_mapped_range().expect("late timestamp bytes");
            let early = early.as_slice();
            assert_eq!(early.len(), PASSES as usize);
            assert_eq!(bytemuck::cast_slice::<[u64; 2], u8>(early), &mapped[..],
                "copies differ on {} ({:?}), generation {generation}", gpu.caps.adapter_name, gpu.caps.backend);
            for seed in [resolve_seed, staging_seed, late_seed] {
                assert_ne!(early, seed.as_slice(), "staging or resolve sentinels survived generation {generation}");
            }
            drop(mapped);
            late.unmap();
        }
    }
}
