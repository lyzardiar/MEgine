use super::*;
use bytemuck::pod_read_unaligned;
use std::sync::mpsc;
use crate::time::Instant;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParticleGpuCounts {
    pub requested: u64,
    pub spawned: u64,
    pub expired: u64,
    pub dropped_capacity: u64,
    pub alive: u32,
    pub quads: u32,
    pub first_ordinal: Option<u64>,
    pub last_ordinal: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct ParticleGpuSnapshot {
    pub generation: u64,
    pub frame: u64,
    pub captured_at: Instant,
    pub available_at: Instant,
    pub pool: ParticleGpuPoolUsage,
    pub emitters: Vec<(ParticleGpuEmitter, ParticleGpuCounts)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParticleGpuReadback { session_id: u64, generation: u64, revision: u64, serial: u64, index: usize }

#[derive(Default)]
pub(super) struct Ring {
    pending: [Option<Pending>; 3],
    serial: u64,
    last_delivered: u64,
}

struct Pending {
    ticket: ParticleGpuReadback,
    metadata: Metadata,
    receiver: Option<mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>>,
}

struct Metadata {
    frame: u64,
    captured_at: Instant,
    pool: ParticleGpuPoolUsage,
    emitters: Vec<ParticleGpuEmitter>,
}

impl ParticleGpuSession {
    /// Copies the finished frame into a free ring slot. Return None instead of waiting if all
    /// three slots are busy. Call map_stats_after_submit with the ticket after submitting.
    pub fn encode_stats_readback(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<ParticleGpuReadback> {
        if self.invalidate_if_lost() { return None; }
        let pool = self.pool.as_ref()?;
        let index = self.readback.pending.iter().position(Option::is_none)?;
        self.readback.serial = self.readback.serial.wrapping_add(1);
        let ticket = ParticleGpuReadback { session_id: self.session_id, generation: self.generation, revision: self.revision, serial: self.readback.serial, index };
        copy_stats(encoder, pool, &pool.staging[index]);
        self.readback.pending[index] = Some(Pending { ticket, metadata: self.readback_metadata(), receiver: None });
        Some(ticket)
    }

    pub fn map_stats_after_submit(&mut self, ticket: ParticleGpuReadback) -> bool {
        if self.invalidate_if_lost() { return false; }
        let Some(pool) = &self.pool else { return false; };
        let Some(pending) = &mut self.readback.pending[ticket.index] else { return false; };
        if pending.ticket != ticket || pending.receiver.is_some() { return false; }
        pending.receiver = Some(map(&pool.staging[ticket.index]));
        true
    }

    /// Releases a ticket whose encoder was discarded before submission.
    pub fn cancel_stats_readback(&mut self, ticket: ParticleGpuReadback) {
        let pending = &mut self.readback.pending[ticket.index];
        if pending.as_ref().is_some_and(|pending| pending.ticket == ticket && pending.receiver.is_none()) { *pending = None; }
    }

    /// Nonblocking. Late samples from a replaced session or restarted emitter are discarded.
    pub fn poll_stats(&mut self) -> Option<ParticleGpuSnapshot> {
        if self.invalidate_if_lost() { return None; }
        let _ = self.gpu.device.poll(wgpu::PollType::Poll);
        if self.invalidate_if_lost() { return None; }
        let pool = self.pool.as_ref()?;
        let mut latest = None;
        for (index, pending) in self.readback.pending.iter_mut().enumerate() {
            let Some(receiver) = pending.as_ref().and_then(|pending| pending.receiver.as_ref()) else { continue; };
            let mapped = match receiver.try_recv() {
                Ok(result) => result.is_ok(),
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(mpsc::TryRecvError::Disconnected) => false,
            };
            let pending = pending.take().unwrap();
            let ticket = pending.ticket;
            if mapped {
                let buffer = &pool.staging[index];
                if ticket.generation == self.generation && ticket.revision == self.revision && ticket.serial > self.readback.last_delivered {
                    if let Ok(snapshot) = decode(buffer, self.generation, pending.metadata) {
                        self.readback.last_delivered = ticket.serial;
                        latest = Some(snapshot);
                    }
                }
                buffer.unmap();
            }
        }
        latest
    }

    /// Offscreen-only exact stats for the last submitted build. Submits a copy and waits once.
    pub fn read_stats_exact(&mut self) -> Result<ParticleGpuSnapshot, crate::GpuError> {
        if self.invalidate_if_lost() { return Err(crate::GpuError::Readback("particle device lost".into())); }
        let metadata = self.readback_metadata();
        let Some(pool) = &self.pool else {
            return Ok(ParticleGpuSnapshot { generation: self.generation, frame: metadata.frame, captured_at: metadata.captured_at,
                available_at: Instant::now(), pool: metadata.pool, emitters: Vec::new() });
        };
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("exact offscreen particle statistics"), size: pool::STATS_BYTES,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("exact offscreen particle statistics") });
        copy_stats(&mut encoder, pool, &buffer);
        let submission = self.gpu.queue.submit([encoder.finish()]);
        let mapped = map(&buffer);
        self.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: None }).map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        mapped.try_recv().map_err(|e| crate::GpuError::Readback(e.to_string()))?.map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        let snapshot = decode(&buffer, self.generation, metadata);
        buffer.unmap();
        snapshot
    }

    fn readback_metadata(&self) -> Metadata {
        Metadata { frame: self.frame, captured_at: self.timestamp.unwrap_or_else(Instant::now), pool: self.pool_usage(),
            emitters: self.slots.iter().flatten().map(|slot| slot.emitter).collect() }
    }
}

fn copy_stats(encoder: &mut wgpu::CommandEncoder, pool: &Pool, buffer: &wgpu::Buffer) {
    encoder.copy_buffer_to_buffer(&pool.work, pool::STATS_OFFSET, buffer, 0, pool::STATS_BYTES);
}

fn map(buffer: &wgpu::Buffer) -> mpsc::Receiver<Result<(), wgpu::BufferAsyncError>> {
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| { let _ = tx.send(result); });
    rx
}

fn decode(buffer: &wgpu::Buffer, generation: u64, metadata: Metadata) -> Result<ParticleGpuSnapshot, crate::GpuError> {
    let bytes = buffer.slice(..).get_mapped_range().map_err(|e| crate::GpuError::Readback(e.to_string()))?;
    let emitters = metadata.emitters.into_iter().map(|emitter| {
        let offset = usize::from(emitter.slot) * 48;
        let raw: [u32; 12] = pod_read_unaligned(&bytes[offset..offset + 48]);
        let wide = |i: usize| u64::from(raw[i]) | (u64::from(raw[i + 1]) << 32);
        let alive = raw[10];
        let requested = wide(0);
        let spawned = wide(2);
        (emitter, ParticleGpuCounts { requested, spawned, expired: wide(4), dropped_capacity: requested.wrapping_sub(spawned), alive, quads: raw[11],
            first_ordinal: (alive != 0).then(|| wide(6)), last_ordinal: (alive != 0).then(|| wide(8)) })
    }).collect();
    Ok(ParticleGpuSnapshot { generation, frame: metadata.frame, captured_at: metadata.captured_at, available_at: Instant::now(), pool: metadata.pool, emitters })
}
