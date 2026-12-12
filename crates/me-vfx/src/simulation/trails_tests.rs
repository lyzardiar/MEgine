use super::*;
use crate::{ParticleBurst, ParticleCollision2D, ParticleColorKey, ParticleSimulationSpace, ParticleSubEmitterSlot2D,
    ParticleSubEmitterTarget2D, ParticleSubEmitters2D, ParticleTrails2D, SerializedParticleSystem2D};
use me_ecs::{LocalTransform, World};
use me_physics::{Collider2D, ColliderShape2D, ParticleQuerySnapshot2D};

const DT: f64 = 1.0 / 60.0;

fn burst(step: u32, count: u32) -> ParticleBurst { ParticleBurst { time_seconds: f64::from(step - 1) * DT, count } }

fn author() -> ParticleSystem2D {
    ParticleSystem2D { seed: ParticleSeed::Fixed(7), looping: false, duration: 16.0 * DT, rate_per_second: 0.0, bursts: vec![burst(1, 1)],
        direction_degrees: [0.0; 2], start_speed: [60.0; 2], lifetime: [8.0 * DT; 2],
        trails: Some(ParticleTrails2D { max_points_per_particle: 3, min_vertex_distance: 0.0, width: 0.5, ..Default::default() }), ..Default::default() }
}

fn input(key: u64, hierarchy_order: u32, config: &ParticleSystem2D) -> EmitterInput2D<'_> {
    EmitterInput2D { key, hierarchy_order, hierarchy_active: true, config, world_transform: Mat4::IDENTITY }
}

fn simulation(config: &ParticleSystem2D) -> ParticleSimulation2D {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.sync_inputs([input(1, 0, config)]);
    sim
}

fn histories(sim: &ParticleSimulation2D, key: u64) -> Vec<(u64, Vec<ParticleTrailPoint2D>)> {
    sim.trails(key).into_iter().flat_map(|emitter| {
        emitter.particles().map(|trail| (trail.ordinal, trail.points.collect())).collect::<Vec<_>>()
    }).collect()
}

fn line(sim: &ParticleSimulation2D, key: u64, ordinal: u64, expected: &[(u64, f32)]) {
    let histories = histories(sim, key);
    assert_eq!(histories.len(), 1);
    let (actual_ordinal, points) = &histories[0];
    assert_eq!((*actual_ordinal, points.len()), (ordinal, expected.len()));
    for (point, &(step, x)) in points.iter().zip(expected) {
        assert_eq!(point.completed_step, step);
        near(point.center.x, x);
    }
}

fn near(actual: f32, expected: f32) { assert!((actual - expected).abs() <= 1e-4, "{actual} vs {expected}"); }

fn counts(sim: &ParticleSimulation2D, points: usize, dropped: u64) {
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D { has_enabled_emitters: true, retained_points: points, points_dropped_budget: dropped });
}

#[test]
fn pt2_01_trajectory_birth_step_roll_and_current_color_without_quad() {
    let mut config = author();
    config.start_size = [0.0; 2];
    config.start_color = [0.5, 1.0, 0.5, 0.5];
    config.color_gradient = vec![ParticleColorKey { t: 0.0, value: [0.0, 1.0, 1.0, 1.0] }, ParticleColorKey { t: 1.0, value: [1.0, 1.0, 0.0, 0.5] }];
    let mut sim = simulation(&config);
    counts(&sim, 0, 0);
    assert!(histories(&sim, 1).is_empty());
    for expected in [&[(1, 0.0)][..], &[(1, 0.0), (2, 1.0)], &[(1, 0.0), (2, 1.0), (3, 2.0)], &[(2, 1.0), (3, 2.0), (4, 3.0)]] {
        sim.step();
        line(&sim, 1, 0, expected);
        assert!(sim.quads(1).is_empty());
    }
    let emitter = sim.trails(1).unwrap();
    assert_eq!(emitter.particles().next().unwrap().color, [0.1875, 1.0, 0.3125, 0.40625]);
    for _ in 5..=9 { sim.step(); }
    assert!(histories(&sim, 1).is_empty());
    counts(&sim, 0, 0);
}

