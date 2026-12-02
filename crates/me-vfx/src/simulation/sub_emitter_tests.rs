use super::*;
use crate::{ParticleBurst, ParticleCollision2D, ParticleSimulationSpace as Space, ParticleSubEmitterDrop2D as Drop,
    ParticleSubEmitterRejection2D as Reject, ParticleSubEmitterSlot2D as Slot, ParticleSubEmitterTarget2D as Target,
    ParticleSubEmitterTrigger2D as Trigger, ParticleSubEmitters2D};
use me_ecs::{LocalTransform, World};
use me_physics::{Collider2D, ColliderShape2D, ParticleQuerySnapshot2D};

const DT: f64 = 1.0 / 60.0;
const RECORDS: [(u64, u64); 5] = [(42, 1), (50, 2), (10, 90), (20, 23), (99, 999)];

fn input(key: u64, order: u32, config: &ParticleSystem2D, position: Vec3) -> EmitterInput2D<'_> {
    EmitterInput2D { key, hierarchy_order: order, hierarchy_active: true, config, world_transform: Mat4::from_translation(position) }
}

fn slot(id: u64, count: u32) -> Option<Slot> { Some(Slot { target: Target::Entity(id), count }) }

fn parent(count: u32, life: u64) -> ParticleSystem2D {
    ParticleSystem2D { bursts: vec![ParticleBurst { time_seconds: 0.0, count }], looping: false, rate_per_second: 0.0,
        start_speed: [60.0; 2], lifetime: [life as f64 * DT; 2], direction_degrees: [0.0; 2], seed: ParticleSeed::Fixed(11), ..Default::default() }
}

fn child() -> ParticleSystem2D {
    ParticleSystem2D { trigger_only: true, duration: DT, rate_per_second: 60.0, start_speed: [0.0; 2], simulation_space: Space::World,
        seed: ParticleSeed::Fixed(37), ..parent(7, 1) }
}

fn walls(centers: &[f32]) -> ParticleQuerySnapshot2D {
    let mut world = World::new();
    for &x in centers {
        world.spawn((LocalTransform::from_translation(Vec3::new(x, 0.0, 0.0)),
            Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [0.125, 6.0] }, ..Default::default() }));
    }
    ParticleQuerySnapshot2D::capture(&mut world)
}

fn collision() -> ParticleCollision2D {
    ParticleCollision2D { enabled: true, radius_scale: 0.0, lifetime_loss: 0.5, restitution: 1.0, ..Default::default() }
}

fn simulation() -> ParticleSimulation2D {
    let mut sim = ParticleSimulation2D::new(DT).unwrap();
    sim.capture_sub_emitter_trace(true);
    sim
}

fn near(actual: Vec3, expected: Vec3) { assert!((actual - expected).abs().max_element() <= 1e-4, "{actual:?} vs {expected:?}"); }

#[test]
fn ron_preserves_stable_targets_default_count_and_old_defaults() {
    let mut config: ParticleSystem2D = ron::from_str("(trigger_only:true, sub_emitters:(on_collision:Some((target:Entity(42),count:2)),on_lifetime_end:Some((target:Missing(24)))))").unwrap();
    assert!(config.trigger_only);
    assert_eq!(config.sub_emitters.on_collision, slot(42, 2));
    assert_eq!(config.sub_emitters.on_lifetime_end, Some(Slot::new(Target::Missing(24))));
    assert_eq!(ron::from_str::<ParticleSystem2D>(&ron::to_string(&config).unwrap()).unwrap(), config);
    config.sub_emitters.on_lifetime_end.as_mut().unwrap().count = 65;
    assert_eq!(config.validate().unwrap_err().field, "sub_emitters.on_lifetime_end.count");
    let legacy: ParticleSystem2D = ron::from_str("()").unwrap();
    let encoded = ron::to_string(&legacy).unwrap();
    assert!(!legacy.trigger_only && legacy.sub_emitters.is_empty() && !encoded.contains("sub_emitters") && !encoded.contains("trigger_only"));
}

