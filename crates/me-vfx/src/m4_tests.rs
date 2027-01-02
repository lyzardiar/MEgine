//! Stream M4-3 safety, fast-path parity tests, and release microbenchmark for `me-vfx`.

use super::*;
use me_base::Mat4;

#[test]
fn gpu_journal_caps_pending_steps_and_prunes_stale_owned_keys() {
    let mut journal = ParticleGpuJournal3D::default();
    let cfg = ParticleSystem3D::default();
    journal.set_owned(1, true);
    journal.set_owned(99, true); // never present in live inputs

    let inputs = [(
        EmitterInput3D {
            key: 1,
            hierarchy_order: 0,
            hierarchy_active: true,
            config: &cfg,
            world_transform: Mat4::IDENTITY,
        },
        None,
    )];
    journal.sync(&inputs, 1.0 / 60.0);
    assert!(journal.is_owned(1));
    assert!(!journal.is_owned(99), "owned key missing from live inputs must be pruned on sync");
    assert!(journal.drain_removed().contains(&99));

    for step in 1..=100 {
        journal.record_step(step);
    }
    assert_eq!(journal.pending_step_count(), 32, "pending GPU steps must stay capped at MAX_PENDING_STEPS");
    let steps = journal.drain_steps();
    assert_eq!(steps.len(), 32);
    assert_eq!(steps.last().unwrap().fixed_step, 100);

    // Removing the emitter prunes ownership.
    journal.sync(&[], 1.0 / 60.0);
    assert!(!journal.is_owned(1));
}

#[test]
fn gpu_journal_scales_step_cap_propagates_evicted_resets_and_retains_all_removed_keys() {
    // (a) 40 GPU emitters in one tick are not starved by MAX_PENDING_STEPS.
    let mut journal = ParticleGpuJournal3D::default();
    let cfg = ParticleSystem3D::default();
    for key in 0..40u64 {
        journal.set_owned(key, true);
    }
    let inputs: Vec<_> = (0..40u64)
        .map(|key| {
            (
                EmitterInput3D {
                    key,
                    hierarchy_order: key as u32,
                    hierarchy_active: true,
                    config: &cfg,
                    world_transform: Mat4::IDENTITY,
                },
                None,
            )
        })
        .collect();
    journal.sync(&inputs, 1.0 / 60.0);
    journal.record_step(1);
    assert_eq!(journal.pending_step_count(), 40);
    let drained = journal.drain_steps();
    assert_eq!(drained.len(), 40);
    for key in 0..40u64 {
        assert!(drained.iter().any(|s| s.key == key), "missing emitter key {key}");
    }

    // (b1) Evicting a reset: true step propagates reset = true to the earliest surviving step.
    let mut reset_journal = ParticleGpuJournal3D::default();
    reset_journal.set_owned(1, true);
    let single = [(
        EmitterInput3D {
            key: 1,
            hierarchy_order: 0,
            hierarchy_active: true,
            config: &cfg,
            world_transform: Mat4::IDENTITY,
        },
        None,
    )];
    reset_journal.sync(&single, 1.0 / 60.0);
    for step in 1..=33 {
        reset_journal.record_step(step);
    }
    let steps = reset_journal.drain_steps();
    assert_eq!(steps.len(), 32);
    assert_eq!(steps[0].fixed_step, 2);
    assert!(steps[0].reset, "evicted reset must propagate to earliest surviving step");
    assert!(steps[1..].iter().all(|s| !s.reset));

    // (b2) Evicting a reset: true step with no surviving step restores pending_reset.
    let mut pending_journal = ParticleGpuJournal3D::default();
    let cfg_paused = ParticleSystem3D { play_on_awake: false, ..ParticleSystem3D::default() };
    pending_journal.set_owned(1, true);
    pending_journal.set_owned(2, true);
    let pair = [
        (
            EmitterInput3D {
                key: 1,
                hierarchy_order: 0,
                hierarchy_active: true,
                config: &cfg_paused,
                world_transform: Mat4::IDENTITY,
            },
            None,
        ),
        (
            EmitterInput3D {
                key: 2,
                hierarchy_order: 1,
                hierarchy_active: true,
                config: &cfg,
                world_transform: Mat4::IDENTITY,
            },
            None,
        ),
    ];
    pending_journal.sync(&pair, 1.0 / 60.0);
    for step in 1..=65 {
        pending_journal.record_step(step);
    }
    let steps = pending_journal.drain_steps();
    assert_eq!(steps.len(), 64);
    assert!(steps.iter().any(|s| s.key == 1 && s.reset), "evicted reset with no surviving step must restore pending_reset");

    // (c) >256 removed keys are all retained until drain_removed().
    let mut removed_journal = ParticleGpuJournal3D::default();
    for key in 0..300u64 {
        removed_journal.set_owned(key, true);
    }
    removed_journal.sync(&[], 1.0 / 60.0);
    let removed = removed_journal.drain_removed();
    assert_eq!(removed.len(), 300);
    for key in 0..300u64 {
        assert!(removed.contains(&key), "missing removed key {key}");
    }
}