#[test]
fn pt2_01_random_speed_and_legacy_particle_stream_are_unchanged() {
    let config = ParticleSystem2D { start_speed: [30.0, 90.0], ..author() };
    let legacy = ParticleSystem2D { trails: None, ..config.clone() };
    let mut sampled = simulation(&config);
    let mut legacy = simulation(&legacy);
    sampled.capture_step_births(true);
    legacy.capture_step_births(true);
    let expected = [0.0, 1.1130261, 2.2260522, 3.3390782];
    for frame in 0..=9 {
        assert_eq!(sampled.quads(1), legacy.quads(1));
        assert_eq!(sampled.motion_samples(1), legacy.motion_samples(1));
        assert_eq!(sampled.step_births(), legacy.step_births());
        assert_eq!(sampled.stats(1), legacy.stats(1));
        assert_eq!(legacy.trail_stats(), ParticleTrailStats2D::default());
        assert!(legacy.trails(1).is_none());
        if (1..=4).contains(&frame) { near(sampled.quads(1)[0].center.x, expected[frame - 1]); }
        if frame == 4 { line(&sampled, 1, 0, &[(2, expected[1]), (3, expected[2]), (4, expected[3])]); }
        if frame < 9 { sampled.step(); legacy.step(); }
    }
}

#[test]
fn pt2_02_stationary_threshold_equality_and_current_local_plane() {
    let stationary = ParticleSystem2D { start_speed: [0.0; 2], ..author() };
    let mut sim = simulation(&stationary);
    for _ in 1..=8 {
        sim.step();
        line(&sim, 1, 0, &[(1, 0.0)]);
    }
    let mut threshold = author();
    threshold.trails.as_mut().unwrap().min_vertex_distance = 2.0;
    let mut sim = simulation(&threshold);
    for expected in [&[(1, 0.0)][..], &[(1, 0.0)], &[(1, 0.0), (3, 2.0)], &[(1, 0.0), (3, 2.0)]] {
        sim.step();
        line(&sim, 1, 0, expected);
    }
    for space in [ParticleSimulationSpace::Local, ParticleSimulationSpace::World] {
        let config = ParticleSystem2D { simulation_space: space, ..author() };
        let mut sim = simulation(&config);
        sim.step();
        sim.step();
        let world_transform = Mat4::from_translation(Vec3::new(3.0, 0.0, 4.0)) * Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0));
        sim.sync_inputs([EmitterInput2D { world_transform, ..input(1, 0, &config) }]);
        counts(&sim, 2, 0);
        sim.step();
        line(&sim, 1, 0, &[(1, 0.0), (2, 1.0), (3, 2.0)]);
        let view = sim.trails(1).unwrap();
        let expected = if space == ParticleSimulationSpace::Local { world_transform } else { Mat4::IDENTITY };
        assert_eq!((view.simulation_space, view.simulation_to_world), (space, expected));
        let last = view.particles().next().unwrap().points.last().unwrap();
        assert_eq!(view.simulation_to_world.transform_point3(last.center), sim.quads(1)[0].center);
        assert_eq!(view.simulation_to_world.transform_vector3(Vec3::Y), expected.transform_vector3(Vec3::Y));
    }
}

