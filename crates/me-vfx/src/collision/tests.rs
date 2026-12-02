use crate::{EmitterInput2D, ParticleBurst, ParticleCollision2D, ParticleDiagnostic2D, ParticleSeed, ParticleShape, ParticleSimulation2D, ParticleSystem2D};
use me_base::{Mat4, Vec3};
use me_ecs::{LocalTransform, World};
use me_physics::{Collider2D, ColliderShape2D, ParticleQuerySnapshot2D, SceneLayer};

fn emitter(config: &ParticleSystem2D, key: u64, order: u32, y: f32) -> EmitterInput2D<'_> {
    EmitterInput2D { key, hierarchy_order: order, hierarchy_active: true, config, world_transform: Mat4::from_translation(Vec3::new(0.0, y, 0.0)) }
}

fn config(count: u32) -> ParticleSystem2D {
    ParticleSystem2D { play_on_awake: true, rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count }],
        direction_degrees: [0.0; 2], start_speed: [60.0; 2], lifetime: [4.0 / 60.0; 2], seed: ParticleSeed::Fixed(89),
        collision: ParticleCollision2D { enabled: true, collides_with: 1, radius_scale: 0.0, ..Default::default() }, ..Default::default() }
}

fn wall(world: &mut World, center: [f32; 2], half_extents: [f32; 2], layer: u8, sensor: bool) -> me_ecs::Entity {
    world.spawn((LocalTransform::from_translation(Vec3::new(center[0], center[1], 0.0)), SceneLayer(layer),
        Collider2D { shape: ColliderShape2D::Cuboid { half_extents }, is_sensor: sensor, ..Default::default() })).id()
}

fn near(actual: f32, expected: f32) { assert!((actual - expected).abs() < 1e-4, "{actual} vs {expected}"); }

#[test]
fn t5_and_t5b_emitter_and_session_budget_match_reference() {
    for (limit, session_limit) in [(4, false), (3, false), (4, true), (3, true)] {
        let mut world = World::new();
        wall(&mut world, [0.42, 1.8], [0.02, 1.8], 0, false);
        wall(&mut world, [0.5, -2.5], [0.1, 0.6], 0, false);
        let query = ParticleQuerySnapshot2D::capture(&mut world);
        let mut a = config(4);
        a.shape = ParticleShape::Box { half_extents: [0.0, 1.5] };
        let mut legacy = config(1);
        legacy.collision = Default::default();
        let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
        if session_limit { simulation.set_max_collision_queries_per_step(limit); } else { a.collision.max_queries_per_step = limit; }
        simulation.sync_inputs([emitter(&a, 10, 10, 1.8), emitter(&legacy, 5, 5, -2.5)]);
        simulation.capture_collision_trace(true);
        simulation.step_with_collision(&query);
        assert_eq!(simulation.step_collision_queries_used(), 0);
        simulation.step_with_collision(&query);
        let stats = simulation.stats(10).unwrap().collision;
        assert_eq!((stats.step_queries_used, stats.step_collided_hits, stats.step_budget_skipped_particles, stats.step_budget_clamped_substeps),
            (limit, 2, 2, u32::from(limit == 3)));
        assert_eq!(simulation.emitter(10).unwrap().diagnostic, Some(&ParticleDiagnostic2D::CollisionBudgetExhausted));
        let samples = simulation.motion_samples(10);
        near(samples[0].center.x, 0.0999);
        near(samples[1].center.x, if limit == 3 { 0.3999 } else { 0.0999 });
        near(samples[1].center.y, 0.7259);
        near(samples[1].velocity.x, -30.0);
        near(samples[2].center.x, 1.0);
        near(samples[3].center.x, 1.0);
        near(simulation.motion_samples(5)[0].center.x, 1.0);
        assert_eq!(simulation.stats(5).unwrap().collision.queries_used, 0);
        if limit == 4 {
            simulation.step_with_collision(&query);
            let stats = simulation.stats(10).unwrap().collision;
            assert_eq!((stats.step_queries_used, stats.queries_used, stats.step_budget_skipped_particles, stats.step_budget_clamped_substeps), (4, 8, 0, 0));
            assert_eq!(simulation.emitter(10).unwrap().diagnostic, None);
        }
        println!("{} limit {limit}: F2 queries/hits/skipped/clamped = {limit}/2/2/{}", if session_limit { "session" } else { "emitter" }, u32::from(limit == 3));
    }
}

