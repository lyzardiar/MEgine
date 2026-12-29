use super::*;
use crate::particle_preview::input::Control;
use me_base::{Quat, Vec3};
use me_scene::transaction::{SceneOp, TransactionBatch};
use me_vfx::{ParticleRuntime3D, ParticleShape3D, ParticleSimulationSpace};

fn author_config(dt: f64) -> ParticleSystem3D {
    ParticleSystem3D {
        seed: 7, duration: 4.0 * dt, looping: false, rate_per_second: 30.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 2.0 * dt, count: 1 }],
        max_particles: 2, lifetime: [3.0 * dt; 2], start_speed: [1.0; 2], ..Default::default()
    }
}

fn world(dual: bool) -> (EditorState, App, Entity, Instant) {
    let mut app = crate::build_editor_app(true);
    let dt = app.world.resource::<Time>().fixed_step_seconds();
    let entity = app.world.spawn((me_scene::SceneName("A long world-space particle emitter name".into()),
        LocalTransform::default(), WorldTransform::IDENTITY, author_config(dt))).id();
    if dual { app.world.entity_mut(entity).insert(main_emitter(dt)); }
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", false));
    state.select_entity(Some(entity), &app);
    let now = Instant::now();
    sync(&mut state, &mut app, now);
    (state, app, entity, now)
}

fn button(state: &mut EditorState, app: &mut App, control: Control, width: f32) {
    let tree = pane_at_height(state, app, width, 520.0);
    click(&mut EditorInputController::default(), &tree, state, app, control.id());
}

fn key(state: &mut EditorState, code: KeyCode, text: Option<&str>, shift: bool) {
    assert!(input::key(state, EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, [false, shift, false]), "{code:?}");
}

fn go_to(state: &mut EditorState, app: &mut App, frame: &str) {
    button(state, app, Control::Frame, 230.0);
    key(state, KeyCode::Digit0, Some(frame), false);
    key(state, KeyCode::Enter, None, false);
}

fn counts(state: &EditorState) -> (u64, u64, u64, u64, usize) {
    let stats = state.particle_preview.stats_3d();
    (stats.requested, stats.spawned, stats.expired, stats.dropped_capacity, stats.alive)
}

fn completed<'a>(state: &'a EditorState, app: &App) -> me_vfx::EmitterSnapshot3D<'a> {
    scene_simulation_3d(state, app, 0).unwrap().emitters().next().unwrap()
}

#[test]
fn p3d_preview_transport_uses_scene_pool_and_fixed_frames() {
    let (mut state, mut app, _, now) = world(false);
    button(&mut state, &mut app, Control::Step, 200.0);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step, counts(&state)), (Playback::Paused, 1, (2, 2, 0, 0, 2)));
    assert_eq!(completed(&state, &app).actual_seed, Some(7));
    assert_eq!(scene_simulation_3d(&state, &app, 0).unwrap().capacity(), 4096);
    for view_id in [1, 2] { assert!(scene_simulation_3d(&state, &app, view_id).is_none()); }
    assert!(!app.world.contains_resource::<ParticleRuntime3D>());

    button(&mut state, &mut app, Control::Play, 299.0);
    sync(&mut state, &mut app, now);
    sync(&mut state, &mut app, now + Duration::from_millis(17));
    button(&mut state, &mut app, Control::Play, 299.0);
    sync(&mut state, &mut app, now + Duration::from_secs(2));
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step, counts(&state)), (Playback::Paused, 2, (3, 2, 0, 1, 2)));
    button(&mut state, &mut app, Control::Step, 260.0);
    assert_eq!(completed(&state, &app).fixed_step, 3);
    button(&mut state, &mut app, Control::Restart, 300.0);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step, counts(&state)), (Playback::Paused, 0, (0, 0, 0, 0, 0)));
    button(&mut state, &mut app, Control::Play, 300.0);
    button(&mut state, &mut app, Control::Restart, 300.0);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Playing, 0));
    sync(&mut state, &mut app, now);
    sync(&mut state, &mut app, now + Duration::from_millis(120));
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Finished, 7));
    button(&mut state, &mut app, Control::Step, 300.0);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Paused, 8));
    button(&mut state, &mut app, Control::Stop, 200.0);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), counts(&state)), (Playback::Ready, 0, (0, 0, 0, 0, 0)));
    assert!(scene_simulation_3d(&state, &app, 0).is_none());
}