#[test]
fn lethal_second_hit_uses_first_contact_or_terminal_fallback_and_never_both() {
    let query = walls(&[0.625, -0.625]);
    for (with_collision_slot, trigger, count, x) in [(true, Trigger::Collision, 2, 0.5), (false, Trigger::LifetimeEnd, 1, -0.5)] {
        let source = ParticleSystem2D { start_speed: [120.0; 2], collision: collision(), sub_emitters: ParticleSubEmitters2D {
            on_collision: if with_collision_slot { slot(42, 2) } else { None }, on_lifetime_end: slot(42, 1) }, ..parent(1, 4) };
        let target = child();
        let mut sim = simulation();
        sim.sync_inputs_with_record_ids([input(1, 0, &target, Vec3::splat(10.0)), input(90, 1, &source, Vec3::Z * 3.0)], RECORDS);
        assert_eq!(sim.sub_emitter_step().step, 0);
        sim.step_with_collision(&query);
        assert_eq!(sim.stats(1).unwrap().alive, 0);
        sim.step_with_collision(&query);
        assert_eq!((sim.step_collision_queries_used(), sim.stats(90).unwrap().collision.step_killed_collision), (2, 1));
        assert_eq!((sim.sub_emitter_step().requested, sim.sub_emitter_step().born, sim.sub_emitter_step().alive), (u64::from(count), count, count as usize));
        assert_eq!(sim.sub_emitter_requests().len(), 1);
        for (ordinal, birth) in sim.sub_emitter_births().iter().enumerate() {
            assert_eq!((birth.step, birth.parent_id, birth.parent_ordinal, birth.trigger), (2, Some(10), 0, trigger));
            assert_eq!((birth.target_id, birth.target_ordinal, birth.actual_seed, birth.age_ticks), (42, ordinal as u64, 37, 0));
            near(birth.world_xyz, Vec3::new(x, 0.0, 3.0));
        }
        assert_eq!(sim.quads(1).len(), count as usize);
        sim.step_with_collision(&query);
        assert_eq!((sim.sub_emitter_step().born, sim.sub_emitter_step().alive, sim.step_collision_queries_used()), (0, 0, 0));
        assert!(sim.is_playing(1) && sim.sub_emitter_births().is_empty());
    }
}

#[test]
fn earliest_hit_survives_query_clamp_and_overlap_uses_published_points() {
    for (centers, loss, limit, x) in [(&[0.625, -0.625][..], 0.5, 1, 0.5), (&[-0.0625][..], 0.0, 8, 0.0625), (&[-0.0625][..], 1.0, 8, 0.0)] {
        let source = ParticleSystem2D { start_speed: [120.0; 2], collision: ParticleCollision2D { lifetime_loss: loss, ..collision() },
            sub_emitters: ParticleSubEmitters2D { on_collision: slot(42, 1), on_lifetime_end: None }, ..parent(1, 4) };
        let query = walls(centers);
        let target = child();
        let mut sim = simulation();
        sim.set_max_collision_queries_per_step(limit);
        sim.sync_inputs_with_record_ids([input(90, 0, &source, Vec3::ZERO), input(1, 1, &target, Vec3::ZERO)], RECORDS);
        sim.step_with_collision(&query);
        sim.step_with_collision(&query);
        assert_eq!(sim.step_collision_queries_used(), 1);
        assert_eq!(sim.sub_emitter_births().len(), 1);
        near(sim.sub_emitter_births()[0].world_xyz, Vec3::new(x, 0.0, 0.0));
        if limit == 1 { assert_eq!(sim.stats(90).unwrap().collision.step_budget_clamped_substeps, 1); }
    }
}

