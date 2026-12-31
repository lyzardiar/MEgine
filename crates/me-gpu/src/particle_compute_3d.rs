//! Session-local 3D particle compute kernel.
//! Reuses the 2D `ParticleGpuSupport` probe, pooling, ping-pong state buffers,
//! 64-lane prefix-sum compaction, and indirect draw architecture for 3D emitters.

mod pipeline;
mod pool;
mod readback;

use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

pub use crate::particle_compute::{ParticleGpuCounts, ParticleGpuFallback, ParticleGpuOptions, ParticleGpuSupport, SimulatedGpuLimits};
pub use readback::{ParticleGpu3DReadback, ParticleGpu3DSnapshot};
pub(crate) use pipeline::Pipelines3D;
use pool::{Input3D, Pool3D, Slot3D};

pub const MAX_GPU_EMITTERS_3D: usize = 256;
pub const MAX_SESSION_PARTICLES_3D: u32 = 262_144;
pub const MAX_PARTICLE_POOL_BYTES_3D: u64 = 72 * 1024 * 1024;
pub const MAX_EMITTER_CAPACITY_3D: u32 = 65_536;
/// Exact byte stride of `me-render::particle_3d_frame::gpu::Instance` (31 x 4 bytes, align 4).
pub const INSTANCE_BYTES_3D: u64 = 124;
static NEXT_SESSION_ID_3D: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ParticleGpu3DEmitter {
    session_id: u64,
    generation: u64,
    serial: u64,
    slot: u16,
}

impl ParticleGpu3DEmitter {
    pub fn slot(self) -> u16 { self.slot }
    pub fn generation(self) -> u64 { self.generation }
}

#[derive(Clone, Copy, Debug)]
pub enum ParticleGpu3DShape {
    Point,
    Sphere { radius: f32 },
    Box { half_extents: [f32; 3] },
}

/// Validated 3D author parameters converted for GPU compute.
pub struct ParticleGpu3DConfig<'a> {
    pub seed: u32,
    pub shape: ParticleGpu3DShape,
    pub world_space: bool,
    pub direction: [f32; 3],
    pub spread_degrees: f32,
    pub start_speed: [f32; 2],
    pub gravity: [f32; 3],
    pub lifetime: [f64; 2],
    pub start_size: [f32; 2],
    pub size_curve: &'a [(f32, f32)],
    pub color_gradient: &'a [(f32, [f32; 4])],
}

/// 64 B, matching scalar/vector offsets in `particle_compute_3d.wgsl`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GpuParticleState3D {
    pub pos: [f32; 3],
    pub start_size: f32,
    pub vel: [f32; 3],
    pub age_ticks: u32,
    pub accel: [f32; 3],
    pub life_ticks: u32,
    pub ordinal_lo: u32,
    pub ordinal_hi: u32,
    pub _pad: [u32; 2],
}
const _: () = assert!(size_of::<GpuParticleState3D>() == 64);