#[test]
fn p3d_preview_collision_uses_author_geometry_in_step_play_and_seek() {
    use me_physics::{Collider3D, ColliderShape3D};
    use me_vfx::{ParticleCollision3D, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D, SerializedParticleModules3D};

    let (mut state, mut app, emitter, now) = world(false);
    let dt = app.world.resource::<Time>().fixed_step_seconds();
    let ground = app.world.spawn((LocalTransform { translation: [0.0, -0.75, 0.0], ..Default::default() },
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(4.0, 0.5, 4.0) }, ..Default::default() })).id();
    let frame = |slice| ParticleFlipbookFrame2D { sprite_path: "assets/atlas.png".into(), sprite_slice_id: slice, ..Default::default() };
    let modules = SerializedParticleModules3D {
        collision: ParticleCollision3D { enabled: true, restitution: 1.0, radius_scale: 0.0, ..Default::default() },
        flipbook: ParticleFlipbook2D { enabled: true, frames: vec![frame(1), frame(2)], mode: ParticleFlipbookMode2D::FixedFps { fps: 20.0 }, ..Default::default() },
        ..Default::default()
    };
    app.world.entity_mut(emitter).insert((Collider3D::default(), modules.to_runtime(None), modules, ParticleSystem3D {
        direction: [0.0, -1.0, 0.0], bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], rate_per_second: 0.0,
        start_speed: [12.0; 2], looping: false, ..Default::default()
    }));
    app.tick_edit_only();
    sync(&mut state, &mut app, now);
    let sample = |state: &EditorState, app: &App, frame| {
        let snapshot = completed(state, app);
        assert_eq!(snapshot.fixed_step, frame);
        let particle = snapshot.particles().next().unwrap();
        (particle.center, particle.velocity, particle.flipbook_frame)
    };
    for _ in 0..2 { button(&mut state, &mut app, Control::Step, 230.0); }
    let before_contact = sample(&state, &app, 2);
    assert!((-0.25..0.0).contains(&before_contact.0.y) && before_contact.1.y < 0.0, "the emitter must exclude its own collider");
    for _ in 0..2 { button(&mut state, &mut app, Control::Step, 230.0); }
    let stepped = sample(&state, &app, 4);
    assert!(stepped.0.y > -0.25 && stepped.1.y > 0.0);
    assert!(stepped.2.is_some());

    button(&mut state, &mut app, Control::Restart, 230.0);
    button(&mut state, &mut app, Control::Play, 230.0);
    sync(&mut state, &mut app, now);
    sync(&mut state, &mut app, now + Duration::from_secs_f64(4.1 * dt));
    assert_eq!(sample(&state, &app, 4), stepped);
    button(&mut state, &mut app, Control::Play, 230.0);
    go_to(&mut state, &mut app, "F4");
    sync(&mut state, &mut app, now + Duration::from_secs_f64(4.1 * dt));
    assert_eq!(sample(&state, &app, 4), stepped);

    app.world.get_mut::<LocalTransform>(ground).unwrap().translation[1] = -4.0;
    app.tick_edit_only();
    sync(&mut state, &mut app, now + Duration::from_secs_f64(4.1 * dt));
    assert!(scene_simulation_3d(&state, &app, 0).is_none());
    go_to(&mut state, &mut app, "F4");
    sync(&mut state, &mut app, now + Duration::from_secs_f64(4.1 * dt));
    let moved = sample(&state, &app, 4);
    assert!(moved.0.y < -0.25 && moved.1.y < 0.0);
    assert_eq!(moved.2, stepped.2);
}

