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

#[test]
fn configurable_joint_3d_add_edit_validate_undo_redo_gizmo_search_and_prefab() {
    use me_physics::JointMotion3D;
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let target = app.world.spawn((
        SceneName("AnchorCfg".into()),
        LocalTransform::from_translation(Vec3::new(2.0, 0.0, 0.0)),
        RigidBody3D::default(),
    )).id();
    let owner = app.world.spawn((
        SceneName("MoverCfg".into()),
        LocalTransform::IDENTITY,
        RigidBody3D::default(),
    )).id();
    state.select_entity(Some(owner), &app);

    assert!(command("AddComp_ConfigurableJoint3D", &mut state, &mut app));
    assert!(app.world.get::<ConfigurableJoint3D>(owner).is_some());
    picker::bind(&mut app, &mut state, owner, JointKind3D::Configurable, Some(target));

    // Motion cycle: Free -> Limited -> Locked -> Free
    assert!(command("Btn_Cfg3DMotionX", &mut state, &mut app));
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().x_motion, JointMotion3D::Limited);
    assert!(command("Btn_Cfg3DAngMotionY", &mut state, &mut app));
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().angular_y_motion, JointMotion3D::Limited);

    // Valid & invalid linear limits
    edit_field(&mut state, &mut app, "Input_Cfg3DLinLimitXMax", "3.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    edit_field(&mut state, &mut app, "Input_Cfg3DLinLimitXMin", "5.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Linear limit Min must be ≤ Max"));
    assert!((app.world.get::<ConfigurableJoint3D>(owner).unwrap().linear_limit_x.min + 1.0).abs() < 1e-4);

    // Valid & invalid angular limits
    edit_field(&mut state, &mut app, "Input_Cfg3DAngLimitYMax", "200.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Enter an angle from -180° to 180°"));
    edit_field(&mut state, &mut app, "Input_Cfg3DAngLimitYMin", "60.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Angular limit Min must be ≤ Max"));
    edit_field(&mut state, &mut app, "Input_Cfg3DAngLimitYMax", "90.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);

    // Drive edits, spring model toggle, and negative validation
    assert!(command("Btn_Cfg3DDriveXModel", &mut state, &mut app));
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().x_drive.model, JointSpringModel::AccelerationBased);
    edit_field(&mut state, &mut app, "Input_Cfg3DDriveXStiff", "-5.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Drive Stiffness must be ≥ 0"));
    edit_field(&mut state, &mut app, "Input_Cfg3DDriveXStiff", "120.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    edit_field(&mut state, &mut app, "Input_Cfg3DDriveXDamp", "-1.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Drive Damping must be ≥ 0"));
    edit_field(&mut state, &mut app, "Input_Cfg3DDriveXMaxForce", "-1.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Drive Max Force must be ≥ 0"));

    // Softness & break thresholds validation
    edit_field(&mut state, &mut app, "Input_Cfg3DLimitStiff", "-2.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Limit Stiffness must be ≥ 0"));
    edit_field(&mut state, &mut app, "Input_Cfg3DBreakForce", "-10.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Break Force must be ≥ 0"));
    edit_field(&mut state, &mut app, "Input_Cfg3DBreakForce", "500.0");
    assert_eq!(state.physics_3d_ui.joints.error, None);
    edit_field(&mut state, &mut app, "Input_Cfg3DBreakTorque", "NaN");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Enter a finite number"));

    // Undo / Redo round-trip on BreakForce
    state.undo(&mut app).expect("undo break force");
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().break_force, 0.0);
    state.redo(&mut app).expect("redo break force");
    assert!((app.world.get::<ConfigurableJoint3D>(owner).unwrap().break_force - 500.0).abs() < 1e-4);

    // Degenerate collinear axis rejection
    edit_field(&mut state, &mut app, "Input_Cfg3DAxisA_Y", "1.0");
    edit_field(&mut state, &mut app, "Input_Cfg3DAxisA_X", "0.0");
    assert_eq!(state.physics_3d_ui.joints.error, Some("Primary and secondary axes A must be non-zero and non-collinear"));

    // Editing _Y and _Z components updates Y and Z (NOT X!) on AxisA, SecAxisA, and TargetPos
    let cfg_before = *app.world.get::<ConfigurableJoint3D>(owner).unwrap();
    edit_field(&mut state, &mut app, "Input_Cfg3DAxisA_Y", "0.25");
    edit_field(&mut state, &mut app, "Input_Cfg3DAxisA_Z", "0.75");
    let cfg_after = *app.world.get::<ConfigurableJoint3D>(owner).unwrap();
    assert_eq!(cfg_after.local_axis_a[0], cfg_before.local_axis_a[0]);
    assert!((cfg_after.local_axis_a[1] - 0.25).abs() < 1e-4);
    assert!((cfg_after.local_axis_a[2] - 0.75).abs() < 1e-4);

    let cfg_before = cfg_after;
    edit_field(&mut state, &mut app, "Input_Cfg3DSecAxisA_Y", "0.8");
    edit_field(&mut state, &mut app, "Input_Cfg3DSecAxisA_Z", "0.6");
    let cfg_after = *app.world.get::<ConfigurableJoint3D>(owner).unwrap();
    assert_eq!(cfg_after.local_secondary_axis_a[0], cfg_before.local_secondary_axis_a[0]);
    assert!((cfg_after.local_secondary_axis_a[1] - 0.8).abs() < 1e-4);
    assert!((cfg_after.local_secondary_axis_a[2] - 0.6).abs() < 1e-4);

    edit_field(&mut state, &mut app, "Input_Cfg3DTargetPos_X", "1.5");
    edit_field(&mut state, &mut app, "Input_Cfg3DTargetPos_Y", "2.5");
    edit_field(&mut state, &mut app, "Input_Cfg3DTargetPos_Z", "-3.5");
    let cfg_after = *app.world.get::<ConfigurableJoint3D>(owner).unwrap();
    assert!((cfg_after.target_position[0] - 1.5).abs() < 1e-4);
    assert!((cfg_after.target_position[1] - 2.5).abs() < 1e-4);
    assert!((cfg_after.target_position[2] + 3.5).abs() < 1e-4);

    // Inspector & Gizmo rendering
    let tree = layout(&app, &state, false);
    for id in [
        "Fold_ConfigurableJoint3D",
        "Btn_Cfg3DMotionX",
        "Input_Cfg3DLinLimitXMin",
        "Input_Cfg3DAngLimitYMin",
        "Input_Cfg3DDriveXStiff",
        "Btn_Cfg3DDriveXModel",
        "Input_Cfg3DBreakForce",
    ] {
        assert!(crate::workspace::find_rect(&tree, id).is_some(), "missing Inspector control {id}");
    }
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    let lines = joint_tool::outlines(&app, &state);
    assert!(!lines.is_empty(), "expected 3D gizmo outlines for ConfigurableJoint3D");

    // Motion continues cycling Limited -> Locked -> Free
    assert!(command("Btn_Cfg3DMotionX", &mut state, &mut app));
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().x_motion, JointMotion3D::Locked);
    assert!(command("Btn_Cfg3DMotionX", &mut state, &mut app));
    assert_eq!(app.world.get::<ConfigurableJoint3D>(owner).unwrap().x_motion, JointMotion3D::Free);

    // Hierarchy component search match
    state.hierarchy_search = "t:ConfigurableJoint3D".into();
    let hits = crate::panels::hierarchy_search::entities(&mut app, &state);
    assert!(hits.contains(&owner), "hierarchy search should match ConfigurableJoint3D");

    // Prefab override anchor check
    let controls = crate::inspector_panel::prefab::field_controls_for_test("configurable_joint_3d.x_drive", owner);
    assert!(controls.contains(&"Input_Cfg3DDriveXStiff".to_owned()));
}

