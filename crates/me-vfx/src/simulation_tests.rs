use super::*;
use crate::{ParticleSimulationSpace, sampling::sample_birth};
use crate::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D};
use crate::ParticleBurst;
use crate::sampling::sample_unit;

#[path = "simulation/ring_buffer_tests.rs"]
mod ring_buffer;

#[path = "simulation/prewarm_tests.rs"]
mod prewarm;

const STEP: f64 = 1.0 / 60.0;

fn burst(time_seconds: f64, count: u32) -> ParticleBurst { ParticleBurst { time_seconds, count } }

fn input(key: u64, hierarchy_order: u32, config: &ParticleSystem2D) -> EmitterInput2D<'_> {
    EmitterInput2D { key, hierarchy_order, hierarchy_active: true, config, world_transform: Mat4::IDENTITY }
}

fn point() -> ParticleSystem2D {
    ParticleSystem2D { rate_per_second: 0.0, bursts: vec![burst(0.0, 1)], start_speed: [0.0; 2], start_size: [1.0; 2], ..Default::default() }
}

fn near(a: f32, b: f32) { assert!((a - b).abs() <= 1e-4, "{a} != {b}"); }

#[cfg(feature = "physics-2d")]
#[test]
fn noise_fixed_steps_preserve_legacy_and_reflect_the_perturbed_velocity() {
    use crate::{ParticleCollision2D, ParticleNoise2D};
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, WorldTransform};
    use me_physics::{Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsWorld2D, sync_bodies_and_colliders_2d};
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    let wall = app.world.spawn((LocalTransform::from_translation(Vec3::new(0.25, 0.0, 0.0)), WorldTransform::IDENTITY,
        Collider2D { shape:ColliderShape2D::Cuboid { half_extents:[0.125,2.0] }, ..Default::default() })).id();
    app.tick_edit_only();
    sync_bodies_and_colliders_2d(&mut app.world);
    let legacy = ParticleSystem2D { duration:1.0, looping:false, acceleration:[0.0,-8.0], direction_degrees:[0.0;2],
        start_speed:[1.0;2], seed:ParticleSeed::Fixed(1), ..point() };
    let disabled = ParticleSystem2D { noise:ParticleNoise2D { strength:16.0, seed:3, ..Default::default() }, ..legacy.clone() };
    let zero = ParticleSystem2D { noise:ParticleNoise2D { enabled:true, strength:0.0, seed:3, ..Default::default() }, ..legacy.clone() };
    let noise = ParticleNoise2D { enabled:true, strength:16.0, seed:3, ..Default::default() };
    let bounce = ParticleSystem2D { noise, seed:ParticleSeed::Fixed(1), simulation_space:ParticleSimulationSpace::World,
        collision:ParticleCollision2D { enabled:true, radius_scale:0.0, restitution:1.0, ..Default::default() }, ..point() };
    let mut sim = ParticleSimulation2D::new(0.125).unwrap();
    sim.capture_collision_trace(true);
    sim.sync_inputs([input(1,0,&legacy),input(2,1,&disabled),input(3,2,&zero),input(4,3,&bounce)]);
    for step in 1..=9 {
        sim.step_with_collision(app.world.resource::<PhysicsWorld2D>());
        assert_eq!(sim.motion_samples(1), sim.motion_samples(2));
        assert_eq!(sim.motion_samples(1), sim.motion_samples(3));
        assert_eq!(sim.quads(1), sim.quads(2));
        assert_eq!(sim.quads(1), sim.quads(3));
        let stats = sim.stats(4).unwrap().collision;
        if step == 2 {
            let hit = stats.last_hit.unwrap();
            assert_eq!((stats.step_queries_used, stats.step_collided_hits, hit.hit_entity), (2, 1, wall));
            assert_eq!(hit.hit_normal, [-1.0, 0.0]);
            near(hit.hit_point[0], 0.125);
            near(hit.hit_point[1], 0.099557);
            let p = sim.motion_samples(4)[0];
            near(p.center.x, 0.020305);
            near(p.center.y, 0.182862);
            near(p.velocity.x, -1.836763);
            near(p.velocity.y, 1.462894);
        }
        if step == 3 {
            assert_eq!((stats.step_queries_used, stats.step_collided_hits), (1, 0));
            let p = sim.motion_samples(4)[0];
            near(p.center.x, 0.008073);
            near(p.center.y, 0.546777);
        }
    }
    assert!(sim.motion_samples(4).is_empty());
    assert_eq!(sim.actual_seed(4), Some(1));
}

