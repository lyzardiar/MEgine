use super::*;
use crate::particle_compute::resolve_scopes;
use me_base::Vec3;

const BLOCK_SIZE: u32 = 64;
const MAX_BLOCKS: u32 = MAX_SESSION_PARTICLES_3D / BLOCK_SIZE + MAX_GPU_EMITTERS_3D as u32;
const ARGS_BYTES: u64 = MAX_GPU_EMITTERS_3D as u64 * 16;
pub(super) const STATS_BYTES: u64 = MAX_GPU_EMITTERS_3D as u64 * 48;
pub(super) const STATS_OFFSET: u64 = ARGS_BYTES;
const WORK_HEADER_BYTES: u64 = ARGS_BYTES + STATS_BYTES + MAX_BLOCKS as u64 * 8;
const INPUT_HEADER_PREFIX_BYTES: u64 = 112;
const INPUT_HEADER_BYTES: u64 = INPUT_HEADER_PREFIX_BYTES + size_of::<Descriptor3D>() as u64 * MAX_GPU_EMITTERS_3D as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GradientKey { rgba: [f32; 4], time: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Descriptor3D {
    range: [u32; 4],
    request: [u32; 4],
    config: [u32; 4],
    keys: [u32; 4],
    shape_params: [f32; 4],
    direction: [f32; 4],
    cone_x: [f32; 4],
    cone_y: [f32; 4],
    gravity: [f32; 4],
    speed_life: [f32; 4],
    size_pad: [f32; 4],
    world_cols: [[f32; 4]; 4],
    uv_rect: [f32; 4],
    uv_clamp: [f32; 4],
    nearest: [u32; 4],
    size_keys: [[f32; 2]; 16],
    gradient: [GradientKey; 16],
}
const _: () = assert!(size_of::<Descriptor3D>() == 928);

pub(super) struct Slot3D {
    pub emitter: ParticleGpu3DEmitter,
    pub base: u32,
    pub capacity: u32,
    lifetime: [f64; 2],
    direction: [f32; 3],
    spread_degrees: f32,
    world_space: bool,
    descriptor: Descriptor3D,
}

impl Slot3D {
    pub fn new(emitter: ParticleGpu3DEmitter, base: u32, capacity: u32, config: &ParticleGpu3DConfig<'_>) -> Self {
        let mut desc = Descriptor3D::zeroed();
        let (kind, sx, sy, sz) = match config.shape {
            ParticleGpu3DShape::Point => (0, 0.0, 0.0, 0.0),
            ParticleGpu3DShape::Sphere { radius } => (1, radius, 0.0, 0.0),
            ParticleGpu3DShape::Box { half_extents } => (2, half_extents[0], half_extents[1], half_extents[2]),
        };
        desc.config = [config.seed, kind, u32::from(config.world_space), 0];
        desc.shape_params = [sx, sy, sz, 0.0];
        desc.gravity = [config.gravity[0], config.gravity[1], config.gravity[2], 0.0];
        desc.speed_life = [config.start_speed[0], config.start_speed[1], 0.0, 0.0];
        desc.size_pad = [config.start_size[0], config.start_size[1], 0.0, 0.0];
        let size_count = config.size_curve.len().min(16);
        let gradient_count = config.color_gradient.len().min(16);
        for (key, &(t, value)) in desc.size_keys.iter_mut().zip(config.size_curve) { *key = [t, value]; }
        for (key, &(t, rgba)) in desc.gradient.iter_mut().zip(config.color_gradient) {
            *key = GradientKey { rgba, time: [t, 0.0, 0.0, 0.0] };
        }
        desc.keys[0] = size_count as u32;
        desc.keys[1] = gradient_count as u32;
        Self {
            emitter, base, capacity, lifetime: config.lifetime, direction: config.direction,
            spread_degrees: config.spread_degrees, world_space: config.world_space, descriptor: desc,
        }
    }

    fn descriptor(&self, world_transform: [[f32; 4]; 4]) -> Descriptor3D {
        let mut desc = self.descriptor;
        desc.range = [u32::from(self.emitter.slot), self.base, self.capacity, 0];
        desc.world_cols = world_transform;
        desc
    }

    pub fn step(&self, step: ParticleGpu3DStep, dt: f64) -> (Descriptor3D, Option<(u32, Vec<u32>)>) {
        let mut desc = self.descriptor(step.world_transform);
        let ordinal = step.request_base_ordinal;
        desc.request = [step.request_count, ordinal as u32, (ordinal >> 32) as u32, step.cpu_demand_before];
        let world = me_base::Mat4::from_cols_array_2d(&step.world_transform);
        let local_dir = Vec3::from_array(self.direction).as_dvec3();
        let dir = if self.world_space {
            world.as_dmat4().transform_vector3(local_dir).try_normalize()
        } else {
            local_dir.try_normalize()
        }.map_or(Vec3::Y, |v| v.as_vec3());
        desc.direction = [dir.x, dir.y, dir.z, 0.0];
        if self.spread_degrees > 0.0 {
            let (x, y) = dir.any_orthonormal_pair();
            let height = 2.0 * (f64::from(self.spread_degrees).to_radians() * 0.5).sin().powi(2);
            desc.cone_x = [x.x, x.y, x.z, 0.0];
            desc.cone_y = [y.x, y.y, y.z, 0.0];
            desc.shape_params[3] = height as f32;
        }
        let [min, max] = self.lifetime;
        desc.speed_life[2] = (min / dt) as f32;
        desc.speed_life[3] = ((max - min) / dt) as f32;
        let min_ticks = quantize_life(min, dt);
        if min_ticks == quantize_life(max, dt) {
            desc.keys[3] = min_ticks;
            return (desc, None);
        }
        let mut corrections = Vec::new();
        let span = max - min;
        let error = f64::from(f32::EPSILON) * ((max / dt).abs() + 1.0) * 4.0;
        let count = step.request_count.min(self.capacity);
        for k in 0..count {
            let random = lifetime_random(self.descriptor.config[0], ordinal.wrapping_add(u64::from(k)));
            let seconds = min + span * random;
            let ticks = seconds / dt;
            if (ticks.fract() - 0.5).abs() <= error {
                corrections.resize(k as usize + 1, 0);
                corrections[k as usize] = quantize_life(seconds, dt);
            }
        }
        if corrections.is_empty() { return (desc, None); }
        corrections.resize(count as usize, 0);
        desc.keys[2] = 1;
        (desc, Some((self.base, corrections)))
    }

    pub fn render(&self, render: ParticleGpu3DRender) -> Descriptor3D {
        let mut desc = self.descriptor(render.world_transform);
        desc.uv_rect = render.material.uv_rect;
        desc.uv_clamp = render.material.uv_clamp;
        desc.nearest = [render.material.nearest[0], render.material.nearest[1], render.material.nearest[2], 0];
        desc
    }
}

fn quantize_life(seconds: f64, dt: f64) -> u32 { ((seconds / dt).round() as u32).max(1) }

fn lifetime_random(seed: u32, ordinal: u64) -> f64 {
    let x = seed ^ (ordinal as u32).wrapping_mul(0x9E3779B9) ^ ((ordinal >> 32) as u32).wrapping_mul(0x85EBCA6B) ^ 5u32.wrapping_mul(0xC2B2AE35);
    let s = x.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    f64::from(((w >> 22) ^ w) >> 8) / 16_777_216.0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct InputHeader3D {
    header: [u32; 4],
    view_proj: [[f32; 4]; 4],
    cam_right_clip: [f32; 4],
    cam_down_clip: [f32; 4],
}
const _: () = assert!(size_of::<InputHeader3D>() == INPUT_HEADER_PREFIX_BYTES as usize);

pub(super) struct Input3D {
    prefix: InputHeader3D,
    descriptors: Vec<Descriptor3D>,
    corrections: Vec<(u32, Vec<u32>)>,
}

impl Input3D {
    pub fn new(cpu_survivors: u32, dt_or_first_instance: u32, view: Option<ParticleGpu3DView>) -> Self {
        let (view_proj, cam_right_clip, cam_down_clip) = match view {
            Some(view) => (view.view_proj, view.cam_right_clip, view.cam_down_clip),
            None => ([[0.0; 4]; 4], [0.0; 4], [0.0; 4]),
        };
        Self {
            prefix: InputHeader3D { header: [0, 0, cpu_survivors, dt_or_first_instance], view_proj, cam_right_clip, cam_down_clip },
            descriptors: Vec::new(),
            corrections: Vec::new(),
        }
    }

    pub fn push(&mut self, mut descriptor: Descriptor3D, capacity: u32) {
        descriptor.range[3] = self.prefix.header[1];
        self.prefix.header[0] += 1;
        self.prefix.header[1] += capacity.div_ceil(BLOCK_SIZE);
        self.descriptors.push(descriptor);
    }

    pub fn correct(&mut self, correction: Option<(u32, Vec<u32>)>) { self.corrections.extend(correction); }

    fn upload(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, dst: &wgpu::Buffer) -> Result<(), ParticleGpu3DInputError> {
        let correction_bytes: usize = self.corrections.iter().map(|(_, data)| data.len() * 4).sum();
        let mut data = Vec::with_capacity(size_of::<InputHeader3D>() + self.descriptors.len() * size_of::<Descriptor3D>() + correction_bytes);
        data.extend_from_slice(bytemuck::bytes_of(&self.prefix));
        data.extend_from_slice(bytemuck::cast_slice(&self.descriptors));
        let descriptors_end = data.len() as u64;
        for (_, values) in &self.corrections { data.extend_from_slice(bytemuck::cast_slice(values)); }
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let upload = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("particle 3D step upload"),
            size: data.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        resolve_scopes([internal.pop(), oom.pop()]).map_err(ParticleGpu3DInputError::UploadUnavailable)?;
        upload.slice(..).get_mapped_range_mut().map_err(|e| ParticleGpu3DInputError::UploadUnavailable(e.to_string()))?.copy_from_slice(&data);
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

pub(super) struct Pool3D {
    pub capacity: u32,
    pub bytes: u64,
    pub first_instance: bool,
    pub instances: wgpu::Buffer,
    pub work: wgpu::Buffer,
    pub staging: [wgpu::Buffer; 3],
    pub states: [wgpu::Buffer; 2],
    input: wgpu::Buffer,
    groups: [wgpu::BindGroup; 2],
    pub ping: usize,
    has_simulated: bool,
}

impl Pool3D {
    pub fn new(gpu: &GpuDevice, pipelines: &Pipelines3D, capacity: u32, support: &ParticleGpuSupport, budget: u64) -> Result<Self, String> {
        let state_bytes = u64::from(capacity) * size_of::<GpuParticleState3D>() as u64;
        let instances_bytes = u64::from(capacity) * INSTANCE_BYTES_3D;
        let input_bytes = INPUT_HEADER_BYTES + u64::from(capacity) * 4;
        let work_bytes = WORK_HEADER_BYTES + u64::from(capacity) * 4;
        let bytes = state_bytes * 2 + instances_bytes + input_bytes + work_bytes + 3 * STATS_BYTES;
        let largest = state_bytes.max(instances_bytes).max(input_bytes).max(work_bytes);
        let ceiling = budget.min(MAX_PARTICLE_POOL_BYTES_3D);
        if bytes > ceiling || largest > u64::from(support.limits.max_storage_buffer_binding_size) || largest > support.limits.max_buffer_size {
            return Err(format!("3D tier {capacity} requires {bytes} B (pool limit {ceiling} B, largest storage binding {largest} B)"));
        }
        let device = &gpu.device;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let buffer = |label, size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        use wgpu::BufferUsages as Usage;
        let states = ["particle 3D state ping", "particle 3D state pong"].map(|label| buffer(label, state_bytes, Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST));
        let input = buffer("particle 3D descriptors and curves", input_bytes, Usage::STORAGE | Usage::COPY_DST);
        let work = buffer("particle 3D scan, counters and indirect arguments", work_bytes, Usage::STORAGE | Usage::INDIRECT | Usage::COPY_SRC | Usage::COPY_DST);
        let instances = buffer("particle 3D instances", instances_bytes, Usage::STORAGE | Usage::VERTEX);
        let staging = std::array::from_fn(|_| buffer("particle 3D statistics staging", STATS_BYTES, Usage::MAP_READ | Usage::COPY_DST));
        let groups = [0, 1].map(|i| {
            let entries = [&input, &states[i], &states[1 - i], &work, &instances].map(wgpu::Buffer::as_entire_binding);
            let entries = std::array::from_fn::<_, 5, _>(|binding| wgpu::BindGroupEntry { binding: binding as u32, resource: entries[binding].clone() });
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("particle 3D ping/pong bindings"), layout: &pipelines.layout, entries: &entries })
        });
        resolve_scopes([internal.pop(), oom.pop(), validation.pop()])?;
        Ok(Self { capacity, bytes, first_instance: support.indirect_first_instance, instances, work, staging, states, input, groups, ping: 0, has_simulated: false })
    }

    pub fn migrate(&mut self, encoder: &mut wgpu::CommandEncoder, old: Option<&Self>, slots: &mut [Option<Box<Slot3D>>]) -> u32 {
        let Some(old) = old else { return 0; };
        self.has_simulated = old.has_simulated;
        if self.has_simulated {
            encoder.copy_buffer_to_buffer(&old.work, STATS_OFFSET, &self.work, STATS_OFFSET, STATS_BYTES);
        }
        let mut base = 0;
        let stride = size_of::<GpuParticleState3D>() as u64;
        for slot in slots.iter_mut().flatten() {
            if self.has_simulated {
                encoder.copy_buffer_to_buffer(
                    &old.states[old.ping], u64::from(slot.base) * stride,
                    &self.states[self.ping], u64::from(base) * stride,
                    u64::from(slot.capacity) * stride,
                );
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

    pub fn step(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, p: &Pipelines3D, input: &Input3D) -> Result<ParticleGpu3DDispatch, ParticleGpu3DInputError> {
        input.upload(device, encoder, &self.input)?;
        let mut receipt = ParticleGpu3DDispatch::default();
        let blocks = grid(input.prefix.header[1]);
        let emitters = (input.prefix.header[0], 1);
        self.pass(encoder, "Particles 3D / age and integrate", &[(&p.age, blocks)], &mut receipt);
        self.pass(encoder, "Particles 3D / stable compact", &[(&p.scan, emitters), (&p.compact, blocks)], &mut receipt);
        self.pass(encoder, "Particles 3D / budget and spawn", &[(&p.budget, (1, 1)), (&p.spawn, blocks)], &mut receipt);
        self.ping = 1 - self.ping;
        self.has_simulated = true;
        Ok(receipt)
    }

    pub fn build(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, p: &Pipelines3D, input: &Input3D) -> Result<ParticleGpu3DDispatch, ParticleGpu3DInputError> {
        input.upload(device, encoder, &self.input)?;
        let mut receipt = ParticleGpu3DDispatch::default();
        let blocks = grid(input.prefix.header[1]);
        let emitters = (input.prefix.header[0], 1);
        self.pass(encoder, "Particles 3D / build billboards and indirect", &[(&p.visible, blocks), (&p.scan, emitters), (&p.emit, blocks), (&p.indirect, emitters)], &mut receipt);
        Ok(receipt)
    }

    fn pass(&self, encoder: &mut wgpu::CommandEncoder, label: &str, dispatches: &[(&wgpu::ComputePipeline, (u32, u32))], receipt: &mut ParticleGpu3DDispatch) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(label), timestamp_writes: None });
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

pub(super) fn free_range(slots: &[Option<Box<Slot3D>>], tier: u32, capacity: u32) -> Option<u32> {
    let mut ranges: Vec<_> = slots.iter().flatten().map(|slot| (slot.base, slot.capacity)).collect();
    ranges.sort_unstable();
    let mut base = 0;
    for (next, size) in ranges {
        if next - base >= capacity { return Some(base); }
        base = next + size;
    }
    (tier - base >= capacity).then_some(base)
}