#[test]
fn configurable_joint_3d_bind_rotated_body_b_keeps_axes_non_collinear() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let target_b = app.world.spawn((
        SceneName("RotatedB".into()),
        LocalTransform {
            translation: [2.0, 0.0, 0.0],
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
            scale: [1.0; 3],
            ..LocalTransform::IDENTITY
        },
        RigidBody3D::default(),
    )).id();
    let owner = app.world.spawn((
        SceneName("OwnerCfg".into()),
        LocalTransform::IDENTITY,
        RigidBody3D::default(),
    )).id();
    state.select_entity(Some(owner), &app);
    assert!(command("AddComp_ConfigurableJoint3D", &mut state, &mut app));
    picker::bind(&mut app, &mut state, owner, JointKind3D::Configurable, Some(target_b));

    let j = app.world.get::<ConfigurableJoint3D>(owner).unwrap();
    assert_eq!(target(j.connected_body), Some(target_b));
    assert!(
        me_physics::validate_configurable_axes(j.local_axis_b, j.local_secondary_axis_b),
        "expected non-collinear axes B after 90° Z bind, got primary={:?} secondary={:?}",
        j.local_axis_b,
        j.local_secondary_axis_b,
    );
    // Owner frame X=(1,0,0) -> B local (0,-1,0); Owner frame Y=(0,1,0) -> B local (1,0,0)
    assert!((Vec3::from_array(j.local_axis_b) - Vec3::NEG_Y).length() < 1e-4);
    assert!((Vec3::from_array(j.local_secondary_axis_b) - Vec3::X).length() < 1e-4);

    // Inspector UI must NOT emit Lbl_Cfg3DBadAxesB while auto-configure is enabled
    let tree = layout(&app, &state, false);
    assert!(crate::workspace::find_rect(&tree, "Lbl_Cfg3DBadAxesB").is_none());
}

