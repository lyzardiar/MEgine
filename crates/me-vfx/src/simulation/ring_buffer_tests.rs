use super::{burst, flipbook, input};
use crate::{ParticleBirthKind2D, ParticleCollision2D, ParticleEmitResult2D, ParticleFlipbookMode2D, ParticleRingBuffer2D,
    ParticleSeed, ParticleShape, ParticleSimulation2D, ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D, ParticleSubEmitterTrigger2D,
    ParticleSubEmitters2D, ParticleSystem2D};
use me_base::Vec3;
use me_ecs::{LocalTransform, World};
use me_physics::{Collider2D, ColliderShape2D, ParticleQuerySnapshot2D};

const DT: f64 = 0.125;
const KEY: u64 = 1;
const LOOP: ParticleRingBuffer2D = ParticleRingBuffer2D::LoopUntilReplaced { start: 0.25, end: 0.75 };
const PAUSE: ParticleRingBuffer2D = ParticleRingBuffer2D::PauseUntilReplaced;
const REQUESTS: [u32; 7] = [1, 1, 1, 0, 0, 1, 3];

type Sample = (u64, u64);
type Summary = (u64, u64, u64, u64, u64, u64, usize);

fn config(ring_buffer: ParticleRingBuffer2D) -> ParticleSystem2D {
    ParticleSystem2D { ring_buffer, max_particles: 2, rate_per_second: 0.0, lifetime: [0.5; 2], seed: ParticleSeed::Fixed(7),
        start_size: [1.0; 2], start_speed: [0.0; 2], direction_degrees: [0.0; 2], ..Default::default() }
}

fn traced(config: &ParticleSystem2D) -> ParticleSimulation2D {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.capture_ring_buffer_trace(true);
    sim.sync_inputs([input(KEY, 0, config)]);
    sim
}

fn queue(sim: &mut ParticleSimulation2D, key: u64, count: u32) {
    assert_eq!(sim.queue_emit(key, count), ParticleEmitResult2D::Queued);
}

fn generation(sim: &ParticleSimulation2D) -> Option<u64> { sim.emitter(KEY).unwrap().session_generation }

fn summary(sim: &ParticleSimulation2D, key: u64) -> Summary {
    let s = sim.stats(key).unwrap();
    (s.requested, s.spawned, s.dropped_capacity, s.expired, s.replaced, s.evicted_resize, s.alive)
}

fn snapshot(sim: &ParticleSimulation2D, key: u64, expected: &[Sample], life: u64, visible: bool) {
    let trace = sim.ring_buffer_trace(key).unwrap();
    let actual: Vec<_> = trace.particles.iter().map(|p| (p.ordinal, p.age, p.life, p.frozen, p.visible)).collect();
    let expected_samples: Vec<_> = expected.iter().map(|&(id, age)| (id, age, life, age == life, visible)).collect();
    assert_eq!(actual, expected_samples, "key {key} F{}", trace.frame);
    let actual_quads: Vec<_> = sim.quads(key).iter().map(|q| q.ordinal).collect();
    let expected_quads: Vec<_> = expected.iter().filter(|_| visible).map(|&(id, _)| id).collect();
    assert_eq!(actual_quads, expected_quads, "key {key} F{}", trace.frame);
    assert!(!trace.truncated);
}

const DISABLED_TIMELINE: [&[Sample]; 7] = [&[(0, 0)], &[(0, 1), (1, 0)], &[(0, 2), (1, 1)], &[(0, 3), (1, 2)], &[(1, 3)], &[(3, 0)], &[(3, 1), (4, 0)]];
const PAUSE_TIMELINE: [&[Sample]; 7] = [&[(0, 0)], &[(0, 1), (1, 0)], &[(1, 1), (2, 0)], &[(1, 2), (2, 1)], &[(1, 3), (2, 2)], &[(2, 3), (3, 0)], &[(5, 0), (6, 0)]];
const LOOP_TIMELINE: [&[Sample]; 7] = [&[(0, 0)], &[(0, 1), (1, 0)], &[(1, 1), (2, 0)], &[(1, 2), (2, 1)], &[(1, 1), (2, 2)], &[(2, 1), (3, 0)], &[(5, 0), (6, 0)]];

