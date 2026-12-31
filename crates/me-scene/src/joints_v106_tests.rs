//! Schema v106 tests for extended 2D and 3D joints (Distance, Spring, Prismatic).

use crate::format::{
    SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin,
    encode_scene_bin, restore_scene_snapshot,
};
use crate::prefab_diff::PrefabFieldValue;
use crate::record_keys::{assign_document_ids, record_id};
use crate::{
    CanvasComponentEdit, EntityRecord, Joint3DEdit, PrefabAsset, PrefabInstanceNode,
    PrefabSourceRef, SCENE_SCHEMA_VERSION as ROOT_SCHEMA_VERSION, SceneName, SceneOp, SceneSubtree,
    TransactionBatch, TransactionLog, TxError, instantiate_linked_prefab, scene_preorder,
    scene_record_id,
};
use bevy_ecs::prelude::*;
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, SiblingIndex};
use me_physics::{
    DistanceJoint2D, DistanceJoint3D, JointLinearLimits2D, JointLinearLimits3D,
    JointLinearMotor2D, JointLinearMotor3D, JointSpringModel, PrismaticJoint2D, PrismaticJoint3D,
    RigidBody2D, RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding, SpringJoint2D,
    SpringJoint3D,
};
use std::collections::BTreeSet;

fn spawn_entity(world: &mut World, name: &str, sibling: u32, parent: Option<Entity>) -> Entity {
    let mut e = world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, SiblingIndex(sibling)));
    if let Some(parent) = parent { e.insert(ParentEntity(parent)); }
    e.id()
}

fn binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: record_id(world, entity) }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: "v106 joint test".into(), ops }
}

fn sample_distance_2d(connected_body: RuntimeBodyBinding) -> DistanceJoint2D {
    DistanceJoint2D {
        enabled: true, connected_body, collide_connected: true,
        auto_configure_connected_anchor: false, local_anchor_a: [0.25, -0.5],
        local_anchor_b: [-0.75, 1.25], auto_configure_distance: false,
        distance: 3.5, max_distance_only: true,
    }
}

fn sample_spring_2d(connected_body: RuntimeBodyBinding) -> SpringJoint2D {
    SpringJoint2D {
        enabled: true, connected_body, collide_connected: false,
        auto_configure_connected_anchor: false, local_anchor_a: [0.5, 0.25],
        local_anchor_b: [-0.25, -0.5], auto_configure_distance: false,
        rest_length: 2.25, stiffness: 180.0, damping: 14.5,
        spring_model: JointSpringModel::AccelerationBased,
    }
}

fn sample_prismatic_2d(connected_body: RuntimeBodyBinding) -> PrismaticJoint2D {
    PrismaticJoint2D {
        enabled: true, connected_body, collide_connected: true,
        auto_configure_connected_anchor: false, local_anchor_a: [1.0, 0.0],
        local_anchor_b: [0.0, 1.0], local_axis: [0.0, 1.0], reference_angle_deg: 22.5,
        use_limits: true, limits: JointLinearLimits2D { min_distance: -2.0, max_distance: 4.0 },
        use_motor: true, motor: JointLinearMotor2D { target_speed: 3.5, max_force: 450.0 },
    }
}

fn sample_distance_3d(connected_body: RuntimeBodyBinding) -> DistanceJoint3D {
    DistanceJoint3D {
        enabled: true, connected_body, collide_connected: true,
        auto_configure_connected_anchor: false, local_anchor_a: [0.1, 0.2, 0.3],
        local_anchor_b: [-0.4, 0.5, -0.6], auto_configure_distance: false,
        distance: 4.75, max_distance_only: true,
    }
}

fn sample_spring_3d(connected_body: RuntimeBodyBinding) -> SpringJoint3D {
    SpringJoint3D {
        enabled: true, connected_body, collide_connected: false,
        auto_configure_connected_anchor: false, local_anchor_a: [0.2, -0.3, 0.4],
        local_anchor_b: [-0.1, 0.2, -0.3], auto_configure_distance: false,
        rest_length: 3.0, stiffness: 240.0, damping: 18.0,
        spring_model: JointSpringModel::AccelerationBased,
    }
}

