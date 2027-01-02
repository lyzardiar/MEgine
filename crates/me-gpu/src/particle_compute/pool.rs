use super::*;
use crate::ordered_quad::QuadMaterial;

const BLOCK_SIZE: u32 = 64;
const MAX_BLOCKS: u32 = MAX_SESSION_PARTICLES / BLOCK_SIZE + MAX_GPU_EMITTERS as u32;
const ARGS_BYTES: u64 = MAX_GPU_EMITTERS as u64 * 16;
pub(super) const STATS_BYTES: u64 = MAX_GPU_EMITTERS as u64 * 48;
pub(super) const STATS_OFFSET: u64 = ARGS_BYTES;
const WORK_HEADER_BYTES: u64 = ARGS_BYTES + STATS_BYTES + MAX_BLOCKS as u64 * 8;
const INPUT_HEADER_BYTES: u64 = 16 + size_of::<Descriptor>() as u64 * MAX_GPU_EMITTERS as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GradientKey { rgba: [f32; 4], time: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Descriptor {
    range: [u32; 4], // slot, base particle, capacity, base block
    request: [u32; 4], // count, ordinal lo, ordinal hi, CPU demand before
    config: [u32; 4], // seed, shape, world space, reverse
    keys: [u32; 4], // size-key count, gradient-key count, corrections present, fixed lifetime ticks
    shape_direction: [f32; 4],
    motion: [f32; 4],
    life_size: [f32; 4],
    color: [f32; 4],
    axes: [f32; 4],
    origin: [f32; 4],
    uv: [f32; 4],
    clamp: [f32; 4],
    material: [u32; 4], // packed kind/slot, filter/light, nearest texel origin x/y (f32 bits)
    size_keys: [[f32; 2]; 32],
    gradient: [GradientKey; 32],
}
const _: () = assert!(size_of::<Descriptor>() == 1488);

pub(super) struct Slot {
    pub emitter: ParticleGpuEmitter,
    pub base: u32,
    pub capacity: u32,
    pub page: usize,
    lifetime: [f64; 2],
    descriptor: Descriptor,
}

impl Slot {
    pub fn new(emitter: ParticleGpuEmitter, base: u32, capacity: u32, config: &ParticleGpuConfig<'_>) -> Self {
        let mut desc = Descriptor::zeroed();
        let (kind, [sx, sy]) = match config.shape {
            ParticleGpuShape::Point => (0, [0.0; 2]),
            ParticleGpuShape::Box { half_extents } => (1, half_extents),
            ParticleGpuShape::Disk { inner_radius, radius } => (2, [inner_radius, radius]),
        };
        desc.config = [config.seed, kind, u32::from(config.world_space), u32::from(config.youngest_first)];
        let [min, max] = config.direction_degrees.map(f64::from);
        // Reduce the starting angle in f64 so large valid author angles retain their phase.
        desc.shape_direction = [sx, sy, min.rem_euclid(360.0) as f32, (max - min) as f32];
        let [vx, vy] = config.start_speed;
        let [ax, ay] = config.acceleration;
        desc.motion = [vx, vy, ax, ay];
        desc.life_size[2..].copy_from_slice(&config.start_size);
        desc.color = config.start_color;
        let size_count = config.size_curve.len().min(32);
        let gradient_count = config.color_gradient.len().min(32);
        for (key, &(t, value)) in desc.size_keys.iter_mut().zip(config.size_curve) { *key = [t, value]; }
        for (key, &(t, rgba)) in desc.gradient.iter_mut().zip(config.color_gradient) { *key = GradientKey { rgba, time: [t, 0.0, 0.0, 0.0] }; }
        desc.keys[0] = size_count as u32;
        desc.keys[1] = gradient_count as u32;
        Self { emitter, base, capacity, page: 0, lifetime: config.lifetime, descriptor: desc }
    }

    fn descriptor(&self, plane: ParticleGpuPlane) -> Descriptor {
        let mut desc = self.descriptor;
        desc.range = [u32::from(self.emitter.slot), self.base, self.capacity, 0];
        desc.axes = [plane.axis_x[0], plane.axis_x[1], plane.axis_y[0], plane.axis_y[1]];
        desc.origin[..3].copy_from_slice(&plane.origin);
        desc
    }

    pub fn step(&self, step: ParticleGpuStep, dt: f64) -> (Descriptor, Option<(u32, Vec<u32>)>) {
        let mut desc = self.descriptor(step.plane);
        let ordinal = step.request_base_ordinal;
        desc.request = [step.request_count, ordinal as u32, (ordinal >> 32) as u32, step.cpu_demand_before];
        let [min, max] = self.lifetime;
        desc.life_size[0] = (min / dt) as f32;
        desc.life_size[1] = ((max - min) / dt) as f32;
        let min_ticks = quantize_life(min, dt);
        if min_ticks == quantize_life(max, dt) {
            desc.keys[3] = min_ticks;
            return (desc, None);
        }

        // WGSL has no portable f64. GPU PCG supplies the 24-bit lifetime variate;
        // upload exact f64 rounding corrections only for candidates near a tick boundary.
        let mut corrections = Vec::new();
        let span = max - min;
        let error = f64::from(f32::EPSILON) * ((max / dt).abs() + 1.0) * 4.0;
        for k in 0..step.request_count.min(self.capacity) {
            let random = lifetime_random(self.descriptor.config[0], ordinal.wrapping_add(u64::from(k)));
            let seconds = min + span * random;
            let ticks = seconds / dt;
            if (ticks.fract() - 0.5).abs() <= error {
                corrections.resize(k as usize + 1, 0);
                corrections[k as usize] = quantize_life(seconds, dt);
            }
        }
        if corrections.is_empty() { return (desc, None); }
        corrections.resize(step.request_count.min(self.capacity) as usize, 0);
        desc.keys[2] = 1;
        (desc, Some((self.base, corrections)))
    }

    pub fn render(&self, render: ParticleGpuRender<'_>, textures: &BindlessTextureTable) -> (Descriptor, usize) {
        let mut desc = self.descriptor(render.plane);
        let mat: &QuadMaterial = &render.material.instance.material;
        let (page, batch_slot) = mat.texture().map_or((0, 0), |texture| (textures.binding_page(texture), textures.batch_slot(texture)));
        desc.uv = mat.uv_rect;
        desc.clamp = mat.uv_clamp;
        desc.material = [mat.kind_texture_filter[0] | (batch_slot << 8), mat.kind_texture_filter[2], mat.rect_size_radius[0].to_bits(), mat.rect_size_radius[1].to_bits()];
        (desc, page)
    }
}

fn quantize_life(seconds: f64, dt: f64) -> u32 { ((seconds / dt).round() as u32).max(1) }

fn lifetime_random(seed: u32, ordinal: u64) -> f64 {
    let x = seed ^ (ordinal as u32).wrapping_mul(0x9E3779B9) ^ ((ordinal >> 32) as u32).wrapping_mul(0x85EBCA6B) ^ 5u32.wrapping_mul(0xC2B2AE35);
    let s = x.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    f64::from(((w >> 22) ^ w) >> 8) / 16_777_216.0
}

const UPLOAD_RING_SLOTS: usize = 16;
const MIN_UPLOAD_SLOT_BYTES: u64 = 4096;

struct UploadRing {
    slots: [Option<(wgpu::Buffer, u64)>; UPLOAD_RING_SLOTS],
    scratch: Vec<u8>,
    cursor: usize,
    epoch: u64,
}

impl Default for UploadRing {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            scratch: Vec::new(),
            cursor: 0,
            epoch: u64::MAX,
        }
    }
}

