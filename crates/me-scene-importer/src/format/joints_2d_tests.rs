use super::*;
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, scene_record_id};
use me_ecs::WorldTransform;
use me_physics::{FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointMotor2D, RuntimeBodyBinding};

const HOST: u64 = 501;
const TARGET: u64 = 907;
const LOST: u64 = 1937;

fn spawn(world: &mut World, name: &str, stable_id: u64) -> Entity {
    world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, crate::record_keys::SceneRecordId(stable_id))).id()
}

fn bind(entity: Entity, stable_id: u64) -> RuntimeBodyBinding { RuntimeBodyBinding::Entity { entity, stable_id } }

fn apply(log: &mut TransactionLog, world: &mut World, ops: Vec<SceneOp>) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "joint edit".into(), ops }).unwrap().1
}

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn delete(entity: Entity) -> SceneOp { SceneOp::Despawn { entity_bits: entity.to_bits() } }

fn fixtures() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures") }

#[test]
fn joints_2d_frozen_mscene18_reads_reference_from_original_writer() {
    // Written by save_scene_bin at 213b2a2 from the v17 controls fixture, v18 CanvasGroup edits,
    // and the physics-2d-mvp RON scene. The adjacent RON came from the same original writer.
    let path = fixtures().join("joints_v18.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(b"MSCENE18"));
    let migrated = load_scene_bin(&path).unwrap();
    assert_eq!(migrated, load_scene_ron(&fixtures().join("joints_v18.ron")).unwrap());
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(migrated.entities.len(), 13);
    assert_eq!(migrated.entities[0].ui_canvas_group.unwrap().alpha, 0.375);
    assert!(migrated.entities.iter().any(|record| record.rigid_body_2d.is_some() && record.collider_2d.is_some()));
    assert!(migrated.entities.iter().all(|record| record.fixed_joint_2d.is_none() && record.hinge_joint_2d.is_none()));
}

#[test]
fn joints_2d_ron_bin_and_snapshot_preserve_authoring_and_body_absence() {
    let mut world = World::new();
    let host = spawn(&mut world, "Host", HOST);
    let target = spawn(&mut world, "Target", TARGET);
    let other = spawn(&mut world, "Unassigned", 2222);
    world.entity_mut(target).insert(SceneActive(false));
    world.get_mut::<LocalTransform>(target).unwrap().scale = [-2.0, 1.5, 1.0];
    let fixed = FixedJoint2D {
        enabled: false, connected_body: bind(target, TARGET), collide_connected: true, auto_configure_connected_anchor: false,
        local_anchor_a: [1.25, -0.5], local_anchor_b: [-0.75, 2.5], reference_angle_deg: -18.0,
    };
    let hinge = HingeJoint2D {
        enabled: false, connected_body: RuntimeBodyBinding::Missing(LOST), collide_connected: true, auto_configure_connected_anchor: false,
        local_anchor_a: [-1.75, 0.5], local_anchor_b: [0.25, -2.5], reference_angle_deg: 35.0,
        use_limits: true, limits: JointAngleLimits2D { min_angle_deg: -63.0, max_angle_deg: 12.0 },
        use_motor: true, motor: JointMotor2D { target_speed_deg: -61.0, max_torque: 92.0 },
    };
    world.entity_mut(host).insert((fixed, hinge)).remove::<RigidBody2D>();
    world.entity_mut(other).insert(FixedJoint2D::default());
    let doc = capture_scene_document(&mut world, "Joints");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-667ce902-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let ron = dir.join("Joints.mscene.ron");
    let bin = dir.join("Joints.mscene.bin");
    let meta = dir.join("Joints.mscene.ron.meta");
    let sidecar = b"version: 1\r\nguid: 4fc547f438ea4a72\r\n";
    std::fs::write(&meta, sidecar).unwrap();
    save_scene_ron(&ron, &doc).unwrap();
    save_scene_bin(&bin, &doc).unwrap();
    let authored = std::fs::read_to_string(&ron).unwrap();
    assert!(authored.contains("connected_body: Entity(907)") && authored.contains("connected_body: Missing(1937)"));
    assert_eq!(authored.matches("hinge_joint_2d:").count(), 1);
    assert!(std::fs::read(&bin).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(std::fs::read(&meta).unwrap(), sidecar);
    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded, doc);
        let mut reopened = World::new();
        // Force different entity handles from the source world.
        reopened.spawn_empty();
        let ids = restore_scene_snapshot(&mut reopened, &loaded);
        assert_eq!(reopened.get::<FixedJoint2D>(ids[&HOST]), Some(&FixedJoint2D { connected_body: bind(ids[&TARGET], TARGET), ..fixed }));
        assert_eq!(reopened.get::<HingeJoint2D>(ids[&HOST]), Some(&hinge));
        assert_eq!(reopened.get::<FixedJoint2D>(ids[&2222]).unwrap().connected_body, RuntimeBodyBinding::Unassigned);
        assert!(reopened.get::<RigidBody2D>(ids[&HOST]).is_none());
        assert!(reopened.get::<RigidBody2D>(ids[&TARGET]).is_none());
        assert_eq!(reopened.get::<SceneActive>(ids[&TARGET]), Some(&SceneActive(false)));
        assert_eq!(reopened.get::<LocalTransform>(ids[&TARGET]).unwrap().scale, [-2.0, 1.5, 1.0]);
    }
    for path in [ron, bin, meta] { std::fs::remove_file(path).unwrap(); }
    std::fs::remove_dir(dir).unwrap();

    let snapshot = capture_scene_snapshot(&mut world, "Play");
    let ids = restore_scene_snapshot(&mut world, &snapshot);
    assert_eq!(scene_record_id(&world, ids[&target.to_bits()]), Some(TARGET));
    assert_eq!(world.get::<FixedJoint2D>(ids[&host.to_bits()]).unwrap().connected_body, bind(ids[&target.to_bits()], TARGET));
}