#[test]
fn hierarchy_then_parent_ordinal_consumes_shared_target_and_other_targets_continue() {
    let a = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot(42, 2), ..Default::default() }, ..parent(2, 1) };
    let b = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot(50, 1), ..Default::default() }, ..parent(1, 1) };
    let target = ParticleSystem2D { max_particles: 3, ..child() };
    let second = child();
    let mut sim = simulation();
    sim.sync_inputs_with_record_ids([input(23, 7, &b, Vec3::Y * 2.0), input(1, 2, &target, Vec3::ZERO),
        input(2, 4, &second, Vec3::ZERO), input(90, 6, &a, Vec3::ZERO)], RECORDS.into_iter().rev());
    sim.step();
    sim.step();
    let births: Vec<_> = sim.sub_emitter_births().iter().map(|b| (b.parent_id, b.parent_ordinal, b.target_id, b.target_ordinal, b.world_xyz.y)).collect();
    assert_eq!(births, [(Some(10), 0, 42, 0, 0.0), (Some(10), 0, 42, 1, 0.0), (Some(10), 1, 42, 2, 0.0), (Some(20), 0, 50, 0, 2.0)]);
    assert_eq!(sim.sub_emitter_step().dropped(Drop::TargetCapacity), 1);
    assert_eq!(sim.sub_emitter_requests()[1].first_target_ordinal, Some(2));
}

#[test]
fn capacity_reasons_are_exclusive_normal_births_win_and_discarded_ordinals_are_skipped() {
    for reason in [Drop::TargetCapacity, Drop::SessionCapacity, Drop::StepBudget] {
        let source = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot(42, 3), ..Default::default() }, ..parent(1, 1) };
        let next = ParticleSystem2D { bursts: vec![ParticleBurst { time_seconds: DT, count: 1 }], sub_emitters: ParticleSubEmitters2D {
            on_lifetime_end: slot(42, 1), ..Default::default() }, ..parent(1, 2) };
        let normal = ParticleSystem2D { bursts: vec![ParticleBurst { time_seconds: DT, count: 2 }], ..parent(2, 1) };
        let target = ParticleSystem2D { max_particles: if reason == Drop::TargetCapacity { 1 } else { 12 }, ..child() };
        let mut sim = simulation();
        if reason == Drop::SessionCapacity { sim.set_max_particles_per_session(4); }
        sim.set_max_sub_emitter_births_per_step(1);
        sim.sync_inputs_with_record_ids([input(1, 0, &target, Vec3::ZERO), input(90, 1, &source, Vec3::ZERO),
            input(23, 2, &next, Vec3::Y * 4.0), input(500, 3, &normal, Vec3::ZERO)], RECORDS);
        sim.step();
        sim.step();
        let step = sim.sub_emitter_step();
        assert_eq!((step.requested, step.born, step.dropped(reason), sim.stats(500).unwrap().spawned), (3, 1, 2, 2));
        assert_eq!(sim.sub_emitter_requests()[0].dropped, Some(reason));
        sim.step();
        assert!(sim.sub_emitter_births().is_empty());
        assert_eq!(sim.sub_emitter_step().dropped(reason), 0);
        sim.step();
        let birth = sim.sub_emitter_births()[0];
        assert_eq!((birth.step, birth.target_ordinal, birth.age_ticks), (4, 3, 0));
        near(birth.world_xyz, Vec3::new(1.0, 4.0, 0.0));
    }
}

#[test]
fn child_world_and_local_positions_use_event_z_and_current_pose_without_double_translation() {
    let query = walls(&[0.625]);
    let source = ParticleSystem2D { collision: collision(), sub_emitters: ParticleSubEmitters2D { on_collision: slot(42, 1), ..Default::default() }, ..parent(1, 2) };
    let transform = Mat4::from_scale_rotation_translation(Vec3::new(-2.0, 0.5, 1.0), me_base::Quat::IDENTITY, Vec3::new(10.0, 10.0, 1.0));
    for (space, raw) in [(Space::Local, Vec3::new(4.75, -20.0, 2.0)), (Space::World, Vec3::new(0.5, 0.0, 3.0))] {
        let target = ParticleSystem2D { lifetime: [3.0 * DT; 2], start_speed: [2.0; 2], simulation_space: space, ..child() };
        let mut sim = simulation();
        sim.sync_inputs_with_record_ids([input(90, 0, &source, Vec3::Z * 3.0), EmitterInput2D { world_transform: transform, ..input(1, 1, &target, Vec3::ZERO) }], RECORDS);
        sim.step_with_collision(&query);
        sim.step_with_collision(&query);
        near(sim.emitters[&1].session.as_ref().unwrap().particles[0].position, raw);
        near(sim.quads(1)[0].center, Vec3::new(0.5, 0.0, 3.0));
        sim.step();
        assert_eq!(sim.motion_samples(1)[0].age_ticks, 1);
        near(sim.motion_samples(1)[0].center, Vec3::new(0.5 - (4.0 * DT) as f32, 0.0, 3.0));
    }
    for space in [Space::Local, Space::World] {
        let target = ParticleSystem2D { simulation_space: space, shape: crate::ParticleShape::Box { half_extents: [2.0, 3.0] }, ..child() };
        let offset = crate::sampling::sample_birth(&target, 37, 0).position * Vec3::new(-2.0, 0.5, 0.0);
        let mut sim = simulation();
        sim.sync_inputs_with_record_ids([input(90, 0, &source, Vec3::Z * 3.0), EmitterInput2D { world_transform: transform, ..input(1, 1, &target, Vec3::ZERO) }], RECORDS);
        sim.step_with_collision(&query);
        sim.step_with_collision(&query);
        near(sim.sub_emitter_births()[0].world_xyz, Vec3::new(0.5, 0.0, 3.0) + offset);
    }
}