impl UploadRing {
    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        dst: &wgpu::Buffer,
        input: &Input,
    ) {
        let epoch = crate::device::current_submit_epoch();
        if self.epoch != epoch {
            self.epoch = epoch;
            self.cursor = 0;
        }

        // Reuse persistent CPU scratch across steps to avoid per-step Vec allocations.
        self.scratch.clear();
        let total = 16
            + input.descriptors.len() * size_of::<Descriptor>()
            + input.corrections.iter().map(|(_, data)| data.len() * 4).sum::<usize>();
        if self.scratch.capacity() < total {
            self.scratch.reserve(total - self.scratch.capacity());
        }
        self.scratch.extend_from_slice(bytemuck::bytes_of(&input.header));
        self.scratch.extend_from_slice(bytemuck::cast_slice(&input.descriptors));
        let descriptors_end = self.scratch.len() as u64;
        for (_, values) in &input.corrections {
            self.scratch.extend_from_slice(bytemuck::cast_slice(values));
        }
        let required = (self.scratch.len() as u64).max(4);
        debug_assert_eq!(required % 4, 0);

        // Distinct ring slots preserve command order when multiple fixed steps share one encoder.
        // Never wrap and overwrite an earlier slot already encoded in this submit epoch.
        let slot_idx = self.cursor;
        self.cursor = self.cursor.saturating_add(1);
        let one_shot;
        let upload = if slot_idx < UPLOAD_RING_SLOTS {
            let needs_alloc = self.slots[slot_idx].as_ref().is_none_or(|(_, cap)| *cap < required);
            if needs_alloc {
                let size = required.max(MIN_UPLOAD_SLOT_BYTES).next_power_of_two();
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("particle step upload ring"),
                    size,
                    usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.slots[slot_idx] = Some((buffer, size));
            }
            &self.slots[slot_idx].as_ref().expect("upload ring slot").0
        } else {
            one_shot = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("particle step upload overflow"),
                size: required,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            &one_shot
        };
        queue.write_buffer(upload, 0, &self.scratch);
        encoder.copy_buffer_to_buffer(upload, 0, dst, 0, descriptors_end);
        let mut cursor = descriptors_end;
        for (base, values) in &input.corrections {
            let bytes = values.len() as u64 * 4;
            encoder.copy_buffer_to_buffer(upload, cursor, dst, INPUT_HEADER_BYTES + u64::from(*base) * 4, bytes);
            cursor += bytes;
        }
    }
}