#[test]
fn extended_joints_prefab_direct_marking_list_apply_and_component_scope_guards() {
    use crate::inspector_panel::prefab::{component_scope_for_test, marks_control_directly_for_test, supports_list_apply_for_test};

    for field in [
        "configurable_joint_3d.enabled",
        "configurable_joint_3d.x_drive",
        "configurable_joint_3d.local_axis_a",
        "distance_joint_2d.distance",
        "spring_joint_2d.stiffness",
        "prismatic_joint_2d.limits",
        "distance_joint_3d.distance",
        "spring_joint_3d.stiffness",
        "prismatic_joint_3d.limits",
    ] {
        assert!(marks_control_directly_for_test(field), "{field} must mark control directly");
        assert!(supports_list_apply_for_test(field), "{field} must support list apply");
    }

    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((SceneName("OwnerJ".into()), LocalTransform::IDENTITY, RigidBody3D::default())).id();
    let other = app.world.spawn((SceneName("OtherJ".into()), LocalTransform::IDENTITY, RigidBody3D::default())).id();
    state.select_entity(Some(owner), &app);
    assert!(command("AddComp_ConfigurableJoint3D", &mut state, &mut app));

    let ext_keys = [
        "distance_joint_2d",
        "spring_joint_2d",
        "prismatic_joint_2d",
        "distance_joint_3d",
        "spring_joint_3d",
        "prismatic_joint_3d",
        "configurable_joint_3d",
    ];

    // Without a matching menu owner, CanvasPicker and CompContext must block every extended joint scope.
    for menu in [OpenMenu::CanvasPicker, OpenMenu::CompContext] {
        state.open_menu = menu;
        state.component_menu_owner = None;
        for key in ext_keys {
            assert!(component_scope_for_test(&app, &state, owner, key).is_none(), "{key} must be blocked on {menu:?} without owner");
        }
    }

    // With Menu_Cfg3D open on owner: unlocked owner passes, mismatched entity and Play Mode lock are blocked.
    state.open_menu = OpenMenu::None;
    assert!(command("Menu_Cfg3D", &mut state, &mut app));
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert!(component_scope_for_test(&app, &state, owner, "configurable_joint_3d").is_some());
    assert!(component_scope_for_test(&app, &state, other, "configurable_joint_3d").is_none());

    state.is_playing = true;
    for key in ext_keys {
        assert!(component_scope_for_test(&app, &state, owner, key).is_none(), "{key} must be blocked while playing");
    }
}
