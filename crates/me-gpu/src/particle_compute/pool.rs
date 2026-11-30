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

    fn upload(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, dst: &wgpu::Buffer) -> Result<(), ParticleGpuInputError> {
        let mut data = Vec::with_capacity(16 + self.descriptors.len() * size_of::<Descriptor>() + self.corrections.iter().map(|(_, data)| data.len() * 4).sum::<usize>());
        data.extend_from_slice(bytemuck::bytes_of(&self.header));
        data.extend_from_slice(bytemuck::cast_slice(&self.descriptors));
        let descriptors_end = data.len() as u64;
        for (_, values) in &self.corrections { data.extend_from_slice(bytemuck::cast_slice(values)); }
        // A per-step upload preserves command order when several fixed steps share an encoder.
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let upload = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particle step upload"), size: data.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC, mapped_at_creation: true });
        super::pipeline::resolve_scopes([internal.pop(), oom.pop()]).map_err(ParticleGpuInputError::UploadUnavailable)?;
        upload.slice(..).get_mapped_range_mut().map_err(|e| ParticleGpuInputError::UploadUnavailable(e.to_string()))?.copy_from_slice(&data);
        upload.unmap();
        encoder.copy_buffer_to_buffer(&upload, 0, dst, 0, descriptors_end);
        let mut cursor = descriptors_end;
        for (base, values) in &self.corrections {
            let bytes = values.len() as u64 * 4;
            encoder.copy_buffer_to_buffer(&upload, cursor, dst, INPUT_HEADER_BYTES + u64::from(*base) * 4, bytes);
            cursor += bytes;
        }
        Ok(())
    }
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
        Ok(Self { capacity, bytes, first_instance: support.indirect_first_instance, instances, work, staging, states, input, groups, ping: 0, has_simulated: false })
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

    pub fn step(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, p: &Pipelines, input: &Input, timestamps: ParticleGpuStepTimestamps<'_>) -> Result<ParticleGpuDispatch, ParticleGpuInputError> {
        input.upload(device, encoder, &self.input)?;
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

    pub fn build(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, p: &Pipelines, input: &Input, timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>) -> Result<ParticleGpuDispatch, ParticleGpuInputError> {
        input.upload(device, encoder, &self.input)?;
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
