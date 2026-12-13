use super::*;
use me_app::Time;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, WorldTransform};
use me_scene::SceneName;
use me_vfx::ParticleRuntime2D;

fn single() -> ParticleSystem2D {
    ParticleSystem2D {
        rate_per_second: 0.0,
        bursts: vec![ParticleBurst::default()],
        seed: ParticleSeed::Fixed(1),
        direction_degrees: [0.0; 2],
        start_speed: [0.0; 2],
        ..Default::default()
    }
}

fn parented(editor: &mut Editor) -> (Entity, Entity) {
    let parent = editor.app.world.spawn((
        SceneName("MotionParent".into()), SceneRecordId(100),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY,
    )).id();
    let child = editor.app.world.spawn((
        SceneName("MotionEmitter".into()), SceneRecordId(101), ParentEntity(parent),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY, single(),
    )).id();
    editor.app.tick_edit_only();
    editor.state.select_entity(Some(child), &editor.app);
    (parent, child)
}

fn transform_parent(editor: &mut Editor, parent: Entity) {
    *editor.app.world.get_mut::<LocalTransform>(parent).unwrap() = LocalTransform::from_trs(
        Vec3::new(3.0, -2.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Vec3::new(2.0, 1.0, 1.0),
    );
}

fn step(editor: &mut Editor) {
    editor.app.world.resource_mut::<Time>().fixed_dt = 0.125;
    editor.state.step_play_frame(&mut editor.app);
    assert!(editor.state.is_playing);
}

fn check_motion(editor: &Editor, emitter: Entity, expected: [f32; 4]) {
    let sim = editor.app.world.resource::<ParticleRuntime2D>().simulation();
    let samples = sim.motion_samples(emitter.to_bits());
    assert_eq!(samples.len(), 1);
    let p = &samples[0];
    let actual = [p.center.x, p.center.y, p.velocity.x, p.velocity.y];
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-4, "{actual:?} vs {expected:?}");
    }
}

fn reject(editor: &mut Editor, field: &str, text: &str, issue: &str) {
    let history = editor.history();
    let before = editor.settings().clone();
    editor.input(field, text);
    editor.assert_issue(issue);
    editor.key(KeyCode::Escape);
    assert_eq!(editor.settings(), &before);
    assert_eq!(editor.history(), history);
}

fn pair(editor: &mut Editor, field: &str, first: &str, second: &str) {
    let history = editor.history();
    editor.type_field(&format!("{field}[0]"), first);
    editor.type_field(&format!("{field}[1]"), second);
    assert_eq!(editor.history(), history);
    editor.key(KeyCode::Enter);
    assert_eq!(editor.history(), (history.0 + 1, 0));
}

#[test]
fn motion_inspector_vectors_transform_in_play() {
    let mut editor = Editor::new();
    let (parent, child) = parented(&mut editor);
    transform_parent(&mut editor, parent);
    editor.click("Particle2DFoldShape");
    reject(&mut editor, "direction_degrees[1]", "361", "direction_degrees[1]");
    reject(&mut editor, "start_speed[0]", "-1", "start_speed[0]");
    reject(&mut editor, "acceleration[1]", "-1001", "acceleration[1]");
    pair(&mut editor, "direction_degrees", "90", "90");
    pair(&mut editor, "start_speed", "4", "4");
    pair(&mut editor, "acceleration", "8", "-8");
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().acceleration, [0.0; 2]);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().acceleration, [8.0, -8.0]);
    step(&mut editor);
    check_motion(&editor, child, [3.0, -2.0, -4.0, 0.0]);
    step(&mut editor);
    // Local v = (1, 3), transformed by R(90°) * S(2, 1).
    check_motion(&editor, child, [2.625, -1.75, -3.0, 2.0]);
}

fn drag(editor: &mut Editor, field: &str, dx: f32, cancel: bool) {
    let id = format!("{}{field}", fields::PREFIX);
    editor.click(&id);
    editor.key(KeyCode::Escape);
    let tree = editor.tree();
    let rect = find_rect(&tree, &id).unwrap();
    let start = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let end = [start[0] + dx, start[1]];
    let history = editor.history();
    let before = editor.settings().limit_velocity;
    editor.pointer(&tree, start, ElementState::Pressed);
    for fraction in [0.25, 0.5, 1.0] {
        editor.controls.handle_cursor_moved(start[0] + dx * fraction, start[1], Some(&tree),
            &mut editor.state, &mut editor.app);
    }
    assert_eq!(editor.history(), history);
    assert_eq!(editor.settings().limit_velocity, before);
    if cancel { editor.key(KeyCode::Escape); }
    editor.pointer(&tree, end, ElementState::Released);
    assert_eq!(editor.history(), (history.0 + usize::from(!cancel), 0));
    if cancel {
        assert!(editor.state.numeric_draft.is_empty());
        assert_eq!(editor.settings().limit_velocity, before);
    }
}

