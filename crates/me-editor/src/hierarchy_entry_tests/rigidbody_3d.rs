use super::*;
use me_physics::{BodyKind, Collider3D, HingeJoint3D, PhysicsWorld3D, RigidBody3D};

fn create(editor: &mut Editor, control: &str) -> Entity {
    let before = editor.history();
    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    let branch = editor.branch(&menu, "go-3d");
    editor.click(&branch, control, MouseButton::Left);
    assert_eq!(editor.history(), before + 1, "{control}");
    editor.selected()
}

fn inspector_click(editor: &mut Editor, id: &str) {
    let mut tree = editor.tree();
    let bounds = find_rect(&tree, "InspectorBody").unwrap();
    let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("Inspector control {id} is missing"));
    if rect.y < bounds.y || rect.y + rect.height > bounds.y + bounds.height {
        editor.state.insp_scroll = (editor.state.insp_scroll + rect.y - bounds.y - bounds.height * 0.5).max(0.0);
        tree = editor.tree();
    }
    editor.click(&tree, id, MouseButton::Left);
}

fn fields(editor: &mut Editor, edits: &[(&str, &str)]) {
    let before = editor.history();
    for &(id, value) in edits {
        inspector_click(editor, id);
        assert_eq!(editor.state.numeric_field.as_deref(), Some(id));
        editor.input.handle_ime_commit(value, &mut editor.state);
    }
    editor.key(KeyCode::Enter, Mods::empty());
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert_eq!(editor.history(), before + 1, "{edits:?}");
}

fn attach_kinematic(editor: &mut Editor) {
    let menu = editor.top(OpenMenu::Component, "Menu_Component");
    let branch = editor.branch(&menu, "comp-physics3d");
    editor.click(&branch, "AddComp_RigidBody", MouseButton::Left);
    inspector_click(editor, "RbKindPickBtn");
    let picker = editor.tree();
    editor.click(&picker, "RbKind_Kinematic", MouseButton::Left);
    assert_eq!(editor.app.world.get::<RigidBody3D>(editor.selected()).unwrap().kind, BodyKind::KinematicPosition);
}

fn playback(editor: &mut Editor, id: &str) {
    assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None));
}