#[test]
fn pt2_03_death_freeze_loop_replacement_and_collision_use_final_survivors() {
    for (mode, life, count) in [(ParticleRingBuffer2D::Disabled, 2, 1), (ParticleRingBuffer2D::PauseUntilReplaced, 8, 1),
        (ParticleRingBuffer2D::PauseUntilReplaced, 8, 2)] {
        let config = ParticleSystem2D { ring_buffer: mode, lifetime: [life as f64 * DT; 2], max_particles: 1,
            simulation_space: ParticleSimulationSpace::World, bursts: vec![burst(1, 1), burst(3, count)], ..author() };
        let mut sim = simulation(&config);
        sim.step();
        sim.step();
        line(&sim, 1, 0, &[(1, 0.0), (2, 1.0)]);
        sim.sync_inputs([EmitterInput2D { world_transform: Mat4::from_translation(Vec3::X * 8.0), ..input(1, 0, &config) }]);
        sim.step();
        line(&sim, 1, u64::from(count), &[(3, 8.0)]);
        sim.step();
        line(&sim, 1, u64::from(count), &[(3, 8.0), (4, 9.0)]);
    }

    let config = ParticleSystem2D { ring_buffer: ParticleRingBuffer2D::PauseUntilReplaced, lifetime: [2.0 * DT; 2], ..author() };
    let mut sim = simulation(&config);
    for _ in 1..=5 { sim.step(); }
    line(&sim, 1, 0, &[(1, 0.0), (2, 1.0)]);
    let config = ParticleSystem2D { ring_buffer: ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 }, ..config };
    let mut sim = simulation(&config);
    for _ in 1..=4 { sim.step(); }
    line(&sim, 1, 0, &[(2, 1.0), (3, 2.0), (4, 3.0)]);

    let mut world = World::new();
    world.spawn((LocalTransform::from_translation(Vec3::new(1.625, 0.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.125, 2.0] }, ..Default::default() }));
    let query = ParticleQuerySnapshot2D::capture(&mut world);
    let config = ParticleSystem2D { max_particles: 1, simulation_space: ParticleSimulationSpace::World, bursts: vec![burst(1, 1), burst(3, 1)],
        collision: ParticleCollision2D { enabled: true, radius_scale: 0.0, lifetime_loss: 1.0, ..Default::default() }, ..author() };
    let mut sim = simulation(&config);
    sim.step_with_collision(&query);
    sim.step_with_collision(&query);
    line(&sim, 1, 0, &[(1, 0.0), (2, 1.0)]);
    sim.sync_inputs([EmitterInput2D { world_transform: Mat4::from_translation(Vec3::X * 8.0), ..input(1, 0, &config) }]);
    sim.step_with_collision(&query);
    let collision = sim.stats(1).unwrap().collision;
    assert_eq!(collision.killed_collision, 1);
    near(collision.last_hit.unwrap().hit_point[0], 1.5);
    line(&sim, 1, 1, &[(3, 8.0)]);
}

#[test]
fn pt2_03_sub_emitter_and_explicit_births_wait_for_final_ordinal() {
    let target = ParticleSystem2D { trigger_only: true, max_particles: 1, ring_buffer: ParticleRingBuffer2D::PauseUntilReplaced, ..author() };
    let source = ParticleSystem2D { lifetime: [DT; 2], sub_emitters: ParticleSubEmitters2D { on_lifetime_end: Some(ParticleSubEmitterSlot2D {
        target: ParticleSubEmitterTarget2D::Entity(42), count: 2 }), ..Default::default() }, ..author() };
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.set_max_trail_points_per_session(1);
    sim.sync_inputs_with_record_ids([input(1, 1, &source), input(2, 0, &target)], [(42, 2)]);
    sim.step();
    line(&sim, 1, 0, &[(1, 0.0)]);
    sim.step();
    assert!(histories(&sim, 1).is_empty());
    line(&sim, 2, 1, &[(2, 0.0)]);
    counts(&sim, 1, 0);

    let config = ParticleSystem2D { trigger_only: false, ..target };
    let mut sim = simulation(&config);
    sim.step();
    assert_eq!(sim.queue_emit(1, 2), ParticleEmitResult2D::Queued);
    sim.step();
    line(&sim, 1, 2, &[(2, 0.0)]);
    counts(&sim, 1, 0);
}