#[test]
fn joints_2d_transaction_add_edit_remove_and_body_repair_are_reversible() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let host = spawn(&mut world, "Host", HOST);
    let fixed = FixedJoint2D::default();
    let hinge = HingeJoint2D { use_limits: true, ..Default::default() };
    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::RigidBody2D(Some(RigidBody2D::default()))),
        edit(host, CanvasComponentEdit::FixedJoint2D(Some(fixed))), edit(host, CanvasComponentEdit::HingeJoint2D(Some(hinge)))]);
    assert!(world.get::<RigidBody2D>(host).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RigidBody2D>(host).is_none());
    assert!(world.get::<FixedJoint2D>(host).is_none() && world.get::<HingeJoint2D>(host).is_none());
    assert!(log.undo(&mut world).is_err());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(host), Some(&fixed));
    assert_eq!(world.get::<HingeJoint2D>(host), Some(&hinge));

    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::RigidBody2D(None))]);
    let edited = HingeJoint2D { local_anchor_a: [2.0, -3.0], local_anchor_b: [4.0, 5.0], ..hinge };
    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::HingeJoint2D(Some(edited)))]);
    assert_eq!(world.get::<HingeJoint2D>(host), Some(&edited));
    assert!(world.get::<RigidBody2D>(host).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<HingeJoint2D>(host), Some(&hinge));
    log.redo(&mut world).unwrap();
    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::HingeJoint2D(None))]);
    assert!(world.get::<HingeJoint2D>(host).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<HingeJoint2D>(host), Some(&edited));
    assert!(world.get::<RigidBody2D>(host).is_none());

    let bare = spawn(&mut world, "Bare", 1500);
    apply(&mut log, &mut world, vec![edit(bare, CanvasComponentEdit::FixedJoint2D(Some(fixed)))]);
    assert!(world.get::<RigidBody2D>(bare).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RigidBody2D>(bare).is_none() && world.get::<FixedJoint2D>(bare).is_none());
}