fn sample_prismatic_3d(connected_body: RuntimeBodyBinding) -> PrismaticJoint3D {
    PrismaticJoint3D {
        enabled: true, connected_body, collide_connected: true,
        auto_configure_connected_anchor: false, local_anchor_a: [1.0, 0.0, 0.5],
        local_anchor_b: [0.0, 1.0, -0.5], local_axis_a: [0.0, 1.0, 0.0],
        local_axis_b: [0.0, 0.0, 1.0], reference_angle_deg: -15.0,
        use_limits: true, limits: JointLinearLimits3D { min_distance: -1.5, max_distance: 3.5 },
        use_motor: true, motor: JointLinearMotor3D { target_speed: -2.0, max_force: 600.0 },
    }
}

#[test]
fn v106_ron_and_binary_roundtrip_for_all_six_joints() {
    assert_eq!(SCENE_SCHEMA_VERSION, crate::SCENE_SCHEMA_VERSION);
    assert_eq!(ROOT_SCHEMA_VERSION, SCENE_SCHEMA_VERSION);
    assert_eq!(SCENE_BIN_MAGIC, format!("MSCEN{SCENE_SCHEMA_VERSION}").as_bytes());

    let mut world = World::new();
    let owner = spawn_entity(&mut world, "Owner", 0, None);
    let target = spawn_entity(&mut world, "Target", 1, None);
    world.entity_mut(owner).insert((RigidBody2D::default(), RigidBody3D::default()));
    world.entity_mut(target).insert((RigidBody2D::default(), RigidBody3D::default()));
    assign_document_ids(&mut world);

    let target_binding = binding(&world, target);
    let target_id = record_id(&world, target);
    let (d2, s2, p2) = (sample_distance_2d(target_binding), sample_spring_2d(target_binding), sample_prismatic_2d(target_binding));
    let (d3, s3, p3) = (sample_distance_3d(target_binding), sample_spring_3d(target_binding), sample_prismatic_3d(target_binding));
    world.entity_mut(owner).insert((d2, s2, p2, d3, s3, p3));

    let doc = capture_scene_document(&mut world, "JointsV106");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);

    let bin_bytes = encode_scene_bin(&doc).expect("encode current scene binary");
    assert!(bin_bytes.starts_with(SCENE_BIN_MAGIC));
    let from_bin = decode_scene_bin(&bin_bytes).expect("decode current scene binary");
    assert_eq!(from_bin, doc);

    #[cfg(feature = "ron-format")]
    let roundtripped = {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("serialize v106 RON");
        let from_ron = crate::format::decode_scene_ron(&ron_text).expect("decode v106 RON");
        assert_eq!(from_ron, doc);
        from_ron
    };
    #[cfg(not(feature = "ron-format"))]
    let roundtripped = from_bin;

    let mut restored_world = World::new();
    let ids = restore_scene_snapshot(&mut restored_world, &roundtripped);
    let ro = ids[&record_id(&world, owner)];
    let rt = ids[&target_id];
    let expected = RuntimeBodyBinding::Entity { entity: rt, stable_id: target_id };

    assert_eq!(restored_world.get::<DistanceJoint2D>(ro), Some(&DistanceJoint2D { connected_body: expected, ..d2 }));
    assert_eq!(restored_world.get::<SpringJoint2D>(ro), Some(&SpringJoint2D { connected_body: expected, ..s2 }));
    assert_eq!(restored_world.get::<PrismaticJoint2D>(ro), Some(&PrismaticJoint2D { connected_body: expected, ..p2 }));
    assert_eq!(restored_world.get::<DistanceJoint3D>(ro), Some(&DistanceJoint3D { connected_body: expected, ..d3 }));
    assert_eq!(restored_world.get::<SpringJoint3D>(ro), Some(&SpringJoint3D { connected_body: expected, ..s3 }));
    assert_eq!(restored_world.get::<PrismaticJoint3D>(ro), Some(&PrismaticJoint3D { connected_body: expected, ..p3 }));
}