#[test]
fn p3d_preview_seek_supersedes_and_cancels_without_exposing_work() {
    let (mut state, mut app, _, now) = world(false);
    go_to(&mut state, &mut app, "F2");
    sync(&mut state, &mut app, now);
    let f2: Vec<_> = completed(&state, &app).particles().collect();
    let expected_centers: Vec<_> = f2.iter().map(|particle| particle.center).collect();
    go_to(&mut state, &mut app, "F18000");
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.playback(), Playback::Seeking(MAX_FRAME));
    assert_eq!(completed(&state, &app).particles().map(|particle| particle.center).collect::<Vec<_>>(), expected_centers);
    let old_job = state.particle_preview.replay.as_ref().unwrap();
    assert!((1..MAX_FRAME).contains(&old_job.simulated));
    go_to(&mut state, &mut app, "F4");
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Seeking(4), 2));
    sync(&mut state, &mut app, now);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step, counts(&state)), (Playback::Paused, 4, (5, 3, 2, 2, 1)));
    let particle = completed(&state, &app).particles().next().unwrap();
    let f4 = (particle.ordinal, particle.center, particle.size, particle.color);
    assert_eq!(f4.0, 4);
    for frame in ["F2", "F4"] {
        go_to(&mut state, &mut app, frame);
        sync(&mut state, &mut app, now);
    }
    let particle = completed(&state, &app).particles().next().unwrap();
    assert_eq!((particle.ordinal, particle.center, particle.size, particle.color), f4);

    let mut controls = EditorInputController::default();
    button(&mut state, &mut app, Control::Play, 230.0);
    let tree = pane_at_height(&state, &mut app, 230.0, 520.0);
    let [x, y] = mouse_position(&tree, Control::Timeline.id());
    controls.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    controls.handle_cursor_moved(1000.0, 0.0, Some(&tree), &mut state, &mut app);
    assert_eq!(state.particle_preview.playback(), Playback::Seeking(MAX_FRAME));
    key(&mut state, KeyCode::Escape, None, false);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Playing, 4));
    assert!(!input::captured_move(&mut state.particle_preview, x));

    for cancel in [0, 1, 2, 3] {
        go_to(&mut state, &mut app, "F18000");
        match cancel {
            0 => key(&mut state, KeyCode::Escape, None, false),
            1 => input::window_blur(&mut state.particle_preview),
            2 => state.focus_panel = FocusPanel::Inspector,
            _ => state.dock.maximized = Some(me_ui::DockTab::new("game_view", "Game", true)),
        }
        sync(&mut state, &mut app, now);
        assert_eq!((state.particle_preview.playback(), state.particle_preview.frame(), counts(&state)), (Playback::Paused, 4, (5, 3, 2, 2, 1)));
    }
}

#[test]
fn p3d_preview_parent_pose_sync_preserves_play_pause_and_transform_history() {
    for space in [ParticleSimulationSpace::Local, ParticleSimulationSpace::World] {
        let (mut state, mut app, entity, now) = world(false);
        let parent = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        app.world.entity_mut(entity).insert(ParentEntity(parent));
        {
            let mut config = app.world.get_mut::<ParticleSystem3D>(entity).unwrap();
            config.simulation_space = space;
            config.play_on_awake = false;
            config.lifetime = [1.0; 2];
        }
        app.tick_edit_only();
        sync(&mut state, &mut app, now);
        button(&mut state, &mut app, Control::Step, 230.0);
        button(&mut state, &mut app, Control::Step, 230.0);
        let before = completed(&state, &app).particles().next().unwrap();
        let (ordinal, center, age_ticks) = (before.ordinal, before.center, before.age_ticks);
        assert!(center.y > 0.0);
        let stats = counts(&state);
        let generation = state.particle_preview.generation();

        button(&mut state, &mut app, Control::Play, 230.0);
        sync(&mut state, &mut app, now);
        let pose = LocalTransform::from_trs(Vec3::new(8.0, 0.0, 0.0), Quat::from_rotation_z(1.0), Vec3::splat(2.0));
        assert!(state.commit_transforms(&mut app, [(parent, pose)], "gizmo_transform"));
        sync(&mut state, &mut app, now);
        let moved = if space == ParticleSimulationSpace::Local { pose.to_affine().transform_point3(center) } else { center };
        let expect = |state: &EditorState, app: &App, playback, expected: Vec3| {
            assert_eq!((state.particle_preview.playback(), state.particle_preview.generation(), completed(state, app).fixed_step, counts(state)),
                (playback, generation, 2, stats));
            let particle = completed(state, app).particles().next().unwrap();
            assert_eq!((particle.ordinal, particle.age_ticks), (ordinal, age_ticks));
            assert!(particle.center.abs_diff_eq(expected, 0.00001), "{space:?}: {:?}", particle.center);
        };
        expect(&state, &app, Playback::Playing, moved);

        button(&mut state, &mut app, Control::Play, 230.0);
        assert_eq!(state.undo(&mut app).as_deref(), Some("gizmo_transform"));
        let later = now + Duration::from_secs(2);
        sync(&mut state, &mut app, later);
        expect(&state, &app, Playback::Paused, center);
        assert_eq!(state.redo(&mut app).as_deref(), Some("gizmo_transform"));
        sync(&mut state, &mut app, later);
        expect(&state, &app, Playback::Paused, moved);
        button(&mut state, &mut app, Control::Play, 230.0);
        sync(&mut state, &mut app, later);
        sync(&mut state, &mut app, later + Duration::from_millis(17));
        assert_eq!(completed(&state, &app).fixed_step, 3);
    }
}

