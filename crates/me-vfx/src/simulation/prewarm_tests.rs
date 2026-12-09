use super::*;

const DT: f64 = 0.125;

fn config() -> ParticleSystem2D {
    ParticleSystem2D { prewarm: true, duration: 0.5, lifetime: [0.375; 2], rate_per_second: 6.0,
        bursts: vec![burst(0.0, 2), burst(0.25, 1)], max_particles: 32, seed: ParticleSeed::Fixed(7), ..point() }
}

fn ages(sim: &ParticleSimulation2D, key: u64) -> Vec<(u64, u64)> {
    let mut ages: Vec<_> = sim.motion_samples(key).into_iter().map(|p| {
        assert_eq!(p.life_ticks, 3);
        (p.ordinal, p.age_ticks)
    }).collect();
    ages.sort_unstable();
    ages
}

#[test]
fn prewarm_first_frames_and_restart() {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.sync_inputs([input(1, 0, &config())]);
    let f0 = [(2, 2), (3, 1), (4, 1), (5, 0)];
    let f1 = [(3, 2), (4, 2), (5, 1), (6, 0), (7, 0)];
    let f2 = [(5, 2), (6, 1), (7, 1), (8, 0)];
    for (frame, expected, total, expired) in [(0, f0.as_slice(), 6, 2), (1, f1.as_slice(), 8, 3), (2, f2.as_slice(), 9, 5)] {
        let e = sim.emitter(1).unwrap();
        assert_eq!((e.frame, e.prewarm_steps, e.actual_seed), (frame, 4, Some(7)));
        assert_eq!((e.stats.requested, e.stats.spawned, e.stats.expired, e.stats.dropped_capacity), (total, total, expired, 0));
        assert_eq!(ages(&sim, 1), expected);
        assert_eq!(sim.quads(1).len(), expected.len());
        if frame == 1 {
            let (generation, stats) = (e.session_generation, e.stats);
            assert!(!sim.play(1) && !sim.play(1));
            for _ in 0..2 {
                let snapshot = sim.emitter(1).unwrap();
                assert_eq!((snapshot.frame, snapshot.session_generation, snapshot.actual_seed), (1, generation, Some(7)));
                assert_eq!(snapshot.stats, stats);
                assert_eq!(ages(&sim, 1), f1);
                assert_eq!(sim.quads(1).len(), f1.len());
            }
        }
        if frame < 2 { sim.step(); }
    }
    let generation = sim.emitter(1).unwrap().session_generation;
    assert!(sim.restart(1));
    assert_ne!(sim.emitter(1).unwrap().session_generation, generation);
    assert_eq!(sim.frame(1), Some(0));
    assert_eq!(ages(&sim, 1), f0);
    sim.step();
    assert_eq!(ages(&sim, 1), f1);
    assert!(sim.stop(1));
    sim.step();
    assert!(ages(&sim, 1).is_empty());
    assert!(sim.play(1));
    assert_eq!(ages(&sim, 1), f0);
}

#[test]
fn prewarm_explicit_play_and_manual_emit_are_distinct() {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    let mut cfg = config();
    cfg.play_on_awake = false;
    sim.sync_inputs([input(1, 0, &cfg)]);
    assert_eq!(sim.actual_seed(1), None);
    sim.queue_emit(1, 1);
    sim.step();
    assert_eq!(ages(&sim, 1), [(0, 0)]);
    assert_eq!(sim.emitter(1).unwrap().prewarm_steps, 0);
    assert!(sim.play(1));
    assert_eq!(ages(&sim, 1), [(2, 2), (3, 1), (4, 1), (5, 0)]);
    assert!(sim.stop(1));
    cfg.looping = false;
    sim.sync_inputs([input(1, 0, &cfg)]);
    assert!(sim.play(1));
    assert!(cfg.prewarm);
    assert!(ages(&sim, 1).is_empty());
    assert_eq!(sim.emitter(1).unwrap().prewarm_steps, 0);
    sim.step();
    assert_eq!(ages(&sim, 1), [(0, 0), (1, 0)]);
}

