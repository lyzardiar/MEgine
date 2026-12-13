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

fn create_emitter(editor: &mut Editor, config: ParticleSystem2D) {
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    editor.click(crate::particle_2d_ops::CREATE);
    editor.attach_fixture(config);
    editor.app.world.resource_mut::<Time>().fixed_dt = 0.125;
}

#[test]
fn particle_emission_loop_updates_keyboard_navigation_before_redraw() {
    let mut editor = Editor::new();
    editor.attach_fixture(ParticleSystem2D::default());

    editor.click("Particle2DLoop");
    assert!(!editor.settings().looping);
    editor.key(KeyCode::Tab);
    assert_eq!(focused_control(&editor.state), Some("Particle2DAwake"));
    editor.key(KeyCode::Space);
    assert!(!editor.settings().play_on_awake);

    editor.click("Particle2DLoop");
    editor.key(KeyCode::Tab);
    assert_eq!(focused_control(&editor.state), Some("Particle2DPrewarm"));
    editor.key(KeyCode::Space);
    assert!(editor.settings().looping && editor.settings().prewarm);
    assert!(!editor.settings().play_on_awake);
}

#[test]
fn particle_emission_main_combinations_reach_game_pixels() {
    use crate::compositor::EditorCompositor;
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};

    let mut editor = Editor::new();
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    create_emitter(&mut editor, ParticleSystem2D {
        rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.125, count: 1 }],
        start_speed: [0.0; 2],
        start_size: [1.0; 2],
        lifetime: [0.5; 2],
        light_mode: me_vfx::ParticleLightMode2D::Unlit,
        ..Default::default()
    });
    editor.input("duration", "0.5");
    assert_eq!(editor.settings().duration, 0.5);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 128, 80);
    let mut compositor = EditorCompositor::new(gpu, target.format);
    let slot = me_ui::UiRect { width: 128.0, height: 80.0, ..Default::default() };
    let mut blank = None;
    let mut visible = None;

    // Columns are Loop, Play On Awake, stored Prewarm, F0/F2/F6 quads, and F0/F2/F6 total births.
    for (looping, awake, prewarm, quads, births) in [
        (true, true, false, [0, 1, 1], [0, 1, 2]),
        (true, false, false, [0, 0, 0], [0, 0, 0]),
        (true, false, true, [0, 0, 0], [0, 0, 0]),
        (true, true, true, [1, 1, 1], [1, 2, 3]),
        (false, true, true, [0, 1, 0], [0, 1, 1]),
        (false, false, true, [0, 0, 0], [0, 0, 0]),
        (false, false, false, [0, 0, 0], [0, 0, 0]),
        (false, true, false, [0, 1, 0], [0, 1, 1]),
    ] {
        if editor.settings().prewarm != prewarm {
            if !editor.settings().looping { editor.click("Particle2DLoop"); }
            editor.click("Particle2DPrewarm");
        }
        if editor.settings().looping != looping { editor.click("Particle2DLoop"); }
        if editor.settings().play_on_awake != awake { editor.click("Particle2DAwake"); }
        let check = editor.tree();
        let (_, control) = check.iter().find(|(_, node)| node.name == "Particle2DPrewarm").unwrap();
        assert_eq!(matches!(control.kind, WidgetKind::Button { .. }), looping);
        let authored = editor.settings().clone();
        assert_eq!((authored.duration, authored.looping, authored.play_on_awake, authored.prewarm), (0.5, looping, awake, prewarm));

        editor.click("PlayButton");
        assert!(editor.state.is_playing && editor.state.dock.is_tab_active("game_view"));
        editor.click("PauseButton");
        assert!(editor.state.is_paused);
        let entity = editor.state.selected.unwrap();
        let runtime = editor.app.world.resource::<ParticleRuntime2D>().simulation();
        let initial = runtime.emitter(entity.to_bits()).unwrap();
        assert_eq!(initial.prewarm_steps, if looping && awake && prewarm { 4 } else { 0 });
        assert_eq!(initial.session_generation.is_some(), awake);

        for (index, frame) in [0, 2, 6].into_iter().enumerate() {
            let context = format!("Loop {looping}, Play On Awake {awake}, Prewarm {prewarm}, F{frame}");
            for step in editor.state.play_step_count + 1..=frame {
                editor.click("StepButton");
                assert_eq!(editor.state.play_step_count, step, "{context}");
            }
            let (image, draws) = compositor.capture_game_with_particles(&mut editor.app, &mut editor.state, slot).unwrap();
            let draw = draws.iter().find(|row| row.entity == entity).unwrap();
            assert_eq!((draw.quads, draw.stats.alive, draw.stats.spawned), (quads[index], quads[index], births[index]), "{context}");
            let center = image.get_pixel(image.width() / 2, image.height() / 2);
            let corner = image.get_pixel(0, 0);
            if quads[index] == 0 {
                assert_eq!(center, corner, "{context}");
                assert_eq!(&*blank.get_or_insert_with(|| image.clone()), &image, "{context}");
            } else {
                assert_ne!(center, corner, "{context}");
                assert_eq!(&*visible.get_or_insert_with(|| image.clone()), &image, "{context}");
            }
        }

        editor.click("PlayButton");
        assert!(!editor.state.is_playing);
        assert_eq!(editor.settings(), &authored);
    }
    assert_ne!(blank.unwrap(), visible.unwrap());
}

