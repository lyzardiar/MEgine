use super::*;
use crate::{ExtractedCamera, particle_3d_frame::{ParticleDrawFrame3D, ParticleSpritePolicy}};
use me_base::{CookedMesh, CookedVertex, Quat, Vec3};
use me_gpu::particle_compute_3d::{
    ParticleGpu3DBudget, ParticleGpu3DSession, ParticleGpu3DStep, ParticleGpuFallback, SimulatedGpuLimits,
};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_vfx::{
    EmitterInput3D, ParticleBurst, ParticleCollision3D, ParticleEmissionMesh3D,
    ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D, ParticleRenderMesh3D,
    ParticleSimulation3D, ParticleSimulationBackend3D, ParticleSizeKey, ParticleColorKey,
    select_backend_3d,
};
use std::time::Instant;

const DT: f64 = 1.0 / 60.0;

fn stats_bounds_mean(points: &[Vec3]) -> (Vec3, Vec3, Vec3) {
    assert!(!points.is_empty());
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let mut sum = glam::DVec3::ZERO;
    for &p in points {
        min = min.min(p);
        max = max.max(p);
        sum += p.as_dvec3();
    }
    (min, max, (sum / points.len() as f64).as_vec3())
}

fn sample_mesh() -> CookedMesh {
    let vertices = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(|position| CookedVertex {
        position, normal: [0.0, 0.0, 1.0], uv: [0.0; 2], tangent: [0.0; 4],
    });
    CookedMesh {
        vertices: vertices.into(), indices: vec![0, 1, 2],
        aabb_min: [0.0; 3], aabb_max: [1.0, 1.0, 0.0], sphere_center: [0.0; 3], sphere_radius: 1.0,
    }
}

#[test]
fn config_to_gpu_params_preserves_shape_cone_gravity_and_curves() {
    let config = ParticleSystem3D {
        seed: 42,
        shape: ParticleShape3D::Box { half_extents: [1.0, 2.0, 3.0] },
        simulation_space: ParticleSimulationSpace::Local,
        direction: [0.0, 0.6, 0.8],
        spread_degrees: 35.0,
        start_speed: [2.0, 5.0],
        gravity: [1.0, -9.8, 0.5],
        lifetime: [0.5, 2.5],
        start_size: [0.2, 0.9],
        size_curve: vec![ParticleSizeKey { t: 0.0, value: 0.5 }, ParticleSizeKey { t: 0.5, value: 2.0 }, ParticleSizeKey { t: 1.0, value: 0.0 }],
        color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 0.2, 0.1, 1.0] }, ParticleColorKey { t: 1.0, value: [0.0, 0.3, 1.0, 0.0] }],
        ..Default::default()
    };
    let params = ParticleGpu3DParams::from_config(&config);
    let gpu = params.as_gpu_config();
    assert_eq!(gpu.seed, 42);
    assert!(matches!(gpu.shape, ParticleGpu3DShape::Box { half_extents } if half_extents == [1.0, 2.0, 3.0]));
    assert!(!gpu.world_space);
    assert_eq!(gpu.direction, [0.0, 0.6, 0.8]);
    assert_eq!(gpu.spread_degrees, 35.0);
    assert_eq!(gpu.start_speed, [2.0, 5.0]);
    assert_eq!(gpu.gravity, [1.0, -9.8, 0.5]);
    assert_eq!(gpu.lifetime, [0.5, 2.5]);
    assert_eq!(gpu.start_size, [0.2, 0.9]);
    assert_eq!(gpu.size_curve, &[(0.0, 0.5), (0.5, 2.0), (1.0, 0.0)]);
    assert_eq!(gpu.color_gradient, &[(0.0, [1.0, 0.2, 0.1, 1.0]), (1.0, [0.0, 0.3, 1.0, 0.0])]);

    assert_eq!(ron::from_str::<ParticleSystem3D>("()").unwrap().simulation_backend, ParticleSimulationBackend3D::Auto);
    let serialized = ron::to_string(&ParticleSystem3D { simulation_backend: ParticleSimulationBackend3D::Gpu, ..Default::default() }).unwrap();
    assert_eq!(ron::from_str::<ParticleSystem3D>(&serialized).unwrap().simulation_backend, ParticleSimulationBackend3D::Gpu);
}

