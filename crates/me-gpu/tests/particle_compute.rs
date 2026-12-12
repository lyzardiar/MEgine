use me_gpu::particle_compute::*;
use me_gpu::{BindlessTextureTable, GpuDevice, GpuDeviceConfig, GpuTimestampCollector, OffscreenCaptureTarget, OrderedDrawInfo, OrderedDrawObserver, OrderedParticleDrawInfo, OrderedPassTrace, OrderedQuad, OrderedQuadDraw, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStreamPass, QuadBlend, QuadFilter, wgpu};

const DT: f64 = 1.0 / 60.0;

fn config() -> ParticleGpuConfig<'static> {
    ParticleGpuConfig { seed: 7, shape: ParticleGpuShape::Point, world_space: false, youngest_first: false, direction_degrees: [0.0; 2],
        start_speed: [0.0; 2], lifetime: [2.0 * DT; 2], acceleration: [0.0; 2], start_size: [6.0; 2],
        start_color: [1.0; 4], size_curve: &[(0.0, 1.0)], color_gradient: &[(0.0, [1.0; 4])] }
}

fn setup() -> std::sync::Arc<GpuDevice> {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless compute adapter");
    let support = ParticleGpuSupport::probe(&gpu, &ParticleGpuOptions::default());
    let limits = &support.limits;
    println!("adapter={} backend={:?} software={} first_instance={} workgroup_x={} workgroups={} storage_slots={} storage_binding={} buffer={} fallback={:?}",
        support.adapter_name, support.backend, support.is_software, support.indirect_first_instance, limits.max_compute_workgroup_size_x,
        limits.max_compute_workgroups_per_dimension, limits.max_storage_buffers_per_shader_stage, limits.max_storage_buffer_binding_size,
        limits.max_buffer_size, support.detail);
    assert_eq!(support.fallback, None, "{:?}", support.detail);
    gpu
}

fn step(emitter: ParticleGpuEmitter, plane: ParticleGpuPlane, request_count: u32, request_base_ordinal: u64) -> ParticleGpuStep {
    ParticleGpuStep { emitter, plane, request_count, request_base_ordinal, cpu_demand_before: 0 }
}

fn plane(x: f32, y: f32) -> ParticleGpuPlane { ParticleGpuPlane { origin: [x, y, 0.0], ..Default::default() } }

#[derive(Default)]
struct Trace(Vec<(u32, u64, u32, usize)>);

impl OrderedDrawObserver for Trace {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.0.push((draw.vertices.end, u64::MAX, draw.instances.start, draw.texture_page));
        false
    }

    fn draw_particle_indirect(&mut self, draw: OrderedParticleDrawInfo) -> bool {
        self.0.push((6, draw.indirect_offset, draw.first_instance, draw.texture_page));
        false
    }
}