fn assert_burst_play(editor: &mut Editor, expected: u64) {
    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    let entity = editor.state.selected.unwrap();
    for (frame, count) in [0, 0, expected, expected].into_iter().enumerate() {
        if frame != 0 { editor.click("StepButton"); }
        assert_eq!(editor.state.play_step_count, frame as u64);
        let runtime = editor.app.world.resource::<ParticleRuntime2D>().simulation();
        let stats = runtime.stats(entity.to_bits()).unwrap();
        assert_eq!((stats.requested, stats.spawned), (count, count), "F{frame}");
    }
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
}

fn save_burst_scene(editor: &mut Editor) {
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert!(!editor.state.scene_dirty);
    assert!(editor.state.active_scene_path.as_ref().unwrap().is_file());
}

fn reopen_burst_scene(editor: &mut Editor) {
    let path = editor.state.active_scene_path.clone().unwrap();
    editor.click("Menu_File");
    editor.click("ReloadSceneBtn");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    editor.click("SceneLeaveDiscard");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert!(!editor.state.scene_dirty);
    let emitter = editor.app.world.query_filtered::<Entity, me_ecs::With<ParticleSystem2D>>()
        .single(&editor.app.world).unwrap();
    editor.click(&format!("EntityRow_{}", emitter.to_bits()));
    assert_eq!(editor.state.selected, Some(emitter));
}

#[test]
fn particle_emission_same_tick_bursts_edit_delete_and_reopen() {
    use std::{fs, path::Path};

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/particle-emission");
    fs::create_dir_all(&base).unwrap();
    let project = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = project.path();
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("scenes")).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE),
        r#"(schema_version:1,name:"Particle emission probe",engine_version:"2.0.0",startup_scene:"assets/scenes/NewScene2D.mscene.ron")"#,
    ).unwrap();

    let mut editor = Editor::with_state(EditorState::for_project(root.into(), assets));
    create_emitter(&mut editor, ParticleSystem2D::default());
    editor.input("rate_per_second", "0");
    editor.input("duration", "0.5");
    editor.click("Particle2DLoop");

    for (index, count) in ["3", "7"].into_iter().enumerate() {
        editor.click("Particle2DAddBurst");
        editor.type_field(&format!("bursts[{index}].time_seconds"), "0.125");
        editor.input(&format!("bursts[{index}].count"), count);
    }
    let expected = [ParticleBurst { time_seconds: 0.125, count: 3 }, ParticleBurst { time_seconds: 0.125, count: 7 }];
    assert_eq!(editor.settings().bursts, expected);
    save_burst_scene(&mut editor);

    editor.input("bursts[1].count", "9");
    assert_eq!(editor.settings().bursts[0], expected[0]);
    assert_eq!(editor.settings().bursts[1].count, 9);
    reopen_burst_scene(&mut editor);
    assert_eq!(editor.settings().bursts, expected);
    assert_burst_play(&mut editor, 10);

    editor.click("Particle2DDeleteBurst_0");
    assert_eq!(editor.settings().bursts, expected[1..]);
    editor.key(KeyCode::Tab);
    assert_eq!(focused_control(&editor.state), Some("Particle2DAddBurst"));
    assert!(fields::current(&editor.state).is_none());
    editor.click("Menu_Edit");
    editor.click("UndoButton");
    assert_eq!(editor.settings().bursts, expected);
    editor.click("Menu_Edit");
    editor.click("RedoButton");
    assert_eq!(editor.settings().bursts, expected[1..]);
    save_burst_scene(&mut editor);

    editor.click("Particle2DDeleteBurst_0");
    assert!(editor.settings().bursts.is_empty());
    assert_eq!(focused_control(&editor.state), Some("Particle2DAddBurst"));
    reopen_burst_scene(&mut editor);
    assert_eq!(editor.settings().bursts, expected[1..]);
    assert!(find_rect(&editor.tree(), "Particle2DField_bursts[1].count").is_none());
    assert_burst_play(&mut editor, 7);
}
