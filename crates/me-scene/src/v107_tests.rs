//! Schema v107 tests for ConfigurableJoint3D, SubStateMachine3D, multi-bone rig constraints,
//! and physics-backed 3D foot grounding IK.

use crate::format::{
    SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, SerializedAnimatorController, capture_scene_document,
    decode_scene_bin, encode_scene_bin, restore_scene_snapshot,
};
use crate::record_keys::{assign_document_ids, record_id, scene_record_id};
use crate::rig_3d::{
    RIG_CONSTRAINTS_FIELD, RIG_FOOT_IK_FIELD, RigAimConstraint3D, RigConstraint3D,
    RigFootChain3D, RigFootGroundingIk3D, RigJointRef3D, RigParentConstraint3D,
    RigPositionConstraint3D, RigRotationConstraint3D, RigTwoBoneIk3D, SerializedRig3D,
};
#[cfg(feature = "ron-format")]
use crate::prefab_diff::PrefabFieldValue;
#[cfg(feature = "ron-format")]
use crate::{EntityRecord, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, instantiate_linked_prefab};
use crate::{Joint3DEdit, SceneName, SceneOp, TransactionBatch, TransactionLog};
use bevy_ecs::prelude::*;
use me_anim::controller::{
    AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode,
    GraphEdge3D, GraphEntry3D, GraphGroup3D, GraphLeaf3D, GraphScope3D, GraphSource3D,
    GraphTarget3D, SubStateMachine2D, SubStateMachine3D,
};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_physics::{
    ConfigurableJoint3D, JointAngularLimit3D, JointDrive3D, JointLinearLimit3D, JointMotion3D,
    JointSpringModel, RigidBody3D, RuntimeBodyBinding,
};
use me_render::SkinnedMesh3D;

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: "v107 test".into(), ops }
}

fn jref(path: &[&str]) -> RigJointRef3D {
    RigJointRef3D { path: path.iter().map(|s| (*s).into()).collect() }
}

