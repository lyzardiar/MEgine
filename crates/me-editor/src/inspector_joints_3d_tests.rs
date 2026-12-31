//! Unit tests for extended 3D joint authoring (Distance, Spring, Prismatic).

use super::*;
use super::super::{joint_tool, verification::layout};
use me_ecs::LocalTransform;
use me_physics::JointSpringModel;
use me_scene::TransactionLog;

fn edit_field(state: &mut EditorState, app: &mut App, name: &str, text: &str) {
    assert!(begin(name, state, app), "failed to begin {name}");
    state.numeric_draft = text.into();
    assert!(commit_field(state, app, true), "failed to commit {name}");
}

#[test]
fn add_undo_redo_and_remove_extended_3d_joints() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();

    let cases = [
        ("AddComp_DistanceJoint3D", "Menu_Dj3d", "Btn_Dj3dRemove", JointKind3D::Distance),
        ("AddComp_SpringJoint3D", "Menu_Sj3d", "Btn_Sj3dRemove", JointKind3D::Spring),
        ("AddComp_PrismaticJoint3D", "Menu_Pj3d", "Btn_Pj3dRemove", JointKind3D::Prismatic),
    ];

    for (add_id, menu_id, remove_id, kind) in cases {
        let entity = app.world.spawn(LocalTransform::IDENTITY).id();
        state.select_entity(Some(entity), &app);
        let before = app.world.resource::<TransactionLog>().undo_len();
        assert!(command(add_id, &mut state, &mut app));
        assert!(Joint::read(&app.world, entity, kind).is_some());
        assert!(app.world.get::<RigidBody3D>(entity).is_some());
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);

        // Removing RigidBody3D must keep the 3D physics Inspector visible for repair/removal.
        app.world.entity_mut(entity).remove::<RigidBody3D>();
        assert!(super::super::has_physics(&app.world, entity));
        app.world.entity_mut(entity).insert(RigidBody3D::default());

        state.undo(&mut app).expect("undo add joint");
        assert!(Joint::read(&app.world, entity, kind).is_none());
        assert!(app.world.get::<RigidBody3D>(entity).is_none());

        state.redo(&mut app).expect("redo add joint");
        assert!(Joint::read(&app.world, entity, kind).is_some());

        assert!(command(menu_id, &mut state, &mut app));
        assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
        assert_eq!(state.canvas_picker.as_deref(), Some(menu_id));
        assert!(command(remove_id, &mut state, &mut app));
        assert!(Joint::read(&app.world, entity, kind).is_none());
    }
}