#[test]
fn continuous_disk_and_layer31_skip_trigger_and_kill_releases_capacity() {
    let mut world = World::new();
    wall(&mut world, [1.0, 0.0], [0.01, 1.0], 31, true);
    wall(&mut world, [2.0, 0.0], [0.01, 1.0], 0, false);
    let target = wall(&mut world, [5.0, 0.0], [0.01, 1.0], 31, false);
    let query = ParticleQuerySnapshot2D::capture(&mut world);
    let mut config = config(1);
    config.start_speed = [1000.0; 2];
    config.start_size = [0.2; 2];
    config.max_particles = 1;
    config.bursts.push(ParticleBurst { time_seconds: 1.0 / 60.0, count: 1 });
    config.collision.radius_scale = 1.0;
    config.collision.collides_with = 1 << 31;
    config.collision.lifetime_loss = 1.0;
    let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
    simulation.sync_inputs([emitter(&config, 1, 0, 0.0)]);
    simulation.step_with_collision(&query);
    assert_eq!(simulation.step_collision_queries_used(), 0);
    simulation.step_with_collision(&query);
    let stats = simulation.stats(1).unwrap();
    assert_eq!((stats.spawned, stats.expired, stats.alive, stats.collision.killed_collision), (2, 1, 1, 1));
    assert_eq!(stats.collision.step_queries_used, 1);
    assert_eq!(stats.collision.last_hit.unwrap().hit_entity, target);
    near(stats.collision.last_hit.unwrap().hit_point[0], 4.99);
    assert_eq!(simulation.motion_samples(1)[0].ordinal, 1);
    near(simulation.motion_samples(1)[0].center.x, 0.0);
}

#[test]
fn zero_toi_pushout_only_sweeps_once_and_preserves_separating_speed() {
    let mut world = World::new();
    wall(&mut world, [-0.08, 0.0], [0.1, 1.0], 0, false);
    let query = ParticleQuerySnapshot2D::capture(&mut world);
    let config = config(1);
    let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
    simulation.sync_inputs([emitter(&config, 1, 0, 0.0)]);
    simulation.step_with_collision(&query);
    simulation.step_with_collision(&query);
    assert_eq!(simulation.step_collision_queries_used(), 1);
    let sample = simulation.motion_samples(1)[0];
    near(sample.center.x, 0.0201);
    near(sample.velocity.x, 60.0);
}

#[test]
fn zero_budget_does_not_charge_stationary_birth_or_naturally_expired_particles() {
    let mut world = World::new();
    wall(&mut world, [0.42, 1.8], [0.02, 1.8], 0, false);
    let query = ParticleQuerySnapshot2D::capture(&mut world);
    let mut stationary = config(1);
    stationary.start_speed = [0.0; 2];
    let mut expired = config(1);
    expired.lifetime = [1.0 / 60.0; 2];
    let mut simulation = ParticleSimulation2D::new(1.0 / 60.0).unwrap();
    simulation.set_max_collision_queries_per_step(0);
    simulation.sync_inputs([emitter(&stationary, 1, 0, 0.0), emitter(&expired, 2, 1, 0.0)]);
    for _ in 0..2 {
        simulation.step_with_collision(&query);
        assert_eq!(simulation.step_collision_queries_used(), 0);
        for row in simulation.emitters() {
            assert_eq!(row.stats.collision, Default::default());
            assert_eq!(row.diagnostic, None);
        }
    }
    assert_eq!(simulation.stats(2).unwrap().expired, 1);
}