#[test]
fn v106_transactions_undo_redo_and_self_connection_rejection() {
    let mut world = World::new();
    let owner = spawn_entity(&mut world, "Owner", 0, None);
    let target = spawn_entity(&mut world, "Target", 1, None);
    world.entity_mut(target).insert((RigidBody2D::default(), RigidBody3D::default()));
    assign_document_ids(&mut world);

    let owner_binding = binding(&world, owner);
    let target_binding = binding(&world, target);
    let mut log = TransactionLog::default();

    for edit in [
        Joint3DEdit::Distance(Some(sample_distance_3d(owner_binding))),
        Joint3DEdit::Spring(Some(sample_spring_3d(owner_binding))),
        Joint3DEdit::Prismatic(Some(sample_prismatic_3d(owner_binding))),
    ] {
        let err = log.apply(&mut world, batch(vec![SceneOp::EditJoint3D { entity_bits: owner.to_bits(), edit }]))
            .expect_err("self-connection should fail");
        assert!(matches!(err, TxError::InvalidJointSelfConnection));
    }
    assert!(world.get::<RigidBody3D>(owner).is_none());

    let (d2, s2, p2) = (sample_distance_2d(target_binding), sample_spring_2d(target_binding), sample_prismatic_2d(target_binding));
    let (d3, s3, p3) = (sample_distance_3d(target_binding), sample_spring_3d(target_binding), sample_prismatic_3d(target_binding));
    let bits = owner.to_bits();
    let c2d = |c| SceneOp::SetCanvasComponent { entity_bits: bits, component: Box::new(c) };
    let c3d = |edit| SceneOp::EditJoint3D { entity_bits: bits, edit };

    log.apply(&mut world, batch(vec![
        c2d(CanvasComponentEdit::DistanceJoint2D(Some(d2))),
        c2d(CanvasComponentEdit::SpringJoint2D(Some(s2))),
        c2d(CanvasComponentEdit::PrismaticJoint2D(Some(p2))),
        c3d(Joint3DEdit::Distance(Some(d3))),
        c3d(Joint3DEdit::Spring(Some(s3))),
        c3d(Joint3DEdit::Prismatic(Some(p3))),
    ])).expect("apply extended joints");

    assert!(world.get::<RigidBody2D>(owner).is_some());
    assert!(world.get::<RigidBody3D>(owner).is_some());
    assert_eq!(world.get::<DistanceJoint2D>(owner), Some(&d2));
    assert_eq!(world.get::<SpringJoint2D>(owner), Some(&s2));
    assert_eq!(world.get::<PrismaticJoint2D>(owner), Some(&p2));
    assert_eq!(world.get::<DistanceJoint3D>(owner), Some(&d3));
    assert_eq!(world.get::<SpringJoint3D>(owner), Some(&s3));
    assert_eq!(world.get::<PrismaticJoint3D>(owner), Some(&p3));

    log.undo(&mut world).expect("undo add joints");
    assert!(world.get::<RigidBody2D>(owner).is_none());
    assert!(world.get::<RigidBody3D>(owner).is_none());
    assert!(world.get::<DistanceJoint2D>(owner).is_none());
    assert!(world.get::<SpringJoint2D>(owner).is_none());
    assert!(world.get::<PrismaticJoint2D>(owner).is_none());
    assert!(world.get::<DistanceJoint3D>(owner).is_none());
    assert!(world.get::<SpringJoint3D>(owner).is_none());
    assert!(world.get::<PrismaticJoint3D>(owner).is_none());

    log.redo(&mut world).expect("redo add joints");
    assert_eq!(world.get::<DistanceJoint2D>(owner), Some(&d2));
    assert_eq!(world.get::<SpringJoint3D>(owner), Some(&s3));

    let edited_d2 = DistanceJoint2D { distance: 9.0, ..d2 };
    let edited_p3 = PrismaticJoint3D { reference_angle_deg: 45.0, ..p3 };
    log.apply(&mut world, batch(vec![
        c2d(CanvasComponentEdit::DistanceJoint2D(Some(edited_d2))),
        c3d(Joint3DEdit::Prismatic(Some(edited_p3))),
    ])).expect("edit joints");
    assert_eq!(world.get::<DistanceJoint2D>(owner).unwrap().distance, 9.0);
    assert_eq!(world.get::<PrismaticJoint3D>(owner).unwrap().reference_angle_deg, 45.0);

    log.apply(&mut world, batch(vec![
        c2d(CanvasComponentEdit::DistanceJoint2D(None)),
        c3d(Joint3DEdit::Prismatic(None)),
    ])).expect("remove joints");
    assert!(world.get::<DistanceJoint2D>(owner).is_none());
    assert!(world.get::<PrismaticJoint3D>(owner).is_none());

    log.undo(&mut world).expect("undo remove joints");
    assert_eq!(world.get::<DistanceJoint2D>(owner), Some(&edited_d2));
    assert_eq!(world.get::<PrismaticJoint3D>(owner), Some(&edited_p3));
}

