use super::*;
use me_app::Time;
use me_ecs::LocalTransform;
use me_render::{TrailRenderer2D, TrailRuntime2D};
use me_vfx::ParticleRuntime2D;

#[test]
fn particle_emission_ui_burst_at_zero_rate_runs_and_undo_restores() {
    let mut editor = Editor::new();
    let config = ParticleSystem2D { rate_per_second: 0.0, looping: false, ..Default::default() };
    let entity = editor.attach_fixture(config);
    editor.click("Particle2DAddBurst");
    editor.input("bursts[0].count", "3");
    assert_eq!(editor.settings().bursts, vec![ParticleBurst { time_seconds: 0.0, count: 3 }]);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().bursts[0].count, 1);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().bursts[0].count, 3);
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.step_play_frame(&mut editor.app);
    let runtime = editor.app.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(runtime.stats(entity.to_bits()).unwrap().spawned, 3);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(editor.settings().bursts[0].count, 3);
    editor.click("Particle2DDeleteBurst_0");
    assert!(editor.settings().bursts.is_empty());
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().bursts[0].count, 3);
}

#[test]
fn particle_limit_ui_edits_validate_cancel_and_undo() {
    let mut editor = Editor::new();
    editor.attach_fixture(ParticleSystem2D { rate_per_second: 0.0, bursts: vec![ParticleBurst::default()], start_speed: [10.0; 2], direction_degrees: [0.0; 2], ..Default::default() });
    editor.click("Particle2DFoldLimitVelocity");
    editor.click("Particle2DLimitVelocityEnabled");
    editor.input("limit_velocity.speed_limit", "2.5");
    editor.input("limit_velocity.dampen", "0.25");
    let limit = editor.settings().limit_velocity;
    assert!(limit.enabled);
    assert_eq!((limit.speed_limit, limit.dampen), (2.5, 0.25));
    let history = editor.history();
    editor.type_field("limit_velocity.dampen", "2");
    editor.key(KeyCode::Enter);
    assert_eq!(editor.settings().limit_velocity, limit);
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Escape);
    editor.type_field("limit_velocity.speed_limit", "7");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.settings().limit_velocity, limit);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().limit_velocity.dampen, 1.0);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().limit_velocity, limit);
    let authored = editor.settings().clone();
    let mut simulation = me_vfx::ParticleSimulation2D::new(0.125).unwrap();
    simulation.sync_inputs([me_vfx::EmitterInput2D { key: 1, hierarchy_order: 0, hierarchy_active: true,
        config: &authored, world_transform: me_base::Mat4::IDENTITY }]);
    simulation.step();
    simulation.step();
    let velocity = simulation.motion_samples(1)[0].velocity;
    assert!((velocity.x - 8.125).abs() < 1e-4);
    assert!(velocity.y.abs() < 1e-4);
}

#[test]
fn particle_noise_ui_edits_validate_cancel_and_undo() {
    let mut editor = Editor::new();
    editor.attach_fixture(ParticleSystem2D::default());
    editor.click("Particle2DFoldNoise");
    editor.click("Particle2DNoiseEnabled");
    editor.input("noise.strength", "4");
    editor.input("noise.frequency", "2");
    editor.input("noise.seed", "42");
    let noise = editor.settings().noise;
    assert!(noise.enabled);
    assert_eq!((noise.strength, noise.frequency, noise.seed), (4.0, 2.0, 42));
    let history = editor.history();
    editor.input("noise.frequency", "0");
    assert_eq!(editor.settings().noise, noise);
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Escape);
    editor.type_field("noise.seed", "17");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.settings().noise, noise);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().noise.seed, 1);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().noise, noise);
}

#[test]
fn trail_editor_play_pause_step_stop_restores_author_and_runtime() {
    let mut editor = Editor::new();
    let entity = editor.state.selected.unwrap();
    let config = TrailRenderer2D { lifetime_seconds: 10.0, ..Default::default() };
    editor.app.world.entity_mut(entity).insert(config.clone());
    editor.app.world.resource_mut::<Time>().fixed_dt = 0.125;
    assert!(!editor.app.world.contains_resource::<TrailRuntime2D>());
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.step_play_frame(&mut editor.app);
    let first = editor.app.world.resource::<TrailRuntime2D>().last_step(entity, &config).unwrap();
    assert_eq!((first.step, first.decision), (0, "seed"));
    let time = editor.app.world.resource::<TrailRuntime2D>().next_sample_time_seconds();
    editor.app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 1.0;
    editor.app.tick_edit_only();
    assert_eq!(editor.app.world.resource::<TrailRuntime2D>().next_sample_time_seconds(), time);
    assert_eq!(editor.app.world.resource::<TrailRuntime2D>().last_step(entity, &config).unwrap().step, 0);
    editor.state.step_play_frame(&mut editor.app);
    let second = editor.app.world.resource::<TrailRuntime2D>().last_step(entity, &config).unwrap();
    assert_eq!((second.step, second.decision), (1, "sample"));
    assert_eq!(second.strips[0].samples.len(), 2);
    editor.app.world.get_mut::<TrailRenderer2D>(entity).unwrap().head_width = 9.0;
    editor.state.exit_play_mode(&mut editor.app);
    let restored = editor.state.selected.unwrap();
    assert!(!editor.app.world.contains_resource::<TrailRuntime2D>());
    assert_eq!(editor.app.world.get::<TrailRenderer2D>(restored), Some(&config));
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.app.world.resource::<TrailRuntime2D>().last_step(restored, &config).is_none());
}
