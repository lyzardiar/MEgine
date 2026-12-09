use std::sync::{Arc, atomic::{AtomicU32, Ordering}};

use me_app::{App, Stage, Time};
use me_ecs::{Entity, HierarchyOrder, ParentEntity, SceneActive, WorldTransform};

use super::ParticleSimulation2D;
use crate::{ParticleBirthSource2D as Source, ParticleBurst, ParticleRuntime2D, ParticleScriptEmitResult2D as ResultCode,
    ParticleSeed, ParticleShape, ParticleSystem2D, begin_particle_script_emit_session_2d, check_particle_script_emit_2d,
    commit_particle_script_emit_2d, initialize_particle_simulation_2d, invalidate_particle_script_emit_target_2d,
    particle_fixed_update_2d, reset_particle_simulation_2d};

const DT: f64 = 0.125;
const SEED_7: [(u32, u32); 8] = [
    (3048551, 3526138), (14145704, 6226909), (11785056, 5485029), (5610044, 7764918),
    (15294980, 3673855), (3963084, 12540885), (8757622, 1327236), (14971509, 1187221),
];
const SEED_8: [(u32, u32); 2] = [(6434994, 13715017), (3122656, 6728508)];

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<Time>().fixed_dt = DT as f32;
    app.add_systems(Stage::FixedUpdate, particle_fixed_update_2d);
    app
}

fn config() -> ParticleSystem2D {
    ParticleSystem2D { rate_per_second: 0.0, seed: ParticleSeed::Fixed(7), max_particles: 8,
        shape: ParticleShape::Box { half_extents: [1.0; 2] }, start_speed: [0.0; 2], lifetime: [4.0 * DT; 2],
        ..Default::default() }
}

fn spawn(app: &mut App, config: ParticleSystem2D, order: u32) -> Entity {
    app.world.spawn((config, HierarchyOrder(order), WorldTransform::IDENTITY)).id()
}

fn sim(app: &App) -> &ParticleSimulation2D { app.world.resource::<ParticleRuntime2D>().simulation() }

fn configure(app: &mut App, configure: impl FnOnce(&mut ParticleSimulation2D)) {
    configure(app.world.resource_mut::<ParticleRuntime2D>().simulation_mut());
}

fn initialize(app: &mut App) {
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    configure(app, |sim| sim.capture_step_births(true));
}

fn start(app: &mut App) {
    begin_particle_script_emit_session_2d(&mut app.world);
    initialize(app);
}

fn emit(app: &mut App, target: Entity, count: u32) {
    let token = check_particle_script_emit_2d(&app.world, target, 0).unwrap();
    assert!(commit_particle_script_emit_2d(&mut app.world, target, token, count));
}

fn tally(app: &App, target: Entity) -> (u64, u64, u64, usize) {
    let stats = sim(app).step_emitter(target.to_bits()).unwrap().stats;
    (stats.requested, stats.spawned, stats.dropped_capacity, stats.alive)
}

fn births(app: &App, target: Entity, global: u64, local: u64, seed: u32, expected: &[(Source, u64)]) {
    let sim = sim(app);
    let key = target.to_bits();
    let step = sim.step_emitter(key).unwrap();
    assert_eq!((step.global_step, step.local_step), (global, local));
    let observed: Vec<_> = sim.step_births().iter().filter(|birth| birth.key == key).collect();
    assert_eq!(observed.len(), expected.len());
    let samples = sim.motion_samples(key);
    for (birth, &(source, ordinal)) in observed.into_iter().zip(expected) {
        assert_eq!((birth.global_step, birth.local_step, birth.source, birth.ordinal), (global, local, source, ordinal));
        assert_eq!((birth.play_generation, birth.emitter_generation), (step.play_generation, step.emitter_generation));
        let sample = samples.iter().find(|sample| sample.ordinal == ordinal).unwrap();
        assert_eq!((birth.actual_seed, birth.age_ticks, sample.age_ticks), (seed, 0, 0));
        let (x, y) = if seed == 7 { SEED_7[ordinal as usize] } else { SEED_8[ordinal as usize] };
        assert_eq!(sample.center.x, x as f32 / 8388608.0 - 1.0);
        assert_eq!(sample.center.y, y as f32 / 8388608.0 - 1.0);
    }
}