#[test]
fn v106_delete_restore_and_clone_subtree_rebind_extended_joints() {
    let mut world = World::new();
    let root = spawn_entity(&mut world, "Root", 0, None);
    let internal = spawn_entity(&mut world, "Internal", 0, Some(root));
    let external = spawn_entity(&mut world, "External", 1, None);
    world.entity_mut(internal).insert((RigidBody2D::default(), RigidBody3D::default()));
    world.entity_mut(external).insert((RigidBody2D::default(), RigidBody3D::default()));
    assign_document_ids(&mut world);

    let (internal_id, external_id) = (record_id(&world, internal), record_id(&world, external));
    let (ib, eb) = (binding(&world, internal), binding(&world, external));
    world.entity_mut(root).insert((
        sample_distance_2d(ib), sample_spring_2d(eb), sample_prismatic_2d(ib),
        sample_distance_3d(ib), sample_spring_3d(eb), sample_prismatic_3d(ib),
    ));

    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: internal.to_bits() }])).expect("despawn");
    assert_eq!(world.get::<DistanceJoint2D>(root).unwrap().connected_body, RuntimeBodyBinding::Missing(internal_id));
    assert_eq!(world.get::<PrismaticJoint2D>(root).unwrap().connected_body, RuntimeBodyBinding::Missing(internal_id));
    assert_eq!(world.get::<DistanceJoint3D>(root).unwrap().connected_body, RuntimeBodyBinding::Missing(internal_id));
    assert_eq!(world.get::<PrismaticJoint3D>(root).unwrap().connected_body, RuntimeBodyBinding::Missing(internal_id));
    assert_eq!(world.get::<SpringJoint2D>(root).unwrap().connected_body, eb);
    assert_eq!(world.get::<SpringJoint3D>(root).unwrap().connected_body, eb);

    log.undo(&mut world).expect("undo despawn");
    let restored = world.query::<(Entity, &SceneRecordId)>().iter(&world)
        .find_map(|(e, id)| (id.0 == internal_id).then_some(e)).expect("restored internal entity");
    let rb = RuntimeBodyBinding::Entity { entity: restored, stable_id: internal_id };
    assert_eq!(world.get::<DistanceJoint2D>(root).unwrap().connected_body, rb);
    assert_eq!(world.get::<PrismaticJoint2D>(root).unwrap().connected_body, rb);
    assert_eq!(world.get::<DistanceJoint3D>(root).unwrap().connected_body, rb);
    assert_eq!(world.get::<PrismaticJoint3D>(root).unwrap().connected_body, rb);

    let subtree = SceneSubtree::capture_selection(&mut world, &[root]).expect("capture subtree");
    let (_, copied) = log.apply(&mut world, batch(vec![SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [3.0, 0.0, 0.0],
    }])).expect("paste subtree");
    let (cr, ci) = (copied[0], copied[1]);
    let cib = binding(&world, ci);
    let eeb = RuntimeBodyBinding::Entity { entity: external, stable_id: external_id };
    assert_eq!(world.get::<DistanceJoint2D>(cr).unwrap().connected_body, cib);
    assert_eq!(world.get::<PrismaticJoint2D>(cr).unwrap().connected_body, cib);
    assert_eq!(world.get::<DistanceJoint3D>(cr).unwrap().connected_body, cib);
    assert_eq!(world.get::<PrismaticJoint3D>(cr).unwrap().connected_body, cib);
    assert_eq!(world.get::<SpringJoint2D>(cr).unwrap().connected_body, eeb);
    assert_eq!(world.get::<SpringJoint3D>(cr).unwrap().connected_body, eeb);
    assert!(scene_preorder(&mut world).contains(&cr));
}