#[test]
fn backend_fallback_selection_covers_cpu_wasm_modules_and_unavailable_gpu() {
    let auto = ParticleSystem3D::default();
    let cpu = ParticleSystem3D { simulation_backend: ParticleSimulationBackend3D::Cpu, ..Default::default() };
    let gpu = ParticleSystem3D { simulation_backend: ParticleSimulationBackend3D::Gpu, ..Default::default() };

    assert_eq!(select_backend_3d(&auto, None, true, false, None), ParticleBackendDecision3D::gpu());
    assert_eq!(select_backend_3d(&gpu, None, true, false, None), ParticleBackendDecision3D::gpu());
    assert_eq!(select_backend_3d(&cpu, None, true, false, None), ParticleBackendDecision3D::cpu(None));

    let wasm = select_backend_3d(&auto, None, true, true, None);
    assert_eq!(wasm.active, ParticleActiveBackend3D::Cpu);
    assert!(wasm.fallback_reason.unwrap().contains("wasm32"));

    let no_compute = select_backend_3d(&auto, None, false, false, Some("CapabilityUnsupported: COMPUTE_SHADERS"));
    assert_eq!(no_compute.active, ParticleActiveBackend3D::Cpu);
    assert!(no_compute.fallback_reason.unwrap().contains("COMPUTE_SHADERS"));

    let collision = ParticleModules3D { collision: ParticleCollision3D { enabled: true, ..Default::default() }, ..Default::default() };
    assert!(select_backend_3d(&auto, Some(&collision), true, false, None).fallback_reason.unwrap().contains("ParticleCollision3D"));

    let mesh = sample_mesh();
    let emit_mesh = ParticleModules3D { mesh: ParticleEmissionMesh3D::from_cooked(&mesh).map(Arc::new), ..Default::default() };
    assert!(select_backend_3d(&auto, Some(&emit_mesh), true, false, None).fallback_reason.unwrap().contains("mesh emission"));

    let render_mesh = ParticleModules3D { render_mesh: ParticleRenderMesh3D::from_cooked(&mesh).map(Arc::new), ..Default::default() };
    assert!(select_backend_3d(&auto, Some(&render_mesh), true, false, None).fallback_reason.unwrap().contains("mesh rendering"));

    let flipbook = ParticleModules3D {
        flipbook: ParticleFlipbook2D {
            enabled: true, mode: ParticleFlipbookMode2D::FixedFps { fps: 8.0 },
            frames: vec![ParticleFlipbookFrame2D { sprite_path: "a.png".into(), ..Default::default() }],
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(select_backend_3d(&auto, Some(&flipbook), true, false, None).fallback_reason.unwrap().contains("flipbook"));

    let stretch = ParticleModules3D { stretch: 0.5, ..Default::default() };
    assert!(select_backend_3d(&auto, Some(&stretch), true, false, None).fallback_reason.unwrap().contains("stretch"));
}

#[test]
fn forced_capability_unsupported_falls_back_to_cpu() {
    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else { return };
    let options = ParticleGpuOptions {
        simulated: SimulatedGpuLimits {
            downlevel_flags: Some(wgpu::DownlevelFlags::empty()),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut rt = GpuParticleRuntime3D::new(Arc::clone(&gpu), 1, options);
    assert_eq!(rt.support().fallback, Some(ParticleGpuFallback::CapabilityUnsupported));

    let config = ParticleSystem3D {
        simulation_backend: ParticleSimulationBackend3D::Auto,
        rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 8 }],
        ..Default::default()
    };
    let mut world = me_ecs::World::new();
    world.insert_resource(me_app::Time::default());
    let entity = world.spawn((config.clone(), me_ecs::WorldTransform::IDENTITY)).id();
    me_vfx::initialize_particle_simulation_3d(&mut world).unwrap();
    let changed = world.resource_scope(|_, mut sim_rt: me_ecs::Mut<ParticleRuntime3D>| {
        rt.sync_and_step(&gpu, &mut sim_rt, &[EmitterSyncInput3D {
            key: entity.to_bits(), hierarchy_order: 0, hierarchy_active: true,
            config: &config, modules: None, world_transform: Mat4::IDENTITY,
        }], |_| Ok(SpriteTexture::default())).unwrap()
    });
    assert!(!changed);
    assert!(!rt.is_gpu_active(entity.to_bits()));
    assert_eq!(rt.decision(entity.to_bits()).unwrap().active, ParticleActiveBackend3D::Cpu);
    assert!(rt.status_text(entity.to_bits()).contains("CapabilityUnsupported"));

    let disabled_rt = GpuParticleRuntime3D::new(Arc::clone(&gpu), 1, ParticleGpuOptions { disabled: true, ..Default::default() });
    assert_eq!(disabled_rt.support().fallback, Some(ParticleGpuFallback::CapabilityUnsupported));
    let failed_rt = GpuParticleRuntime3D::new(gpu, 1, ParticleGpuOptions {
        simulated: SimulatedGpuLimits { fail_pipeline_validation: true, ..Default::default() },
        ..Default::default()
    });
    assert_eq!(failed_rt.support().fallback, Some(ParticleGpuFallback::PipelineUnavailable));
}

#[test]
fn gpu_vs_cpu_simulation_matches_counts_bounds_and_mean_position() {
    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }) else { return };
    if ParticleGpuSupport::probe(&gpu, &Default::default()).fallback.is_some() { return; }

    let cases = [
        ("point_world_cone", ParticleShape3D::Point, ParticleSimulationSpace::World, 35.0_f32),
        ("sphere_world_hemi", ParticleShape3D::Sphere { radius: 2.0 }, ParticleSimulationSpace::World, 90.0),
        ("box_local_full", ParticleShape3D::Box { half_extents: [1.0, 2.0, 0.5] }, ParticleSimulationSpace::Local, 180.0),
    ];
    let steps = 25;
    for (name, shape, simulation_space, spread_degrees) in cases {
        let config = ParticleSystem3D {
            seed: 743,
            shape,
            simulation_space,
            direction: [0.3, 0.9, -0.2],
            spread_degrees,
            start_speed: [1.5, 4.5],
            gravity: [0.5, -9.8, 0.25],
            lifetime: [0.3, 0.8],
            start_size: [0.15, 0.5],
            rate_per_second: 120.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 512 }],
            duration: 1.0,
            looping: true,
            max_particles: 1024,
            ..Default::default()
        };
        let initial = Mat4::from_scale_rotation_translation(Vec3::new(1.2, 1.0, 0.8), Quat::from_rotation_y(0.4), Vec3::new(1.0, 0.5, -5.0));
        let moved = Mat4::from_scale_rotation_translation(Vec3::new(1.0, 1.1, 0.9), Quat::from_rotation_x(0.3), Vec3::new(-0.5, 1.2, -5.0));

        let mut cpu_sim = ParticleSimulation3D::new(DT).unwrap();
        let mut session = ParticleGpu3DSession::new(Arc::clone(&gpu), 1, ParticleGpuOptions {
            force_zero_first_instance: name == "box_local_full",
            ..Default::default()
        });
        let params = ParticleGpu3DParams::from_config(&config);
        let mut init_enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let emitter = session.allocate(&mut init_enc, config.max_particles, &params.as_gpu_config()).unwrap();
        gpu.queue.submit([init_enc.finish()]);

        let mut prev_requested = 0u64;
        for step in 1..=steps {
            let pose = if step < 12 { initial } else { moved };
            cpu_sim.sync_inputs([EmitterInput3D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &config, world_transform: pose }]);
            cpu_sim.step();
            let cpu_em = cpu_sim.emitter(1).unwrap();
            let req = (cpu_em.stats.requested - prev_requested) as u32;
            let base_ord = prev_requested;
            prev_requested = cpu_em.stats.requested;
            let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            session.encode_step(&mut enc, DT, ParticleGpu3DBudget::default(), &[ParticleGpu3DStep {
                emitter, world_transform: pose.to_cols_array_2d(), request_count: req, request_base_ordinal: base_ord, cpu_demand_before: 0,
            }]).unwrap();
            gpu.queue.submit([enc.finish()]);
        }

        // Frustum cull check against a camera looking down -Z.
        let camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 1.5, 0.1, 100.0);
        let view_proj = camera.proj * camera.view;
        let gpu_view = camera_to_gpu_view_3d(camera.view, view_proj).unwrap();
        let mut build_enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        session.encode_instances(&mut build_enc, gpu_view, &[ParticleGpu3DRender {
            emitter, world_transform: moved.to_cols_array_2d(), material: ParticleGpu3DMaterial::default(),
        }]).unwrap();
        gpu.queue.submit([build_enc.finish()]);

        let (gpu_counts, gpu_states) = session.read_states_exact(emitter).unwrap();
        let cpu_em = cpu_sim.emitter(1).unwrap();
        let cpu_stats = cpu_em.stats;
        assert_eq!(gpu_counts.requested, cpu_stats.requested, "{name} requested");
        assert_eq!(gpu_counts.spawned, cpu_stats.spawned, "{name} spawned");
        assert_eq!(gpu_counts.expired, cpu_stats.expired, "{name} expired");
        assert_eq!(gpu_counts.alive as usize, cpu_stats.alive, "{name} alive");

        let cpu_frame = ParticleDrawFrame3D::prepare_resolving(&cpu_sim, ParticleSpritePolicy::Player, |_| unreachable!()).unwrap();
        let cpu_visible = cpu_frame.submitted_quads(&camera);
        assert_eq!(gpu_counts.quads as usize, cpu_visible, "{name} frustum-culled visible quads");

        let cpu_pts: Vec<Vec3> = cpu_em.particles().map(|p| p.center).collect();
        let gpu_pts: Vec<Vec3> = gpu_states.iter().map(|s| state_world_center(&config, moved, s)).collect();
        let (c_min, c_max, c_mean) = stats_bounds_mean(&cpu_pts);
        let (g_min, g_max, g_mean) = stats_bounds_mean(&gpu_pts);
        let max_diff = cpu_pts.iter().zip(&gpu_pts).map(|(&c, &g)| (c - g).length()).fold(0.0_f32, f32::max);
        eprintln!(
            "CPU/GPU 3D [{name}] adapter={} alive={} visible={} cpu_mean={c_mean:?} gpu_mean={g_mean:?} min_diff={} max_diff_b={} max_particle_diff={max_diff:.6}",
            gpu.caps.adapter_name, cpu_stats.alive, cpu_visible, (c_min - g_min).length(), (c_max - g_max).length(),
        );
        assert!((c_min - g_min).length() < 1e-3, "{name} min bounds diverged");
        assert!((c_max - g_max).length() < 1e-3, "{name} max bounds diverged");
        assert!((c_mean - g_mean).length() < 1e-3, "{name} mean diverged");
        assert!(max_diff < 1e-3, "{name} max particle diff {max_diff}");
    }
}

