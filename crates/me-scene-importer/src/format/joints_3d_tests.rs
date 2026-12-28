use super::*;

fn has_joint(record: &EntityRecord) -> bool {
    record.fixed_joint_3d.is_some() || record.hinge_joint_3d.is_some()
}
use crate::{Joint3DEdit, SceneOp, SceneScriptHost, TransactionBatch, TransactionLog, TxError, scene_record_id};
use me_app::App;
use me_physics::{BodyKind, ColliderShape3D, FixedJoint3D, HingeJoint3D, PhysicsPlugin, PhysicsWorld3D, RigidBody3D,
    RuntimeBodyBinding, SerializedBodyBinding, sync_bodies_and_colliders_3d};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures").join(name) }

struct Scratch(PathBuf);
impl Scratch {
    fn new(case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_0ca229b4")
            .join(format!("{case}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn joints_3d_frozen_v26_preserves_sprite_camera_and_physics() {
    // The v26 writer at a580d1a produced the fixed witness carried by f41de27.
    let bin = fixture("joints_3d_v26.bin");
    let ron = fixture("joints_3d_v26.ron");
    let original_bin = std::fs::read(&bin).unwrap();
    let original_ron = std::fs::read(&ron).unwrap();
    assert!(original_bin.starts_with(binary::SCENE_BIN_MAGIC_V26));
    let document = load_scene_bin(&bin).unwrap();
    assert_eq!(load_scene_ron(&ron).unwrap(), document);
    assert_eq!(document.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(document.physics_2d.gravity, [0.25, -9.5]);
    assert_eq!(document.physics_3d.gravity, [1.5, -1.62, 0.75]);
    assert!(document.entities.iter().all(|record| !has_joint(record)));
    let camera = document.entities.iter().find(|record| record.stable_id == 10).unwrap();
    assert_eq!(camera.camera.unwrap().orthographic_size, 7.25);
    assert_eq!(camera.camera_follow_2d.as_ref().unwrap().target, me_render::SceneEntityBinding::Entity(23));
    let body = document.entities.iter().find(|record| record.stable_id == 23).unwrap();
    assert_eq!((body.layer, body.sprite.as_ref().unwrap().normal_scale, body.light_2d.as_ref().unwrap().height), (31, 1.75, 2.5));
    assert_eq!((body.rigid_body_3d.unwrap().kind, body.rigid_body_3d.unwrap().linear_velocity), (BodyKind::KinematicPosition, [1.5, -2.5, 3.25]));
    let collider = body.collider_3d.unwrap();
    assert_eq!(collider.shape, ColliderShape3D::Cuboid { half_extents: Vec3::new(0.75, 1.0, 2.0) });
    assert_eq!((collider.is_sensor, collider.collision_mask, collider.offset), (true, 0x8000_0001, [-0.25, 0.5, 1.25]));
    let work = Scratch::new("legacy");
    let output = work.0.join("upgrade.mscene.bin");
    save_scene_bin(&output, &document).unwrap();
    assert!(std::fs::read(&output).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&output).unwrap(), document);
    assert_eq!(std::fs::read(&bin).unwrap(), original_bin);
    assert_eq!(std::fs::read(&ron).unwrap(), original_ron);
}

#[test]
fn joints_3d_roundtrip_forward_binding_missing_and_author_values() {
    let ron = r#"(
        schema_version: 27, name: "Joints",
        entities: [
            (stable_id: 10, name: "Owner", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                rigid_body_3d: Some(()),
                fixed_joint_3d: Some((connected_body: Entity(20), auto_configure_connected_anchor: false,
                    local_anchor_a: (0.5, -1.0, 2.0), reference_rotation: (0.0, 1.0, 0.0, 0.0))),
                hinge_joint_3d: Some((connected_body: Entity(77), local_axis_a: (0.0, 0.0, 3.0),
                    use_limits: true, limits: (min_angle_deg: -12.0, max_angle_deg: 40.0),
                    use_motor: true, motor: (target_speed_deg: 240.0, max_torque: 4.0)))),
            (stable_id: 20, name: "Pivot", tag: "", parent_id: None,
                translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
        ],
    )"#;
    let work = Scratch::new("roundtrip");
    let source = work.0.join("source.mscene.ron");
    let text = work.0.join("copy.mscene.ron");
    let binary = work.0.join("copy.mscene.bin");
    std::fs::write(&source, ron).unwrap();
    let document = load_scene_ron(&source).unwrap();
    assert_eq!(document.entities[0].hinge_joint_3d.unwrap().connected_body, SerializedBodyBinding::Missing(77));
    save_scene_ron(&text, &document).unwrap();
    // Saving a directly constructed scene also canonicalizes dangling references.
    save_scene_bin(&binary, &ron::from_str(ron).unwrap()).unwrap();
    assert_eq!(load_scene_ron(&text).unwrap(), document);
    assert_eq!(load_scene_bin(&binary).unwrap(), document);
    assert!(std::fs::read_to_string(&text).unwrap().contains("Missing(77)"));
    assert_eq!(std::fs::read_to_string(&source).unwrap(), ron);

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &document).unwrap();
    let fixed = world.get::<FixedJoint3D>(ids[&10]).unwrap();
    assert_eq!(fixed.connected_body, RuntimeBodyBinding::Entity { entity: ids[&20], stable_id: 20 });
    assert_eq!(fixed.local_anchor_a, [0.5, -1.0, 2.0]);
    assert_eq!(fixed.reference_rotation, [0.0, 1.0, 0.0, 0.0]);
    assert!(world.get::<RigidBody3D>(ids[&20]).is_none());
    let hinge = world.get::<HingeJoint3D>(ids[&10]).unwrap();
    assert_eq!(hinge.connected_body, RuntimeBodyBinding::Missing(77));
    assert_eq!(hinge.local_axis_a, [0.0, 0.0, 3.0]);
    assert_eq!((hinge.limits.min_angle_deg, hinge.motor.target_speed_deg), (-12.0, 240.0));
    let snapshot = capture_scene_snapshot(&mut world, "Joints");
    let restored = try_restore_scene_snapshot(&mut world, &snapshot).unwrap();
    assert_eq!(world.get::<FixedJoint3D>(restored[&ids[&10].to_bits()]).unwrap().connected_body,
        RuntimeBodyBinding::Entity { entity: restored[&ids[&20].to_bits()], stable_id: 20 });
    assert_eq!(capture_scene_document(&mut world, "Joints"), document);
}

fn batch(op: SceneOp) -> TransactionBatch { TransactionBatch { label: "Joint".into(), ops: vec![op] } }

#[test]
fn joints_3d_single_transaction_auto_body_and_delete_undo_redo_reconnect() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    let world = &mut app.world;
    let owner = world.spawn(LocalTransform::IDENTITY).id();
    let pivot = world.spawn((LocalTransform::IDENTITY, RigidBody3D { kind: BodyKind::Fixed, ..Default::default() })).id();
    let edit = |target| batch(SceneOp::EditJoint3D { entity_bits: owner.to_bits(), edit: Joint3DEdit::Fixed(Some(FixedJoint3D {
        connected_body: RuntimeBodyBinding::Entity { entity: target, stable_id: 0 }, ..Default::default()
    })) });
    let mut log = TransactionLog::default();
    assert!(!log.dry_run(world, &edit(owner)).valid);
    assert!(matches!(log.apply(world, edit(owner)), Err(TxError::InvalidJointSelfConnection)));
    assert!(world.get::<RigidBody3D>(owner).is_none());
    log.apply(world, edit(pivot)).unwrap();
    let target_id = scene_record_id(world, pivot).unwrap();
    assert_ne!(target_id, 0);
    assert_eq!(log.undo_len(), 1);
    assert!(world.get::<RigidBody3D>(owner).is_some());
    log.undo(world).unwrap();
    assert!(world.get::<RigidBody3D>(owner).is_none() && world.get::<FixedJoint3D>(owner).is_none());
    log.redo(world).unwrap();
    sync_bodies_and_colliders_3d(world);
    assert!(world.resource::<PhysicsWorld3D>().fixed_joint_handle(owner).is_some());

    log.apply(world, batch(SceneOp::Despawn { entity_bits: pivot.to_bits() })).unwrap();
    for pass in 0..2 {
        assert_eq!(world.get::<FixedJoint3D>(owner).unwrap().connected_body, RuntimeBodyBinding::Missing(target_id));
        assert!(world.resource::<PhysicsWorld3D>().fixed_joint_handle(owner).is_none());
        let (_, restored) = log.undo_with_restored(world).unwrap();
        let new_pivot = restored[0];
        assert_eq!(scene_record_id(world, new_pivot), Some(target_id));
        assert_eq!(world.get::<FixedJoint3D>(owner).unwrap().connected_body, RuntimeBodyBinding::Entity { entity: new_pivot, stable_id: target_id });
        assert!(world.resource::<PhysicsWorld3D>().fixed_joint_handle(owner).is_some());
        if pass == 0 { log.redo(world).unwrap(); }
    }
}

#[test]
fn joints_3d_scene_adapter_reads_live_f0_in_quickjs() {
    use me_script::{ScriptHost, ScriptHostAdapter, ScriptPlugin, ScriptSessionOptions, begin_play_session};
    use me_script::model::{ScriptComponents, ScriptSlot};

    let work = Scratch::new("f0");
    std::fs::create_dir_all(work.0.join("assets")).unwrap();
    std::fs::write(work.0.join("assets/joint.js"), r#"
        export default { onAwake(ctx) {
            const fixed = ctx.getFixedJoint3D(), hinge = ME.getHingeJoint3D(ctx.entity);
            if (!fixed.isActive || !hinge.isActive || hinge.currentAngleDeg !== 0 || hinge.currentSpeedDeg !== 0) {
                throw Error("F0 joint query");
            }
            ctx.setHingeJoint3DMotor({enabled: true, speedDeg: 30, maxTorque: 10});
        } };
    "#).unwrap();
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(ScriptPlugin);
    let pivot = app.world.spawn((LocalTransform::IDENTITY, RigidBody3D { kind: BodyKind::Fixed, ..Default::default() })).id();
    let target = RuntimeBodyBinding::Entity { entity: pivot, stable_id: 42 };
    let owner = app.world.spawn((FixedJoint3D { connected_body: target, ..Default::default() },
        HingeJoint3D { connected_body: target, ..Default::default() },
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/joint.js".into(), ..Default::default() }], 2))).id();
    assert!(!SceneScriptHost.get_fixed_joint_3d(&app.world, owner).unwrap().joint.is_active);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(&work.0, None).with_adapter(SceneScriptHost)).unwrap();
    assert!(app.world.non_send::<ScriptHost>().slot_status(owner, 1).unwrap().fault.is_none());
    assert_eq!(app.world.resource::<PhysicsWorld3D>().joint_count(), 2);
    assert_eq!(app.world.get::<HingeJoint3D>(owner).unwrap().motor.target_speed_deg, 30.0);
}


#[test]
fn joints_3d_and_prefab_v27_migrate_to_joint_prefab_v28() {
    let prefab = load_scene_bin(&fixture("prefab_apply_v27.bin")).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron");
    let mut reference = load_scene_ron(&source).unwrap();
    // The historical RON fixture predates the split v27 archives. Check the provenance
    // of each link before comparing every other field in the two documents.
    for link in reference.entities.iter_mut().filter_map(|row| row.prefab_link.as_mut()) {
        assert!(link.overridden_fields.remove("@components-before-95.23"));
        assert!(link.overridden_fields.insert("@components-before-95.27".into()));
    }
    assert_eq!(prefab, reference);
    assert_eq!(prefab.entities.iter().filter(|row| row.prefab_link.is_some()).count(), 10);
    assert!(prefab.entities.iter().all(|row| !has_joint(row)));

    let joints = load_scene_bin(&fixture("joints_3d_v27.bin")).unwrap();
    assert_eq!(joints.entities.iter().filter(|row| has_joint(row)).count(), 5);
    assert!(joints.entities.iter().all(|row| row.prefab_link.is_none()));
    let orphan = joints.entities.iter().find(|row| row.stable_id == 43).unwrap();
    assert_eq!(orphan.hinge_joint_3d.unwrap().connected_body, SerializedBodyBinding::Missing(42));

    let mut combined = prefab;
    let root = combined.entities.iter_mut().find(|row| row.prefab_link.is_some()).unwrap();
    root.rigid_body_3d = orphan.rigid_body_3d;
    root.hinge_joint_3d = orphan.hinge_joint_3d;
    root.hinge_joint_3d.as_mut().unwrap().connected_body = SerializedBodyBinding::Missing(u64::MAX);
    let save = Scratch::new("joint-prefab-v28");
    let bin = save.0.join("combined.mscene.bin");
    let ron = save.0.join("combined.mscene.ron");
    save_scene_bin(&bin, &combined).unwrap();
    save_scene_ron(&ron, &combined).unwrap();
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&bin).unwrap(), combined);
    assert_eq!(load_scene_ron(&ron).unwrap(), combined);
}