#[test]
fn p3d_preview_pose_change_cancels_work_and_same_frame_seek_replays_at_current_pose() {
    let (mut state, mut app, entity, now) = world(false);
    go_to(&mut state, &mut app, "F2");
    sync(&mut state, &mut app, now);
    let centers = |state: &EditorState, app: &App| completed(state, app).particles().map(|particle| particle.center).collect::<Vec<_>>();
    let before = centers(&state, &app);
    assert_eq!(before.len(), 2);
    let mut controls = EditorInputController::default();
    let tree = pane_at_height(&state, &mut app, 230.0, 520.0);
    let [x, y] = mouse_position(&tree, Control::Timeline.id());
    controls.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    controls.handle_cursor_moved(1000.0, 0.0, Some(&tree), &mut state, &mut app);
    sync(&mut state, &mut app, now);
    let old_id = state.particle_preview.replay.as_ref().unwrap().id;
    assert_eq!(state.particle_preview.playback(), Playback::Seeking(MAX_FRAME));

    let offset = Vec3::new(8.0, 0.0, 0.0);
    *app.world.get_mut::<LocalTransform>(entity).unwrap() = LocalTransform::from_translation(offset);
    app.tick_edit_only();
    sync(&mut state, &mut app, now);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Paused, 2));
    assert!(state.particle_preview.replay.is_none());
    assert!(!input::captured_move(&mut state.particle_preview, x));
    assert_ne!(state.particle_preview.sequence, old_id.sequence);
    assert_eq!(centers(&state, &app), before);

    go_to(&mut state, &mut app, "F2");
    assert_eq!(state.particle_preview.playback(), Playback::Seeking(2));
    sync(&mut state, &mut app, now);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Paused, 2));
    assert_eq!(centers(&state, &app), before.into_iter().map(|center| center + offset).collect::<Vec<_>>());
}

#[test]
fn p3d_preview_emission_settings_reset_the_session() {
    let (mut state, mut app, entity, now) = world(false);
    let changes: [fn(&mut ParticleSystem3D); 4] = [
        |config| config.shape = ParticleShape3D::Sphere { radius: 0.5 },
        |config| config.spread_degrees = 45.0,
        |config| config.simulation_space = ParticleSimulationSpace::Local,
        |config| config.gravity = [0.0, -9.0, 0.0],
    ];
    for change in changes {
        button(&mut state, &mut app, Control::Step, 230.0);
        go_to(&mut state, &mut app, "F18000");
        assert_eq!(state.particle_preview.playback(), Playback::Seeking(MAX_FRAME));
        let generation = state.particle_preview.generation();
        let mut config = app.world.get::<ParticleSystem3D>(entity).unwrap().clone();
        change(&mut config);
        let op = SceneOp::SetParticle3D { entity_bits: entity.to_bits(), settings: Some(Box::new(config)) };
        assert!(state.commit_tx(&mut app, TransactionBatch { label: "edit_particle_3d".into(), ops: vec![op] }).is_some());
        sync(&mut state, &mut app, now);
        assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Ready, 0));
        assert!(scene_simulation_3d(&state, &app, 0).is_none());
        assert_ne!(state.particle_preview.generation(), generation);
    }
    button(&mut state, &mut app, Control::Step, 230.0);
    assert_eq!(state.undo(&mut app).as_deref(), Some("edit_particle_3d"));
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Ready, 0));
}