#[test]
fn bind_toggle_and_validate_extended_3d_joint_fields() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let target = app.world.spawn((
        SceneName("AnchorBody".into()),
        LocalTransform::from_translation(Vec3::new(3.0, 0.0, 0.0)),
        RigidBody3D::default(),
    )).id();
    let owner = app.world.spawn((
        SceneName("MoverBody".into()),
        LocalTransform::IDENTITY,
        RigidBody3D::default(),
    )).id();
    state.select_entity(Some(owner), &app);

    assert!(command("AddComp_DistanceJoint3D", &mut state, &mut app));
    assert!(command("AddComp_SpringJoint3D", &mut state, &mut app));
    assert!(command("AddComp_PrismaticJoint3D", &mut state, &mut app));

    picker::bind(&mut app, &mut state, owner, JointKind3D::Distance, Some(target));
    picker::bind(&mut app, &mut state, owner, JointKind3D::Spring, Some(target));
    picker::bind(&mut app, &mut state, owner, JointKind3D::Prismatic, Some(target));

    let dj = app.world.get::<DistanceJoint3D>(owner).unwrap();
    assert!((dj.distance - 3.0).abs() < 1e-4, "auto distance should capture 3.0 m, got {}", dj.distance);
    let sj = app.world.get::<SpringJoint3D>(owner).unwrap();
    assert!((sj.rest_length - 3.0).abs() < 1e-4, "auto rest length should capture 3.0 m, got {}", sj.rest_length);

    // Distance toggles and negative rejection
    assert!(command("Chk_Dj3dAutoDist", &mut state, &mut app));
    assert!(!app.world.get::<DistanceJoint3D>(owner).unwrap().auto_configure_distance);
    assert!(command("Chk_Dj3dMaxOnly", &mut state, &mut app));
    assert!(app.world.get::<DistanceJoint3D>(owner).unwrap().max_distance_only);
    edit_field(&mut state, &mut app, "Input_Dj3dDistance", "-2.5");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Distance must be ≥ 0 m"));
    assert!((app.world.get::<DistanceJoint3D>(owner).unwrap().distance - 3.0).abs() < 1e-4);
    edit_field(&mut state, &mut app, "Input_Dj3dDistance", "4.5");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    assert!((app.world.get::<DistanceJoint3D>(owner).unwrap().distance - 4.5).abs() < 1e-4);

    // Spring toggles, model switch, and negative rejection
    assert!(command("Chk_Sj3dAutoDist", &mut state, &mut app));
    assert!(command("Btn_Sj3dSpringModel", &mut state, &mut app));
    assert_eq!(app.world.get::<SpringJoint3D>(owner).unwrap().spring_model, JointSpringModel::AccelerationBased);
    edit_field(&mut state, &mut app, "Input_Sj3dStiffness", "-10");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Stiffness must be ≥ 0"));
    edit_field(&mut state, &mut app, "Input_Sj3dStiffness", "250");
    assert!((app.world.get::<SpringJoint3D>(owner).unwrap().stiffness - 250.0).abs() < 1e-4);

    // Prismatic limits (> 180 m allowed) and motor max force validation
    assert!(command("Chk_Pj3dUseLimits", &mut state, &mut app));
    edit_field(&mut state, &mut app, "Input_Pj3dLimitMax", "250.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    assert!((app.world.get::<PrismaticJoint3D>(owner).unwrap().limits.max_distance - 250.0).abs() < 1e-4);
    edit_field(&mut state, &mut app, "Input_Pj3dLimitMin", "-220.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    assert!((app.world.get::<PrismaticJoint3D>(owner).unwrap().limits.min_distance + 220.0).abs() < 1e-4);

    assert!(command("Chk_Pj3dUseMotor", &mut state, &mut app));
    edit_field(&mut state, &mut app, "Input_Pj3dMotorForce", "-1.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Max Force must be ≥ 0 N"));
    edit_field(&mut state, &mut app, "Input_Pj3dMotorForce", "500.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    assert!((app.world.get::<PrismaticJoint3D>(owner).unwrap().motor.max_force - 500.0).abs() < 1e-4);
}

#[test]
fn inspector_and_gizmo_outlines_render_all_five_3d_joints() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let target = app.world.spawn((
        SceneName("Support".into()),
        LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0)),
        RigidBody3D::default(),
    )).id();
    let owner = app.world.spawn((
        SceneName("AllJoints".into()),
        LocalTransform::IDENTITY,
        RigidBody3D::default(),
    )).id();
    state.select_entity(Some(owner), &app);

    for add in [
        "AddComp_FixedJoint3D",
        "AddComp_HingeJoint3D",
        "AddComp_DistanceJoint3D",
        "AddComp_SpringJoint3D",
        "AddComp_PrismaticJoint3D",
    ] {
        assert!(command(add, &mut state, &mut app));
    }
    for kind in KINDS {
        picker::bind(&mut app, &mut state, owner, kind, Some(target));
    }
    assert!(command("Chk_Pj3dUseLimits", &mut state, &mut app));
    assert!(command("Chk_Hj3dUseLimits", &mut state, &mut app));

    let tree = layout(&app, &state, false);
    for id in [
        "Fold_FixedJoint3D",
        "Fold_HingeJoint3D",
        "Fold_DistanceJoint3D",
        "Fold_SpringJoint3D",
        "Fold_PrismaticJoint3D",
        "Chk_Dj3dAutoDist",
        "Chk_Dj3dMaxOnly",
        "Chk_Sj3dAutoDist",
        "Btn_Sj3dSpringModel",
        "Chk_Pj3dUseLimits",
        "Chk_Pj3dUseMotor",
        "Lbl_Pj3dWorldAxis",
    ] {
        assert!(crate::workspace::find_rect(&tree, id).is_some(), "missing Inspector control {id}");
    }

    state.scene_is_2d = false;
    state.scene_is_iso = false;
    let lines = joint_tool::outlines(&app, &state);
    assert!(!lines.is_empty(), "expected 3D gizmo outlines for all 5 joints");
}