fn flipbook(mode: ParticleFlipbookMode2D) -> ParticleFlipbook2D {
    let frames = (1..=4).map(|sprite_slice_id| ParticleFlipbookFrame2D {
        sprite_path: "assets/FlipbookStrip.png".into(), sprite_slice_id, ..Default::default()
    }).collect();
    ParticleFlipbook2D { enabled: true, frames, mode, ..Default::default() }
}

#[test]
fn flipbook_fixture_a_matches_every_frame_and_exact_fps_boundary() {
    use ParticleFlipbookMode2D::*;

    let cases = [
        (OverLifetime { cycles: 1 }, FlipbookWrap2D::Clamp, 4, [None, Some(0), Some(1), Some(2), Some(3), None, None, None, None, None, None, None]),
        (OverLifetime { cycles: 2 }, FlipbookWrap2D::Loop, 8, [None, Some(0), Some(1), Some(2), Some(3), Some(0), Some(1), Some(2), Some(3), None, None, None]),
        (FixedFps { fps: 30.0 }, FlipbookWrap2D::Clamp, 10, [None, Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(3), Some(3), Some(3), Some(3), None]),
    ];
    for (mode, wrap, life, frames) in cases {
        let config = ParticleSystem2D { lifetime: [life as f64 * STEP; 2], flipbook: ParticleFlipbook2D { wrap, ..flipbook(mode) }, ..point() };
        let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
        simulation.sync_inputs([input(1, 0, &config)]);
        for (frame, expected) in frames.into_iter().enumerate() {
            let actual: Vec<_> = simulation.quads(1).iter().map(|quad| quad.frame_index.unwrap()).collect();
            assert_eq!(actual.as_slice(), expected.as_slice(), "{mode:?} F{frame}");
            simulation.step();
        }
    }
    let mode = FixedFps { fps: 60.0 };
    assert_eq!(crate::eval_flipbook_raw_step(mode, 31, 60, STEP, 4), 31);
    assert_eq!(crate::eval_flipbook_raw_step(mode, 31, 60, 0.025, 4), 46);
}