#[test]
fn p3d_preview_kind_switch_selection_and_global_play_are_isolated() {
    let (mut state, mut app, entity, now) = world(true);
    assert_eq!(selected_kind(&state, &app, entity), Some(PreviewKind::TwoD));
    button(&mut state, &mut app, Control::Step, 200.0);
    assert!(scene_quads(&state, &app, 0).is_some());
    let history_before = app.world.resource::<me_scene::transaction::TransactionLog>().undo_len();
    for kind in [PreviewKind::ThreeD, PreviewKind::TwoD, PreviewKind::ThreeD] {
        assert!(select_kind(&mut state, &app, entity, kind));
        sync(&mut state, &mut app, now);
        assert_eq!((selected_kind(&state, &app, entity), state.particle_preview.playback(), state.particle_preview.frame()), (Some(kind), Playback::Ready, 0));
        let tree = pane_at_height(&state, &mut app, 259.0, 520.0);
        assert_eq!(find_named_rect(&tree, Control::Stop.id()).is_some(), kind == PreviewKind::ThreeD);
        assert!(scene_quads(&state, &app, 0).is_none() && scene_simulation_3d(&state, &app, 0).is_none());
        button(&mut state, &mut app, Control::Step, 259.0);
        assert_eq!(scene_quads(&state, &app, 0).is_some(), kind == PreviewKind::TwoD);
        assert_eq!(scene_simulation_3d(&state, &app, 0).is_some(), kind == PreviewKind::ThreeD);
    }
    assert_eq!(app.world.resource::<me_scene::transaction::TransactionLog>().undo_len(), history_before);
    go_to(&mut state, &mut app, "F18000");
    state.select_entity(None, &app);
    state.select_entity(Some(entity), &app);
    sync(&mut state, &mut app, now);
    assert_eq!((selected_kind(&state, &app, entity), state.particle_preview.playback()), (Some(PreviewKind::ThreeD), Playback::Ready));
    go_to(&mut state, &mut app, "F18000");
    state.enter_play_mode(&mut app);
    assert_eq!((state.particle_preview.playback(), state.particle_preview.frame()), (Playback::Suspended, 0));
    assert!(scene_simulation_3d(&state, &app, 0).is_none());
    state.step_play_frame(&mut app);
    let runtime = app.world.resource::<ParticleRuntime3D>().simulation().emitter(entity.to_bits()).unwrap();
    assert_eq!((runtime.fixed_step, runtime.stats.alive), (1, 2));
    app.world.get_mut::<ParticleSystem3D>(entity).unwrap().seed = 50;
    state.exit_play_mode(&mut app);
    let restored = state.selected.unwrap();
    assert_eq!(app.world.get::<ParticleSystem3D>(restored).unwrap().seed, 7);
    assert_eq!((selected_kind(&state, &app, restored), state.particle_preview.playback(), state.particle_preview.frame()), (Some(PreviewKind::ThreeD), Playback::Ready, 0));
    app.world.entity_mut(restored).remove::<ParticleSystem3D>();
    sync(&mut state, &mut app, now);
    assert_eq!((selected_kind(&state, &app, restored), state.particle_preview.frame()), (Some(PreviewKind::TwoD), 0));
}