#[test]
fn invalid_winning_slots_stop_and_single_layer_do_not_fall_through() {
    let query = walls(&[0.625]);
    let legal = child();
    let ordinary = parent(0, 1);
    let illegal = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot(50, 1), ..Default::default() }, ..child() };
    let cases = [(10, Some(&legal), false, false, Reject::SubEmitterSelfReference), (42, None, false, false, Reject::SubEmitterTargetMissing),
        (42, Some(&illegal), false, false, Reject::SubEmitterTargetIneligible), (42, Some(&ordinary), false, false, Reject::SubEmitterTargetIneligible),
        (99, None, false, false, Reject::SubEmitterTargetIneligible), (42, Some(&legal), true, false, Reject::SubEmitterTargetInactive),
        (42, Some(&legal), false, true, Reject::SubEmitterInvalidTransform)];
    for (id, target, stop, invalid_transform, reason) in cases {
        let source = ParticleSystem2D { collision: collision(), sub_emitters: ParticleSubEmitters2D { on_collision: slot(id, 2), on_lifetime_end: slot(50, 1) }, ..parent(1, 2) };
        let mut sim = simulation();
        let target_input = target.map(|target| EmitterInput2D { world_transform: if invalid_transform { Mat4::from_scale(Vec3::ZERO) } else { Mat4::IDENTITY },
            ..input(1, 2, target, Vec3::ZERO) });
        sim.sync_inputs_with_record_ids([input(90, 0, &source, Vec3::ZERO), input(2, 1, &legal, Vec3::ZERO)].into_iter().chain(target_input),
            RECORDS.into_iter().filter(|&(id, _)| id != 42 || target.is_some()));
        sim.step_with_collision(&query);
        if stop { assert!(sim.stop(1)); }
        sim.step_with_collision(&query);
        assert_eq!(sim.stats(90).unwrap().collision.step_killed_collision, 1);
        assert_eq!((sim.sub_emitter_step().requested, sim.sub_emitter_step().born, sim.sub_emitter_step().rejected(reason)), (0, 0, 1));
        assert_eq!((sim.sub_emitter_requests()[0].trigger, sim.sub_emitter_requests()[0].first_target_ordinal), (Trigger::Collision, None));
        assert_eq!(sim.stats(2).unwrap().requested, 0);
    }
}