#[test]
fn flipbook_fixture_b_consumes_dropped_ordinals_and_keeps_painter_order() {
    use ParticleFlipbookMode2D::*;

    let mut config = ParticleSystem2D {
        duration: 5.0 * STEP, looping: false, rate_per_second: 60.0, max_particles: 2,
        start_speed: [60.0; 2], direction_degrees: [0.0; 2], lifetime: [4.0 * STEP; 2], seed: ParticleSeed::Fixed(7),
        flipbook: ParticleFlipbook2D { start_phase: FlipbookStartPhase2D::RandomFrame, ..flipbook(Static) },
        ..Default::default()
    };
    for (ordinal, (unit, offset)) in [(0.0709806681, 0), (0.2557885051, 1), (0.9400996566, 3), (0.2336251736, 0), (0.5917392969, 2)].into_iter().enumerate() {
        assert!((sample_unit(7, ordinal as u64, 6) - unit).abs() < 1e-9);
        assert_eq!(config.flipbook.sample_start_offset(7, ordinal as u64), offset);
    }
    let unlimited = ParticleSystem2D { max_particles: 5, ..config.clone() };
    let mut reference = ParticleSimulation2D::new(STEP).unwrap();
    reference.sync_inputs([input(1, 0, &unlimited)]);
    for _ in 0..5 { reference.step(); }
    let reference_birth = reference.quads(1).into_iter().find(|quad| quad.ordinal == 4).unwrap();
    assert_eq!(reference_birth.frame_index, Some(2));

    let stats = [(1, 1, 0, 0, 1), (2, 2, 0, 0, 2), (3, 2, 0, 1, 2), (4, 2, 0, 2, 2), (5, 3, 1, 2, 2), (5, 3, 2, 2, 1)];
    let static_frames = [&[(0, 0)][..], &[(0, 0), (1, 1)], &[(0, 0), (1, 1)], &[(0, 0), (1, 1)], &[(1, 1), (4, 2)], &[(4, 2)]];
    let lifetime_frames = [&[(0, 0)][..], &[(0, 1), (1, 1)], &[(0, 2), (1, 2)], &[(0, 3), (1, 3)], &[(1, 0), (4, 2)], &[(4, 3)]];
    for (mode, expected) in [(Static, static_frames), (OverLifetime { cycles: 1 }, lifetime_frames)] {
        config.flipbook.mode = mode;
        let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
        simulation.sync_inputs([input(1, 0, &config)]);
        for (index, ((requested, spawned, expired, dropped_capacity, alive), frames)) in stats.into_iter().zip(expected).enumerate() {
            simulation.step();
            assert_eq!(simulation.stats(1), Some(ParticleStats2D { requested, spawned, expired, dropped_capacity, alive, ..Default::default() }));
            let quads = simulation.quads(1);
            let actual: Vec<_> = quads.iter().map(|quad| (quad.ordinal, quad.frame_index.unwrap())).collect();
            assert_eq!(actual.as_slice(), frames, "{mode:?} F{}", index + 1);
            if index == 4 { assert_eq!(quads.last(), Some(&reference_birth)); }
        }
        for _ in 6..9 { simulation.step(); }
        assert!(simulation.quads(1).is_empty());
    }

    let oldest = ParticleSystem2D {
        lifetime: [4.0 * STEP; 2], bursts: vec![burst(0.0, 1), burst(STEP, 1)],
        start_color: [1.0, 1.0, 1.0, 0.5], flipbook: flipbook(OverLifetime { cycles: 1 }), ..point()
    };
    let youngest = ParticleSystem2D { sort_mode: ParticleSortMode::YoungestFirst, ..oldest.clone() };
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([input(1, 0, &oldest), input(2, 1, &youngest)]);
    simulation.step();
    for (older, younger) in [(1, 0), (2, 1), (3, 2)] {
        simulation.step();
        let frames = |key| simulation.quads(key).iter().map(|quad| quad.frame_index.unwrap()).collect::<Vec<_>>();
        assert_eq!(frames(1), [older, younger]);
        assert_eq!(frames(2), [younger, older]);
    }
}

#[test]
fn flipbook_fixed_and_random_phases_preserve_birth_attribute_bits() {
    let mut config = ParticleSystem2D {
        shape: crate::ParticleShape::Disk { inner_radius: 2.0, radius: 5.0 },
        direction_degrees: [20.0, 200.0], start_speed: [1.0, 4.0], lifetime: [1.0, 4.0], start_size: [2.0, 6.0], ..point()
    };
    let plane = Plane2D::from_matrix(Mat4::IDENTITY).unwrap();
    let attributes = |particle: &Particle| (particle.position.to_array().map(f32::to_bits), particle.velocity.to_array().map(f32::to_bits), particle.life, particle.size.to_bits());
    let reference = Particle::new(&config, plane, 7, 4, STEP);
    let lifetime_bits = sample_birth(&config, 7, 4).lifetime.to_bits();
    config.flipbook = flipbook(ParticleFlipbookMode2D::OverLifetime { cycles: 1 });
    for (phase, offset) in [(FlipbookStartPhase2D::FixedFrame(3), 3), (FlipbookStartPhase2D::RandomFrame, 2)] {
        config.flipbook.start_phase = phase;
        let particle = Particle::new(&config, plane, 7, 4, STEP);
        assert_eq!(attributes(&particle), attributes(&reference));
        assert_eq!(sample_birth(&config, 7, 4).lifetime.to_bits(), lifetime_bits);
        assert_eq!(particle.start_offset, offset);
    }
    config.flipbook.start_phase = FlipbookStartPhase2D::FixedFrame(3);
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    config.lifetime = [4.0 * STEP; 2];
    simulation.sync_inputs([input(1, 0, &config)]);
    simulation.step();
    assert_eq!(simulation.quads(1)[0].frame_index, Some(3));
    simulation.step();
    assert_eq!(simulation.quads(1)[0].frame_index, Some(0));
}