#[test]
fn motion_limit_drag_clamps_cancels_and_steps_once() {
    let mut editor = Editor::new();
    let emitter = editor.attach_fixture(ParticleSystem2D { start_speed: [10.0; 2], ..single() });
    editor.click("Particle2DFoldLimitVelocity");
    editor.click("Particle2DLimitVelocityEnabled");
    let [speed, dampen] = fields::LIMIT_FIELDS;
    drag(&mut editor, speed, 40.0, true);
    drag(&mut editor, speed, 40.0, false);
    assert_eq!(editor.settings().limit_velocity.speed_limit, 2.0);
    drag(&mut editor, dampen, -440.0, false);
    assert_eq!(editor.settings().limit_velocity.dampen, 0.0);
    drag(&mut editor, dampen, 200.0, false);
    assert_eq!(editor.settings().limit_velocity.dampen, 0.5);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().limit_velocity.dampen, 0.0);
    editor.state.redo(&mut editor.app).unwrap();
    step(&mut editor);
    step(&mut editor);
    let sim = editor.app.world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(sim.motion_samples(emitter.to_bits())[0].velocity.x, 6.0);
}

#[test]
fn motion_noise_reopens_local_and_world_with_distinct_trajectories() {
    for (index, space) in [ParticleSimulationSpace::Local, ParticleSimulationSpace::World].into_iter().enumerate() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let root = repo.join("tmp/docs-artifacts/editor-wave2")
            .join(format!("motion-noise-{}-{index}", std::process::id()));
        let assets = root.join("assets");
        std::fs::create_dir_all(assets.join("scenes")).unwrap();
        let _project = FlipbookProject(root.clone());
        let fresh = || Editor::with_state(EditorState::for_project(root.clone(), assets.clone()));
        let mut editor = fresh();
        parented(&mut editor);
        editor.click("Particle2DSpace");
        editor.click(&format!("CanvasPick_Particle2DSpace_{index}"));
        editor.click("Particle2DFoldNoise");
        editor.click("Particle2DNoiseEnabled");
        editor.input("noise.strength", "16");
        editor.input("noise.frequency", "2");
        editor.input("noise.seed", "3");
        let authored = editor.settings().clone();
        assert_eq!(authored.simulation_space, space);
        assert_eq!(authored.noise, me_vfx::ParticleNoise2D {
            enabled: true, strength: 16.0, frequency: 2.0, seed: 3,
        });
        assert!(editor.state.try_save_current_scene(&mut editor.app));
        let path = editor.state.active_scene_path.clone().unwrap();
        drop(editor);

        let mut reopened = fresh();
        reopened.state.open_scene_document(&path, &mut reopened.app).unwrap();
        reopened.state.select_by_name(&mut reopened.app, "MotionEmitter");
        let child = reopened.state.selected.unwrap();
        let parent = reopened.app.world.get::<ParentEntity>(child).unwrap().0;
        assert_eq!(reopened.settings(), &authored);
        step(&mut reopened);
        step(&mut reopened);
        check_motion(&reopened, child, [0.229595, 0.182862, 1.836763, 1.462894]);
        transform_parent(&mut reopened, parent);
        step(&mut reopened);
        // Frequency2 reference from the fixed-step noise fixture, transformed only for Local.
        let expected = match space {
            ParticleSimulationSpace::Local => [2.534086, -0.990656, -2.264414, 4.401218],
            ParticleSimulationSpace::World => [0.504672, 0.465914, 2.200609, 2.264414],
        };
        check_motion(&reopened, child, expected);
        reopened.state.exit_play_mode(&mut reopened.app);
        assert_eq!(reopened.settings(), &authored);
    }
}

#[test]
fn motion_start_size_rgba_validate_and_filter_geometry() {
    for (size, alpha) in [("64", "1"), ("64", "0"), ("0", "1")] {
        let mut editor = Editor::new();
        let entity = editor.attach_fixture(single());
        editor.click("Particle2DFoldAppearance");
        let visible = size != "0" && alpha != "0";
        if visible {
            reject(&mut editor, "start_size[0]", "-0.01", "start_size[0]");
            reject(&mut editor, "start_size[1]", "64.1", "start_size[1]");
            reject(&mut editor, "start_size[0]", "1", "start_size[1]");
            for (i, bad) in ["-0.01", "1.01", "NaN", "2"].into_iter().enumerate() {
                let field = format!("start_color[{i}]");
                reject(&mut editor, &field, bad, &field);
            }
        }
        pair(&mut editor, "start_size", size, size);
        let history = editor.history();
        for (i, channel) in ["0", "0.25", "1", alpha].into_iter().enumerate() {
            editor.type_field(&format!("start_color[{i}]"), channel);
        }
        assert_eq!(editor.settings().start_color, [1.0; 4]);
        editor.key(KeyCode::Enter);
        assert_eq!(editor.history(), (history.0 + 1, 0));
        let color = [0.0, 0.25, 1.0, alpha.parse::<f32>().unwrap()];
        assert_eq!(editor.settings().start_color, color);
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(editor.settings().start_color, [1.0; 4]);
        editor.state.redo(&mut editor.app).unwrap();
        step(&mut editor);
        let sim = editor.app.world.resource::<ParticleRuntime2D>().simulation();
        assert_eq!(sim.stats(entity.to_bits()).unwrap().alive, 1);
        let quads = sim.quads(entity.to_bits());
        assert_eq!(quads.len(), usize::from(visible));
        if visible {
            assert_eq!(quads[0].color, color);
            assert_eq!(quads[0].edge_x.length(), 64.0);
            assert_eq!(quads[0].edge_y.length(), 64.0);
        }
    }
}