fn text_in(tree: &UiTree, id: &str) -> String {
    let prefix = format!("{id}::");
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(&prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn rigidbody_3d_and_hinge_inspector_edits_reach_fixed_step() {
    let mut editor = Editor::new();
    let arm = create(&mut editor, "CreatePhys3dHingePendulumBtn");
    let pivot = editor.named("Hinge_Pivot_3D").unwrap();
    fields(&mut editor, &[("Input_Rb3dGravityScale", "0")]);
    fields(&mut editor, &[("Input_Rb3dAngDamp", "0.5")]);
    inspector_click(&mut editor, "Chk_Hj3dUseLimits");
    inspector_click(&mut editor, "Chk_Hj3dUseMotor");
    fields(&mut editor, &[("Input_Hj3dLimitMax", "24")]);
    fields(&mut editor, &[("Input_Hj3dMotorSpeed", "120")]);
    fields(&mut editor, &[("Input_Hj3dMotorTorque", "10")]);
    let binding = editor.app.world.get::<HingeJoint3D>(arm).unwrap().connected_body;
    let host = editor.app.world.entity_mut(arm).take::<RigidBody3D>().unwrap();
    assert!(text_in(&editor.tree(), "Lbl_Hj3dHostMissing").contains("host requires Rigidbody 3D"));
    editor.app.world.entity_mut(arm).insert(host);
    editor.app.world.get_mut::<RigidBody3D>(arm).unwrap().enabled = false;
    assert!(text_in(&editor.tree(), "Lbl_Hj3dBodyInactive").contains("host Rigidbody 3D disabled"));
    editor.app.world.get_mut::<RigidBody3D>(arm).unwrap().enabled = true;
    editor.app.world.get_mut::<RigidBody3D>(pivot).unwrap().enabled = false;
    assert!(text_in(&editor.tree(), "Lbl_Hj3dBodyInactive").contains("connected Rigidbody 3D disabled"));
    editor.app.world.get_mut::<RigidBody3D>(pivot).unwrap().enabled = true;
    editor.app.world.get_mut::<LocalTransform>(pivot).unwrap().scale[0] = 0.0;
    assert!(text_in(&editor.tree(), "Lbl_Hj3dDegenerate").contains("effective scale"));
    editor.app.world.get_mut::<LocalTransform>(pivot).unwrap().scale[0] = 1.0;

    playback(&mut editor, "PlayButton");
    playback(&mut editor, "PauseButton");
    let physics = editor.app.world.resource::<PhysicsWorld3D>();
    let arm_body = &physics.rigid_body_set[physics.body_handle(arm).unwrap()];
    assert_eq!((arm_body.gravity_scale(), arm_body.angular_damping()), (0.0, 0.5));
    let initial_angle = physics.hinge_angle_deg(arm).unwrap();
    editor.app.tick_edit_only();
    assert_eq!(editor.app.world.resource::<PhysicsWorld3D>().hinge_angle_deg(arm), Some(initial_angle));
    assert!(text_in(&editor.tree(), "Phys3dPaused").contains("Step advances"));
    assert!(text_in(&editor.tree(), "Lbl_J3dTelemetry").starts_with("Active"));
    for _ in 0..60 { playback(&mut editor, "StepButton"); }
    let angle = editor.app.world.resource::<PhysicsWorld3D>().hinge_angle_deg(arm).unwrap();
    assert!((angle - 24.0).abs() < 1.0, "hinge stopped at {angle}°");
    assert!(text_in(&editor.tree(), "Lbl_J3dTelemetry").contains("[AT MAX LIMIT]"));

    editor.app.world.entity_mut(pivot).insert(SceneActive(false));
    playback(&mut editor, "StepButton");
    assert_eq!(editor.app.world.get::<HingeJoint3D>(arm).unwrap().connected_body, binding);
    assert_eq!(text_in(&editor.tree(), "Lbl_J3dTelemetry"), "Paused");
    assert!(text_in(&editor.tree(), "Lbl_Hj3dBodyInactive").contains("connected body is inactive"));
    editor.app.world.get_mut::<SceneActive>(pivot).unwrap().0 = true;
    playback(&mut editor, "StepButton");
    assert!(text_in(&editor.tree(), "Lbl_J3dTelemetry").starts_with("Active"));
    assert!(!has(&editor.tree(), "Lbl_Hj3dBodyInactive"));
}

#[test]
fn rigidbody_3d_menu_presets_inspector_history_and_archives() {
    let mut editor = Editor::new();
    let floor = create(&mut editor, "CreatePhys3dStaticFloorBtn");
    let floor_body = RigidBody3D { kind: BodyKind::Fixed, ..Default::default() };
    assert_eq!(editor.app.world.get::<RigidBody3D>(floor), Some(&floor_body));
    assert_eq!(editor.app.world.get::<LocalTransform>(floor).unwrap().scale, [10.0, 1.0, 10.0]);
    let sensor = create(&mut editor, "CreatePhys3dTriggerZoneBtn");
    assert!(editor.app.world.get::<RigidBody3D>(sensor).is_none());
    let sensor_collider = *editor.app.world.get::<Collider3D>(sensor).unwrap();
    assert!(sensor_collider.is_sensor);
    assert!(!has(&editor.tree(), "Fold_RigidBody"));
    let actor = create(&mut editor, "CreatePhys3dDynBoxBtn");
    fields(&mut editor, &[("Input_Rb3dGravityScale", "-0.5")]);
    fields(&mut editor, &[("Input_Rb3dLinDamp", "0.25")]);
    fields(&mut editor, &[("Input_Rb3dAngDamp", "0.125")]);
    fields(&mut editor, &[("Input_Rb3dLinVelX", "1.25"), ("Input_Rb3dLinVelY", "-2.5"), ("Input_Rb3dLinVelZ", "3.75")]);
    fields(&mut editor, &[("Input_Rb3dAngVelX", "-1"), ("Input_Rb3dAngVelY", "2"), ("Input_Rb3dAngVelZ", "-3")]);
    for id in ["Chk_Rb3dLockRotX", "Chk_Rb3dLockRotZ", "Chk_Rb3dCcd", "Chk_Rb3dAllowSleep", "Chk_Rb3dEnabled"] {
        inspector_click(&mut editor, id);
    }
    let authored = RigidBody3D {
        enabled: false, kind: BodyKind::Dynamic, gravity_scale: -0.5,
        linear_damping: 0.25, angular_damping: 0.125,
        linear_velocity: [1.25, -2.5, 3.75], angular_velocity: [-1.0, 2.0, -3.0],
        lock_rotation: [true, false, true], ccd_enabled: true, can_sleep: false,
    };
    assert_eq!(editor.app.world.get::<RigidBody3D>(actor), Some(&authored));
    editor.undo();
    assert_eq!(editor.app.world.get::<RigidBody3D>(actor), Some(&RigidBody3D { enabled: true, ..authored }));
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    assert_eq!(editor.app.world.get::<RigidBody3D>(actor), Some(&authored));

    editor.select(Some(sensor));
    attach_kinematic(&mut editor);
    fields(&mut editor, &[("Input_Rb3dLinVelX", "-2"), ("Input_Rb3dLinVelZ", "1.5")]);
    let mover = RigidBody3D { kind: BodyKind::KinematicPosition, linear_velocity: [-2.0, 0.0, 1.5], ..Default::default() };
    let scene = me_scene::capture_scene_document(&mut editor.app.world, "Physics presets");
    let folder = editor._project.path();
    let ron = folder.join("presets.mscene.ron");
    let binary = folder.join("presets.mscene.bin");
    me_scene::save_scene_ron(&ron, &scene).unwrap();
    me_scene::save_scene_bin(&binary, &scene).unwrap();
    for reopened in [me_scene::load_scene_ron(&ron).unwrap(), me_scene::load_scene_bin(&binary).unwrap()] {
        let mut world = me_ecs::World::new();
        me_scene::format::try_restore_scene_snapshot(&mut world, &reopened).unwrap();
        let mut bodies = world.query::<(&SceneName, &RigidBody3D, &Collider3D)>();
        let actors: Vec<_> = bodies.iter(&world).collect();
        for (name, body, collider) in [
            ("Physics Dynamic Box", authored, Collider3D::default()),
            ("Physics Static Floor", floor_body, Collider3D::default()),
            ("Physics Trigger Zone 3D", mover, sensor_collider),
        ] {
            let matches: Vec<_> = actors.iter().filter(|(n, _, _)| n.0 == name).collect();
            assert_eq!(matches.len(), 1, "{name}");
            assert_eq!((matches[0].1, matches[0].2), (&body, &collider), "{name}");
        }
    }
}

#[test]
fn rigidbody_3d_play_pause_small_kinematic_motion_and_stop() {
    let mut editor = Editor::new();
    let actor = create(&mut editor, "CreatePhys3dDynBoxBtn");
    fields(&mut editor, &[("Input_Rb3dLinVelX", "2")]);
    fields(&mut editor, &[("Input_Rb3dGravityScale", "2")]);
    let floor = create(&mut editor, "CreatePhys3dStaticFloorBtn");
    let mover = create(&mut editor, "CreatePhys3dTriggerZoneBtn");
    attach_kinematic(&mut editor);
    fields(&mut editor, &[("Input_Rb3dLinVelZ", "0.000002")]);
    fields(&mut editor, &[("Input_Rb3dAngVelX", "3")]);
    inspector_click(&mut editor, "Chk_Rb3dLockRotX");
    let pose = |editor: &Editor, entity| *editor.app.world.get::<LocalTransform>(entity).unwrap();
    let before = [actor, floor, mover].map(|entity| pose(&editor, entity));
    let history = editor.history();
    editor.select(Some(actor));
    playback(&mut editor, "PlayButton");
    assert!(editor.state.is_playing);
    let play_history = editor.history();
    playback(&mut editor, "PauseButton");
    assert!(editor.state.is_paused);
    let dt = editor.app.world.resource::<me_app::Time>().fixed_dt;
    for _ in 0..12 { playback(&mut editor, "StepButton"); }
    let elapsed = dt * 12.0;
    let dynamic_position = pose(&editor, actor).translation_vec();
    assert!((dynamic_position.x - before[0].translation[0] - 2.0 * elapsed).abs() < 1e-4);
    assert!(dynamic_position.y < before[0].translation[1]);
    assert_eq!(pose(&editor, floor), before[1]);
    let result = pose(&editor, mover);
    let expected_travel = 0.000002 * elapsed;
    let runtime = editor.app.world.resource::<PhysicsWorld3D>();
    let actual = &runtime.rigid_body_set[runtime.body_handle(mover).unwrap()];
    assert!((actual.position().translation.z - before[2].translation[2] - expected_travel).abs() < 1e-9);
    assert!((result.translation[2] - before[2].translation[2] - expected_travel).abs() <= 1e-7);
    assert_eq!((result.translation[1], result.rotation), (before[2].translation[1], before[2].rotation));
    let dynamic = &runtime.rigid_body_set[runtime.body_handle(actor).unwrap()];
    let [x, y, z] = dynamic.linvel().to_array();
    assert!((y + 2.0 * 9.81 * elapsed).abs() < 0.01, "actual vertical velocity {y}");
    let expected = format!("Linear velocity: [{x:.3}, {y:.3}, {z:.3}] m/s");
    let tree = editor.tree();
    assert_eq!(text_in(&tree, "Phys3dRuntimeTelemetry::linear"), expected);
    assert!(text_in(&tree, "Phys3dRuntimeTelemetry::mass").contains("Awake"));
    let paused = [actor, floor, mover].map(|entity| pose(&editor, entity));
    editor.app.tick_edit_only();
    assert_eq!([actor, floor, mover].map(|entity| pose(&editor, entity)), paused);
    assert_eq!(editor.history(), play_history);
    playback(&mut editor, "StopButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    for (name, original) in ["Physics Dynamic Box", "Physics Static Floor", "Physics Trigger Zone 3D"].into_iter().zip(before) {
        let restored = editor.named(name).unwrap();
        assert_eq!(pose(&editor, restored), original);
    }
    assert!(editor.app.world.resource::<PhysicsWorld3D>().rigid_body_set.is_empty());
    assert_eq!(editor.history(), history);
    editor.undo();
    let restored = editor.named("Physics Trigger Zone 3D").unwrap();
    assert_eq!(editor.app.world.get::<RigidBody3D>(restored).unwrap().lock_rotation, [false; 3]);
}
