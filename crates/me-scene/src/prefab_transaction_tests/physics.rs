use super::*;
use me_physics::{Collider2D, Collider3D, FixedJoint2D, FixedJoint3D, HingeJoint2D, HingeJoint3D, JointAngleLimits2D, JointAngleLimits3D, JointMotor2D, JointMotor3D, RuntimeBodyBinding, SerializedBodyBinding};

fn entity_binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: crate::scene_record_id(world, entity).unwrap() }
}

fn set_field(entity: Entity, key: &str, value: &impl serde::Serialize) -> SceneOp {
    SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value: Some(PrefabFieldValue::new(value).unwrap()) }
}

#[test]
fn prefab_fixed_and_hinge_2d_capture_binding_and_grouped_parameters() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Joints2D.prefab.ron".into() };
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "2D joints".into(), entities: vec![
        record(10, "Joints", "fixed_joint_2d: Some((connected_body: Entity(11))), hinge_joint_2d: Some((connected_body: Entity(11), use_limits: true, use_motor: true))"),
        record(11, "Original target", "parent_id: Some(10), sibling_index: 0, rigid_body_2d: Some(())"),
        record(12, "Local target", "parent_id: Some(10), sibling_index: 1, rigid_body_2d: Some(())"),
    ] };
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let owner = a[0];
    let original_fixed = *world.get::<FixedJoint2D>(owner).unwrap();
    let original_hinge = *world.get::<HingeJoint2D>(owner).unwrap();
    let peer_fixed = *world.get::<FixedJoint2D>(b[0]).unwrap();
    let peer_hinge = *world.get::<HingeJoint2D>(b[0]).unwrap();
    assert_eq!(original_fixed.connected_body, entity_binding(&world, a[1]));
    assert_eq!(original_hinge.connected_body, entity_binding(&world, a[1]));
    assert_eq!(peer_fixed.connected_body, entity_binding(&world, b[1]));
    let fixed = FixedJoint2D { connected_body: entity_binding(&world, a[2]), reference_angle_deg: 15.0, ..original_fixed };
    let hinge = HingeJoint2D { connected_body: entity_binding(&world, b[1]), limits: JointAngleLimits2D { min_angle_deg: -30.0, max_angle_deg: 60.0 },
        motor: JointMotor2D { target_speed_deg: 30.0, max_torque: 70.0 }, ..original_hinge };
    let all = BTreeSet::from(["fixed_joint_2d.connected_body".into(), "fixed_joint_2d.reference_angle_deg".into(), "hinge_joint_2d.connected_body".into(),
        "hinge_joint_2d.limits".into(), "hinge_joint_2d.motor".into()]);
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![edit(owner, CanvasComponentEdit::FixedJoint2D(Some(fixed))), edit(owner, CanvasComponentEdit::HingeJoint2D(Some(hinge)))])).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&hinge));
    assert_eq!(keys(&world, owner), &all);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&original_fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&original_hinge));
    assert!(keys(&world, owner).is_empty());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&hinge));
    assert_eq!(keys(&world, owner), &all);

    log.apply(&mut world, batch(vec![field(owner, "fixed_joint_2d.connected_body"), component(owner, "hinge_joint_2d")])).unwrap();
    let expected_fixed = FixedJoint2D { connected_body: original_fixed.connected_body, ..fixed };
    let remaining = BTreeSet::from(["fixed_joint_2d.reference_angle_deg".into()]);
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&expected_fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&original_hinge));
    assert_eq!(keys(&world, owner), &remaining);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&hinge));
    assert_eq!(keys(&world, owner), &all);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(owner), Some(&expected_fixed));
    assert_eq!(world.get::<HingeJoint2D>(owner), Some(&original_hinge));
    assert_eq!(keys(&world, owner), &remaining);
    assert_eq!(world.get::<FixedJoint2D>(b[0]), Some(&peer_fixed));
    assert_eq!(world.get::<HingeJoint2D>(b[0]), Some(&peer_hinge));
    assert!(keys(&world, b[0]).is_empty());
}