#[test]
fn flipbook_inactive_and_empty_tables_fall_back_and_invalid_emitter_is_isolated() {
    let single = ParticleSystem2D { sprite_path: "assets/Single.png".into(), ..point() };
    let empty_table = ParticleSystem2D { flipbook: ParticleFlipbook2D { enabled: true, ..Default::default() }, ..single.clone() };
    let disabled = ParticleSystem2D { flipbook: ParticleFlipbook2D { enabled: false, ..flipbook(ParticleFlipbookMode2D::Static) }, ..single.clone() };
    let empty_slot = ParticleSystem2D {
        flipbook: ParticleFlipbook2D { frames: vec![ParticleFlipbookFrame2D::default()], ..empty_table.flipbook.clone() }, ..single.clone()
    };
    let mut invalid = disabled.clone();
    invalid.flipbook.mode = ParticleFlipbookMode2D::OverLifetime { cycles: 0 };
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([input(1, 0, &single), input(2, 1, &empty_table), input(3, 2, &disabled), input(4, 3, &empty_slot), input(5, 4, &invalid)]);
    simulation.step();
    let original = simulation.quads(1);
    assert_eq!(original[0].frame_index, None);
    assert_eq!(simulation.quads(2), original);
    assert_eq!(simulation.quads(3), original);
    assert_eq!(simulation.quads(4), [ParticleQuad2D { frame_index: Some(0), ..original[0] }]);
    assert_eq!(simulation.stats(5), Some(ParticleStats2D::default()));
    assert!(simulation.quads(5).is_empty());
    assert!(matches!(simulation.emitter(5).unwrap().diagnostic, Some(ParticleDiagnostic2D::InvalidParameters(error)) if error.field == "flipbook.mode.cycles"));
}

#[test]
fn flipbook_paused_extraction_and_f4_f1_f4_replay_reuse_actual_seed() {
    let config = ParticleSystem2D {
        seed: ParticleSeed::RandomOnPlay, lifetime: [8.0 * STEP; 2], bursts: vec![burst(0.0, 1), burst(STEP, 1)],
        flipbook: ParticleFlipbook2D { start_phase: FlipbookStartPhase2D::RandomFrame, ..flipbook(ParticleFlipbookMode2D::OverLifetime { cycles: 2 }) },
        ..point()
    };
    let mut next_seed = 7;
    let mut simulation = ParticleSimulation2D::with_seed_source(STEP, move || { let seed = next_seed; next_seed += 1; seed }).unwrap();
    simulation.sync_inputs([input(1, 0, &config)]);
    let snapshot = |simulation: &ParticleSimulation2D| {
        let particles = &simulation.emitters[&1].session.as_ref().unwrap().particles;
        let phases: Vec<_> = particles.iter().map(|particle| (particle.ordinal, particle.age, particle.start_offset)).collect();
        (simulation.frame(1), simulation.actual_seed(1), phases, simulation.quads(1))
    };
    assert_eq!(snapshot(&simulation), (Some(0), Some(7), vec![], vec![]));
    simulation.step();
    let f1 = snapshot(&simulation);
    assert_eq!(f1.2, [(0, 0, 0)]);
    assert_eq!(f1.3[0].frame_index, Some(0));
    for _ in 1..4 { simulation.step(); }
    let f4 = snapshot(&simulation);
    assert_eq!(f4.2, [(0, 3, 0), (1, 2, 1)]);
    assert_eq!(f4.3.iter().map(|quad| quad.frame_index).collect::<Vec<_>>(), [Some(3), Some(3)]);
    for _ in 0..10 { assert_eq!(snapshot(&simulation), f4); }
    assert!(simulation.restart(1));
    assert_eq!(snapshot(&simulation), (Some(0), Some(7), vec![], vec![]));
    simulation.step();
    assert_eq!(snapshot(&simulation), f1);
    for _ in 1..4 { simulation.step(); }
    assert_eq!(snapshot(&simulation), f4);
    assert!(simulation.stop(1));
    assert!(simulation.play(1));
    assert_eq!(simulation.actual_seed(1), Some(8));
}