#[test]
fn prb_01_to_03_fixed_steps_and_random_ordinal_witness() {
    let cases = [
        (ParticleRingBuffer2D::Disabled, DISABLED_TIMELINE, (7, 4, 3, 2, 0, 0, 2)),
        (PAUSE, PAUSE_TIMELINE, (7, 7, 0, 0, 5, 0, 2)),
        (LOOP, LOOP_TIMELINE, (7, 7, 0, 0, 5, 0, 2)),
    ];
    let box_witness = [(3048551, 3526138), (14145704, 6226909), (11785056, 5485029), (5610044, 7764918),
        (15294980, 3673855), (3963084, 12540885), (8757622, 1327236)];
    for (mode, samples, totals) in cases {
        for shape in [ParticleShape::Point, ParticleShape::Box { half_extents: [1.0; 2] }] {
            let mut sim = traced(&ParticleSystem2D { shape, ..config(mode) });
            assert!(sim.quads(KEY).is_empty());
            for (i, (count, expected)) in REQUESTS.into_iter().zip(samples).enumerate() {
                if count != 0 { queue(&mut sim, KEY, count); }
                sim.step();
                snapshot(&sim, KEY, expected, 4, true);
                let trace = sim.ring_buffer_trace(KEY).unwrap();
                assert_eq!((trace.frame, trace.seed), (i as u64 + 1, 7));
                let (births, replacements): (&[u64], &[(u64, u64)]) = match (mode, i + 1) {
                    (_, 1) => (&[0], &[]),
                    (_, 2) => (&[1], &[]),
                    (ParticleRingBuffer2D::Disabled, 6) => (&[3], &[]),
                    (ParticleRingBuffer2D::Disabled, 7) => (&[4], &[]),
                    (ParticleRingBuffer2D::Disabled, _) => (&[], &[]),
                    (_, 3) => (&[2], &[(0, 2)]),
                    (_, 6) => (&[3], &[(1, 3)]),
                    (_, 7) => (&[4, 5, 6], &[(2, 4), (3, 5), (4, 6)]),
                    _ => (&[], &[]),
                };
                assert_eq!(trace.births.iter().map(|birth| birth.ordinal).collect::<Vec<_>>(), births);
                assert!(trace.births.iter().all(|birth| birth.kind == ParticleBirthKind2D::Explicit));
                assert_eq!(trace.replacements, replacements);
                assert!(trace.evictions.is_empty());
                if matches!(shape, ParticleShape::Box { .. }) {
                    for quad in sim.quads(KEY) {
                        let (qx, qy) = box_witness[quad.ordinal as usize];
                        let position = Vec3::new(2.0 * qx as f32 / 16777216.0 - 1.0, 2.0 * qy as f32 / 16777216.0 - 1.0, 0.0);
                        assert!(quad.center.abs_diff_eq(position, 1e-6), "F{} ID {}", trace.frame, quad.ordinal);
                    }
                }
            }
            assert_eq!(summary(&sim, KEY), totals);
        }
    }

    let mut sim = traced(&config(LOOP));
    for count in [1, 1, 1, 0, 1] {
        if count != 0 { queue(&mut sim, KEY, count); }
        sim.step();
    }
    snapshot(&sim, KEY, &[(2, 2), (3, 0)], 4, true);
    assert_eq!(sim.ring_buffer_trace(KEY).unwrap().replacements, [(1, 3)]);
}