#[test]
fn particle_compute_executes_ordered_indirect_and_reads_exact_stats() {
    let gpu = setup();
    for forced_slice in [false, true] {
        let target = OffscreenCaptureTarget::new(&gpu, 32, 16);
        let mut textures = BindlessTextureTable::new(&gpu, 2);
        let _unused = textures.upload_rgba8(&gpu, 1, 1, &[255, 0, 255, 255], true);
        let strip = textures.upload_rgba8(&gpu, 2, 1, &[255, 0, 0, 255, 0, 255, 255, 255], true);
        let gpu_material = OrderedQuad::world_sprite([0.0; 3], [[0.0; 3]; 2], [0.0, 0.0, 0.5, 1.0], [1.0; 4], strip, QuadFilter::Nearest)
            .with_nearest_texels([0.0, 0.0, 1.0, 1.0], [0.5; 4], [1, 0]);
        let solid = OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]);
        let cpu = [OrderedQuad::solid([5.0, 4.0, 14.0, 8.0], [0.0, 0.0, 1.0, 1.0], 0.0, None)];
        let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
        let mut session = ParticleGpuSession::new(gpu.clone(), 21, ParticleGpuOptions { force_zero_first_instance: forced_slice, ..Default::default() });
        assert_eq!(session.pool_usage(), ParticleGpuPoolUsage::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let a = session.allocate(&mut encoder, 70, &ParticleGpuConfig { start_color: [1.0, 0.0, 0.0, 1.0], ..config() })
            .unwrap_or_else(|e| panic!("{e:?}: {:?}", session.support().detail));
        let b = session.allocate(&mut encoder, 4, &ParticleGpuConfig { youngest_first: true, world_space: true,
            start_color: [1.0, 1.0, 1.0, 0.5], ..config() }).unwrap();
        let ordinal = u64::from(u32::MAX) - 2;
        let mut collector = GpuTimestampCollector::new(&gpu);
        let mut timestamps = collector.as_mut().and_then(GpuTimestampCollector::begin_frame);
        let mut step_receipts = Vec::new();
        for (offset, count, request_b) in [(0, 65, 0), (65, 6, 0), (71, 3, 1)] {
            let first = step_receipts.len() as u32 * 3;
            let writes = |index| timestamps.as_ref().and_then(|frame| frame.compute_pass_writes(index));
            step_receipts.push(session.encode_step_with_timestamps(&mut encoder, DT, ParticleGpuBudget::default(),
                &[step(a, plane(8.0, 8.0), count, ordinal + offset), step(b, plane(16.0, 8.0), request_b, 0)],
                ParticleGpuStepTimestamps { age: writes(first), compact: writes(first + 1), spawn: writes(first + 2) }).unwrap());
        }
        let build = session.encode_instances_with_timestamps(&mut encoder, &textures, &[ParticleGpuRender { emitter: a, plane: plane(8.0, 8.0), material: &solid },
            ParticleGpuRender { emitter: b, plane: plane(28.0, 8.0), material: &gpu_material }], timestamps.as_ref().and_then(|frame| frame.compute_pass_writes(9))).unwrap();
        assert_eq!(step_receipts, vec![ParticleGpuDispatch { passes: 3, dispatches: 5, workgroups: 12 }; 3]);
        assert_eq!(build, ParticleGpuDispatch { passes: 1, dispatches: 4, workgroups: 10 });
        let b_draw = session.indirect(b, QuadBlend::Additive, None).unwrap();
        let b_first_instance = b_draw.first_instance();
        assert_eq!(b_first_instance, if session.support().indirect_first_instance { 70 } else { 0 });
        let draws = [OrderedQuadDraw::Particle(session.indirect(a, QuadBlend::Alpha, None).unwrap()), OrderedQuadDraw::Stream(&cpu),
            OrderedQuadDraw::Particle(b_draw)];
        let mut observer = Trace::default();
        let draw_stats = renderer.render_stream_with_trace(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
            target: &target.view, space: OrderedQuadSpace::Screen([32, 16]), draws: &draws, glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
        }, Some(OrderedPassTrace { label: "particle mixed order test", writes: timestamps.as_ref().and_then(|frame| frame.pass_writes(10)), draws: &mut observer }));
        assert_eq!(draw_stats.batches, 3);
        assert_eq!(draw_stats.quads, 1);
        assert_eq!(observer.0, [(6, 0, 0, 0), (4, u64::MAX, 0, 0), (6, 16, b_first_instance, textures.binding_page(strip))]);
        let tickets: Vec<_> = (0..3).map(|_| session.encode_stats_readback(&mut encoder).unwrap()).collect();
        assert!(session.encode_stats_readback(&mut encoder).is_none());
        if let Some(frame) = &mut timestamps { frame.resolve_passes(&mut encoder, 11); }
        gpu.queue.submit([encoder.finish()]);
        let gpu_times = timestamps.and_then(|frame| frame.request_readback(&gpu));
        for ticket in tickets { assert!(session.map_stats_after_submit(ticket)); }
        let rgba = target.readback_rgba8(&gpu).unwrap();
        let pixel = |x: usize, y: usize| -> [u8; 4] { rgba[(y * 32 + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(pixel(8, 8), [0, 0, 255, 255]);
        let additive = pixel(16, 8);
        assert_eq!([additive[0], additive[2], additive[3]], [0, 255, 255]);
        assert!((187..=188).contains(&additive[1]), "{additive:?}");
        assert_eq!(pixel(28, 8), [0, 0, 0, 255]);
        let async_stats = session.poll_stats().expect("GPU completed earlier statistics copies");
        let exact = session.read_stats_exact().unwrap();
        assert_eq!(async_stats.emitters, exact.emitters);
        assert_eq!(exact.frame, 3);
        assert_eq!(exact.emitters[0], (a, ParticleGpuCounts { requested: 74, spawned: 73, expired: 65, dropped_capacity: 1,
            alive: 8, quads: 8, first_ordinal: Some(ordinal + 65), last_ordinal: Some(ordinal + 73) }));
        assert_eq!(exact.emitters[1].1.alive, 1);
        let timestamp_count = gpu_times.map_or(0, |mut readback| {
            let durations = readback.try_read(&gpu).unwrap().expect("completed timestamp readback");
            assert_eq!(durations.len(), 11);
            assert!(durations.iter().all(|duration| duration.is_finite() && *duration >= 0.0));
            durations.len()
        });
        println!("steps=3 dispatches={} workgroups={} indirect_draws=2 first_instance={} tier={} pool_bytes={} alive={} quads={} timestamp_passes={timestamp_count}",
            3 * step_receipts[0].dispatches + build.dispatches, 3 * step_receipts[0].workgroups + build.workgroups, b_first_instance,
            exact.pool.capacity, exact.pool.bytes, exact.emitters[0].1.alive + exact.emitters[1].1.alive, exact.emitters[0].1.quads + exact.emitters[1].1.quads);
    }
}

#[test]
fn particle_compute_fallback_growth_budget_and_generation() {
    let gpu = setup();
    for (options, expected) in [
        (ParticleGpuOptions { disabled: true, ..Default::default() }, ParticleGpuFallback::CapabilityUnsupported),
        (ParticleGpuOptions { simulated: SimulatedGpuLimits { downlevel_flags: Some(wgpu::DownlevelFlags::COMPUTE_SHADERS), ..Default::default() },
            ..Default::default() }, ParticleGpuFallback::CapabilityUnsupported),
        (ParticleGpuOptions { simulated: SimulatedGpuLimits { fail_pipeline_validation: true, ..Default::default() },
            ..Default::default() }, ParticleGpuFallback::PipelineUnavailable),
        (ParticleGpuOptions { buffer_budget_bytes: 0, ..Default::default() }, ParticleGpuFallback::BufferBudgetExceeded),
    ] {
        let mut session = ParticleGpuSession::new(gpu.clone(), 0, options);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let result = session.allocate(&mut encoder, 1, &config());
        assert_eq!(result, Err(expected), "{:?}", session.support().detail);
        assert_eq!(session.pool_usage(), ParticleGpuPoolUsage::default());
    }
    let textures = BindlessTextureTable::new(&gpu, 1);
    let solid = OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]);
    let mut session = ParticleGpuSession::new(gpu.clone(), 42, ParticleGpuOptions { buffer_budget_bytes: 7 * 1024 * 1024, ..Default::default() });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let a = session.allocate(&mut encoder, 64, &config()).unwrap();
    let mut a_step = step(a, plane(0.0, 0.0), 4, 0);
    a_step.cpu_demand_before = 1;
    session.encode_step(&mut encoder, DT, ParticleGpuBudget { cpu_survivors: MAX_SESSION_PARTICLES - 3 }, &[a_step]).unwrap();
    let stale = session.encode_stats_readback(&mut encoder).unwrap();
    let b = session.allocate(&mut encoder, 4096, &config()).unwrap();
    let before = session.pool_usage();
    assert_eq!(before.capacity, 16384);
    assert_eq!(session.allocate(&mut encoder, 16384, &config()), Err(ParticleGpuFallback::BufferBudgetExceeded));
    assert_eq!(session.pool_usage(), before);
    session.encode_step(&mut encoder, DT, ParticleGpuBudget { cpu_survivors: MAX_SESSION_PARTICLES - 4 },
        &[step(a, plane(0.0, 0.0), 0, 4), ParticleGpuStep { cpu_demand_before: 1, ..step(b, plane(0.0, 0.0), 6, 0) }]).unwrap();
    session.encode_instances(&mut encoder, &textures, &[ParticleGpuRender { emitter: a, plane: plane(0.0, 0.0), material: &solid },
        ParticleGpuRender { emitter: b, plane: plane(0.0, 0.0), material: &solid }]).unwrap();
    let ticket = session.encode_stats_readback(&mut encoder).unwrap();
    gpu.queue.submit([encoder.finish()]);
    assert!(!session.map_stats_after_submit(stale));
    assert!(session.map_stats_after_submit(ticket));
    let exact = session.read_stats_exact().unwrap();
    assert_eq!(exact.emitters[0].1.alive, 2);
    assert_eq!(exact.emitters[0].1.dropped_capacity, 2);
    assert_eq!(exact.emitters[1].1.alive, 1);
    assert_eq!(exact.emitters[1].1.dropped_capacity, 5);

    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    assert!(session.restart(&mut encoder, a));
    assert!(session.stop(&mut encoder, b));
    gpu.queue.submit([encoder.finish()]);
    assert!(session.poll_stats().is_none());
    let restart = session.read_stats_exact().unwrap();
    assert_eq!(restart.emitters, [(a, ParticleGpuCounts::default())]);
    assert_eq!(restart.pool.bytes, before.bytes);
    session.reset(43);
    assert_eq!(session.pool_usage().bytes, 0);
    assert!(session.indirect(a, QuadBlend::Alpha, None).is_none());
    assert!(session.poll_stats().is_none());

    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut emitters = Vec::new();
    for _ in 0..MAX_GPU_EMITTERS { emitters.push(session.allocate(&mut encoder, 1, &config()).unwrap()); }
    assert_eq!(session.allocate(&mut encoder, 1, &config()), Err(ParticleGpuFallback::EmitterSlotLimitExceeded));
    assert_eq!(session.pool_usage().slots, MAX_GPU_EMITTERS as u16);
    assert!(session.stop(&mut encoder, emitters[5]));
    let reused = session.allocate(&mut encoder, 1, &config()).unwrap();
    assert_eq!(reused.slot(), emitters[5].slot());
    assert_ne!(reused, emitters[5]);
    gpu.queue.submit([encoder.finish()]);
    println!("mixed_live=3 growth_tier={} growth_bytes={} slot_limit={} reset_bytes=0", before.capacity, before.bytes, MAX_GPU_EMITTERS);
}