#[test]
fn main_fixture_matches_all_fixed_frames() {
    let mut config = ParticleSystem2D {
        duration: 0.1, looping: false, rate_per_second: 30.0, bursts: vec![burst(0.0, 2), burst(0.0333333333333333, 3)], max_particles: 3,
        direction_degrees: [0.0; 2], start_speed: [60.0; 2], lifetime: [0.0666666666666667; 2], start_size: [1.0; 2], seed: ParticleSeed::Fixed(7),
        ..Default::default()
    };
    config.size_curve[1].value = 0.0;
    config.color_gradient[0].value = [1.0, 0.0, 0.0, 1.0];
    config.color_gradient[1].value = [0.0, 0.0, 1.0, 1.0];
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([input(1, 0, &config)]);
    assert_eq!(simulation.actual_seed(1), Some(7));
    let expected = [
        (0, (0, 0, 0, 0, 0)), (1, (2, 2, 0, 0, 2)), (2, (3, 3, 0, 0, 3)), (3, (6, 3, 0, 3, 3)),
        (4, (7, 3, 0, 4, 3)), (5, (7, 3, 2, 4, 1)), (6, (8, 4, 3, 4, 1)), (10, (8, 4, 4, 4, 0)),
    ];
    let mut current = 0;
    for (frame, counts) in expected {
        for _ in current..frame { simulation.step(); }
        current = frame;
        assert_eq!(simulation.frame(1), Some(frame));
        let stats = simulation.stats(1).unwrap();
        assert_eq!((stats.requested, stats.spawned, stats.expired, stats.dropped_capacity, stats.alive), counts, "F{frame}");
        let quads = simulation.quads(1);
        assert_eq!(quads.len(), stats.alive, "F{frame}");
        match frame {
            1 => assert_eq!(quads[0].color, [1.0, 0.0, 0.0, 1.0]),
            2 => {
                near(quads[0].center.x, 1.0);
                near(quads[0].edge_x.x, 0.75);
                assert_eq!(quads[0].color, [0.75, 0.0, 0.25, 1.0]);
            }
            4 => {
                near(quads[2].center.x, 2.0);
                assert_eq!(quads[2].color, [0.5, 0.0, 0.5, 1.0]);
            }
            6 => assert_eq!((quads[0].ordinal, quads[0].center, quads[0].color), (7, Vec3::ZERO, [1.0, 0.0, 0.0, 1.0])),
            _ => {}
        }
    }
    assert!(!simulation.is_playing(1));
    simulation.step();
    assert_eq!(simulation.frame(1), Some(10));
}

#[test]
fn seed_probe_uses_stable_slots_and_box_position() {
    assert!((sample_unit(7, 0, 0) - 0.1817077994).abs() < 1e-9);
    assert!((sample_unit(7, 0, 1) - 0.2101742029).abs() < 1e-9);
    assert_ne!(sample_unit(7, 1, 0), sample_unit(7, (1 << 32) | 1, 0));
    let disk = ParticleSystem2D {
        shape: crate::ParticleShape::Disk { inner_radius: 2.0, radius: 5.0 },
        direction_degrees: [20.0, 200.0], start_speed: [1.0, 4.0], lifetime: [1.0, 4.0], start_size: [2.0, 6.0], ..point()
    };
    let birth = sample_birth(&disk, 7, 0);
    near(birth.position.x, 0.6922947);
    near(birth.position.y, 2.7086144);
    near(birth.velocity.x, -2.8064275);
    near(birth.velocity.y, 0.42933625);
    assert!((birth.lifetime - 1.1746531128883362).abs() < 1e-12);
    near(birth.size, 2.1034303);
    let probe = ParticleSystem2D {
        shape: crate::ParticleShape::Box { half_extents: [1.0; 2] },
        lifetime: [4.0 * STEP; 2], seed: ParticleSeed::Fixed(7), start_size: [0.2; 2], ..point()
    };
    let probe8 = ParticleSystem2D { seed: ParticleSeed::Fixed(8), ..probe.clone() };
    let zero = ParticleSystem2D { bursts: Vec::new(), ..point() };
    let world_transform = Mat4::from_translation(Vec3::new(5.0, 2.0, 0.0));
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([EmitterInput2D { world_transform, ..input(7, 0, &probe) }, EmitterInput2D { world_transform, ..input(8, 1, &probe8) }, input(9, 2, &zero)]);
    simulation.step();
    let center = simulation.quads(7)[0].center;
    near(center.x, 4.3634156);
    near(center.y, 1.4203484);
    for (key, pixel) in [(7, [247.5, 62.5]), (8, [255.5, 37.5])] {
        let quad = simulation.quads(key)[0];
        let screen = [160.0 + 20.0 * quad.center.x, 90.0 - 20.0 * quad.center.y];
        assert!((screen[0] - pixel[0]).abs() < 2.0 && (screen[1] - pixel[1]).abs() < 2.0);
    }
    for _ in 0..4 { simulation.step(); }
    assert!(simulation.quads(7).is_empty() && simulation.quads(8).is_empty());
    assert_eq!(simulation.stats(9), Some(ParticleStats2D::default()));
}