pub(super) struct Input {
    header: [u32; 4],
    descriptors: Vec<Descriptor>,
    corrections: Vec<(u32, Vec<u32>)>,
}

impl Input {
    pub fn new(cpu_survivors: u32, dt_or_first_instance: u32) -> Self {
        Self { header: [0, 0, cpu_survivors, dt_or_first_instance], descriptors: Vec::new(), corrections: Vec::new() }
    }

    pub fn push(&mut self, mut descriptor: Descriptor, capacity: u32) {
        descriptor.range[3] = self.header[1];
        self.header[0] += 1;
        self.header[1] += capacity.div_ceil(BLOCK_SIZE);
        self.descriptors.push(descriptor);
    }

    pub fn correct(&mut self, correction: Option<(u32, Vec<u32>)>) { self.corrections.extend(correction); }
}

pub(super) struct Pool {
    pub capacity: u32,
    pub bytes: u64,
    pub first_instance: bool,
    pub instances: wgpu::Buffer,
    pub work: wgpu::Buffer,
    pub staging: [wgpu::Buffer; 3],
    states: [wgpu::Buffer; 2],
    input: wgpu::Buffer,
    upload_ring: UploadRing,
    groups: [wgpu::BindGroup; 2],
    ping: usize,
    has_simulated: bool,
}