fn spawn_named(world: &mut World, name: &str) -> Entity {
    world
        .spawn((
            SceneName(name.into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id()
}

fn sample_configurable_3d(connected_body: RuntimeBodyBinding) -> ConfigurableJoint3D {
    ConfigurableJoint3D {
        enabled: true,
        connected_body,
        collide_connected: true,
        auto_configure_connected_anchor: false,
        local_anchor_a: [0.1, 0.2, 0.3],
        local_anchor_b: [-0.1, 0.0, 0.2],
        local_axis_a: [1.0, 0.0, 0.0],
        local_secondary_axis_a: [0.0, 1.0, 0.0],
        local_axis_b: [0.0, 1.0, 0.0],
        local_secondary_axis_b: [0.0, 0.0, 1.0],
        x_motion: JointMotion3D::Limited,
        y_motion: JointMotion3D::Locked,
        z_motion: JointMotion3D::Free,
        angular_x_motion: JointMotion3D::Limited,
        angular_y_motion: JointMotion3D::Locked,
        angular_z_motion: JointMotion3D::Free,
        linear_limit_x: JointLinearLimit3D { min: -0.5, max: 1.5 },
        linear_limit_y: JointLinearLimit3D { min: -0.2, max: 0.2 },
        linear_limit_z: JointLinearLimit3D { min: -1.0, max: 1.0 },
        angular_limit_x: JointAngularLimit3D { min_deg: -60.0, max_deg: 45.0 },
        angular_limit_y: JointAngularLimit3D { min_deg: -15.0, max_deg: 15.0 },
        angular_limit_z: JointAngularLimit3D { min_deg: -90.0, max_deg: 90.0 },
        target_position: [0.2, 0.0, -0.1],
        target_velocity: [0.5, 0.0, 0.0],
        target_rotation_deg: [10.0, -5.0, 0.0],
        target_angular_velocity_deg: [0.0, 15.0, 0.0],
        x_drive: JointDrive3D { stiffness: 120.0, damping: 12.0, max_force: 500.0, model: JointSpringModel::ForceBased },
        angular_x_drive: JointDrive3D { stiffness: 40.0, damping: 4.0, max_force: 200.0, model: JointSpringModel::AccelerationBased },
        limit_stiffness: 25.0,
        limit_damping: 2.5,
        break_force: 1000.0,
        break_torque: 500.0,
        ..Default::default()
    }
}

fn sample_ssm_3d() -> SubStateMachine3D {
    SubStateMachine3D {
        next_id: 5,
        root_entry: Some(GraphEntry3D::Leaf(1)),
        groups: vec![GraphGroup3D {
            id: 2,
            name: "Combat".into(),
            parent: GraphScope3D::Root,
            position: [120.0, 40.0],
            entry_pos: [10.0, 10.0],
            exit_pos: [240.0, 80.0],
            any_state_pos: [10.0, 80.0],
            default_entry: Some(GraphEntry3D::Leaf(3)),
        }],
        leaves: vec![
            GraphLeaf3D { id: 1, state: "Idle".into(), scope: GraphScope3D::Root },
            GraphLeaf3D { id: 3, state: "Slash".into(), scope: GraphScope3D::Group(2) },
        ],
        edges: vec![GraphEdge3D {
            id: 4,
            source: GraphSource3D::Leaf(1),
            target: GraphTarget3D::GroupEntry(2),
            duration: 0.2,
            has_exit_time: false,
            exit_time: 0.0,
            condition: None,
        }],
    }
}

fn sample_controller_v107() -> AnimatorController {
    let idle = AnimatorStateNode::empty("Idle".into(), [0.0, 0.0]);
    let slash = AnimatorStateNode::empty("Slash".into(), [120.0, 0.0]);
    let layer_ssm = sample_ssm_3d();
    AnimatorController {
        controller_name: "HeroV107".into(),
        entry_pos: [0.0; 2],
        any_state_pos: [0.0; 2],
        exit_pos: [0.0; 2],
        default_state: "Idle".into(),
        states: vec![idle.clone(), slash.clone()],
        transitions: Vec::new(),
        parameters: vec![AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.0) }],
        sub_state_machine_2d: None,
        override_layer_2d: None,
        sub_state_machine_3d: Some(sample_ssm_3d()),
        layers_3d: vec![AnimatorLayer3D {
            name: "Upper".into(),
            default_state: "Idle".into(),
            states: vec![idle, slash],
            sub_state_machine_3d: Some(layer_ssm),
            ..Default::default()
        }],
        current_state: "Idle".into(),
        state_time: 0.0,
        normalized_time: 0.0,
        active_transition: None,
        base_y: None,
        last_bob_y: 0.0,
        precise_state_time: 0.0,
    }
}

fn sample_rig_v107() -> SerializedRig3D {
    SerializedRig3D {
        constraints: vec![
            RigConstraint3D::TwoBoneIk(RigTwoBoneIk3D {
                enabled: true,
                root: jref(&["Root"]),
                mid: jref(&["Root", "Mid"]),
                tip: jref(&["Root", "Mid", "Tip"]),
                target: [0.5, 1.0, 0.2],
                pole: [0.0, 0.0, 1.0],
                weight: 0.8,
            }),
            RigConstraint3D::Aim(RigAimConstraint3D {
                enabled: true,
                joint: jref(&["Root", "Head"]),
                local_axis: [0.0, 0.0, 1.0],
                target: [1.0, 1.5, 2.0],
                weight: 0.6,
            }),
            RigConstraint3D::Parent(RigParentConstraint3D {
                enabled: true,
                joint: jref(&["Root", "Weapon"]),
                source_joint: jref(&["Root", "Hand"]),
                affect_translation: true,
                affect_rotation: true,
                translation_offset: [0.1, 0.0, 0.0],
                rotation_offset_deg: [0.0, 90.0, 0.0],
                weight: 1.0,
            }),
            RigConstraint3D::Rotation(RigRotationConstraint3D {
                enabled: true,
                joint: jref(&["Root", "Twist"]),
                source_joint: jref(&["Root", "Hand"]),
                offset_deg: [0.0, 0.0, 15.0],
                weight: 0.5,
            }),
            RigConstraint3D::Position(RigPositionConstraint3D {
                enabled: true,
                joint: jref(&["Root", "Holster"]),
                source_joint: jref(&["Root", "Pelvis"]),
                offset: [0.2, -0.1, 0.0],
                weight: 0.75,
            }),
        ],
        foot_ik: Some(RigFootGroundingIk3D {
            pelvis: jref(&["Root", "Pelvis"]),
            feet: vec![RigFootChain3D {
                name: "Left".into(),
                hip: jref(&["Root", "Pelvis", "L_Hip"]),
                knee: jref(&["Root", "Pelvis", "L_Hip", "L_Knee"]),
                ankle: jref(&["Root", "Pelvis", "L_Hip", "L_Knee", "L_Ankle"]),
                toe: Some(jref(&["Root", "Pelvis", "L_Hip", "L_Knee", "L_Ankle", "L_Toe"])),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn v107_binary_and_ron_roundtrip_all_new_features() {
    assert!(SCENE_SCHEMA_VERSION >= 107);
    assert!(SCENE_BIN_MAGIC.starts_with(b"MSCEN"));

    let mut world = World::new();
    let owner = spawn_named(&mut world, "Owner");
    let target = spawn_named(&mut world, "Target");
    world.entity_mut(owner).insert((
        RigidBody3D::default(),
        SkinnedMesh3D { model_path: "assets/hero.glb".into(), ..Default::default() },
    ));
    world.entity_mut(target).insert(RigidBody3D::default());
    assign_document_ids(&mut world);

    let target_id = record_id(&world, target);
    let joint = sample_configurable_3d(RuntimeBodyBinding::Entity { entity: target, stable_id: target_id });
    let controller = sample_controller_v107();
    let rig = sample_rig_v107();

    world.entity_mut(owner).insert((joint, controller.clone(), rig.clone()));

    let doc = capture_scene_document(&mut world, "V107");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);

    let bin = encode_scene_bin(&doc).expect("encode scene bin");
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    let from_bin = decode_scene_bin(&bin).expect("decode MSCEN107");
    assert_eq!(from_bin, doc);

    #[cfg(feature = "ron-format")]
    let roundtripped = {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode v107 RON");
        let from_ron = crate::format::decode_scene_ron(&ron_text).expect("decode v107 RON");
        assert_eq!(from_ron, doc);
        from_ron
    };
    #[cfg(not(feature = "ron-format"))]
    let roundtripped = from_bin;

    let mut restored = World::new();
    let ids = restore_scene_snapshot(&mut restored, &roundtripped);
    let ro = ids[&record_id(&world, owner)];
    let rt = ids[&target_id];
    let expected_binding = RuntimeBodyBinding::Entity { entity: rt, stable_id: target_id };

    assert_eq!(
        restored.get::<ConfigurableJoint3D>(ro),
        Some(&ConfigurableJoint3D { connected_body: expected_binding, ..joint })
    );
    assert_eq!(restored.get::<AnimatorController>(ro), Some(&controller));
    assert_eq!(restored.get::<SerializedRig3D>(ro), Some(&rig));

    // Also verify invalid SerializedAnimatorController with 2D subgraph + sub_state_machine_3d is rejected.
    let mut bad_ctrl = SerializedAnimatorController::from(&controller);
    bad_ctrl.sub_state_machine_2d = Some(SubStateMachine2D {
        next_id: 1,
        root_entry: None,
        groups: Vec::new(),
        leaves: Vec::new(),
        edges: Vec::new(),
    });
    assert!(bad_ctrl.validate_motion_3d().is_err());
}

#[test]
fn v107_configurable_joint_transaction_undo_redo_and_validation() {
    let mut world = World::new();
    let owner = spawn_named(&mut world, "Owner");
    let target = spawn_named(&mut world, "Target");
    world.entity_mut(target).insert(RigidBody3D::default());
    assign_document_ids(&mut world);

    let owner_id = record_id(&world, owner);
    let target_id = record_id(&world, target);
    let valid = sample_configurable_3d(RuntimeBodyBinding::Entity { entity: target, stable_id: target_id });
    let mut log = TransactionLog::default();

    // Reject self-connection, collinear axes, inverted limits, out-of-range angular limits, negative break force.
    let self_joint = ConfigurableJoint3D { connected_body: RuntimeBodyBinding::Entity { entity: owner, stable_id: owner_id }, ..valid };
    let bad_axes = ConfigurableJoint3D { local_axis_a: [1.0, 0.0, 0.0], local_secondary_axis_a: [2.0, 0.0, 0.0], ..valid };
    let bad_lin = ConfigurableJoint3D { linear_limit_x: JointLinearLimit3D { min: 2.0, max: -1.0 }, ..valid };
    let bad_ang = ConfigurableJoint3D { angular_limit_y: JointAngularLimit3D { min_deg: -200.0, max_deg: 45.0 }, ..valid };
    let bad_break = ConfigurableJoint3D { break_force: -5.0, ..valid };
    let bad_drive = ConfigurableJoint3D { x_drive: JointDrive3D { stiffness: -1.0, ..Default::default() }, ..valid };

    for bad in [self_joint, bad_axes, bad_lin, bad_ang, bad_break, bad_drive] {
        let op = SceneOp::EditJoint3D { entity_bits: owner.to_bits(), edit: Joint3DEdit::Configurable(Some(bad)) };
        assert!(log.apply(&mut world, batch(vec![op])).is_err());
    }

    log.apply(&mut world, batch(vec![SceneOp::EditJoint3D {
        entity_bits: owner.to_bits(),
        edit: Joint3DEdit::Configurable(Some(valid)),
    }])).expect("apply valid configurable joint");
    assert_eq!(world.get::<ConfigurableJoint3D>(owner), Some(&valid));

    log.undo(&mut world).expect("undo add configurable joint");
    assert!(world.get::<ConfigurableJoint3D>(owner).is_none());

    log.redo(&mut world).expect("redo add configurable joint");
    assert_eq!(world.get::<ConfigurableJoint3D>(owner), Some(&valid));
}

#[test]
fn v107_rig_constraints_and_foot_ik_transaction_and_validation() {
    let mut world = World::new();
    let entity = spawn_named(&mut world, "Character");
    world.entity_mut(entity).insert(SkinnedMesh3D { model_path: "assets/char.glb".into(), ..Default::default() });
    let rig = sample_rig_v107();
    let set = |value: Option<SerializedRig3D>| SceneOp::SetRig3D {
        entity_bits: entity.to_bits(),
        value: value.map(Box::new),
    };
    let mut log = TransactionLog::default();

    // Reject invalid weights, self-source constraint, zero aim axis, negative ray distance, excessive tilt.
    let mut bad_weight = rig.clone();
    bad_weight.foot_ik.as_mut().unwrap().weight = 1.5;
    let mut bad_self = rig.clone();
    bad_self.constraints[2] = RigConstraint3D::Position(RigPositionConstraint3D {
        enabled: true, joint: jref(&["Root", "A"]), source_joint: jref(&["Root", "A"]), offset: [0.0; 3], weight: 1.0,
    });
    let mut bad_axis = rig.clone();
    bad_axis.constraints[1] = RigConstraint3D::Aim(RigAimConstraint3D {
        enabled: true, joint: jref(&["Root", "Head"]), local_axis: [0.0; 3], target: [0.0, 1.0, 0.0], weight: 1.0,
    });
    let mut bad_ray = rig.clone();
    bad_ray.foot_ik.as_mut().unwrap().ray_distance = 0.0;
    let mut bad_tilt = rig.clone();
    bad_tilt.foot_ik.as_mut().unwrap().max_foot_tilt_deg = 95.0;

    for bad in [bad_weight, bad_self, bad_axis, bad_ray, bad_tilt] {
        assert!(log.apply(&mut world, batch(vec![set(Some(bad))])).is_err());
    }

    log.apply(&mut world, batch(vec![set(Some(rig.clone()))])).expect("apply valid v107 rig");
    assert_eq!(world.get::<SerializedRig3D>(entity), Some(&rig));

    log.undo(&mut world).expect("undo rig");
    assert!(world.get::<SerializedRig3D>(entity).is_none());

    log.redo(&mut world).expect("redo rig");
    assert_eq!(world.get::<SerializedRig3D>(entity), Some(&rig));
}

#[cfg(feature = "ron-format")]
#[test]
fn v107_prefab_diff_and_variant_schema() {
    use crate::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantError, PrefabVariantOp};
    let record = |id: u64, name: &str, fields: &str| -> EntityRecord {
        ron::from_str(&format!(
            r#"(stable_id: {id}, name: "{name}", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields})"#
        )).unwrap()
    };
    let prefab = PrefabAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name: "V107Prefab".into(),
        entities: vec![
            record(
                10,
                "Actor",
                r#"rigid_body_3d: Some(()), configurable_joint_3d: Some((connected_body: Entity(11), break_force: 100.0)), skinned_mesh_3d: Some((model_path: "assets/char.glb")), rig_3d: Some(())"#,
            ),
            record(11, "Anchor", "parent_id: Some(10), rigid_body_3d: Some(())"),
        ],
    };
    let source = PrefabSourceRef { guid: None, path: "assets/V107.prefab.ron".into() };
    let mut world = World::new();
    let actor = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let rig = sample_rig_v107();

    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![
        SceneOp::SetPrefabField {
            entity_bits: actor.to_bits(),
            field_key: "configurable_joint_3d.break_force".into(),
            value: Some(PrefabFieldValue::new(&250.0f32).unwrap()),
        },
        SceneOp::SetPrefabField {
            entity_bits: actor.to_bits(),
            field_key: RIG_CONSTRAINTS_FIELD.into(),
            value: Some(PrefabFieldValue::new(&rig.constraints).unwrap()),
        },
        SceneOp::SetPrefabField {
            entity_bits: actor.to_bits(),
            field_key: RIG_FOOT_IK_FIELD.into(),
            value: Some(PrefabFieldValue::new(&rig.foot_ik).unwrap()),
        },
    ])).expect("apply v107 prefab overrides");

    let overrides = &world.get::<PrefabInstanceNode>(actor).unwrap().overridden_fields;
    assert!(overrides.contains("configurable_joint_3d.break_force"));
    assert!(overrides.contains(RIG_CONSTRAINTS_FIELD));
    assert!(overrides.contains(RIG_FOOT_IK_FIELD));
    assert_eq!(world.get::<ConfigurableJoint3D>(actor).unwrap().break_force, 250.0);
    assert_eq!(world.get::<SerializedRig3D>(actor).unwrap().constraints, rig.constraints);
    assert_eq!(world.get::<SerializedRig3D>(actor).unwrap().foot_ik, rig.foot_ik);
    assert!(scene_record_id(&world, actor).is_some());

    // Variants reject legacy schema versions and persist at the current schema version.
    let legacy = PrefabVariantDocument {
        schema_version: 106,
        name: "Variant".into(),
        base: source.clone(),
        patches: Vec::new(),
    };
    assert!(matches!(legacy.to_ron(), Err(PrefabVariantError::UnsupportedVersion(106))));
    for (key, value) in [
        ("configurable_joint_3d.break_force", PrefabFieldValue::new(&250.0f32).unwrap()),
        (RIG_CONSTRAINTS_FIELD, PrefabFieldValue::new(&rig.constraints).unwrap()),
        (RIG_FOOT_IK_FIELD, PrefabFieldValue::new(&rig.foot_ik).unwrap()),
    ] {
        let mut doc = PrefabVariantDocument {
            schema_version: PREFAB_VARIANT_SCHEMA_VERSION,
            name: "Variant".into(),
            base: source.clone(),
            patches: Vec::new(),
        };
        let op = PrefabVariantOp::set(&value).unwrap();
        doc.set_patch(10, &key.parse().unwrap(), Some(op)).unwrap();
        let saved = PrefabVariantDocument::from_ron(&doc.to_ron().unwrap()).unwrap();
        assert_eq!(saved.schema_version, PREFAB_VARIANT_SCHEMA_VERSION, "key {key} should stay at current variant schema");
    }
}

#[cfg(all(feature = "physics-3d", feature = "animation"))]
#[test]
fn v107_foot_grounding_system_raycasts_floor_and_lowers_pelvis() {
    use me_anim::{
        AnimatorStateMachine, AuthoredRigPlayback3D, FootChain3D, FootGroundingHits3D,
        FootGroundingIk3D, Joint, JointPose, Skeleton, SkinMatrices, SkinPlayback3D,
    };
    use me_app::{App, Stage};
    use me_base::Mat4;
    use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsPlugin};

    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(me_anim::AnimPlugin);
    app.add_systems(
        Stage::FixedUpdate,
        crate::skinning_3d::foot_ik::update_foot_grounding_3d_system
            .after(me_app::PhysicsFixedUpdate)
            .before(me_anim::SkinPlaybackSet3D),
    );

    // Static floor whose top surface sits at y = -0.20 (center -0.70, half-height 0.50).
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.70, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(10.0, 0.50, 10.0) }, ..Default::default() },
    ));

    let make_joint = |name: &str, parent: Option<usize>, t: Vec3| Joint {
        name: name.into(),
        parent,
        inverse_bind_matrix: Mat4::IDENTITY,
        rest_pose: JointPose { translation: t, ..Default::default() },
    };
    let skeleton = Skeleton {
        joints: vec![
            make_joint("Root", None, Vec3::ZERO),
            make_joint("Pelvis", Some(0), Vec3::new(0.0, 1.0, 0.0)),
            make_joint("L_Hip", Some(1), Vec3::new(-0.15, 0.0, 0.0)),
            make_joint("L_Knee", Some(2), Vec3::new(0.0, -0.5, 0.0)),
            make_joint("L_Ankle", Some(3), Vec3::new(0.0, -0.5, 0.0)),
        ],
    };
    let mut matrices = SkinMatrices::default();
    let rest: Vec<JointPose> = skeleton.joints.iter().map(|j| j.rest_pose).collect();
    matrices.evaluate(&skeleton, &rest);

    let rig_cfg = SerializedRig3D {
        foot_ik: Some(RigFootGroundingIk3D {
            enabled: true,
            pelvis: jref(&["Root", "Pelvis"]),
            ray_origin_offset_y: 0.5,
            ray_distance: 1.5,
            max_pelvis_drop: 0.5,
            pelvis_smooth_speed: 0.0,
            foot_smooth_speed: 0.0,
            weight: 1.0,
            feet: vec![RigFootChain3D {
                name: "Left".into(),
                hip: jref(&["Root", "Pelvis", "L_Hip"]),
                knee: jref(&["Root", "Pelvis", "L_Hip", "L_Knee"]),
                ankle: jref(&["Root", "Pelvis", "L_Hip", "L_Knee", "L_Ankle"]),
                foot_height: 0.0,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let authored = AuthoredRigPlayback3D {
        foot_grounding: Some(FootGroundingIk3D {
            enabled: true,
            pelvis: 1,
            max_pelvis_drop: 0.5,
            pelvis_smooth_speed: 0.0,
            foot_smooth_speed: 0.0,
            align_foot_rotation: true,
            max_foot_tilt_deg: 45.0,
            weight: 1.0,
            feet: vec![FootChain3D {
                hip: 2,
                knee: 3,
                ankle: 4,
                toe: None,
                pole_offset: Vec3::Z,
                foot_height: 0.0,
                foot_up_axis: Vec3::Y,
                weight: 1.0,
            }],
        }),
        ..Default::default()
    };

    let character = app.world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        skeleton,
        matrices,
        AnimatorStateMachine::new(""),
        SkinPlayback3D,
        rig_cfg,
        authored,
    )).id();

    app.tick_fixed_once();

    let hits = app.world.get::<FootGroundingHits3D>(character).expect("FootGroundingHits3D inserted");
    assert_eq!(hits.hits.len(), 1);
    assert!(hits.hits[0].grounded, "expected foot raycast to hit static floor");
    assert!((hits.hits[0].point_model.y - (-0.20)).abs() < 1e-3);

    let skin = app.world.get::<SkinMatrices>(character).unwrap();
    let pelvis_y = skin.model_space[1].w_axis.y;
    let ankle_y = skin.model_space[4].w_axis.y;
    assert!(pelvis_y < 0.99, "expected pelvis lowered from 1.0, got {pelvis_y}");
    assert!((ankle_y - (-0.20)).abs() < 0.02, "expected ankle grounded near -0.20, got {ankle_y}");
}

#[test]
fn v107_configurable_joint_incremental_validation_allows_unrelated_edits() {
    let mut world = World::new();
    let owner = spawn_named(&mut world, "Owner");
    let target = spawn_named(&mut world, "Target");
    world.entity_mut(target).insert(RigidBody3D::default());
    assign_document_ids(&mut world);
    let target_id = record_id(&world, target);
    let base = ConfigurableJoint3D {
        auto_configure_connected_anchor: true,
        local_axis_b: [1.0, 0.0, 0.0],
        local_secondary_axis_b: [2.0, 0.0, 0.0],
        z_motion: JointMotion3D::Free,
        linear_limit_z: JointLinearLimit3D { min: 2.0, max: -1.0 },
        ..sample_configurable_3d(RuntimeBodyBinding::Entity { entity: target, stable_id: target_id })
    };
    let mut log = TransactionLog::default();
    let edit = |j| SceneOp::EditJoint3D { entity_bits: owner.to_bits(), edit: Joint3DEdit::Configurable(Some(j)) };
    // Adding with auto_configure_connected_anchor=true skips axis_b check; simulate hidden inverted Free limit on disk.
    let mut valid_new = base;
    valid_new.linear_limit_z = JointLinearLimit3D { min: -1.0, max: 1.0 };
    log.apply(&mut world, batch(vec![edit(valid_new)])).expect("new with auto axis_b");
    world.entity_mut(owner).insert(base);
    // Unrelated edits (enabled, break_force, unchecking auto_configure) must succeed.
    let edited = ConfigurableJoint3D { enabled: false, break_force: 250.0, auto_configure_connected_anchor: false, ..base };
    log.apply(&mut world, batch(vec![edit(edited)])).expect("unrelated edit with hidden invalid fields");
    assert_eq!(world.get::<ConfigurableJoint3D>(owner), Some(&edited));
    // Actually editing the broken field must still be rejected.
    let bad_axis = ConfigurableJoint3D { local_axis_b: [0.0, 1.0, 0.0], local_secondary_axis_b: [0.0, 2.0, 0.0], ..edited };
    let bad_lim = ConfigurableJoint3D { linear_limit_z: JointLinearLimit3D { min: 3.0, max: -2.0 }, ..edited };
    assert!(log.apply(&mut world, batch(vec![edit(bad_axis)])).is_err());
    assert!(log.apply(&mut world, batch(vec![edit(bad_lim)])).is_err());
}