#[test]
fn loop_boundaries_keep_rate_phase_and_burst_order() {
    let burst_loop = ParticleSystem2D { duration: 2.0 * STEP, ..point() };
    let rate_loop = ParticleSystem2D { duration: STEP, rate_per_second: 15.0, bursts: Vec::new(), ..point() };
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([input(1, 0, &burst_loop), input(2, 1, &rate_loop)]);
    for (requested_bursts, requested_rate) in [(1, 0), (1, 0), (2, 0), (2, 1)] {
        simulation.step();
        assert_eq!(simulation.stats(1).unwrap().requested, requested_bursts);
        assert_eq!(simulation.stats(2).unwrap().requested, requested_rate);
    }
    let overlap = ParticleSystem2D {
        duration: 0.26, looping: false, rate_per_second: 4.0, lifetime: [0.375; 2], max_particles: 3,
        bursts: vec![burst(0.25, 1), burst(0.0, 2)], sort_mode: ParticleSortMode::YoungestFirst, ..point()
    };
    let mut simulation = ParticleSimulation2D::new(0.25).unwrap();
    simulation.sync_inputs([input(1, 0, &overlap)]);
    simulation.step();
    let ordinals: Vec<_> = simulation.quads(1).iter().map(|quad| quad.ordinal).collect();
    assert_eq!(ordinals, [2, 1, 0]);
    assert_eq!(simulation.stats(1).unwrap().dropped_capacity, 1);
    simulation.step();
    assert_eq!(simulation.stats(1).unwrap().alive, 3);
    simulation.step();
    assert_eq!(simulation.stats(1).unwrap().expired, 3);
}

#[test]
fn hierarchy_preorder_reuses_global_capacity_after_all_expirations() {
    let first = ParticleSystem2D { bursts: vec![burst(0.0, 3), burst(STEP, 2)], ..point() };
    let second = ParticleSystem2D { bursts: vec![burst(0.0, 3)], lifetime: [STEP; 2], ..point() };
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.capacity = 4;
    simulation.sync_inputs([input(300, 20, &second), input(200, 10, &first)]);
    assert_eq!(simulation.emitters().map(|emitter| emitter.key).collect::<Vec<_>>(), [200, 300]);
    simulation.step();
    assert_eq!(simulation.stats(200), Some(ParticleStats2D { requested: 3, spawned: 3, expired: 0, dropped_capacity: 0, alive: 3, ..Default::default() }));
    assert_eq!(simulation.stats(300), Some(ParticleStats2D { requested: 3, spawned: 1, expired: 0, dropped_capacity: 2, alive: 1, ..Default::default() }));
    simulation.step();
    assert_eq!(simulation.stats(200), Some(ParticleStats2D { requested: 5, spawned: 4, expired: 0, dropped_capacity: 1, alive: 4, ..Default::default() }));
    assert_eq!(simulation.quads(200).last().unwrap().ordinal, 3);
    assert_eq!(simulation.stats(300).unwrap().expired, 1);
}

#[test]
fn manual_play_restart_rebuild_and_stop_keep_session_boundaries() {
    let mut config = ParticleSystem2D { play_on_awake: false, seed: ParticleSeed::RandomOnPlay, ..point() };
    let mut next_seed = 40;
    let mut simulation = ParticleSimulation2D::with_seed_source(STEP, move || { next_seed += 1; next_seed }).unwrap();
    simulation.sync_inputs([input(1, 0, &config)]);
    simulation.step();
    assert_eq!((simulation.frame(1), simulation.actual_seed(1)), (Some(0), None));
    assert!(simulation.play(1));
    assert!(!simulation.play(1));
    assert_eq!(simulation.actual_seed(1), Some(41));
    simulation.step();
    let first = simulation.quads(1);
    assert_eq!(first.len(), 1);
    assert!(simulation.restart(1));
    assert_eq!((simulation.frame(1), simulation.actual_seed(1)), (Some(0), Some(41)));
    simulation.step();
    assert_eq!(simulation.quads(1), first);
    config.start_size = [2.0; 2];
    simulation.sync_inputs([input(1, 0, &config)]);
    assert_eq!((simulation.frame(1), simulation.actual_seed(1)), (Some(0), Some(42)));
    simulation.step();
    near(simulation.quads(1)[0].edge_x.x, 2.0);
    assert!(simulation.stop(1));
    simulation.sync_inputs([input(1, 0, &config)]);
    simulation.step();
    assert_eq!(simulation.stats(1), Some(ParticleStats2D::default()));
    assert!(simulation.play(1));
    assert_eq!(simulation.actual_seed(1), Some(43));
}