#[test]
fn p3d_preview_narrow_controls_hit_and_camera_navigation_keeps_clock() {
    let (mut state, mut app, _, now) = world(false);
    go_to(&mut state, &mut app, "F2");
    sync(&mut state, &mut app, now);
    button(&mut state, &mut app, Control::Details, 200.0);
    state.particle_preview.sprite_warning = true;
    for width in [378.0, 300.0, 299.0, 260.0, 259.0, 200.0] {
        let tree = pane_at_height(&state, &mut app, width, 520.0);
        let root = find_named_rect(&tree, input::ROOT).unwrap();
        let view = find_named_rect(&tree, "scene_view").unwrap();
        assert_eq!((root.y - view.y - view.height).abs() < 1.0, width < 260.0);
        for &control in Control::order(&state.particle_preview) {
            if control == Control::LocateIssue { continue; }
            let rect = find_named_rect(&tree, control.id()).unwrap();
            let [x, y] = mouse_position(&tree, control.id());
            assert!(root.contains(x, y) && rect.width >= 20.0 && rect.height >= 20.0, "{width}: {control:?} {rect:?}");
        }
        assert!(find_named_rect(&tree, "ParticlePreview::Counts0").is_some());
        assert!(find_named_rect(&tree, "ParticlePreview::Diagnostic1").is_some());
    }
    let order = [Control::Play, Control::Step, Control::Restart, Control::Stop, Control::Timeline, Control::Frame,
        Control::Details, Control::LocateBudget, Control::LocateTexture];
    input::set_focus(&mut state.particle_preview, Control::Play);
    for control in order.into_iter().skip(1) {
        key(&mut state, KeyCode::Tab, None, false);
        assert_eq!(state.particle_preview.input.focus, Some(control));
    }
    for control in order.into_iter().rev().skip(1) {
        key(&mut state, KeyCode::Tab, None, true);
        assert_eq!(state.particle_preview.input.focus, Some(control));
    }
    button(&mut state, &mut app, Control::Play, 200.0);
    sync(&mut state, &mut app, now);
    let tree = pane_at_height(&state, &mut app, 200.0, 520.0);
    let mut controls = EditorInputController::default();
    let view = find_named_rect(&tree, "scene_view").unwrap();
    let [x, y] = [view.x + view.width * 0.4, view.y + view.height * 0.4];
    let camera_before = state.cam_target;
    controls.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &tree, &mut state, &mut app, None);
    controls.handle_cursor_moved(x + 10.0, y + 8.0, Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(MouseButton::Middle, ElementState::Released, &tree, &mut state, &mut app, None);
    sync(&mut state, &mut app, now + Duration::from_millis(17));
    assert_ne!(state.cam_target, camera_before);
    assert_eq!((state.particle_preview.playback(), completed(&state, &app).fixed_step), (Playback::Playing, 3));
    assert!(state.particle_preview.input.focus.is_none());

    let tree = pane_at_height(&state, &mut app, 350.0, 168.0);
    let root = find_named_rect(&tree, input::ROOT).unwrap();
    let view = find_named_rect(&tree, "scene_view").unwrap();
    let content = find_named_rect(&tree, "ParticlePreview::Content").unwrap();
    assert!(content.height > root.height && view.height >= 1.0);
    controls.handle_cursor_moved(root.x + 10.0, root.y + 10.0, Some(&tree), &mut state, &mut app);
    controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -30.0), Some(&tree), &mut state, &mut app);
    let tree = pane_at_height(&state, &mut app, 350.0, 168.0);
    let scroll_content = find_named_rect(&tree, "ParticlePreview::Content").unwrap();
    assert!(scroll_content.y < content.y);
}

#[test]
fn locked_dual_emitter_owns_the_scene_preview_until_unlock() {
    let (mut state, mut app, owner, now) = world(true);
    let other = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParticleSystem2D::default())).id();
    state.inspector_locked = true;
    state.locked_entity = Some(owner);
    assert!(select_kind(&mut state, &app, owner, PreviewKind::ThreeD));
    sync(&mut state, &mut app, now);
    button(&mut state, &mut app, Control::Step, 259.0);
    state.select_entity(Some(other), &app);
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.frame(), 1);
    assert!(scene_simulation_3d(&state, &app, 0).is_some());
    assert!(scene_batches(&state, &app, 0).next().is_none());

    assert!(select_kind(&mut state, &app, owner, PreviewKind::TwoD));
    sync(&mut state, &mut app, now);
    button(&mut state, &mut app, Control::Step, 259.0);
    assert_eq!(scene_quads(&state, &app, 0).unwrap().entity, owner);
    assert!(scene_simulation_3d(&state, &app, 0).is_none());
    assert!(crate::control_actions::handle_unity_command("InspLockBtn", &mut state, &mut app, None));
    sync(&mut state, &mut app, now);
    assert_eq!(state.particle_preview.target.as_ref().unwrap().entity, other);
}