#[test]
fn pse_01_fifo_birth_age_and_zero_step() {
    let mut app = app();
    let target = spawn(&mut app, config(), 0);
    start(&mut app);
    emit(&mut app, target, 2);
    app.tick_edit_only();
    emit(&mut app, target, 1);
    app.tick_edit_only();
    births(&app, target, 0, 0, 7, &[]);
    assert_eq!(tally(&app, target), (0, 0, 0, 0));
    app.tick_fixed_once();
    births(&app, target, 1, 1, 7, &[(Source::Script, 0), (Source::Script, 1), (Source::Script, 2)]);
    assert_eq!(tally(&app, target), (3, 3, 0, 3));
    app.tick_fixed_once();
    births(&app, target, 2, 2, 7, &[]);
    assert!(sim(&app).motion_samples(target.to_bits()).iter().all(|sample| sample.age_ticks == 1));
}

#[test]
fn pse_03_capacity_advances_ordinal_and_reclaims_first() {
    let mut app = app();
    let target = spawn(&mut app, ParticleSystem2D { max_particles: 2, lifetime: [2.0 * DT; 2], ..config() }, 0);
    start(&mut app);
    for (index, (requests, ordinal, stats)) in [
        (&[1][..], 0, (1, 1, 0, 1)), (&[2, 1], 1, (4, 2, 2, 2)),
        (&[2], 4, (6, 3, 3, 2)), (&[1], 6, (7, 4, 3, 2)),
    ].into_iter().enumerate() {
        for &count in requests { emit(&mut app, target, count); }
        app.tick_fixed_once();
        let step = index as u64 + 1;
        births(&app, target, step, step, 7, &[(Source::Script, ordinal)]);
        assert_eq!(tally(&app, target), stats);
    }
    assert_eq!(sim(&app).alive_ordinals(target.to_bits()), Some([4, 6]));
}

#[test]
fn pse_04_author_order_and_no_script_baseline() {
    for with_script in [true, false] {
        let mut app = app();
        let target = spawn(&mut app, ParticleSystem2D { duration: 1.0, rate_per_second: 8.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..config() }, 0);
        if with_script { start(&mut app); } else { initialize(&mut app); }
        assert_eq!(check_particle_script_emit_2d(&app.world, target, 0).is_ok(), with_script);
        if with_script { emit(&mut app, target, 2); }
        app.tick_fixed_once();
        let mut first = vec![(Source::Burst, 0), (Source::Burst, 1), (Source::Continuous, 2)];
        if with_script { first.extend([(Source::Script, 3), (Source::Script, 4)]); }
        births(&app, target, 1, 1, 7, &first);
        let mut second = vec![(Source::Continuous, first.len() as u64)];
        if with_script { emit(&mut app, target, 1); second.push((Source::Script, 6)); }
        app.tick_fixed_once();
        births(&app, target, 2, 2, 7, &second);
        app.tick_fixed_once();
        let total = (first.len() + second.len() + 1) as u64;
        births(&app, target, 3, 3, 7, &[(Source::Continuous, total - 1)]);
        assert_eq!(tally(&app, target), (total, total, 0, total as usize));
    }
}

#[test]
fn pse_05_startup_restart_and_play_generation() {
    for policy in [ParticleSeed::Fixed(7), ParticleSeed::RandomOnPlay] {
        let mut app = app();
        let target = spawn(&mut app, ParticleSystem2D { seed: policy, play_on_awake: policy == ParticleSeed::Fixed(7), ..config() }, 0);
        let seeds = Arc::new(AtomicU32::new(7));
        let install_seed_source = |app: &mut App| {
            let seeds = seeds.clone();
            configure(app, |sim| sim.seed_source = Box::new(move || seeds.fetch_add(1, Ordering::Relaxed)));
        };
        begin_particle_script_emit_session_2d(&mut app.world);
        emit(&mut app, target, 2);
        initialize(&mut app);
        install_seed_source(&mut app);
        births(&app, target, 0, 0, 7, &[]);
        app.tick_fixed_once();
        let pair = [(Source::Script, 0), (Source::Script, 1)];
        births(&app, target, 1, 1, 7, &pair);
        let old_step = sim(&app).step_emitter(target.to_bits()).unwrap();
        let stale = check_particle_script_emit_2d(&app.world, target, 0).unwrap();
        emit(&mut app, target, 5);
        configure(&mut app, |sim| assert!(sim.restart(target.to_bits())));
        assert!(!commit_particle_script_emit_2d(&mut app.world, target, stale, 1));
        emit(&mut app, target, 2);
        app.tick_fixed_once();
        births(&app, target, 2, 1, 7, &pair);
        assert_ne!(sim(&app).step_emitter(target.to_bits()).unwrap().emitter_generation, old_step.emitter_generation);
        let stale = check_particle_script_emit_2d(&app.world, target, 0).unwrap();
        reset_particle_simulation_2d(&mut app.world);
        assert_eq!(check_particle_script_emit_2d(&app.world, target, 0), Err(ResultCode::Unavailable));
        begin_particle_script_emit_session_2d(&mut app.world);
        assert!(!commit_particle_script_emit_2d(&mut app.world, target, stale, 1));
        emit(&mut app, target, 2);
        initialize(&mut app);
        install_seed_source(&mut app);
        app.tick_fixed_once();
        let random = policy == ParticleSeed::RandomOnPlay;
        births(&app, target, 1, 1, if random { 8 } else { 7 }, &pair);
        assert_ne!(sim(&app).step_emitter(target.to_bits()).unwrap().play_generation, old_step.play_generation);
        assert_eq!(seeds.load(Ordering::Relaxed), if random { 9 } else { 7 });
    }
}