#[test]
fn invalid_and_invisible_particles_have_distinct_state() {
    for dt in [f64::NAN, 0.0, 0.00009, 0.25001] { assert!(ParticleSimulation2D::new(dt).is_err()); }
    let no_size = ParticleSystem2D { start_size: [0.0; 2], ..point() };
    let no_alpha = ParticleSystem2D { start_color: [1.0, 1.0, 1.0, 0.0], ..point() };
    let invalid = ParticleSystem2D { duration: 0.0, ..point() };
    let config = point();
    let mut simulation = ParticleSimulation2D::new(STEP).unwrap();
    simulation.sync_inputs([
        input(1, 0, &no_size), input(2, 1, &no_alpha), input(3, 2, &invalid),
        EmitterInput2D { world_transform: Mat4::from_rotation_y(0.5), ..input(4, 3, &config) },
        EmitterInput2D { world_transform: Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0)), ..input(5, 4, &config) },
    ]);
    simulation.step();
    for key in [1, 2] {
        assert_eq!(simulation.stats(key).unwrap().alive, 1);
        assert!(simulation.quads(key).is_empty());
    }
    assert!(matches!(simulation.emitter(3).unwrap().diagnostic, Some(ParticleDiagnostic2D::InvalidParameters(error)) if error.field == "duration"));
    for key in [4, 5] {
        assert_eq!(simulation.emitter(key).unwrap().diagnostic, Some(&ParticleDiagnostic2D::InvalidTransform));
        assert_eq!(simulation.frame(key), Some(0));
    }
    simulation.sync_inputs([input(4, 0, &config)]);
    assert_eq!(simulation.actual_seed(4), Some(1));
    assert!(simulation.emitter(4).unwrap().diagnostic.is_none());
    simulation.step();
    assert_eq!(simulation.stats(4).unwrap().alive, 1);
    assert!(simulation.emitter(5).is_none());
}

