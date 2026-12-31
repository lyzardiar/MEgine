use super::*;
use bytemuck::pod_read_unaligned;
use std::sync::mpsc;
use crate::time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParticleGpu3DReadback { session_id: u64, generation: u64, revision: u64, serial: u64, index: usize }

#[derive(Clone, Debug)]
pub struct ParticleGpu3DSnapshot {
    pub generation: u64,
    pub frame: u64,
    pub captured_at: Instant,
    pub available_at: Instant,
    pub pool: ParticleGpu3DPoolUsage,
    pub emitters: Vec<(ParticleGpu3DEmitter, ParticleGpuCounts)>,
}

#[derive(Default)]
pub(super) struct Ring3D {
    pending: [Option<Pending>; 3],
    serial: u64,
    last_delivered: u64,
}

struct Pending {
    ticket: ParticleGpu3DReadback,
    metadata: Metadata,
    receiver: Option<mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>>,
}

struct Metadata {
    frame: u64,
    captured_at: Instant,
    pool: ParticleGpu3DPoolUsage,
    emitters: Vec<ParticleGpu3DEmitter>,
}

impl ParticleGpu3DSession {
    pub fn encode_stats_readback(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<ParticleGpu3DReadback> {
        if self.invalidate_if_lost() { return None; }
        let pool = self.pool.as_ref()?;
        let index = self.readback.pending.iter().position(Option::is_none)?;
        self.readback.serial = self.readback.serial.wrapping_add(1);
        let ticket = ParticleGpu3DReadback { session_id: self.session_id, generation: self.generation, revision: self.revision, serial: self.readback.serial, index };
        copy_stats(encoder, pool, &pool.staging[index]);
        self.readback.pending[index] = Some(Pending { ticket, metadata: self.readback_metadata(), receiver: None });
        Some(ticket)
    }

    pub fn map_stats_after_submit(&mut self, ticket: ParticleGpu3DReadback) -> bool {
        if self.invalidate_if_lost() { return false; }
        let Some(pool) = &self.pool else { return false; };
        let Some(pending) = &mut self.readback.pending[ticket.index] else { return false; };
        if pending.ticket != ticket || pending.receiver.is_some() { return false; }
        pending.receiver = Some(map(&pool.staging[ticket.index]));
        true
    }

    pub fn poll_stats(&mut self) -> Option<ParticleGpu3DSnapshot> {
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

    /// Offscreen/test exact stats readback for the last submitted step/build.
    pub fn read_stats_exact(&mut self) -> Result<ParticleGpu3DSnapshot, crate::GpuError> {
        if self.invalidate_if_lost() { return Err(crate::GpuError::Readback("particle 3D device lost".into())); }
        let metadata = self.readback_metadata();
        let Some(pool) = &self.pool else {
            return Ok(ParticleGpu3DSnapshot {
                generation: self.generation, frame: metadata.frame, captured_at: metadata.captured_at,
                available_at: Instant::now(), pool: metadata.pool, emitters: Vec::new(),
            });
        };
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exact offscreen particle 3D statistics"),
            size: pool::STATS_BYTES,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("exact offscreen particle 3D statistics") });
        copy_stats(&mut encoder, pool, &buffer);
        let submission = self.gpu.queue.submit([encoder.finish()]);
        let mapped = map(&buffer);
        self.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: None })
            .map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        mapped.try_recv().map_err(|e| crate::GpuError::Readback(e.to_string()))?.map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        let snapshot = decode(&buffer, self.generation, metadata);
        buffer.unmap();
        snapshot
    }

    /// Offscreen/test exact particle state readback for one live emitter slot.
    pub fn read_states_exact(&mut self, emitter: ParticleGpu3DEmitter) -> Result<(ParticleGpuCounts, Vec<GpuParticleState3D>), crate::GpuError> {
        if self.invalidate_if_lost() { return Err(crate::GpuError::Readback("particle 3D device lost".into())); }
        let Some(slot) = self.slot(emitter) else { return Err(crate::GpuError::Readback("unknown particle 3D emitter".into())); };
        let Some(pool) = &self.pool else { return Ok((ParticleGpuCounts::default(), Vec::new())); };
        let stride = size_of::<GpuParticleState3D>() as u64;
        let state_bytes = u64::from(slot.capacity) * stride;
        let stats_buf = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exact particle 3D slot stats"), size: 48,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let states_buf = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exact particle 3D slot states"), size: state_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("exact particle 3D slot readback") });
        encoder.copy_buffer_to_buffer(&pool.work, pool::STATS_OFFSET + u64::from(emitter.slot) * 48, &stats_buf, 0, 48);
        encoder.copy_buffer_to_buffer(&pool.states[pool.ping], u64::from(slot.base) * stride, &states_buf, 0, state_bytes);
        let submission = self.gpu.queue.submit([encoder.finish()]);
        let rx_stats = map(&stats_buf);
        let rx_states = map(&states_buf);
        self.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: None })
            .map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        rx_stats.try_recv().map_err(|e| crate::GpuError::Readback(e.to_string()))?.map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        rx_states.try_recv().map_err(|e| crate::GpuError::Readback(e.to_string()))?.map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        let stats_bytes = stats_buf.slice(..).get_mapped_range().map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        let counts = decode_counts(&stats_bytes[..48]);
        drop(stats_bytes);
        stats_buf.unmap();
        let state_slice = states_buf.slice(..).get_mapped_range().map_err(|e| crate::GpuError::Readback(e.to_string()))?;
        let alive = (counts.alive as usize).min(slot.capacity as usize);
        let mut out = Vec::with_capacity(alive);
        for i in 0..alive {
            let offset = i * size_of::<GpuParticleState3D>();
            out.push(pod_read_unaligned(&state_slice[offset..offset + size_of::<GpuParticleState3D>()]));
        }
        drop(state_slice);
        states_buf.unmap();
        Ok((counts, out))
    }

    fn readback_metadata(&self) -> Metadata {
        Metadata {
            frame: self.frame,
            captured_at: self.timestamp.unwrap_or_else(Instant::now),
            pool: self.pool_usage(),
            emitters: self.slots.iter().flatten().map(|slot| slot.emitter).collect(),
        }
    }
}