#[test]
fn prb_04_freeze_keeps_occupancy_and_last_frame_while_loop_keeps_integrating() {
    for mode in [PAUSE, LOOP] {
        for flipbook_mode in [ParticleFlipbookMode2D::OverLifetime { cycles: 1 }, ParticleFlipbookMode2D::FixedFps { fps: 8.0 }] {
            for hide_at_end in [false, true] {
                let mut author = ParticleSystem2D { max_particles: 1, start_speed: [8.0; 2], flipbook: flipbook(flipbook_mode), ..config(mode) };
                if hide_at_end { author.color_gradient[1].value[3] = 0.0; }
                let mut sim = traced(&author);
                queue(&mut sim, KEY, 1);
                let (ages, centers) = if mode == PAUSE { ([0, 1, 2, 3, 4, 4], [0, 1, 2, 3, 3, 3]) }
                    else { ([0, 1, 2, 1, 2, 1], [0, 1, 2, 3, 4, 5]) };
                for (age, x) in ages.into_iter().zip(centers) {
                    sim.step();
                    let visible = !hide_at_end || age < 4;
                    snapshot(&sim, KEY, &[(0, age)], 4, visible);
                    assert_eq!(sim.stats(KEY).unwrap().alive, 1);
                    assert!((sim.motion_samples(KEY)[0].center.x - x as f32).abs() < 1e-6);
                    if visible { assert_eq!(sim.quads(KEY)[0].frame_index, Some(age.min(3) as u8)); }
                }
                queue(&mut sim, KEY, 1);
                sim.step();
                snapshot(&sim, KEY, &[(1, 0)], 4, true);
                assert_eq!(sim.ring_buffer_trace(KEY).unwrap().replacements, [(0, 1)]);
                assert_eq!(summary(&sim, KEY), (2, 2, 0, 0, 1, 0, 1));
            }
        }
    }
}

#[test]
fn prb_05_resize_keeps_order_queue_seed_and_generation_until_rebuild() {
    let mut author = ParticleSystem2D { max_particles: 3, ..config(PAUSE) };
    let mut sim = traced(&author);
    queue(&mut sim, KEY, 3);
    sim.step();
    snapshot(&sim, KEY, &[(0, 0), (1, 0), (2, 0)], 4, true);
    let current = generation(&sim).unwrap();

    queue(&mut sim, KEY, 1);
    author.max_particles = 1;
    sim.sync_inputs([input(KEY, 0, &author)]);
    assert_eq!(sim.quads(KEY).len(), 3, "resize applies on the fixed boundary");
    sim.step();
    snapshot(&sim, KEY, &[(3, 0)], 4, true);
    let trace = sim.ring_buffer_trace(KEY).unwrap();
    assert_eq!(trace.evictions, [0, 1]);
    assert_eq!(trace.replacements, [(2, 3)]);

    author.max_particles = 3;
    sim.sync_inputs([input(KEY, 0, &author)]);
    queue(&mut sim, KEY, 2);
    sim.step();
    snapshot(&sim, KEY, &[(3, 1), (4, 0), (5, 0)], 4, true);
    assert_eq!(summary(&sim, KEY), (6, 6, 0, 0, 1, 2, 3));
    assert_eq!((sim.frame(KEY), sim.actual_seed(KEY), generation(&sim)), (Some(3), Some(7), Some(current)));

    author.max_particles = 2;
    author.ring_buffer = LOOP;
    sim.sync_inputs([input(KEY, 0, &author)]);
    sim.step();
    snapshot(&sim, KEY, &[], 4, true);
    assert_ne!(generation(&sim), Some(current));
    queue(&mut sim, KEY, 1);
    sim.step();
    snapshot(&sim, KEY, &[(0, 0)], 4, true);
}

#[test]
fn prb_06_local_replacement_at_global_limit_never_evicts_other_emitter() {
    let mut a = ParticleSystem2D { max_particles: 1, ..config(PAUSE) };
    let b = config(PAUSE);
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.capture_ring_buffer_trace(true);
    sim.set_max_particles_per_session(2);
    sim.sync_inputs([input(2, 1, &b), input(KEY, 0, &a)]);
    queue(&mut sim, KEY, 1);
    queue(&mut sim, 2, 1);
    sim.step();
    snapshot(&sim, KEY, &[(0, 0)], 4, true);
    snapshot(&sim, 2, &[(0, 0)], 4, true);

    queue(&mut sim, 2, 1);
    queue(&mut sim, KEY, 1);
    sim.step();
    snapshot(&sim, KEY, &[(1, 0)], 4, true);
    snapshot(&sim, 2, &[(0, 1)], 4, true);
    assert_eq!(sim.ring_buffer_trace(KEY).unwrap().replacements, [(0, 1)]);
    assert_eq!(summary(&sim, 2), (2, 1, 1, 0, 0, 0, 1));

    a.max_particles = 2;
    sim.sync_inputs([input(KEY, 0, &a), input(2, 1, &b)]);
    queue(&mut sim, KEY, 1);
    sim.step();
    snapshot(&sim, KEY, &[(1, 1)], 4, true);
    snapshot(&sim, 2, &[(0, 2)], 4, true);
    assert_eq!(summary(&sim, KEY), (3, 2, 1, 0, 1, 0, 1));
}