#[test]
fn pt2_04_shared_budget_reuses_freed_points_and_ignores_draw_sort() {
    for sort_mode in [ParticleSortMode::OldestFirst, ParticleSortMode::YoungestFirst] {
        let mut a = ParticleSystem2D { sort_mode, lifetime: [3.0 * DT; 2], ..author() };
        a.trails.as_mut().unwrap().max_points_per_particle = 2;
        let b = ParticleSystem2D { order_in_layer: -1, lifetime: [8.0 * DT; 2], ..a.clone() };
        let mut sim = ParticleSimulation2D::new(DT).unwrap();
        sim.set_max_trail_points_per_session(3);
        sim.sync_inputs([EmitterInput2D { world_transform: Mat4::from_translation(Vec3::Y * 2.0), ..input(1, 1, &b) }, input(9, 0, &a)]);
        sim.step();
        counts(&sim, 2, 0);
        sim.step();
        counts(&sim, 3, 1);
        line(&sim, 9, 0, &[(1, 0.0), (2, 1.0)]);
        sim.step();
        counts(&sim, 3, 2);
        line(&sim, 9, 0, &[(2, 1.0), (3, 2.0)]);
        line(&sim, 1, 0, &[(1, 0.0)]);
        sim.step();
        counts(&sim, 2, 2);
        assert!(histories(&sim, 9).is_empty());
        line(&sim, 1, 0, &[(1, 0.0), (4, 3.0)]);
    }

    let a = ParticleSystem2D { lifetime: [2.0 * DT; 2], ..author() };
    let b = author();
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.set_max_trail_points_per_session(1);
    sim.sync_inputs([input(1, 0, &a), input(2, 1, &b)]);
    sim.step();
    counts(&sim, 1, 1);
    sim.step();
    counts(&sim, 1, 3);
    sim.step();
    counts(&sim, 1, 3);
    line(&sim, 2, 0, &[(3, 2.0)]);

    let order = ParticleSystem2D { sort_mode: ParticleSortMode::YoungestFirst, bursts: vec![burst(1, 2)], ..author() };
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.set_max_trail_points_per_session(1);
    sim.sync_inputs([input(1, 0, &order)]);
    sim.step();
    line(&sim, 1, 0, &[(1, 0.0)]);
    counts(&sim, 1, 1);
    assert_eq!(sim.quads(1).iter().map(|quad| quad.ordinal).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn pt2_04_production_budget_accepts_last_slot_and_rolls_at_capacity() {
    assert_eq!(MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D, 65_536);
    let mut config = ParticleSystem2D { duration: 70.0 * DT, lifetime: [70.0 * DT; 2], max_particles: 1025,
        bursts: vec![burst(1, 1024), burst(64, 1)], ..author() };
    config.trails.as_mut().unwrap().max_points_per_particle = 64;
    let mut sim = simulation(&config);
    for _ in 1..=63 { sim.step(); }
    counts(&sim, 64_512, 0);
    sim.step();
    counts(&sim, 65_536, 1);
    let view = sim.trails(1).unwrap();
    let last = view.particles().last().unwrap();
    assert_eq!((last.ordinal, last.points.len()), (1023, 64));
    sim.step();
    counts(&sim, 65_536, 2);
    let view = sim.trails(1).unwrap();
    let first = view.particles().next().unwrap();
    assert_eq!(first.points.clone().next().unwrap().completed_step, 2);
    assert_eq!(first.points.last().unwrap().completed_step, 65);
}

#[test]
fn pt2_05_read_only_pause_restart_replay_and_prewarm_match_fixed_steps() {
    let config = author();
    let mut sim = simulation(&config);
    for _ in 1..=3 { sim.step(); }
    let paused = histories(&sim, 1);
    let stats = sim.trail_stats();
    let generation = sim.trails(1).unwrap().session_generation;
    for _ in 0..3 {
        assert_eq!(histories(&sim, 1), paused);
        assert_eq!(sim.trail_stats(), stats);
        assert_eq!(sim.frame(1), Some(3));
    }
    sim.step();
    line(&sim, 1, 0, &[(2, 1.0), (3, 2.0), (4, 3.0)]);
    assert!(sim.restart(1));
    assert_ne!(sim.trails(1).unwrap().session_generation, generation);
    assert_eq!((sim.frame(1), sim.actual_seed(1)), (Some(0), Some(7)));
    counts(&sim, 0, 0);
    for _ in 1..=3 { sim.step(); }
    assert_eq!(histories(&sim, 1), paused);
    let mut replay = simulation(&config);
    for _ in 1..=3 { replay.step(); }
    assert_eq!(histories(&replay, 1), paused);

    let warm = ParticleSystem2D { duration: 3.0 * DT, looping: true, prewarm: true, ..config };
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.set_max_trail_points_per_session(3);
    sim.sync_inputs([input(8, 1, &warm), input(9, 0, &warm)]);
    assert_eq!(sim.frame(9), Some(0));
    assert_eq!(sim.emitter(9).unwrap().prewarm_steps, 3);
    assert_eq!(histories(&sim, 9), paused);
    assert!(histories(&sim, 8).is_empty());
    counts(&sim, 3, 3);
    assert!(sim.stop(9));
    counts(&sim, 0, 3);
    assert!(sim.restart(8));
    assert_eq!(histories(&sim, 8), paused);
    counts(&sim, 3, 3);
    sim.clear();
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D::default());
}

#[test]
fn pt2_06_author_round_trip_and_first_error_are_stable() {
    let omitted: ParticleSystem2D = ron::from_str("()").unwrap();
    let explicit: ParticleSystem2D = ron::from_str("(trails:None)").unwrap();
    assert_eq!(omitted, explicit);
    assert_eq!(omitted.trails, None);
    assert!(!ron::to_string(&omitted).unwrap().contains("trails"));
    let mut config: SerializedParticleSystem2D = ron::from_str("(trails:Some(()))").unwrap();
    let defaults = config.trails.as_ref().unwrap();
    assert_eq!((defaults.max_points_per_particle, defaults.min_vertex_distance, defaults.width), (16, 0.05, 0.1));
    assert_eq!((defaults.color_gradient[0].value, defaults.color_gradient[1].value), ([1.0, 1.0, 1.0, 0.0], [1.0; 4]));
    let trails = config.trails.as_mut().unwrap();
    trails.max_points_per_particle = 64;
    trails.min_vertex_distance = 1024.0;
    trails.width = 0.0;
    assert_eq!(config.validate(), Ok(()));
    assert_eq!(ron::from_str::<ParticleSystem2D>(&ron::to_string(&config).unwrap()).unwrap(), config);
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&config).unwrap();
    assert_eq!(rkyv::from_bytes::<SerializedParticleSystem2D, rkyv::rancor::Error>(&bytes).unwrap(), config);
    config.duration = 0.0;
    let trails = config.trails.as_mut().unwrap();
    trails.max_points_per_particle = 65;
    trails.min_vertex_distance = f32::NAN;
    trails.width = f32::INFINITY;
    trails.color_gradient[1].t = 0.0;
    assert_eq!(config.validate().unwrap_err().field, "duration");
    config.duration = 1.0;
    assert_eq!(config.validate().unwrap_err().field, "trails.max_points_per_particle");
    config.trails.as_mut().unwrap().max_points_per_particle = 2;
    assert_eq!(config.validate().unwrap_err().field, "trails.min_vertex_distance");
    config.trails.as_mut().unwrap().min_vertex_distance = 0.0;
    assert_eq!(config.validate().unwrap_err().field, "trails.width");
    config.trails.as_mut().unwrap().width = 64.0;
    assert_eq!(config.validate().unwrap_err().field, "trails.color_gradient[1].t");
    let trails = config.trails.as_mut().unwrap();
    trails.color_gradient[1].t = 1.0;
    trails.color_gradient[1].value[2] = 1.1;
    assert_eq!(config.validate().unwrap_err().field, "trails.color_gradient[1].value[2]");
    let key = config.trails.as_ref().unwrap().color_gradient[0];
    config.trails.as_mut().unwrap().color_gradient.resize(33, key);
    assert_eq!(config.validate().unwrap_err().field, "trails.color_gradient");
    let sim = simulation(&config);
    assert!(matches!(sim.emitter(1).unwrap().diagnostic, Some(ParticleDiagnostic2D::InvalidParameters(error)) if error.field == "trails.color_gradient"));
    assert_eq!(sim.emitter(1).unwrap().config, &config);
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D::default());
}