fn copy_stats(encoder: &mut wgpu::CommandEncoder, pool: &Pool3D, buffer: &wgpu::Buffer) {
    encoder.copy_buffer_to_buffer(&pool.work, pool::STATS_OFFSET, buffer, 0, pool::STATS_BYTES);
}

fn map(buffer: &wgpu::Buffer) -> mpsc::Receiver<Result<(), wgpu::BufferAsyncError>> {
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| { let _ = tx.send(result); });
    rx
}

fn decode_counts(raw_bytes: &[u8]) -> ParticleGpuCounts {
    let raw: [u32; 12] = pod_read_unaligned(raw_bytes);
    let wide = |i: usize| u64::from(raw[i]) | (u64::from(raw[i + 1]) << 32);
    let alive = raw[10];
    let requested = wide(0);
    let spawned = wide(2);
    ParticleGpuCounts {
        requested, spawned, expired: wide(4), dropped_capacity: requested.wrapping_sub(spawned),
        alive, quads: raw[11], first_ordinal: (alive != 0).then(|| wide(6)), last_ordinal: (alive != 0).then(|| wide(8)),
    }
}

fn decode(buffer: &wgpu::Buffer, generation: u64, metadata: Metadata) -> Result<ParticleGpu3DSnapshot, crate::GpuError> {
    let bytes = buffer.slice(..).get_mapped_range().map_err(|e| crate::GpuError::Readback(e.to_string()))?;
    let emitters = metadata.emitters.into_iter().map(|emitter| {
        let offset = usize::from(emitter.slot) * 48;
        (emitter, decode_counts(&bytes[offset..offset + 48]))
    }).collect();
    Ok(ParticleGpu3DSnapshot { generation, frame: metadata.frame, captured_at: metadata.captured_at, available_at: Instant::now(), pool: metadata.pool, emitters })
}