#[test]
fn recovered_identity_never_replays_and_random_targets_leave_ordinary_seeds_and_queries_unchanged() {
    let source = ParticleSystem2D { collision: collision(), sub_emitters: ParticleSubEmitters2D {
        on_collision: Some(Slot::new(Target::Missing(42))), ..Default::default() }, seed: ParticleSeed::RandomOnPlay,
        looping: true, duration: 2.0 * DT, ..parent(1, 2) };
    let old = ParticleSystem2D { sub_emitters: Default::default(), ..source.clone() };
    let target = ParticleSystem2D { seed: ParticleSeed::RandomOnPlay, ..child() };
    let query = walls(&[0.625]);
    let setup = || { let mut seed = 10; ParticleSimulation2D::with_seed_sources(DT, move || { seed += 1; seed }, || 93).unwrap() };
    let mut sim = setup();
    sim.capture_sub_emitter_trace(true);
    let mut baseline = setup();
    baseline.sync_inputs([input(90, 1, &old, Vec3::ZERO)]);
    let mut both_awake = setup();
    both_awake.sync_inputs_with_record_ids([input(90, 1, &source, Vec3::ZERO), input(501, 0, &target, Vec3::ZERO)], [(10, 90), (42, 501)]);
    assert_eq!(both_awake.actual_seed(90), baseline.actual_seed(90));
    assert_eq!(both_awake.actual_seed(501), Some(93));
    sim.sync_inputs_with_record_ids([input(90, 1, &source, Vec3::ZERO)], [(10, 90)]);
    for step in 1..=4 {
        if step == 3 {
            sim.sync_inputs_with_record_ids([input(90, 1, &source, Vec3::ZERO), input(501, 0, &target, Vec3::ZERO)], [(10, 90), (42, 501)]);
        }
        sim.step_with_collision(&query);
        baseline.step_with_collision(&query);
        assert_eq!(sim.stats(90), baseline.stats(90));
        assert_eq!(sim.actual_seed(90), baseline.actual_seed(90));
        assert_eq!(sim.motion_samples(90), baseline.motion_samples(90));
        assert_eq!(sim.step_collision_queries_used(), baseline.step_collision_queries_used());
        if step == 2 { assert_eq!(sim.sub_emitter_step().rejected(Reject::SubEmitterTargetMissing), 1); }
        if step < 4 { assert!(sim.sub_emitter_births().is_empty()); }
    }
    assert_eq!((sim.sub_emitter_births()[0].actual_seed, sim.sub_emitter_births()[0].target_ordinal), (93, 0));
    assert!(sim.stop(501));
    assert!(sim.sub_emitter_births().is_empty());
    assert_eq!(sim.sub_emitter_step().alive, 0);
    assert!(sim.play(501));
    sim.step();
    assert!(sim.quads(501).is_empty());
}

#[test]
fn ecs_runtime_projects_stable_records_and_scene_reset_clears_the_fixed_step() {
    use crate::{ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d, reset_particle_simulation_2d};
    use me_app::{App, Stage};
    use me_ecs::{SceneRecordId, WorldTransform};
    let mut app = App::new();
    app.add_systems(Stage::FixedUpdate, particle_fixed_update_2d);
    let source = ParticleSystem2D { sub_emitters: ParticleSubEmitters2D { on_lifetime_end: slot(42, 1), ..Default::default() }, ..parent(1, 1) };
    let parent = app.world.spawn((source, SceneRecordId(10), WorldTransform::IDENTITY)).id();
    let target = app.world.spawn((child(), SceneRecordId(42), WorldTransform::IDENTITY)).id();
    assert_ne!(target.to_bits(), 42);
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    app.world.resource_mut::<ParticleRuntime2D>().simulation_mut().capture_sub_emitter_trace(true);
    app.tick_fixed_once();
    app.tick_fixed_once();
    let sim = app.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(sim.stats(parent.to_bits()).unwrap().expired, 1);
    assert_eq!(sim.stats(target.to_bits()).unwrap().alive, 1);
    let birth = sim.sub_emitter_births()[0];
    assert_eq!((birth.step, birth.parent_id, birth.target_id), (2, Some(10), 42));
    reset_particle_simulation_2d(&mut app.world);
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    let sim = app.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(sim.sub_emitter_step(), ParticleSubEmitterStep2D::default());
    assert!(sim.quads(target.to_bits()).is_empty());
}

#[test]
fn no_slots_skip_record_projection_and_budget_stays_bounded() {
    let emitter = parent(1, 5);
    let mut sim = simulation();
    sim.sync_inputs_with_record_ids([input(1, 0, &emitter, Vec3::ZERO)], std::iter::from_fn(|| panic!("records must not be read when no slots are authored")));
    sim.set_max_sub_emitter_births_per_step(u32::MAX);
    assert_eq!(sim.max_sub_emitter_births_per_step(), MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D);
    sim.step();
    assert_eq!(sim.stats(1).unwrap().spawned, 1);
    assert!(sim.sub_emitter_births().is_empty());
}