#[test]
fn pt2_06_disable_clear_and_invalid_transform_release_history_at_boundary() {
    let mut enabled = author();
    enabled.trails.as_mut().unwrap().width = 0.0;
    let disabled = ParticleSystem2D { trails: None, ..enabled.clone() };
    let mut sim = simulation(&enabled);
    sim.step();
    sim.step();
    counts(&sim, 2, 0);
    sim.sync_inputs([input(1, 0, &disabled)]);
    assert!(sim.trails(1).is_none());
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D::default());
    sim.step();
    assert_eq!(sim.quads(1).len(), 1);
    sim.sync_inputs([input(1, 0, &enabled)]);
    sim.step();
    line(&sim, 1, 0, &[(1, 0.0)]);
    assert!(sim.clear_emitter(1));
    counts(&sim, 0, 0);
    assert_eq!(sim.queue_emit(1, 1), ParticleEmitResult2D::Queued);
    sim.step();
    line(&sim, 1, 1, &[(2, 0.0)]);
    sim.sync_inputs([EmitterInput2D { world_transform: Mat4::ZERO, ..input(1, 0, &enabled) }]);
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D::default());
    assert!(sim.trails(1).is_none());
    sim.sync_inputs([input(1, 0, &enabled)]);
    sim.step();
    sim.detach_emitter(1);
    assert_eq!(sim.trail_stats(), ParticleTrailStats2D::default());
    assert!(sim.trails(1).is_none());
}