#[test]
fn emission_schedule_zero_fixed_step_and_curve_edge_cases_are_safe() {
    let schedule = crate::emission::EmissionSchedule::new(1.0, &[ParticleBurst { time_seconds: 0.0, count: 5 }], 10.0, 1.0 / 60.0);
    let mut phase = 0;
    assert_eq!(schedule.request_counts(0, &mut phase, true), [0, 0]);
    assert_eq!(phase, 0);

    let two_size = [ParticleSizeKey { t: 0.0, value: 2.0 }, ParticleSizeKey { t: 1.0, value: 4.0 }];
    assert_eq!(sample_size_curve(&two_size, f32::NAN), 2.0);
    assert_eq!(sample_size_curve(&two_size, f32::NEG_INFINITY), 2.0);
    assert_eq!(sample_size_curve(&two_size, f32::INFINITY), 4.0);
    assert_eq!(sample_size_curve(&two_size, -1.0), 2.0);
    assert_eq!(sample_size_curve(&two_size, 0.5), 3.0);
    assert_eq!(sample_size_curve(&two_size, 2.0), 4.0);

    let zero_span_2 = [ParticleSizeKey { t: 0.5, value: 1.5 }, ParticleSizeKey { t: 0.5 + 1e-7, value: 9.0 }];
    assert_eq!(sample_size_curve(&zero_span_2, 0.5), 1.5);
    assert_eq!(sample_size_curve(&zero_span_2, 0.5 + 5e-8), 1.5);
    let zero_span_3 = [
        ParticleSizeKey { t: 0.0, value: 1.0 },
        ParticleSizeKey { t: 0.5, value: 3.0 },
        ParticleSizeKey { t: 0.5 + 1e-7, value: 7.0 },
    ];
    assert_eq!(sample_size_curve(&zero_span_3, f32::NAN), 1.0);
    assert_eq!(sample_size_curve(&zero_span_3, 0.5 + 5e-8), 3.0);

    let grad = [
        ParticleColorKey { t: 0.0, value: [1.0, 0.0, 0.0, 1.0] },
        ParticleColorKey { t: 1.0, value: [0.0, 1.0, 0.0, 0.5] },
    ];
    assert_eq!(sample_color_gradient(&grad, f32::NAN), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(sample_color_gradient(&grad, 0.5), [0.5, 0.5, 0.0, 0.75]);
}

#[test]
fn trail_runtime_sorted_reclaim_preserves_oldest_and_youngest_order() {
    let mut sim = ParticleSimulation2D::with_seed_source(1.0 / 60.0, || 7).unwrap();
    let cfg_old = ParticleSystem2D {
        rate_per_second: 120.0,
        lifetime: [0.1, 0.1],
        start_speed: [5.0, 5.0],
        sort_mode: ParticleSortMode::OldestFirst,
        trails: Some(ParticleTrails2D { min_vertex_distance: 0.01, max_points_per_particle: 8, ..Default::default() }),
        ..Default::default()
    };
    let cfg_young = ParticleSystem2D { sort_mode: ParticleSortMode::YoungestFirst, ..cfg_old.clone() };
    sim.sync_inputs([
        EmitterInput2D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &cfg_old, world_transform: Mat4::IDENTITY },
        EmitterInput2D { key: 2, hierarchy_order: 1, hierarchy_active: true, config: &cfg_young, world_transform: Mat4::IDENTITY },
    ]);
    for _ in 0..30 {
        sim.step();
    }
    let old_ords: Vec<_> = sim.trails(1).unwrap().particles().map(|t| t.ordinal).collect();
    let young_ords: Vec<_> = sim.trails(2).unwrap().particles().map(|t| t.ordinal).collect();
    assert!(!old_ords.is_empty());
    assert!(old_ords.windows(2).all(|w| w[0] < w[1]), "OldestFirst trails must be strictly ascending: {old_ords:?}");
    let mut reversed = young_ords.clone();
    reversed.reverse();
    assert_eq!(old_ords, reversed, "YoungestFirst trails must be exact reverse of OldestFirst");
}