#[test]
fn joints_2d_delete_undo_and_play_rebind_live_components_and_history() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let host = spawn(&mut world, "Host", HOST);
    let target = spawn(&mut world, "Target", TARGET);
    world.entity_mut(target).insert(RigidBody2D { enabled: false, ..Default::default() });
    let fixed = FixedJoint2D { connected_body: bind(target, TARGET), ..Default::default() };
    let hinge = HingeJoint2D { connected_body: bind(target, TARGET), ..Default::default() };
    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::FixedJoint2D(Some(fixed))), edit(host, CanvasComponentEdit::HingeJoint2D(Some(hinge)))]);
    apply(&mut log, &mut world, vec![edit(target, CanvasComponentEdit::RigidBody2D(None))]);
    assert_eq!(world.get::<FixedJoint2D>(host).unwrap().connected_body, bind(target, TARGET));
    log.undo(&mut world).unwrap();

    apply(&mut log, &mut world, vec![delete(target)]);
    assert_eq!(world.get::<FixedJoint2D>(host).unwrap().connected_body, RuntimeBodyBinding::Missing(TARGET));
    assert_eq!(world.get::<HingeJoint2D>(host).unwrap().connected_body, RuntimeBodyBinding::Missing(TARGET));
    apply(&mut log, &mut world, vec![delete(host)]);
    let host_after_delete = log.undo_with_restored(&mut world).unwrap().1[0];
    assert_eq!(world.get::<FixedJoint2D>(host_after_delete).unwrap().connected_body, RuntimeBodyBinding::Missing(TARGET));
    let target_after_delete = log.undo_with_restored(&mut world).unwrap().1[0];
    assert_ne!(target_after_delete, target);
    assert_eq!(scene_record_id(&world, target_after_delete), Some(TARGET));
    assert_eq!(world.get::<FixedJoint2D>(host_after_delete).unwrap().connected_body, bind(target_after_delete, TARGET));
    assert_eq!(world.get::<HingeJoint2D>(host_after_delete).unwrap().connected_body, bind(target_after_delete, TARGET));

    let snapshot = capture_scene_document(&mut world, "Play");
    world.despawn(target_after_delete);
    world.get_mut::<HingeJoint2D>(host_after_delete).unwrap().enabled = false;
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&HashMap::from([(host_after_delete.to_bits(), restored[&HOST]), (target_after_delete.to_bits(), restored[&TARGET])]));
    let host = restored[&HOST];
    assert_eq!(world.get::<HingeJoint2D>(host), Some(&HingeJoint2D { connected_body: bind(restored[&TARGET], TARGET), ..hinge }));
    log.undo(&mut world).unwrap();
    assert!(world.get::<FixedJoint2D>(host).is_none() && world.get::<HingeJoint2D>(host).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(host).unwrap().connected_body, bind(restored[&TARGET], TARGET));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(host).unwrap().connected_body, RuntimeBodyBinding::Missing(TARGET));
}