#[test]
fn prefab_physics_field_validation_rolls_back_other_entities_and_preserves_history() {
    let source = crate::PrefabSourceRef { guid: None, path: "assets/PhysicsFields.prefab.ron".into() };
    let mut root = record(10, "Physics", "fixed_joint_3d: Some((connected_body: Entity(11))), hinge_joint_3d: Some((connected_body: Entity(11), use_limits: true, use_motor: true))");
    root.collider_2d = Some(Collider2D::default());
    root.collider_3d = Some(Collider3D::default());
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Physics fields".into(), entities: vec![
        root, record(11, "Target", "parent_id: Some(10), rigid_body_3d: Some(())"),
    ] };
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let [owner, peer, target] = [a[0], b[0], b[1]];
    let fixed = *world.get::<FixedJoint3D>(owner).unwrap();
    let hinge = *world.get::<HingeJoint3D>(owner).unwrap();
    let collider = *world.get::<Collider3D>(owner).unwrap();
    let collider_2d = world.get::<Collider2D>(owner).unwrap().clone();
    let mut log = TransactionLog::default();
    one(&mut log, &mut world, name(target, "Redo checkpoint"));
    log.undo(&mut world).unwrap();
    let checkpoint = (log.undo_labels(), log.redo_labels());

    let self_id = crate::scene_record_id(&world, owner).unwrap();
    let invalid_cases = [
        set_field(owner, "fixed_joint_3d.connected_body", &SerializedBodyBinding::Entity(self_id)),
        set_field(owner, "collider_3d.friction", &-0.25f32),
        set_field(owner, "hinge_joint_3d.limits", &JointAngleLimits3D { min_angle_deg: 60.0, max_angle_deg: -30.0 }),
        set_field(owner, "hinge_joint_3d.motor", &JointMotor3D { target_speed_deg: 30.0, max_torque: -1.0 }),
        set_field(owner, "collider_2d.material", &(Some(me_base::AssetGuid::from_hash(b"material")), "assets/../bad.pmat2d.ron")),
    ];
    for (index, invalid) in invalid_cases.into_iter().enumerate() {
        let result = log.apply_with_follow_up(&mut world, batch(vec![name(target, "Pending change"), set_field(peer, "collider_3d.friction", &0.875f32)]), |world| {
            assert_eq!(world.get::<SceneName>(target).unwrap().0, "Pending change");
            assert_eq!(world.get::<Collider3D>(peer).unwrap().friction, 0.875);
            assert!(keys(world, peer).contains("collider_3d.friction"));
            vec![invalid]
        });
        let error = result.expect_err("invalid Prefab physics field accepted");
        assert!(matches!((index, &error),
            (0, TxError::InvalidJointSelfConnection) | (1..=3, TxError::InvalidPhysics3DField(_)) | (4, TxError::InvalidPhysicsMaterial2DPath)), "case {index}: {error}");
        assert_eq!(world.get::<SceneName>(target).unwrap().0, "Target");
        assert_eq!(world.get::<Collider3D>(peer), Some(&collider));
        assert_eq!(world.get::<Collider3D>(owner), Some(&collider));
        assert_eq!(world.get::<Collider2D>(owner), Some(&collider_2d));
        assert_eq!(world.get::<FixedJoint3D>(owner), Some(&fixed));
        assert_eq!(world.get::<HingeJoint3D>(owner), Some(&hinge));
        assert!(world.get::<crate::PhysicsMaterial2DPaths>(owner).is_none());
        assert!([owner, peer, target].iter().all(|&member| keys(&world, member).is_empty()));
        assert_eq!((log.undo_labels(), log.redo_labels()), checkpoint);
    }
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SceneName>(target).unwrap().0, "Redo checkpoint");
}

fn character_prefab() -> PrefabAsset {
    use me_physics::{BodyKind, CharacterController3D, ColliderGeometry3D, RigidBody3D};
    let mut root = record(10, "Character", "");
    root.rigid_body_3d = Some(RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() });
    root.collider_3d = Some(Collider3D::default());
    root.collider_geometry_3d = Some(ColliderGeometry3D::ConvexHull { points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] });
    root.character_controller_3d = Some(CharacterController3D::default());
    PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Character".into(), entities: vec![root] }
}

#[test]
fn physics_3d_extended_author_prefab_mixes_typed_changes_with_field_and_component_revert() {
    use me_physics::{CharacterController3D, ColliderGeometry3D};
    let prefab = character_prefab();
    let template = &prefab.entities[0];
    let original = template.character_controller_3d.unwrap();
    let source = crate::PrefabSourceRef { guid: None, path: "assets/Character.prefab.ron".into() };
    let (mut world, a, b) = instantiate_pair(&prefab, source);
    let (left, right) = (a[0], b[0]);
    let bits = left.to_bits();
    let mesh = ColliderGeometry3D::TriMesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![[0, 1, 2]] };
    let disabled = CharacterController3D { enabled: false, step_height: 0.4, ..original };
    let mut log = TransactionLog::default();
    let edit = batch(vec![SceneOp::SetCharacterController3D { entity_bits: bits, controller: Some(disabled) },
        set_field(left, "collider_geometry_3d.shape", &mesh)]);
    assert!(log.dry_run(&world, &edit).valid);
    log.apply(&mut world, edit).unwrap();
    let overrides = BTreeSet::from(["character_controller_3d.enabled".into(), "character_controller_3d.step_height".into(), "collider_geometry_3d.shape".into()]);
    assert_eq!(keys(&world, left), &overrides);
    assert_eq!(world.get::<ColliderGeometry3D>(left), Some(&mesh));
    assert_eq!(world.get::<CharacterController3D>(left), Some(&disabled));
    let invalid = batch(vec![field(left, "character_controller_3d.enabled")]);
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(log.apply(&mut world, invalid).is_err());
    let revert = batch(vec![component(left, "collider_geometry_3d"), field(left, "character_controller_3d.enabled")]);
    assert!(log.dry_run(&world, &revert).valid);
    log.apply(&mut world, revert).unwrap();
    let enabled = CharacterController3D { enabled: true, ..disabled };
    assert_eq!(world.get::<CharacterController3D>(left), Some(&enabled));
    assert_eq!(world.get::<ColliderGeometry3D>(left), template.collider_geometry_3d.as_ref());
    assert_eq!(keys(&world, left), &BTreeSet::from(["character_controller_3d.step_height".into()]));
    log.undo(&mut world).unwrap();
    assert_eq!(keys(&world, left), &overrides);
    assert_eq!(world.get::<ColliderGeometry3D>(left), Some(&mesh));
    assert_eq!(world.get::<CharacterController3D>(left), Some(&disabled));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<CharacterController3D>(left), Some(&enabled));
    assert_eq!(world.get::<ColliderGeometry3D>(right), template.collider_geometry_3d.as_ref());
    assert_eq!(world.get::<CharacterController3D>(right), Some(&original));
    assert!(keys(&world, right).is_empty());
}