#[test]
fn prb_07_clear_stop_restart_and_new_play_bind_requests_to_the_right_session() {
    for (seed, after_stop, next_play) in [(ParticleSeed::Fixed(7), 7, 7), (ParticleSeed::RandomOnPlay, 8, 9)] {
        let mut seeds = [7, 8, 9].into_iter();
        let mut sim = ParticleSimulation2D::with_seed_source(DT, move || seeds.next().unwrap()).unwrap();
        sim.capture_ring_buffer_trace(true);
        let author = ParticleSystem2D { seed, max_particles: 1, looping: false, bursts: vec![burst(0.0, 1)], ..config(PAUSE) };
        sim.sync_inputs([input(KEY, 0, &author)]);
        sim.step();
        snapshot(&sim, KEY, &[(0, 0)], 4, true);
        assert_eq!(sim.actual_seed(KEY), Some(7));
        let original = generation(&sim).unwrap();

        queue(&mut sim, KEY, 1);
        assert!(sim.clear_emitter(KEY));
        assert!(sim.quads(KEY).is_empty());
        snapshot(&sim, KEY, &[], 4, true);
        assert_eq!(summary(&sim, KEY), (1, 1, 0, 0, 0, 0, 0));
        assert_eq!((sim.frame(KEY), sim.actual_seed(KEY), generation(&sim)), (Some(1), Some(7), Some(original)));
        queue(&mut sim, KEY, 1);
        sim.step();
        snapshot(&sim, KEY, &[(1, 0)], 4, true);
        assert_eq!(summary(&sim, KEY), (2, 2, 0, 0, 0, 0, 1));

        queue(&mut sim, KEY, 1);
        assert!(sim.stop(KEY));
        assert!(sim.quads(KEY).is_empty());
        assert_eq!(summary(&sim, KEY), (0, 0, 0, 0, 0, 0, 0));
        sim.step();
        assert!(sim.quads(KEY).is_empty());
        assert_eq!(generation(&sim), None);

        queue(&mut sim, KEY, 1);
        sim.step();
        snapshot(&sim, KEY, &[(0, 0)], 4, true);
        assert_eq!(sim.actual_seed(KEY), Some(after_stop));
        let manual = generation(&sim).unwrap();
        assert_ne!(manual, original);
        assert_eq!(sim.ring_buffer_trace(KEY).unwrap().births[0].kind, ParticleBirthKind2D::Explicit);

        queue(&mut sim, KEY, 1);
        assert!(sim.restart(KEY));
        assert!(sim.quads(KEY).is_empty());
        sim.step();
        snapshot(&sim, KEY, &[(0, 0)], 4, true);
        assert_eq!((sim.frame(KEY), sim.actual_seed(KEY)), (Some(1), Some(after_stop)));
        assert_ne!(generation(&sim), Some(manual));
        assert_eq!(sim.ring_buffer_trace(KEY).unwrap().births[0].kind, ParticleBirthKind2D::Burst);
        assert_eq!(summary(&sim, KEY), (1, 1, 0, 0, 0, 0, 1));

        sim.clear();
        assert!(sim.emitter(KEY).is_none());
        sim.sync_inputs([input(KEY, 0, &author)]);
        sim.step();
        assert_eq!(sim.actual_seed(KEY), Some(next_play));
        assert_eq!(sim.quads(KEY)[0].ordinal, 0);
    }
}