#[test]
fn particle_compute_variable_lifetimes_and_visibility_are_exact() {
    let gpu = setup();
    let textures = BindlessTextureTable::new(&gpu, 1);
    let material = OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]);
    let lifetime = [2.5 * DT - 1e-10, 2.5 * DT + 1e-10];
    let config = ParticleGpuConfig { lifetime, size_curve: &[(0.0, 1.0), (0.5, 0.0)], ..config() };
    let mut session = ParticleGpuSession::new(gpu.clone(), 4, ParticleGpuOptions::default());
    let first = u64::from(u32::MAX) - 5;
    let reference: Vec<_> = (first..first + 130).filter(|&ordinal| {
        let x = 7 ^ (ordinal as u32).wrapping_mul(0x9e3779b9) ^ ((ordinal >> 32) as u32).wrapping_mul(0x85ebca6b) ^ 5u32.wrapping_mul(0xc2b2ae35);
        let s = x.wrapping_mul(747796405).wrapping_add(2891336453);
        let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
        let unit = f64::from(((w >> 22) ^ w) >> 8) / 16_777_216.0;
        ((lifetime[0] + (lifetime[1] - lifetime[0]) * unit) / DT).round() == 3.0
    }).collect();
    assert!(!reference.is_empty() && reference.len() < 130);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let emitter = session.allocate(&mut encoder, 130, &config).unwrap();
    for (count, ordinal) in [(130, first), (0, first + 130), (0, first + 130)] {
        session.encode_step(&mut encoder, DT, ParticleGpuBudget::default(), &[step(emitter, plane(0.0, 0.0), count, ordinal)]).unwrap();
    }
    session.encode_instances(&mut encoder, &textures, &[ParticleGpuRender { emitter, plane: plane(0.0, 0.0), material: &material }]).unwrap();
    gpu.queue.submit([encoder.finish()]);
    let stats = session.read_stats_exact().unwrap().emitters[0].1;
    assert_eq!(stats.expired, 130 - reference.len() as u64);
    assert_eq!(stats.alive, reference.len() as u32);
    assert_eq!(stats.quads, 0);
    assert_eq!(stats.first_ordinal, reference.first().copied());
    assert_eq!(stats.last_ordinal, reference.last().copied());
    println!("variable_life requested=130 expired={} alive={} visible={}", stats.expired, stats.alive, stats.quads);
}