#[test]
fn gpu_frustum_cull_rejects_behind_camera_and_reports_indicative_10k_50k_timing() {
    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else { return };
    if ParticleGpuSupport::probe(&gpu, &Default::default()).fallback.is_some() { return; }

    let camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 1.5, 0.1, 50.0);
    let view_proj = camera.proj * camera.view;
    let gpu_view = camera_to_gpu_view_3d(camera.view, view_proj).unwrap();

    let config = ParticleSystem3D {
        seed: 7, shape: ParticleShape3D::Box { half_extents: [0.5; 3] },
        start_speed: [1.0, 3.0], gravity: [0.0, -9.8, 0.0], lifetime: [5.0; 2],
        rate_per_second: 0.0, max_particles: 4096, ..Default::default()
    };
    let mut session = ParticleGpu3DSession::new(Arc::clone(&gpu), 1, ParticleGpuOptions::default());
    let params = ParticleGpu3DParams::from_config(&config);
    let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let behind = session.allocate(&mut enc, 256, &params.as_gpu_config()).unwrap();
    session.encode_step(&mut enc, DT, ParticleGpu3DBudget::default(), &[ParticleGpu3DStep {
        emitter: behind, world_transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 20.0)).to_cols_array_2d(),
        request_count: 256, request_base_ordinal: 0, cpu_demand_before: 0,
    }]).unwrap();
    session.encode_instances(&mut enc, gpu_view, &[ParticleGpu3DRender {
        emitter: behind, world_transform: Mat4::from_translation(Vec3::new(0.0, 0.0, 20.0)).to_cols_array_2d(),
        material: ParticleGpu3DMaterial::default(),
    }]).unwrap();
    gpu.queue.submit([enc.finish()]);
    let snap = session.read_stats_exact().unwrap();
    assert_eq!((snap.emitters[0].1.alive, snap.emitters[0].1.quads), (256, 0));

    // Indicative CPU vs GPU step timings (no strict threshold assertion).
    for count in [10_000u32, 50_000u32] {
        let mut perf_session = ParticleGpu3DSession::new(Arc::clone(&gpu), 2, ParticleGpuOptions::default());
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let slot = perf_session.allocate(&mut enc, count, &params.as_gpu_config()).unwrap();
        perf_session.encode_step(&mut enc, DT, ParticleGpu3DBudget::default(), &[ParticleGpu3DStep {
            emitter: slot, world_transform: Mat4::IDENTITY.to_cols_array_2d(),
            request_count: count, request_base_ordinal: 0, cpu_demand_before: 0,
        }]).unwrap();
        let sub = gpu.queue.submit([enc.finish()]);
        let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(sub), timeout: None });
        let gpu_start = Instant::now();
        for _ in 0..10 {
            let mut step_enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            perf_session.encode_step(&mut step_enc, DT, ParticleGpu3DBudget::default(), &[ParticleGpu3DStep {
                emitter: slot, world_transform: Mat4::IDENTITY.to_cols_array_2d(),
                request_count: 0, request_base_ordinal: u64::from(count), cpu_demand_before: 0,
            }]).unwrap();
            let s = gpu.queue.submit([step_enc.finish()]);
            let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(s), timeout: None });
        }
        let gpu_ms = gpu_start.elapsed().as_secs_f64() * 1000.0 / 10.0;

        // CPU ParticleSimulation3D caps a single emitter at 4096 and a session at 16384.
        let emitters = count.div_ceil(4096).min(4);
        let per_emitter = (count / emitters).min(4096);
        let cpu_cfg = ParticleSystem3D { max_particles: per_emitter, bursts: vec![ParticleBurst { time_seconds: 0.0, count: per_emitter }], ..config.clone() };
        let mut cpu_sim = ParticleSimulation3D::new(DT).unwrap();
        cpu_sim.sync_inputs((0..emitters).map(|i| EmitterInput3D {
            key: u64::from(i) + 1, hierarchy_order: i, hierarchy_active: true, config: &cpu_cfg, world_transform: Mat4::IDENTITY,
        }));
        cpu_sim.step();
        let cpu_alive: usize = cpu_sim.emitters().map(|e| e.stats.alive).sum();
        let cpu_start = Instant::now();
        for _ in 0..10 { cpu_sim.step(); }
        let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1000.0 / 10.0;
        eprintln!("INDICATIVE 3D particles count={count} gpu_step_wait_ms={gpu_ms:.3} cpu_alive={cpu_alive} cpu_step_ms={cpu_ms:.3} adapter={}", gpu.caps.adapter_name);
    }
}