#[test]
fn physics_3d_extended_author_prefab_apply_updates_source_and_preserves_sibling_override() {
    use crate::transaction::{PrefabApplyScope, commit_prefab_apply, preview_prefab_apply};
    use me_physics::{CharacterController3D, ColliderGeometry3D};
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct ScratchProject(PathBuf);
    impl Drop for ScratchProject {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("me-physics-author-prefab-{}-{stamp}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let project = ScratchProject(path);
    let prefab = character_prefab();
    let data = ron::ser::to_string(&prefab).unwrap();
    let asset = me_asset::create_prefab_asset(&project.0, "assets/Character.prefab.ron", data.as_bytes()).unwrap();
    let original = prefab.entities[0].character_controller_3d.unwrap();
    let (mut world, a, b) = instantiate_pair(&prefab, crate::PrefabSourceRef::from(&asset));
    let (left, right) = (a[0], b[0]);
    let controller = CharacterController3D { step_height: 0.5, ..original };
    let peer = CharacterController3D { step_height: 0.75, ..original };
    let shape = ColliderGeometry3D::ConvexHull { points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]] };
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![
        SceneOp::SetCharacterController3D { entity_bits: left.to_bits(), controller: Some(controller) },
        SceneOp::SetColliderGeometry3D { entity_bits: left.to_bits(), geometry: Some(Box::new(shape.clone())) },
        SceneOp::SetCharacterController3D { entity_bits: right.to_bits(), controller: Some(peer) },
    ])).unwrap();

    let preview = preview_prefab_apply(&mut world, &project.0, left, PrefabApplyScope::Instance).unwrap();
    let fields: BTreeSet<_> = preview.items().iter().map(|item| item.field.as_str()).collect();
    assert_eq!(fields, BTreeSet::from(["character_controller_3d.step_height", "collider_geometry_3d.shape"]));
    assert_eq!(commit_prefab_apply(&mut world, &project.0, &preview).unwrap(), 2);
    let disk: PrefabAsset = ron::de::from_bytes(&fs::read(&asset.path).unwrap()).unwrap();
    assert_eq!(disk.entities[0].character_controller_3d, Some(controller));
    assert_eq!(disk.entities[0].collider_geometry_3d.as_ref(), Some(&shape));
    assert!(keys(&world, left).is_empty());
    assert_eq!(keys(&world, right), &BTreeSet::from(["character_controller_3d.step_height".into()]));
    assert_eq!(world.get::<CharacterController3D>(right), Some(&peer));
    assert_eq!(world.get::<ColliderGeometry3D>(right), Some(&shape));

    // Let the sibling opt in locally before changing the source to a non-convex shape.
    let enabled_key = "character_controller_3d.enabled";
    one(&mut log, &mut world, set_field(left, enabled_key, &false));
    let disable = preview_prefab_apply(&mut world, &project.0, left, PrefabApplyScope::Field(enabled_key.parse().unwrap())).unwrap();
    assert_eq!(commit_prefab_apply(&mut world, &project.0, &disable).unwrap(), 1);
    one(&mut log, &mut world, set_field(right, enabled_key, &true));
    let non_convex = ColliderGeometry3D::TriMesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![[0, 1, 2]] };
    let shape_key = "collider_geometry_3d.shape";
    one(&mut log, &mut world, set_field(left, shape_key, &non_convex));
    let before = fs::read(&asset.path).unwrap();
    assert!(keys(&world, right).contains(enabled_key));
    let error = preview_prefab_apply(&mut world, &project.0, left, PrefabApplyScope::Field(shape_key.parse().unwrap())).expect_err("enabled sibling accepted a non-convex collider");
    assert!(matches!(&error, crate::transaction::PrefabApplyError::Field(crate::prefab_diff::PrefabDiffError::InvalidValue(reason))
        if reason.contains("enabled solid convex collider")), "{error:?}");
    assert_eq!(fs::read(&asset.path).unwrap(), before);
    assert_eq!(world.get::<ColliderGeometry3D>(right), Some(&shape));
    assert!(world.get::<CharacterController3D>(right).unwrap().enabled);
}