#[cfg(feature = "ron-format")]
#[test]
fn v106_prefab_diff_and_override_for_extended_joints() {
    let record = |id: u64, name: &str, fields: &str| -> EntityRecord {
        ron::from_str(&format!(
            r#"(stable_id: {id}, name: "{name}", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields})"#
        )).unwrap()
    };
    let prefab = PrefabAsset {
        schema_version: SCENE_SCHEMA_VERSION,
        name: "ExtendedJointsPrefab".into(),
        entities: vec![
            record(
                10, "Owner",
                "rigid_body_2d: Some(()), rigid_body_3d: Some(()), \
                 distance_joint_2d: Some((connected_body: Entity(11), distance: 2.0)), \
                 spring_joint_2d: Some((connected_body: Entity(11), rest_length: 1.5, stiffness: 50.0, damping: 5.0)), \
                 prismatic_joint_2d: Some((connected_body: Entity(11), use_limits: true, use_motor: true)), \
                 distance_joint_3d: Some((connected_body: Entity(11), distance: 3.0)), \
                 spring_joint_3d: Some((connected_body: Entity(11), rest_length: 2.0, stiffness: 75.0, damping: 8.0)), \
                 prismatic_joint_3d: Some((connected_body: Entity(11), use_limits: true, use_motor: true))",
            ),
            record(11, "Target", "parent_id: Some(10), rigid_body_2d: Some(()), rigid_body_3d: Some(())"),
        ],
    };

    let source = PrefabSourceRef { guid: None, path: "assets/ExtendedJoints.prefab.ron".into() };
    let mut world = World::new();
    let a = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::NEG_X).unwrap();
    let b = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    let (owner, peer) = (a[0], b[0]);
    let self_id = scene_record_id(&world, owner).unwrap();
    let op = |entity: Entity, key: &str, val: PrefabFieldValue| SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(), field_key: key.into(), value: Some(val),
    };

    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![
        op(owner, "distance_joint_2d.distance", PrefabFieldValue::new(&5.0f32).unwrap()),
        op(owner, "spring_joint_2d.stiffness", PrefabFieldValue::new(&120.0f32).unwrap()),
        op(owner, "prismatic_joint_2d.reference_angle_deg", PrefabFieldValue::new(&30.0f32).unwrap()),
        op(owner, "distance_joint_3d.distance", PrefabFieldValue::new(&6.5f32).unwrap()),
        op(owner, "spring_joint_3d.damping", PrefabFieldValue::new(&20.0f32).unwrap()),
        op(owner, "prismatic_joint_3d.reference_angle_deg", PrefabFieldValue::new(&-12.5f32).unwrap()),
    ])).expect("apply prefab field overrides");

    let expected = BTreeSet::from([
        "distance_joint_2d.distance".to_owned(),
        "spring_joint_2d.stiffness".to_owned(),
        "prismatic_joint_2d.reference_angle_deg".to_owned(),
        "distance_joint_3d.distance".to_owned(),
        "spring_joint_3d.damping".to_owned(),
        "prismatic_joint_3d.reference_angle_deg".to_owned(),
    ]);
    assert_eq!(&world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields, &expected);
    assert!(world.get::<PrefabInstanceNode>(peer).unwrap().overridden_fields.is_empty());
    assert_eq!(world.get::<DistanceJoint2D>(owner).unwrap().distance, 5.0);
    assert_eq!(world.get::<SpringJoint2D>(owner).unwrap().stiffness, 120.0);
    assert_eq!(world.get::<PrismaticJoint2D>(owner).unwrap().reference_angle_deg, 30.0);
    assert_eq!(world.get::<DistanceJoint3D>(owner).unwrap().distance, 6.5);
    assert_eq!(world.get::<SpringJoint3D>(owner).unwrap().damping, 20.0);
    assert_eq!(world.get::<PrismaticJoint3D>(owner).unwrap().reference_angle_deg, -12.5);

    let self_bind = PrefabFieldValue::new(&SerializedBodyBinding::Entity(self_id)).unwrap();
    for bad in [
        op(owner, "distance_joint_2d.connected_body", self_bind.clone()),
        op(owner, "spring_joint_3d.connected_body", self_bind),
        op(owner, "distance_joint_2d.distance", PrefabFieldValue::new(&-1.0f32).unwrap()),
        op(owner, "spring_joint_2d.stiffness", PrefabFieldValue::new(&-5.0f32).unwrap()),
        op(owner, "prismatic_joint_2d.local_axis", PrefabFieldValue::new(&[0.0f32, 0.0f32]).unwrap()),
        op(owner, "prismatic_joint_3d.limits", PrefabFieldValue::new(&JointLinearLimits3D { min_distance: 2.0, max_distance: -2.0 }).unwrap()),
        op(owner, "prismatic_joint_3d.motor", PrefabFieldValue::new(&JointLinearMotor3D { target_speed: 1.0, max_force: -10.0 }).unwrap()),
    ] {
        assert!(log.apply(&mut world, batch(vec![bad])).is_err());
    }

    log.apply(&mut world, batch(vec![SceneOp::RevertPrefabComponent {
        entity_bits: owner.to_bits(), component_key: "distance_joint_2d".into(),
    }])).expect("revert distance_joint_2d");
    assert_eq!(world.get::<DistanceJoint2D>(owner).unwrap().distance, 2.0);
    assert!(!world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains("distance_joint_2d.distance"));
}