impl Pool {
    pub fn new(gpu: &GpuDevice, pipelines: &Pipelines, capacity: u32, support: &ParticleGpuSupport, budget: u64) -> Result<Self, String> {
        let state_bytes = u64::from(capacity) * size_of::<GpuParticleState>() as u64;
        let instances_bytes = u64::from(capacity) * INSTANCE_BYTES;
        let input_bytes = INPUT_HEADER_BYTES + u64::from(capacity) * 4;
        let work_bytes = WORK_HEADER_BYTES + u64::from(capacity) * 4;
        let bytes = state_bytes * 2 + instances_bytes + input_bytes + work_bytes + 3 * STATS_BYTES;
        let largest = state_bytes.max(instances_bytes).max(input_bytes).max(work_bytes);
        let ceiling = budget.min(MAX_PARTICLE_POOL_BYTES);
        if bytes > ceiling || largest > u64::from(support.limits.max_storage_buffer_binding_size) || largest > support.limits.max_buffer_size {
            return Err(format!("tier {capacity} requires {bytes} B (pool limit {ceiling} B, largest storage binding {largest} B)"));
        }
        let device = &gpu.device;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let buffer = |label, size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        use wgpu::BufferUsages as Usage;
        let states = ["particle state ping", "particle state pong"].map(|label| buffer(label, state_bytes, Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST));
        let input = buffer("particle descriptors and curves", input_bytes, Usage::STORAGE | Usage::COPY_DST);
        let work = buffer("particle scan, counters and indirect arguments", work_bytes, Usage::STORAGE | Usage::INDIRECT | Usage::COPY_SRC | Usage::COPY_DST);
        let instances = buffer("particle instances", instances_bytes, Usage::STORAGE | Usage::VERTEX);
        let staging = std::array::from_fn(|_| buffer("particle statistics staging", STATS_BYTES, Usage::MAP_READ | Usage::COPY_DST));
        let groups = [0, 1].map(|i| {
            let entries = [&input, &states[i], &states[1 - i], &work, &instances].map(wgpu::Buffer::as_entire_binding);
            let entries = std::array::from_fn::<_, 5, _>(|binding| wgpu::BindGroupEntry { binding: binding as u32, resource: entries[binding].clone() });
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("particle ping/pong bindings"), layout: &pipelines.layout, entries: &entries })
        });
        super::pipeline::resolve_scopes([internal.pop(), oom.pop(), validation.pop()])?;
        Ok(Self { capacity, bytes, first_instance: support.indirect_first_instance, instances, work, staging, states, input, upload_ring: UploadRing::default(), groups, ping: 0, has_simulated: false })
    }

    pub fn migrate(&mut self, encoder: &mut wgpu::CommandEncoder, old: Option<&Self>, slots: &mut [Option<Box<Slot>>]) -> u32 {
        let Some(old) = old else { return 0; };
        self.has_simulated = old.has_simulated;
        if self.has_simulated { encoder.copy_buffer_to_buffer(&old.work, STATS_OFFSET, &self.work, STATS_OFFSET, STATS_BYTES); }
        let mut base = 0;
        let stride = size_of::<GpuParticleState>() as u64;
        for slot in slots.iter_mut().flatten() {
            if self.has_simulated {
                encoder.copy_buffer_to_buffer(&old.states[old.ping], u64::from(slot.base) * stride, &self.states[self.ping],
                    u64::from(base) * stride, u64::from(slot.capacity) * stride);
            }
            slot.base = base;
            base += slot.capacity;
        }
        base
    }

    pub fn clear_slot(&self, encoder: &mut wgpu::CommandEncoder, slot: usize) {
        encoder.clear_buffer(&self.work, slot as u64 * 16, Some(16));
        encoder.clear_buffer(&self.work, STATS_OFFSET + slot as u64 * 48, Some(48));
    }

    pub fn step(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, p: &Pipelines, input: &Input, timestamps: ParticleGpuStepTimestamps<'_>) -> Result<ParticleGpuDispatch, ParticleGpuInputError> {
        self.upload_ring.upload(device, queue, encoder, &self.input, input);
        let mut receipt = ParticleGpuDispatch::default();
        let blocks = grid(input.header[1]);
        let emitters = (input.header[0], 1);
        self.pass(encoder, "Particles 2D / age and integrate", &[(&p.age, blocks)], timestamps.age, &mut receipt);
        self.pass(encoder, "Particles 2D / stable compact", &[(&p.scan, emitters), (&p.compact, blocks)], timestamps.compact, &mut receipt);
        self.pass(encoder, "Particles 2D / budget and spawn", &[(&p.budget, (1, 1)), (&p.spawn, blocks)], timestamps.spawn, &mut receipt);
        self.ping = 1 - self.ping;
        self.has_simulated = true;
        Ok(receipt)
    }

    pub fn build(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, p: &Pipelines, input: &Input, timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>) -> Result<ParticleGpuDispatch, ParticleGpuInputError> {
        self.upload_ring.upload(device, queue, encoder, &self.input, input);
        let mut receipt = ParticleGpuDispatch::default();
        let blocks = grid(input.header[1]);
        let emitters = (input.header[0], 1);
        self.pass(encoder, "Particles 2D / build instances and indirect", &[(&p.visible, blocks), (&p.scan, emitters), (&p.emit, blocks), (&p.indirect, emitters)], timestamps, &mut receipt);
        Ok(receipt)
    }

    fn pass(&self, encoder: &mut wgpu::CommandEncoder, label: &str, dispatches: &[(&wgpu::ComputePipeline, (u32, u32))], timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>, receipt: &mut ParticleGpuDispatch) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(label), timestamp_writes: timestamps });
        pass.set_bind_group(0, &self.groups[self.ping], &[]);
        receipt.passes += 1;
        for &(pipeline, (x, y)) in dispatches {
            pass.set_pipeline(pipeline);
            pass.dispatch_workgroups(x, y, 1);
            receipt.dispatches += 1;
            receipt.workgroups += x * y;
        }
    }
}