#[test]
fn joints_2d_subtree_and_prefab_remap_internal_targets_and_preserve_external_identity() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let owner = spawn(&mut world, "Owner", HOST);
    let inner = spawn(&mut world, "Inner", TARGET);
    let outer = spawn(&mut world, "Outer", LOST);
    world.entity_mut(inner).insert(ParentEntity(owner));
    world.entity_mut(owner).insert((FixedJoint2D { connected_body: bind(inner, TARGET), ..Default::default() },
        HingeJoint2D { connected_body: bind(outer, LOST), ..Default::default() }));
    let clipboard = capture_scene_subtree(&mut world, owner).unwrap();
    let paste = || SceneOp::PasteSubtree { subtree: Box::new(clipboard.clone()), parent: None, root_offset: [0.0; 3] };
    let pasted = apply(&mut log, &mut world, vec![paste()]);
    assert_eq!(world.get::<FixedJoint2D>(pasted[0]).unwrap().connected_body, bind(pasted[1], pasted[1].to_bits()));
    assert_eq!(world.get::<HingeJoint2D>(pasted[0]).unwrap().connected_body, bind(outer, LOST));

    apply(&mut log, &mut world, vec![delete(outer)]);
    let revived_outer = log.undo_with_restored(&mut world).unwrap().1[0];
    let pasted = apply(&mut log, &mut world, vec![paste()]);
    assert_eq!(world.get::<HingeJoint2D>(pasted[0]).unwrap().connected_body, bind(revived_outer, LOST));

    let mut other = World::new();
    let other_outer = spawn(&mut other, "Unrelated", LOST);
    let pasted = apply(&mut TransactionLog::default(), &mut other, vec![paste()]);
    assert_eq!(world.get::<FixedJoint2D>(owner).unwrap().connected_body, bind(inner, TARGET));
    assert_eq!(other.get::<FixedJoint2D>(pasted[0]).unwrap().connected_body, bind(pasted[1], pasted[1].to_bits()));
    assert_eq!(other.get::<HingeJoint2D>(pasted[0]).unwrap().connected_body, RuntimeBodyBinding::Missing(LOST));
    assert!(other.get::<RigidBody2D>(other_outer).is_none());

    let mut doc = capture_scene_document(&mut world, "Prefab");
    doc.entities.retain(|record| [HOST, TARGET].contains(&record.stable_id));
    let prefab = PrefabAsset { schema_version: doc.schema_version, name: doc.name, entities: doc.entities };
    let spawned = instantiate_prefab(&mut other, &prefab, Vec3::ZERO, &[]);
    let find = |name| spawned.iter().copied().find(|&entity| other.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    assert_eq!(other.get::<FixedJoint2D>(find("Owner")).unwrap().connected_body, bind(find("Inner"), find("Inner").to_bits()));
    assert_eq!(other.get::<HingeJoint2D>(find("Owner")).unwrap().connected_body, RuntimeBodyBinding::Missing(LOST));

    let persisted = capture_scene_document(&mut other, "Cross-world paste");
    let pasted_id = scene_record_id(&other, pasted[0]).unwrap();
    let restored = restore_scene_snapshot(&mut other, &persisted);
    assert_eq!(other.get::<HingeJoint2D>(restored[&pasted_id]).unwrap().connected_body, RuntimeBodyBinding::Missing(LOST));
}


#[test]
fn joints_2d_rollback_preserves_stable_target_and_history_rebinds_missing_snapshots() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let host = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let target = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let invalid = world.spawn_empty().id();
    let stable_id = target.to_bits();
    world.entity_mut(host).insert(FixedJoint2D { connected_body: bind(target, stable_id), ..Default::default() }).remove::<RigidBody2D>();
    assert!(log.apply(&mut world, TransactionBatch { label: "failed deletion".into(),
        ops: vec![delete(host), delete(target), delete(invalid)] }).is_err());
    let document = capture_scene_document(&mut world, "Rollback");
    let restored = restore_scene_snapshot(&mut world, &document);
    let host = restored[&host.to_bits()];
    let target = restored[&stable_id];
    assert_eq!(scene_record_id(&world, target), Some(stable_id));
    assert_eq!(world.get::<FixedJoint2D>(host).unwrap().connected_body, bind(target, stable_id));
    assert!(world.get::<RigidBody2D>(host).is_none());
    assert!(log.undo(&mut world).is_err());

    let missing = FixedJoint2D { connected_body: RuntimeBodyBinding::Missing(stable_id), ..Default::default() };
    world.entity_mut(host).insert(missing);
    let moved = FixedJoint2D { local_anchor_a: [3.0, 4.0], ..missing };
    apply(&mut log, &mut world, vec![edit(host, CanvasComponentEdit::FixedJoint2D(Some(moved)))]);
    apply(&mut log, &mut world, vec![delete(target)]);
    let target = log.undo_with_restored(&mut world).unwrap().1[0];
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(host), Some(&FixedJoint2D { connected_body: bind(target, stable_id), ..missing }));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<FixedJoint2D>(host), Some(&FixedJoint2D { connected_body: bind(target, stable_id), ..moved }));
}