#[test]
fn pse_06_zero_step_disable_parent_remove_and_despawn() {
    for change in ["disable", "parent", "remove", "despawn"] {
        let mut app = app();
        let mut target = spawn(&mut app, config(), 1);
        let parent = app.world.spawn(SceneActive(true)).id();
        app.world.entity_mut(target).insert(ParentEntity(parent));
        start(&mut app);
        emit(&mut app, target, 1);
        app.tick_fixed_once();
        births(&app, target, 1, 1, 7, &[(Source::Script, 0)]);
        emit(&mut app, target, 2);
        let old = target;
        let stale = check_particle_script_emit_2d(&app.world, target, 0).unwrap();
        match change {
            "disable" => app.world.get_mut::<ParticleSystem2D>(target).unwrap().enabled = false,
            "parent" => app.world.get_mut::<SceneActive>(parent).unwrap().0 = false,
            "remove" => { app.world.entity_mut(target).remove::<ParticleSystem2D>(); }
            "despawn" => assert!(app.world.despawn(target)),
            _ => unreachable!(),
        }
        let expected = if matches!(change, "disable" | "parent") { ResultCode::Inactive } else { ResultCode::TargetMissing };
        assert_eq!(check_particle_script_emit_2d(&app.world, target, 0), Err(expected));
        invalidate_particle_script_emit_target_2d(&mut app.world, target);
        assert!(sim(&app).motion_samples(old.to_bits()).is_empty());
        match change {
            "disable" => app.world.get_mut::<ParticleSystem2D>(target).unwrap().enabled = true,
            "parent" => app.world.get_mut::<SceneActive>(parent).unwrap().0 = true,
            "remove" => { app.world.entity_mut(target).insert(config()); }
            "despawn" => {
                // Bevy batches freed IDs before returning them to the allocator.
                let placeholders: Vec<_> = (0..256).map(|_| app.world.spawn_empty().id()).collect();
                for placeholder in placeholders { app.world.despawn(placeholder); }
                target = (0..256).map(|_| app.world.spawn_empty().id()).find(|entity| entity.index() == old.index())
                    .expect("allocator reused the deleted emitter index");
                app.world.entity_mut(target).insert((config(), HierarchyOrder(1), WorldTransform::IDENTITY));
                assert_ne!(target, old);
                assert_eq!(check_particle_script_emit_2d(&app.world, old, 0), Err(ResultCode::TargetMissing));
            }
            _ => unreachable!(),
        }
        assert!(!commit_particle_script_emit_2d(&mut app.world, old, stale, 1));
        if change == "despawn" {
            app.tick_fixed_once();
            births(&app, target, 2, 1, 7, &[]);
            assert_eq!(tally(&app, target), (0, 0, 0, 0));
        }
        emit(&mut app, target, 1);
        app.tick_fixed_once();
        let (global, local) = if change == "despawn" { (3, 2) } else { (2, 1) };
        births(&app, target, global, local, 7, &[(Source::Script, 0)]);
        assert_eq!(tally(&app, target), (1, 1, 0, 1));
    }
}

#[test]
fn pse_08_manual_survives_empty_and_play_restores_author_clock() {
    let mut app = app();
    let target = spawn(&mut app, ParticleSystem2D { play_on_awake: false, rate_per_second: 8.0, lifetime: [4.0 * DT; 2],
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], ..config() }, 0);
    let child = spawn(&mut app, ParticleSystem2D { trigger_only: true, ..config() }, 1);
    start(&mut app);
    assert_eq!(check_particle_script_emit_2d(&app.world, child, 0), Err(ResultCode::Inactive));
    app.tick_fixed_once();
    births(&app, target, 1, 0, 7, &[]);
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 2, 1, 7, &[(Source::Script, 0)]);
    for global in 3..=6 {
        app.tick_fixed_once();
        births(&app, target, global, global - 1, 7, &[]);
    }
    assert_eq!(tally(&app, target), (1, 1, 0, 0));
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 7, 6, 7, &[(Source::Script, 1)]);
    emit(&mut app, target, 2);
    configure(&mut app, |sim| assert!(sim.play(target.to_bits())));
    app.tick_fixed_once();
    births(&app, target, 8, 1, 7, &[(Source::Burst, 0), (Source::Continuous, 1)]);
}