#[test]
fn ecs_fixed_snapshot_applies_parent_motion_to_local_and_new_world_particles() {
    use crate::runtime::{ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d, reset_particle_simulation_2d};
    use me_app::{App, Stage};
    use me_base::Quat;
    use me_ecs::{HierarchyOrder, IntoScheduleConfigs, LocalTransform, ParentEntity, SceneActive, WorldTransform, propagate_transforms_system};
    let mut app = App::new();
    app.add_systems(Stage::FixedUpdate, (propagate_transforms_system, particle_fixed_update_2d).chain());
    let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneActive(true))).id();
    let local_config = ParticleSystem2D {
        direction_degrees: [0.0; 2], start_speed: [60.0; 2], acceleration: [60.0, 0.0],
        bursts: vec![burst(0.0, 1), burst(STEP, 1)], ..point()
    };
    let world_config = ParticleSystem2D { simulation_space: ParticleSimulationSpace::World, ..local_config.clone() };
    let spawn = |app: &mut App, config, order| {
        app.world.spawn((config, HierarchyOrder(order), LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent))).id()
    };
    let local = spawn(&mut app, local_config, 1).to_bits();
    let world = spawn(&mut app, world_config, 2).to_bits();
    fn simulation(app: &App) -> &ParticleSimulation2D { app.world.resource::<ParticleRuntime2D>().simulation() }
    app.tick_edit_only();
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    assert_eq!(simulation(&app).frame(local), Some(0));
    assert!(simulation(&app).quads(local).is_empty());
    app.tick_fixed_once();
    let moved = LocalTransform::from_trs(Vec3::new(3.0, 0.0, 2.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 1.0));
    *app.world.get_mut::<LocalTransform>(parent).unwrap() = moved;
    app.tick_edit_only();
    assert_eq!(simulation(&app).quads(local)[0].center, Vec3::ZERO);
    assert_eq!(simulation(&app).frame(world), Some(1));
    app.tick_fixed_once();
    let locals = simulation(&app).quads(local);
    let worlds = simulation(&app).quads(world);
    near(locals[0].center.x, 3.0);
    near(locals[0].center.y, -2.0 * 61.0 / 60.0);
    near(locals[0].edge_x.y, -2.0);
    near(locals[0].edge_y.x, -3.0);
    near(worlds[0].center.x, 61.0 / 60.0);
    assert_eq!((worlds[0].center.z, worlds[0].edge_x, worlds[0].edge_y), (0.0, Vec3::X, Vec3::Y));
    assert_eq!(worlds[1].center, Vec3::new(3.0, 0.0, 2.0));
    near(worlds[1].edge_x.y, -2.0);
    assert_eq!(simulation(&app).emitter(world).unwrap().world_z, 2.0);
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    app.tick_fixed_once();
    assert_eq!(simulation(&app).stats(local), Some(ParticleStats2D::default()));
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    app.tick_fixed_once();
    assert_eq!(simulation(&app).frame(local), Some(1));
    assert_eq!(simulation(&app).quads(world)[0].ordinal, 0);
    app.world.entity_mut(me_ecs::Entity::from_bits(local)).remove::<ParticleSystem2D>();
    app.tick_fixed_once();
    assert!(simulation(&app).emitter(local).is_none());
    reset_particle_simulation_2d(&mut app.world);
    app.tick_fixed_once();
    assert!(app.world.get_resource::<ParticleRuntime2D>().is_none());
}

#[test]
fn non_finite_motion_reclaims_particles_before_new_requests() {
    let config = ParticleSystem2D {
        direction_degrees: [0.0; 2], start_speed: [2.0; 2], simulation_space: ParticleSimulationSpace::World,
        max_particles: 1, bursts: vec![burst(0.0, 1), burst(0.5, 1)], ..point()
    };
    let world_transform = Mat4::from_scale_rotation_translation(
        Vec3::new(f32::MAX * 0.5, 1.0, 1.0), me_base::Quat::IDENTITY, Vec3::new(f32::MAX * 0.75, 0.0, 0.0),
    );
    let mut simulation = ParticleSimulation2D::new(0.25).unwrap();
    simulation.sync_inputs([EmitterInput2D { world_transform, ..input(1, 0, &config) }]);
    simulation.step();
    simulation.step();
    assert_eq!(simulation.quads(1)[0].ordinal, 0);
    simulation.step();
    assert_eq!(simulation.emitter(1).unwrap().diagnostic, Some(&ParticleDiagnostic2D::NonFiniteState));
    assert_eq!(simulation.stats(1), Some(ParticleStats2D { requested: 2, spawned: 2, expired: 0, dropped_capacity: 0, alive: 1, ..Default::default() }));
    assert_eq!(simulation.quads(1)[0].ordinal, 1);
}

#[test]
fn ecs_accumulated_steps_match_individual_fixed_frames() {
    use crate::runtime::{ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d};
    use me_app::{App, Stage};
    use me_ecs::WorldTransform;
    fn new_app() -> (App, u64) {
        let mut app = App::new();
        app.add_systems(Stage::FixedUpdate, particle_fixed_update_2d);
        let config = ParticleSystem2D { rate_per_second: 60.0, ..point() };
        let emitter = app.world.spawn((config, WorldTransform::IDENTITY)).id().to_bits();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        (app, emitter)
    }
    let (mut multi, key) = new_app();
    let (mut individual, other_key) = new_app();
    multi.tick(0.051);
    for _ in 0..3 { individual.tick_fixed_once(); }
    let a = multi.world.resource::<ParticleRuntime2D>().simulation();
    let b = individual.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(a.frame(key), Some(3));
    assert_eq!(a.frame(key), b.frame(other_key));
    assert_eq!(a.stats(key), b.stats(other_key));
    assert_eq!(a.quads(key), b.quads(other_key));
}