#[test]
fn particle_compute_scales_to_100k_and_invalidates_lost_device() {
    let gpu = setup();
    let textures = BindlessTextureTable::new(&gpu, 1);
    let material = OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]);
    let mut session = ParticleGpuSession::new(gpu.clone(), 8, ParticleGpuOptions::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let emitters: Vec<_> = (0..10).map(|_| session.allocate(&mut encoder, 10_000, &config()).unwrap()).collect();
    let renders: Vec<_> = emitters.iter().map(|&emitter| ParticleGpuRender { emitter, plane: ParticleGpuPlane::default(), material: &material }).collect();
    let birth: Vec<_> = emitters.iter().map(|&emitter| step(emitter, ParticleGpuPlane::default(), 10_000, 0)).collect();
    let idle: Vec<_> = emitters.iter().map(|&emitter| step(emitter, ParticleGpuPlane::default(), 0, 10_000)).collect();
    let integration = session.encode_step(&mut encoder, DT, ParticleGpuBudget::default(), &birth).unwrap();
    session.encode_step(&mut encoder, DT, ParticleGpuBudget::default(), &idle).unwrap();
    let building = session.encode_instances(&mut encoder, &textures, &renders).unwrap();
    gpu.queue.submit([encoder.finish()]);
    let snapshot = session.read_stats_exact().unwrap();
    assert_eq!(snapshot.frame, 2);
    assert_eq!(snapshot.pool.capacity, MAX_SESSION_PARTICLES);
    assert!(snapshot.pool.bytes < MAX_PARTICLE_POOL_BYTES);
    let alive = snapshot.emitters.iter().map(|(_, counts)| counts.alive).sum::<u32>();
    let quads = snapshot.emitters.iter().map(|(_, counts)| counts.quads).sum::<u32>();
    assert_eq!((alive, quads), (100_000, 100_000));
    println!("scale alive={alive} quads={quads} tier={} pool_bytes={} dispatches={}",
        snapshot.pool.capacity, snapshot.pool.bytes, 2 * integration.dispatches + building.dispatches);

    gpu.device.destroy();
    let _ = gpu.device.poll(wgpu::PollType::Poll);
    assert!(session.invalidate_if_lost());
    assert_eq!(session.generation(), 9);
    assert_eq!(session.pool_usage().bytes, 0);
    assert_eq!(session.support().fallback, Some(ParticleGpuFallback::DeviceLost));
    assert!(session.indirect(emitters[0], QuadBlend::Alpha, None).is_none());
}