#[test]
fn prewarm_clips_and_preserves_phase_and_capacity() {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    let clipped = ParticleSystem2D { duration: 75.125, rate_per_second: 8.0, bursts: vec![burst(75.0, 2)], ..config() };
    sim.sync_inputs([input(1, 0, &clipped)]);
    assert_eq!(sim.emitter(1).unwrap().prewarm_clipped_from, Some(601));
    assert_eq!(sim.emitter(1).unwrap().prewarm_steps, 600);
    assert_eq!(ages(&sim, 1), [(597, 2), (598, 1), (599, 0)]);
    sim.step();
    assert_eq!(ages(&sim, 1), [(598, 2), (599, 1), (600, 0), (601, 0), (602, 0)]);
    let limit = ParticleSystem2D { duration: 75.0, bursts: Vec::new(), ..clipped };
    sim.sync_inputs([input(1, 0, &limit)]);
    assert_eq!(sim.emitter(1).unwrap().prewarm_clipped_from, None);
    let phase = ParticleSystem2D { duration: 0.3125, bursts: Vec::new(), ..config() };
    sim.sync_inputs([input(1, 0, &phase)]);
    assert_eq!(ages(&sim, 1), [(0, 1), (1, 0)]);
    sim.step();
    assert_eq!(ages(&sim, 1), [(0, 2), (1, 1), (2, 0)]);

    sim.clear();
    sim.set_max_particles_per_session(2);
    let cfg = ParticleSystem2D { play_on_awake: false, ..config() };
    let neighbor = ParticleSystem2D { lifetime: [0.375; 2], ..point() };
    sim.sync_inputs([input(2, 1, &cfg), input(1, 0, &neighbor)]);
    sim.step();
    assert!(sim.play(2));
    assert_eq!(sim.frame(1), Some(1));
    assert_eq!(ages(&sim, 1), [(0, 0)]);
    assert_eq!(ages(&sim, 2), [(5, 0)]);
    let stats = sim.stats(2).unwrap();
    assert_eq!((stats.requested, stats.spawned, stats.expired, stats.dropped_capacity), (6, 2, 1, 4));
}

#[test]
fn prewarm_reuses_random_seed_until_stopped() {
    let mut seeds = [7, 8].into_iter();
    let mut sim = ParticleSimulation2D::with_seed_source(DT, move || seeds.next().unwrap()).unwrap();
    let cfg = ParticleSystem2D { seed: ParticleSeed::RandomOnPlay, shape: crate::ParticleShape::Box { half_extents: [1.0; 2] }, ..config() };
    sim.sync_inputs([input(1, 0, &cfg)]);
    let first = sim.motion_samples(1);
    let expected = [(0.40488815, -0.34613359), (-0.33123064, -0.07434964), (0.82330370, -0.56204236), (-0.52756357, 0.49498999)];
    for (p, (x, y)) in first.iter().zip(expected) {
        assert!((p.center.x - x).abs() <= 1e-6 && (p.center.y - y).abs() <= 1e-6);
    }
    assert!(!sim.play(1));
    for _ in 0..2 {
        assert!(sim.restart(1));
        assert_eq!(sim.actual_seed(1), Some(7));
        assert_eq!(sim.motion_samples(1), first);
    }
    assert!(sim.stop(1) && sim.play(1));
    assert_eq!(sim.actual_seed(1), Some(8));
}


#[test]
fn prewarm_lifetime_events_begin_at_f1() {
    use crate::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D, ParticleSubEmitters2D};
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    let parent = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D {
        on_lifetime_end: Some(ParticleSubEmitterSlot2D::new(ParticleSubEmitterTarget2D::Entity(22))), ..Default::default()
    }, ..config() };
    let child = ParticleSystem2D { trigger_only: true, ..config() };
    sim.sync_inputs_with_record_ids([input(1, 0, &parent), input(2, 1, &child)], [(11, 1), (22, 2)]);
    assert_eq!(sim.emitter(2).unwrap().prewarm_steps, 0);
    assert!(ages(&sim, 2).is_empty());
    sim.step();
    assert_eq!(ages(&sim, 2), [(0, 0)]);
}

#[test]
fn prewarm_collision_queries_begin_at_f1() {
    use crate::ParticleCollision2D;
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, WorldTransform};
    use me_physics::{Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsWorld2D, sync_bodies_and_colliders_2d};

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    app.world.spawn((LocalTransform::from_translation(Vec3::new(0.25, 0.0, 0.0)), WorldTransform::IDENTITY,
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.125, 2.0] }, ..Default::default() }));
    app.tick_edit_only();
    sync_bodies_and_colliders_2d(&mut app.world);
    let cfg = ParticleSystem2D { simulation_space: ParticleSimulationSpace::World, direction_degrees: [0.0; 2], start_speed: [1.0; 2],
        collision: ParticleCollision2D { enabled: true, radius_scale: 0.0, ..Default::default() }, ..config() };
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.sync_inputs([input(1, 0, &cfg)]);
    assert_eq!(sim.step_collision_queries_used(), 0);
    assert_eq!(sim.stats(1).unwrap().collision.step_queries_used, 0);
    assert_eq!(ages(&sim, 1), [(2, 2), (3, 1), (4, 1), (5, 0)]);
    sim.step_with_collision(app.world.resource::<PhysicsWorld2D>());
    assert!(sim.stats(1).unwrap().collision.step_queries_used > 0);
}