#[test]
fn pse_09_hierarchy_order_owns_global_capacity() {
    for order in [[0, 1], [1, 0]] {
        let mut app = app();
        let first = spawn(&mut app, config(), order[0]);
        let second = spawn(&mut app, config(), order[1]);
        let (a, b) = if order[0] == 0 { (first, second) } else { (second, first) };
        start(&mut app);
        configure(&mut app, |sim| sim.set_max_particles_per_session(2));
        emit(&mut app, b, 1);
        emit(&mut app, a, 2);
        app.tick_fixed_once();
        births(&app, a, 1, 1, 7, &[(Source::Script, 0), (Source::Script, 1)]);
        births(&app, b, 1, 1, 7, &[]);
        assert_eq!(tally(&app, a), (2, 2, 0, 2));
        assert_eq!(tally(&app, b), (1, 0, 1, 0));
    }
}

#[test]
fn pse_10_queue_bound_max_count_and_uncommitted_staging() {
    let expected: Vec<_> = (0..8).map(|ordinal| (Source::Script, ordinal)).collect();
    for count in [4096, u32::MAX] {
        let mut app = app();
        let target = spawn(&mut app, config(), 0);
        start(&mut app);
        let staged = check_particle_script_emit_2d(&app.world, target, 0).unwrap();
        if count == 4096 {
            for staged_count in 0..4096 { assert_eq!(check_particle_script_emit_2d(&app.world, target, staged_count), Ok(staged)); }
            assert_eq!(check_particle_script_emit_2d(&app.world, target, 4096), Err(ResultCode::QueueFull));
            for _ in 0..4096 { assert!(commit_particle_script_emit_2d(&mut app.world, target, staged, 1)); }
            assert_eq!(check_particle_script_emit_2d(&app.world, target, 0), Err(ResultCode::QueueFull));
            assert!(!commit_particle_script_emit_2d(&mut app.world, target, staged, 1));
        } else {
            emit(&mut app, target, count);
        }
        app.tick_fixed_once();
        births(&app, target, 1, 1, 7, &expected);
        assert_eq!(tally(&app, target), (u64::from(count), 8, u64::from(count) - 8, 8));
    }
    let mut app = app();
    let target = spawn(&mut app, config(), 0);
    start(&mut app);
    assert!(check_particle_script_emit_2d(&app.world, target, 0).is_ok());
    app.tick_fixed_once();
    births(&app, target, 1, 1, 7, &[]);
    assert_eq!(tally(&app, target), (0, 0, 0, 0));
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 2, 2, 7, &[(Source::Script, 0)]);
}

#[test]
fn fixed_boundary_rechecks_pose_config_and_stop() {
    let mut app = app();
    let target = spawn(&mut app, config(), 0);
    start(&mut app);
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    emit(&mut app, target, 2);
    app.world.get_mut::<WorldTransform>(target).unwrap().matrix[0] = 0.0;
    app.tick_fixed_once();
    births(&app, target, 2, 0, 7, &[]);
    assert_eq!(tally(&app, target), (0, 0, 0, 0));
    *app.world.get_mut::<WorldTransform>(target).unwrap() = WorldTransform::IDENTITY;
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 3, 1, 7, &[(Source::Script, 0)]);
    emit(&mut app, target, 2);
    app.world.get_mut::<ParticleSystem2D>(target).unwrap().start_size = [0.5; 2];
    app.tick_fixed_once();
    births(&app, target, 4, 1, 7, &[]);
    emit(&mut app, target, 2);
    configure(&mut app, |sim| assert!(sim.stop(target.to_bits())));
    app.tick_fixed_once();
    births(&app, target, 5, 0, 7, &[]);
    assert_eq!(tally(&app, target), (0, 0, 0, 0));
}

#[test]
fn last_automatic_step_accepts_script_then_exhausted_emitter_can_reopen() {
    let mut app = app();
    let target = spawn(&mut app, ParticleSystem2D { duration: DT, looping: false, lifetime: [DT; 2], ..config() }, 0);
    start(&mut app);
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 1, 1, 7, &[(Source::Script, 0)]);
    assert!(sim(&app).is_playing(target.to_bits()));
    app.tick_fixed_once();
    assert!(!sim(&app).is_playing(target.to_bits()));
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 3, 1, 7, &[(Source::Script, 0)]);
    configure(&mut app, |sim| sim.capture_step_births(false));
    emit(&mut app, target, 1);
    app.tick_fixed_once();
    births(&app, target, 4, 2, 7, &[]);
    assert_eq!(tally(&app, target), (2, 2, 0, 1));
}