#[derive(Clone, Copy, Debug)]
pub struct ParticleGpu3DStep {
    pub emitter: ParticleGpu3DEmitter,
    pub world_transform: [[f32; 4]; 4],
    pub request_count: u32,
    pub request_base_ordinal: u64,
    pub cpu_demand_before: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParticleGpu3DBudget { pub cpu_survivors: u32 }

#[derive(Clone, Copy, Debug)]
pub struct ParticleGpu3DView {
    pub view_proj: [[f32; 4]; 4],
    pub cam_right_clip: [f32; 4],
    pub cam_down_clip: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct ParticleGpu3DMaterial {
    pub uv_rect: [f32; 4],
    pub uv_clamp: [f32; 4],
    pub nearest: [u32; 3],
}

impl Default for ParticleGpu3DMaterial {
    fn default() -> Self {
        Self { uv_rect: [0.0, 0.0, 1.0, 1.0], uv_clamp: [0.0, 0.0, 1.0, 1.0], nearest: [0; 3] }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ParticleGpu3DRender {
    pub emitter: ParticleGpu3DEmitter,
    pub world_transform: [[f32; 4]; 4],
    pub material: ParticleGpu3DMaterial,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParticleGpu3DDispatch {
    pub passes: u32,
    pub dispatches: u32,
    pub workgroups: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParticleGpu3DPoolUsage {
    pub capacity: u32,
    pub reserved_particles: u32,
    pub slots: u16,
    pub bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ParticleGpu3DInputError {
    #[error("particle 3D GPU device lost")]
    DeviceLost,
    #[error("particle fixed dt must be within 0.0001..=0.25 seconds")]
    InvalidFixedDt,
    #[error("the particle 3D input must name each live GPU emitter exactly once")]
    InvalidEmitterList,
    #[error("unable to upload GPU 3D particle inputs: {0}")]
    UploadUnavailable(String),
}

pub struct ParticleGpu3DSession {
    gpu: Arc<GpuDevice>,
    support: ParticleGpuSupport,
    options: ParticleGpuOptions,
    session_id: u64,
    generation: u64,
    serial: u64,
    revision: u64,
    frame: u64,
    timestamp: Option<crate::time::Instant>,
    pipelines: Option<Result<Arc<Pipelines3D>, String>>,
    slots: [Option<Box<Slot3D>>; MAX_GPU_EMITTERS_3D],
    pool: Option<Pool3D>,
    readback: readback::Ring3D,
}

impl ParticleGpu3DSession {
    pub fn new(gpu: Arc<GpuDevice>, generation: u64, options: ParticleGpuOptions) -> Self {
        let support = ParticleGpuSupport::probe(&gpu, &options);
        Self {
            gpu, support, options,
            session_id: NEXT_SESSION_ID_3D.fetch_add(1, Ordering::Relaxed),
            generation, serial: 0, revision: 0, frame: 0, timestamp: None,
            pipelines: None,
            slots: std::array::from_fn(|_| None),
            pool: None,
            readback: readback::Ring3D::default(),
        }
    }

    pub fn support(&self) -> &ParticleGpuSupport { &self.support }
    pub fn generation(&self) -> u64 { self.generation }
    pub fn frame(&self) -> u64 { self.frame }
    pub fn device_lost(&self) -> bool { self.gpu.particle_device_lost() }

    pub fn pool_usage(&self) -> ParticleGpu3DPoolUsage {
        if self.device_lost() { return ParticleGpu3DPoolUsage::default(); }
        self.pool.as_ref().map_or_else(ParticleGpu3DPoolUsage::default, |pool| ParticleGpu3DPoolUsage {
            capacity: pool.capacity,
            reserved_particles: self.slots.iter().flatten().map(|s| s.capacity).sum(),
            slots: self.slots.iter().flatten().count() as u16,
            bytes: pool.bytes,
        })
    }

    pub fn allocate(&mut self, encoder: &mut wgpu::CommandEncoder, capacity: u32, config: &ParticleGpu3DConfig<'_>) -> Result<ParticleGpu3DEmitter, ParticleGpuFallback> {
        if self.invalidate_if_lost() { return Err(ParticleGpuFallback::DeviceLost); }
        if let Some(reason) = self.support.fallback { return Err(reason); }
        self.support.last_allocation_error = None;
        if !(1..=MAX_EMITTER_CAPACITY_3D).contains(&capacity) {
            self.support.last_allocation_error = Some(format!("3D emitter capacity {capacity} exceeds 1..={MAX_EMITTER_CAPACITY_3D}"));
            return Err(ParticleGpuFallback::BufferBudgetExceeded);
        }
        let Some(index) = self.slots.iter().position(Option::is_none) else {
            return Err(ParticleGpuFallback::EmitterSlotLimitExceeded);
        };
        let reserved = self.pool_usage().reserved_particles + capacity;
        let Some(tier) = [4096, 16384, 65536, MAX_SESSION_PARTICLES_3D].into_iter().find(|&tier| tier >= reserved) else {
            self.support.last_allocation_error = Some(format!("reserved 3D GPU particle capacity {reserved} exceeds {MAX_SESSION_PARTICLES_3D}"));
            return Err(ParticleGpuFallback::BufferBudgetExceeded);
        };
        let pipelines = self.pipelines.get_or_insert_with(|| Pipelines3D::new(&self.gpu).map(Arc::new)).clone();
        if self.invalidate_if_lost() { return Err(ParticleGpuFallback::DeviceLost); }
        let pipelines = match pipelines {
            Ok(value) => value,
            Err(error) => {
                self.support.fallback = Some(ParticleGpuFallback::PipelineUnavailable);
                self.support.detail = Some(error);
                return Err(ParticleGpuFallback::PipelineUnavailable);
            }
        };
        let mut base = self.pool.as_ref().and_then(|pool| pool::free_range(&self.slots, pool.capacity, capacity));
        if base.is_none() {
            let target = self.pool.as_ref().map_or(tier, |pool| pool.capacity.max(tier));
            let mut next = Pool3D::new(&self.gpu, &pipelines, target, &self.support, self.options.buffer_budget_bytes).map_err(|detail| {
                self.support.last_allocation_error = Some(detail);
                ParticleGpuFallback::BufferBudgetExceeded
            })?;
            base = Some(next.migrate(encoder, self.pool.as_ref(), &mut self.slots));
            self.pool = Some(next);
            self.readback = readback::Ring3D::default();
        }
        self.serial = self.serial.wrapping_add(1);
        let emitter = ParticleGpu3DEmitter { session_id: self.session_id, generation: self.generation, serial: self.serial, slot: index as u16 };
        self.slots[index] = Some(Box::new(Slot3D::new(emitter, base.expect("allocated 3D particle range"), capacity, config)));
        self.bump_revision();
        Ok(emitter)
    }

    pub fn update_config(&mut self, emitter: ParticleGpu3DEmitter, config: &ParticleGpu3DConfig<'_>) -> bool {
        let Some(slot) = self.slots.get_mut(emitter.slot as usize).and_then(Option::as_mut).filter(|slot| slot.emitter == emitter) else {
            return false;
        };
        **slot = Slot3D::new(emitter, slot.base, slot.capacity, config);
        self.bump_revision();
        true
    }

    pub fn restart(&mut self, encoder: &mut wgpu::CommandEncoder, emitter: ParticleGpu3DEmitter) -> bool {
        if self.invalidate_if_lost() || self.slot(emitter).is_none() { return false; }
        self.clear_slot(encoder, emitter.slot as usize);
        true
    }

    pub fn stop(&mut self, encoder: &mut wgpu::CommandEncoder, emitter: ParticleGpu3DEmitter) -> bool {
        if self.invalidate_if_lost() || self.slot(emitter).is_none() { return false; }
        let index = emitter.slot as usize;
        self.clear_slot(encoder, index);
        self.slots[index] = None;
        if self.slots.iter().all(Option::is_none) {
            self.pool = None;
            self.readback = readback::Ring3D::default();
        }
        true
    }

    pub fn reset(&mut self, generation: u64) {
        self.generation = generation;
        self.frame = 0;
        self.timestamp = None;
        self.revision = self.revision.wrapping_add(1);
        self.slots.fill_with(|| None);
        self.pool = None;
        self.readback = readback::Ring3D::default();
    }

    pub fn invalidate_if_lost(&mut self) -> bool {
        if !self.device_lost() { return false; }
        if self.pool.is_some() { self.reset(self.generation.wrapping_add(1)); }
        self.pipelines = None;
        self.support.fallback = Some(ParticleGpuFallback::DeviceLost);
        self.support.detail = self.gpu.particle_device_loss.get().cloned();
        true
    }

    pub fn encode_step(&mut self, encoder: &mut wgpu::CommandEncoder, fixed_dt: f64, budget: ParticleGpu3DBudget, steps: &[ParticleGpu3DStep]) -> Result<ParticleGpu3DDispatch, ParticleGpu3DInputError> {
        if self.invalidate_if_lost() { return Err(ParticleGpu3DInputError::DeviceLost); }
        if !(0.0001..=0.25).contains(&fixed_dt) { return Err(ParticleGpu3DInputError::InvalidFixedDt); }
        self.check_slots(steps.iter().map(|step| step.emitter))?;
        if self.pool.is_none() { return Ok(ParticleGpu3DDispatch::default()); }
        let pipelines = self.pipelines()?;
        let pool = self.pool.as_mut().unwrap();
        let mut inputs = Input3D::new(budget.cpu_survivors, (fixed_dt as f32).to_bits(), None);
        for step in steps {
            let slot = self.slots[step.emitter.slot as usize].as_ref().unwrap();
            let (descriptor, correction) = slot.step(*step, fixed_dt);
            inputs.push(descriptor, slot.capacity);
            inputs.correct(correction);
        }
        let dispatch = pool.step(&self.gpu.device, encoder, &pipelines, &inputs)?;
        self.frame = self.frame.wrapping_add(1);
        self.timestamp = Some(crate::time::Instant::now());
        Ok(dispatch)
    }

    pub fn encode_instances(&mut self, encoder: &mut wgpu::CommandEncoder, view: ParticleGpu3DView, renders: &[ParticleGpu3DRender]) -> Result<ParticleGpu3DDispatch, ParticleGpu3DInputError> {
        if self.invalidate_if_lost() { return Err(ParticleGpu3DInputError::DeviceLost); }
        self.check_slots(renders.iter().map(|render| render.emitter))?;
        if self.pool.is_none() { return Ok(ParticleGpu3DDispatch::default()); }
        let pipelines = self.pipelines()?;
        let pool = self.pool.as_ref().unwrap();
        let mut inputs = Input3D::new(0, u32::from(pool.first_instance), Some(view));
        for render in renders {
            let slot = self.slots[render.emitter.slot as usize].as_ref().unwrap();
            inputs.push(slot.render(*render), slot.capacity);
        }
        let dispatch = pool.build(&self.gpu.device, encoder, &pipelines, &inputs)?;
        self.timestamp = Some(crate::time::Instant::now());
        Ok(dispatch)
    }

    pub fn indirect(&self, emitter: ParticleGpu3DEmitter) -> Option<ParticleGpu3DDrawPacket> {
        if self.device_lost() { return None; }
        let slot = self.slot(emitter)?;
        let pool = self.pool.as_ref()?;
        let first_instance = if pool.first_instance { slot.base } else { 0 };
        let (start, end) = if pool.first_instance { (0, pool.capacity) } else { (slot.base, slot.base + slot.capacity) };
        Some(ParticleGpu3DDrawPacket {
            instances: pool.instances.clone(),
            args: pool.work.clone(),
            start,
            end,
            first_instance,
            capacity: slot.capacity,
            offset: u64::from(emitter.slot) * 16,
        })
    }

    fn pipelines(&self) -> Result<Arc<Pipelines3D>, ParticleGpu3DInputError> {
        self.pipelines.as_ref().and_then(|cached| cached.as_ref().ok()).cloned().ok_or(ParticleGpu3DInputError::DeviceLost)
    }

    fn slot(&self, emitter: ParticleGpu3DEmitter) -> Option<&Slot3D> {
        self.slots.get(emitter.slot as usize)?.as_deref().filter(|slot| slot.emitter == emitter)
    }

    fn check_slots(&self, emitters: impl Iterator<Item = ParticleGpu3DEmitter>) -> Result<(), ParticleGpu3DInputError> {
        let mut seen = [false; MAX_GPU_EMITTERS_3D];
        for emitter in emitters {
            if self.slot(emitter).is_none() || std::mem::replace(&mut seen[emitter.slot as usize], true) {
                return Err(ParticleGpu3DInputError::InvalidEmitterList);
            }
        }
        if self.slots.iter().enumerate().any(|(i, slot)| slot.is_some() != seen[i]) {
            return Err(ParticleGpu3DInputError::InvalidEmitterList);
        }
        Ok(())
    }

    fn clear_slot(&mut self, encoder: &mut wgpu::CommandEncoder, index: usize) {
        self.pool.as_ref().unwrap().clear_slot(encoder, index);
        self.bump_revision();
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.timestamp = Some(crate::time::Instant::now());
    }
}

/// Retained 3D particle indirect draw packet valid until the next simulation step.
#[derive(Clone)]
pub struct ParticleGpu3DDrawPacket {
    instances: wgpu::Buffer,
    args: wgpu::Buffer,
    start: u32,
    end: u32,
    first_instance: u32,
    capacity: u32,
    offset: u64,
}

impl ParticleGpu3DDrawPacket {
    pub fn instances(&self) -> &wgpu::Buffer { &self.instances }
    pub fn args(&self) -> &wgpu::Buffer { &self.args }
    pub fn instance_buffer_range(&self) -> std::ops::Range<u64> {
        u64::from(self.start) * INSTANCE_BYTES_3D..u64::from(self.end) * INSTANCE_BYTES_3D
    }
    pub fn indirect_offset(&self) -> u64 { self.offset }
    pub fn first_instance(&self) -> u32 { self.first_instance }
    pub fn capacity(&self) -> u32 { self.capacity }
}