#[test]
fn prb_08_zero_step_cannot_consume_requests_and_birth_kinds_follow_fixed_priority() {
    use ParticleBirthKind2D::{Burst, Explicit, Rate};
    use crate::{ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d};
    use me_app::{App, Stage, Time};
    use me_ecs::WorldTransform;
    let author = ParticleSystem2D { duration: DT, looping: false, rate_per_second: 8.0, max_particles: 1, bursts: vec![burst(0.0, 1)],
        ..config(ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 }) };
    let mut app = App::new();
    app.world.resource_mut::<Time>().fixed_dt = DT as f32;
    app.add_systems(Stage::FixedUpdate, particle_fixed_update_2d);
    let key = app.world.spawn((author, WorldTransform::IDENTITY)).id().to_bits();
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    {
        let mut runtime = app.world.resource_mut::<ParticleRuntime2D>();
        let sim = runtime.simulation_mut();
        sim.capture_ring_buffer_trace(true);
        queue(sim, key, 1);
    }
    app.tick((DT / 2.0) as f32);
    let sim = app.world.resource::<ParticleRuntime2D>().simulation();
    assert!(sim.quads(key).is_empty());
    assert_eq!(sim.frame(key), Some(0));
    assert_eq!(summary(sim, key), (0, 0, 0, 0, 0, 0, 0));

    app.tick((DT / 2.0) as f32);
    let sim = app.world.resource::<ParticleRuntime2D>().simulation();
    snapshot(sim, key, &[(2, 0)], 4, true);
    let trace = sim.ring_buffer_trace(key).unwrap();
    assert_eq!(trace.births.iter().map(|b| (b.ordinal, b.kind)).collect::<Vec<_>>(), [(0, Burst), (1, Rate), (2, Explicit)]);
    assert_eq!(trace.replacements, [(0, 1), (1, 2)]);
    for age in [1, 2, 3, 0] {
        app.tick_fixed_once();
        let sim = app.world.resource::<ParticleRuntime2D>().simulation();
        snapshot(sim, key, &[(2, age)], 4, true);
        assert!(sim.ring_buffer_trace(key).unwrap().births.is_empty());
    }
    assert_eq!(summary(app.world.resource::<ParticleRuntime2D>().simulation(), key), (3, 3, 0, 0, 2, 0, 1));
}

#[test]
fn prb_10_short_loop_suppresses_lifetime_event_but_forced_collision_frees_slot() {
    let target_key = 2;
    let slot = Some(ParticleSubEmitterSlot2D::new(ParticleSubEmitterTarget2D::Entity(target_key)));
    let target = ParticleSystem2D { trigger_only: true, ..config(PAUSE) };
    let mut source = ParticleSystem2D { lifetime: [DT; 2], max_particles: 1, sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot, ..Default::default() },
        ..config(ParticleRingBuffer2D::LoopUntilReplaced { start: 0.2, end: 0.3 }) };
    let mut sim = traced(&source);
    sim.capture_sub_emitter_trace(true);
    sim.sync_inputs_with_record_ids([input(KEY, 0, &source), input(target_key, 1, &target)], [(KEY, KEY), (target_key, target_key)]);
    for (index, ordinal) in [0, 0, 0, 1].into_iter().enumerate() {
        if index == 0 || index == 3 { queue(&mut sim, KEY, 1); }
        sim.step();
        snapshot(&sim, KEY, &[(ordinal, 0)], 1, true);
        assert!(sim.sub_emitter_requests().is_empty());
    }
    assert_eq!(sim.ring_buffer_trace(KEY).unwrap().replacements, [(0, 1)]);
    assert_eq!(summary(&sim, KEY), (2, 2, 0, 0, 1, 0, 1));

    sim.clear();
    source.start_speed = [8.0; 2];
    source.collision = ParticleCollision2D { enabled: true, lifetime_loss: 1.0, radius_scale: 0.0, ..Default::default() };
    source.sub_emitters.on_collision = slot;
    let mut world = World::new();
    world.spawn((LocalTransform::from_translation(Vec3::new(0.5, 0.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.125, 6.0] }, ..Default::default() }));
    let query = ParticleQuerySnapshot2D::capture(&mut world);
    sim.sync_inputs_with_record_ids([input(KEY, 0, &source), input(target_key, 1, &target)], [(KEY, KEY), (target_key, target_key)]);
    for ordinal in 0..=1 {
        queue(&mut sim, KEY, 1);
        sim.step_with_collision(&query);
        snapshot(&sim, KEY, &[(ordinal, 0)], 1, true);
    }
    assert_eq!(summary(&sim, KEY), (2, 2, 0, 1, 0, 0, 1));
    assert_eq!(sim.stats(KEY).unwrap().collision.step_killed_collision, 1);
    assert_eq!(sim.sub_emitter_requests().len(), 1);
    assert_eq!(sim.sub_emitter_requests()[0].trigger, ParticleSubEmitterTrigger2D::Collision);
    assert_eq!(sim.sub_emitter_births()[0].parent_ordinal, 0);
}