fn grid(blocks: u32) -> (u32, u32) {
    let rows = blocks.div_ceil(4096);
    (blocks.div_ceil(rows), rows)
}

pub(super) fn free_range(slots: &[Option<Box<Slot>>], tier: u32, capacity: u32) -> Option<u32> {
    let mut ranges: Vec<_> = slots.iter().flatten().map(|slot| (slot.base, slot.capacity)).collect();
    ranges.sort_unstable();
    let mut base = 0;
    for (next, size) in ranges {
        if next - base >= capacity { return Some(base); }
        base = next + size;
    }
    (tier - base >= capacity).then_some(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_ring_overflow_within_single_epoch_preserves_all_uploads() {
        let Ok(gpu) = GpuDevice::new_headless(crate::GpuDeviceConfig::default()) else {
            eprintln!("upload ring overflow test skipped: headless adapter unavailable");
            return;
        };
        const COUNT: usize = UPLOAD_RING_SLOTS + 4;
        let mut ring = UploadRing::default();
        let dsts: Vec<wgpu::Buffer> = (0..COUNT)
            .map(|_| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("upload ring test dst"),
                    size: 16,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("upload ring test readback"),
            size: (COUNT * 16) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        for (i, dst) in dsts.iter().enumerate() {
            let v = i as u32;
            let input = Input::new(v, v.wrapping_mul(37).wrapping_add(11));
            ring.upload(&gpu.device, &gpu.queue, &mut encoder, dst, &input);
            encoder.copy_buffer_to_buffer(dst, 0, &readback, (i * 16) as u64, 16);
        }
        assert_eq!(ring.cursor, COUNT);
        let _submission = crate::device::submit_render_commands(&gpu.queue, [encoder.finish()]);

        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll readback");
        rx.recv().expect("map channel").expect("map ok");
        {
            let mapped = readback.slice(..).get_mapped_range().expect("mapped range");
            let words: &[[u32; 4]] = bytemuck::cast_slice(&mapped);
            for (i, word) in words.iter().enumerate() {
                let v = i as u32;
                assert_eq!(*word, [0, 0, v, v.wrapping_mul(37).wrapping_add(11)], "upload {i} corrupted");
            }
        }
        readback.unmap();

        // After submit advances the epoch, the cursor resets to 0 and reuses slot 0.
        let mut next_encoder = gpu.device.create_command_encoder(&Default::default());
        ring.upload(&gpu.device, &gpu.queue, &mut next_encoder, &dsts[0], &Input::new(99, 123));
        assert_eq!(ring.cursor, 1);
    }
}