#[test]
fn simulation_3d_empty_emitter_still_advances_fixed_step() {
    let mut sim = ParticleSimulation3D::new(1.0 / 60.0).unwrap();
    let cfg = ParticleSystem3D { rate_per_second: 0.0, bursts: Vec::new(), ..Default::default() };
    sim.sync_inputs([EmitterInput3D { key: 1, hierarchy_order: 0, hierarchy_active: true, config: &cfg, world_transform: Mat4::IDENTITY }]);
    for _ in 0..10 {
        sim.step();
    }
    let snap = sim.emitter(1).unwrap();
    assert_eq!(snap.fixed_step, 10);
    assert_eq!(snap.stats.alive, 0);
}

#[test]
#[ignore = "Release microbenchmark"]
fn bench_m4_vfx_2d_3d_steady_emitters() {
    let dt = 1.0 / 60.0;
    let mut sim_2d = ParticleSimulation2D::with_seed_source(dt, || 42).unwrap();
    let mut sim_3d = ParticleSimulation3D::new(dt).unwrap();

    let cfg_2d = ParticleSystem2D {
        rate_per_second: 20.0,
        lifetime: [0.5, 0.8],
        max_particles: 64,
        start_speed: [2.0, 4.0],
        trails: Some(ParticleTrails2D { max_points_per_particle: 8, min_vertex_distance: 0.05, ..Default::default() }),
        ..Default::default()
    };
    let cfg_3d = ParticleSystem3D {
        rate_per_second: 20.0,
        lifetime: [0.5, 0.8],
        max_particles: 64,
        start_speed: [2.0, 4.0],
        ..Default::default()
    };

    let inputs_2d: Vec<_> = (0..100u64)
        .map(|i| EmitterInput2D { key: i, hierarchy_order: i as u32, hierarchy_active: true, config: &cfg_2d, world_transform: Mat4::IDENTITY })
        .collect();
    let inputs_3d: Vec<_> = (0..100u64)
        .map(|i| EmitterInput3D { key: i, hierarchy_order: i as u32, hierarchy_active: true, config: &cfg_3d, world_transform: Mat4::IDENTITY })
        .collect();

    sim_2d.sync_inputs(inputs_2d.iter().copied());
    sim_3d.sync_inputs(inputs_3d.iter().copied());

    let start = std::time::Instant::now();
    for _ in 0..500 {
        sim_2d.step();
        sim_3d.step();
    }
    let elapsed = start.elapsed();
    let total_2d: usize = sim_2d.emitters().map(|e| e.stats.alive).sum();
    let total_3d: usize = sim_3d.emitters().map(|e| e.stats.alive).sum();
    assert!(total_2d > 0 && total_3d > 0);
    eprintln!("bench_m4_vfx_2d_3d_steady_emitters: 200 emitters x 500 steps (alive 2d={total_2d}, 3d={total_3d}) in {elapsed:?}");
}