#[test]
fn particle_compute_draws_oldest_and_youngest_in_opposite_order() {
    let gpu = setup();
    let target = OffscreenCaptureTarget::new(&gpu, 32, 16);
    let mut textures = BindlessTextureTable::new(&gpu, 1);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let material = OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]);
    let mut session = ParticleGpuSession::new(gpu.clone(), 5, ParticleGpuOptions::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let color_gradient = &[(0.0, [0.0, 1.0, 0.0, 1.0]), (0.25, [1.0, 0.0, 0.0, 1.0])];
    let cfg = ParticleGpuConfig { color_gradient, lifetime: [4.0 * DT; 2], ..config() };
    let oldest = session.allocate(&mut encoder, 4, &cfg).unwrap();
    let youngest = session.allocate(&mut encoder, 4, &ParticleGpuConfig { youngest_first: true, ..cfg }).unwrap();
    let [left, right] = [plane(8.0, 8.0), plane(24.0, 8.0)];
    for ordinal in 0..2 {
        session.encode_step(&mut encoder, DT, ParticleGpuBudget::default(), &[step(oldest, left, 1, ordinal), step(youngest, right, 1, ordinal)]).unwrap();
    }
    session.encode_instances(&mut encoder, &textures, &[ParticleGpuRender { emitter: oldest, plane: left, material: &material },
        ParticleGpuRender { emitter: youngest, plane: right, material: &material }]).unwrap();
    let draws = [oldest, youngest].map(|emitter| OrderedQuadDraw::Particle(session.indirect(emitter, QuadBlend::Alpha, None).unwrap()));
    renderer.render_stream(&gpu, &mut encoder, &mut textures, OrderedQuadStreamPass {
        target: &target.view, space: OrderedQuadSpace::Screen([32, 16]), draws: &draws, glyph_atlas: None, clear: Some(wgpu::Color::BLACK),
    });
    gpu.queue.submit([encoder.finish()]);
    let rgba = target.readback_rgba8(&gpu).unwrap();
    let pixel = |x: usize| -> &[u8] { &rgba[(8 * 32 + x) * 4..][..4] };
    assert_eq!(pixel(8), [0, 255, 0, 255]);
    assert_eq!(pixel(24), [255, 0, 0, 255]);
}
