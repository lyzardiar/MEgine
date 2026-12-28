use super::*;
use crate::transaction::NOOP_TRANSACTION_ID;
use crate::{CanvasComponentEdit, RuntimeAnimationTarget2D, SceneOp, TransactionBatch, TransactionLog, scene_record_id};
use me_base::{AssetGuid, JointPose2D, SpriteDrawMode};
use me_render::sprite_skin::SpriteSkinPose2D;
use std::fs;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures").join(name)
}

fn skin(value: u8, enabled: bool, path: &str) -> SerializedSpriteSkin2D {
    SerializedSpriteSkin2D { enabled, rig_guid: Some(AssetGuid([value; 16])), rig_path: path.into(), shared_member: None }
}

fn binding(world: &World, entity: Entity) -> Option<SerializedSpriteSkin2D> {
    world.get::<SpriteSkin2D>(entity).map(SerializedSpriteSkin2D::from)
}

fn skin_op(entity: Entity, value: Option<SerializedSpriteSkin2D>) -> SceneOp {
    SceneOp::SetSpriteSkin2D { entity_bits: entity.to_bits(), value }
}

fn tx(label: &str, ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops }
}

#[test]
fn sprite_skin_2d_frozen_v18_retains_canvas_and_animation_bindings() {
    // The fixture was written with save_scene_bin at 8dc134a, using the adjacent v18 RON.
    let old_bin = fixture("sprite_skin_v18.bin");
    let old_ron = fixture("sprite_skin_v18.ron");
    let bytes = fs::read(&old_bin).unwrap();
    let text = fs::read(&old_ron).unwrap();
    assert!(bytes.starts_with(b"MSCENE18"));
    let raw: SceneAsset = ron::de::from_bytes(&text).unwrap();
    assert_eq!(raw.schema_version, 18);
    let migrated = load_scene_bin(&old_bin).unwrap();
    assert_eq!(migrated, load_scene_ron(&old_ron).unwrap());
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(migrated.entities.len(), 6);
    assert!(migrated.entities.iter().all(|record| record.sprite_skin_2d.is_none()));
    let canvas = &migrated.entities[0];
    assert_eq!(canvas.ui_canvas_group.unwrap().alpha, 0.625);
    let player = canvas.animation_player_2d.as_ref().unwrap();
    assert_eq!(player.bindings[0].target, AnimationTarget2D::Entity(33));
    assert_eq!(player.bindings[1].target, AnimationTarget2D::Missing(902));
    assert_eq!(fs::read(old_bin).unwrap(), bytes);
    assert_eq!(fs::read(old_ron).unwrap(), text);
}

#[test]
fn sprite_skin_2d_frozen_v19_retains_joint_authoring_and_bindings() {
    use me_physics::{FixedJoint2D, HingeJoint2D, RuntimeBodyBinding};
    // The fixture was written with the v19 writer at 105decf and the adjacent RON.
    let path = fixture("sprite_skin_v19.bin");
    assert!(fs::read(&path).unwrap().starts_with(b"MSCENE19"));
    let migrated = load_scene_bin(&path).unwrap();
    assert_eq!(migrated, load_scene_ron(&fixture("sprite_skin_v19.ron")).unwrap());
    assert!(migrated.entities.iter().all(|record| record.sprite_skin_2d.is_none()));
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &migrated);
    let fixed = world.get::<FixedJoint2D>(entities[&11]).unwrap();
    assert_eq!(fixed.connected_body, RuntimeBodyBinding::Entity { entity: entities[&33], stable_id: 33 });
    assert_eq!(fixed.reference_angle_deg, 37.5);
    let hinge = world.get::<HingeJoint2D>(entities[&33]).unwrap();
    assert_eq!(hinge.connected_body, RuntimeBodyBinding::Missing(407));
    assert_eq!(hinge.limits.min_angle_deg, -33.5);
    assert_eq!(hinge.motor.max_torque, 123.0);
}

#[test]
fn sprite_skin_2d_frozen_v20_retains_the_3d_skin_bindings() {
    // Written by the MSCENE20 3D skin scene round-trip at ada36bd.
    let bin = fixture("sprite_skin_v20.bin");
    let ron = fixture("sprite_skin_v20.ron");
    let bytes = fs::read(&bin).unwrap();
    assert!(bytes.starts_with(b"MSCENE20"));
    let migrated = load_scene_bin(&bin).unwrap();
    assert_eq!(migrated, load_scene_ron(&ron).unwrap());
    assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
    assert!(migrated.entities.iter().all(|record| record.sprite_skin_2d.is_none()));
    let mut times: Vec<_> = migrated.entities.iter().map(|record| {
        let binding = record.skinned_mesh_3d.as_ref().unwrap();
        assert!(binding.model_guid.is_some());
        assert_eq!(binding.model_path, "assets/Arm.gltf");
        assert_eq!(binding.clip_name, "Move");
        binding.initial_time
    }).collect();
    times.sort_by(f32::total_cmp);
    assert_eq!(times, [0.1, 0.5]);
    assert_eq!(fs::read(&bin).unwrap(), bytes);
}

#[test]
fn sprite_skin_2d_defaults_to_enabled_with_no_rig() {
    let skin: SerializedSpriteSkin2D = ron::from_str("()").unwrap();
    assert!(skin.enabled);
    assert_eq!(skin.rig_guid, None);
    assert!(skin.rig_path.is_empty());
}

#[test]
fn sprite_skin_2d_roundtrips_ron_binary_and_author_snapshot() {
    let old = load_scene_ron(&fixture("sprite_skin_v18.ron")).unwrap();
    let authored = skin(27, false, "assets/rigs/TwoJointArm.spriterig.ron");
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &old);
    let (owner, target) = (entities[&11], entities[&33]);
    world.entity_mut(target).insert(SpriteSkin2D::from(&authored));
    world.entity_mut(entities[&44]).insert(SpriteSkin2D::from(&SerializedSpriteSkin2D::default()));
    let model = me_render::SkinnedMesh3D { model_path: "assets/arm.gltf".into(), clip_name: "Move".into(), initial_time: 0.5, ..Default::default() };
    world.entity_mut(target).insert(model.clone());
    let clean_snapshot = capture_scene_snapshot(&mut world, "Play");
    let pose = SpriteSkinPose2D { overrides: [(17, JointPose2D::default())].into() };
    world.entity_mut(target).insert(pose);
    assert!(world.get::<SpriteSkinPose2D>(target).unwrap().overrides.contains_key(&17));
    assert_eq!(capture_scene_snapshot(&mut world, "Play"), clean_snapshot);

    let document = capture_scene_document(&mut world, "Saved");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("sprite-skin-scene-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let ron_path = dir.join("Scene.mscene.ron");
    let bin_path = dir.join("Scene.mscene.bin");
    let meta_path = dir.join("Scene.mscene.ron.meta");
    let meta = b"(guid: \"01234567-89ab-cdef-0123-456789abcdef\")\r\n";
    fs::write(&meta_path, meta).unwrap();
    save_scene_ron(&ron_path, &document).unwrap();
    save_scene_bin(&bin_path, &document).unwrap();
    assert_eq!(fs::read(&meta_path).unwrap(), meta);
    assert_eq!(fs::read_to_string(&ron_path).unwrap().matches("sprite_skin_2d:").count(), 2);
    assert!(fs::read(&bin_path).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
    let ron = load_scene_ron(&ron_path).unwrap();
    let bin = load_scene_bin(&bin_path).unwrap();
    for path in [ron_path, bin_path, meta_path] { fs::remove_file(path).unwrap(); }
    fs::remove_dir(&dir).unwrap();
    assert_eq!(ron, bin);
    let mut reopened = World::new();
    let reopened_ids = restore_scene_snapshot(&mut reopened, &bin);
    assert_eq!(binding(&reopened, reopened_ids[&33]), Some(authored.clone()));
    assert_eq!(reopened.get::<me_render::SkinnedMesh3D>(reopened_ids[&33]).unwrap().initial_time, model.initial_time);
    assert_eq!(binding(&reopened, reopened_ids[&44]), Some(SerializedSpriteSkin2D::default()));
    assert_eq!(scene_record_id(&reopened, reopened_ids[&33]), Some(33));
    let slots = reopened.get::<AnimationPlayer2D>(reopened_ids[&11]).unwrap().bindings();
    assert_eq!(slots[&3], RuntimeAnimationTarget2D::Entity { entity: reopened_ids[&33], stable_id: 33 });
    assert_eq!(slots[&9], RuntimeAnimationTarget2D::Missing(902));

    world.entity_mut(target).insert(SpriteSkin2D::from(&skin(99, true, "runtime")));
    let stopped = restore_scene_snapshot(&mut world, &clean_snapshot);
    let restored = stopped[&target.to_bits()];
    assert_eq!(binding(&world, restored), Some(authored));
    assert!(world.get::<SpriteSkinPose2D>(restored).is_none());
    assert_eq!(scene_record_id(&world, restored), Some(33));
    let slots = world.get::<AnimationPlayer2D>(stopped[&owner.to_bits()]).unwrap().bindings();
    assert_eq!(slots[&3], RuntimeAnimationTarget2D::Entity { entity: restored, stable_id: 33 });
    assert_eq!(slots[&9], RuntimeAnimationTarget2D::Missing(902));
}

#[test]
fn sprite_skin_2d_undo_redo_rebinds_deleted_target_and_binding_edits() {
    let old = load_scene_ron(&fixture("sprite_skin_v18.ron")).unwrap();
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &old);
    let (owner, target) = (entities[&11], entities[&33]);
    let a = skin(1, true, "assets/Arm.spriterig.ron");
    let b = skin(2, true, "assets/Replacement.spriterig.ron");
    let disabled = SerializedSpriteSkin2D { enabled: false, ..b.clone() };
    let mut log = TransactionLog::new(8);
    log.apply(&mut world, tx("Attach", vec![skin_op(target, Some(a.clone()))])).unwrap();
    log.apply(&mut world, tx("Replace", vec![skin_op(target, Some(b.clone()))])).unwrap();
    log.apply(&mut world, tx("Disable", vec![skin_op(target, Some(disabled.clone()))])).unwrap();
    let (no_op, _) = log.apply(&mut world, tx("Same state", vec![skin_op(target, Some(disabled.clone()))])).unwrap();
    assert_eq!(no_op, NOOP_TRANSACTION_ID);
    assert_eq!(log.undo_len(), 3);
    log.apply(&mut world, tx("Remove", vec![skin_op(target, None)])).unwrap();
    assert_eq!(binding(&world, target), None);
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, target), Some(disabled.clone()));

    log.apply(&mut world, tx("Delete", vec![SceneOp::Despawn { entity_bits: target.to_bits() }])).unwrap();
    let slots = |world: &World, slot| world.get::<AnimationPlayer2D>(owner).unwrap().bindings()[&slot];
    assert_eq!(slots(&world, 3), RuntimeAnimationTarget2D::Missing(33));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let revived = restored[0];
    assert_ne!(revived, target);
    assert_eq!(scene_record_id(&world, revived), Some(33));
    assert_eq!(slots(&world, 3), RuntimeAnimationTarget2D::Entity { entity: revived, stable_id: 33 });
    assert_eq!(slots(&world, 9), RuntimeAnimationTarget2D::Missing(902));
    assert_eq!(binding(&world, revived), Some(disabled.clone()));
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, revived), Some(b));
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, revived), Some(a));
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, revived), None);
    for _ in 0..3 { log.redo(&mut world).unwrap(); }
    assert_eq!(binding(&world, revived), Some(disabled.clone()));
    log.redo(&mut world).unwrap();
    assert_eq!(slots(&world, 3), RuntimeAnimationTarget2D::Missing(33));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let revived = restored[0];
    assert_eq!(binding(&world, revived), Some(disabled));
    assert_eq!(slots(&world, 3), RuntimeAnimationTarget2D::Entity { entity: revived, stable_id: 33 });
}

#[test]
fn sprite_skin_2d_renderer_repairs_are_atomic_and_reversible() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, me_ecs::WorldTransform::default())).id();
    let entity_bits = entity.to_bits();
    let mut log = TransactionLog::default();
    let authored = skin(14, true, "assets/Arm.spriterig.ron");
    let renderer_op = |renderer| SceneOp::SetCanvasComponent { entity_bits, component: Box::new(CanvasComponentEdit::Sprite(Some(renderer))) };
    let add = renderer_op(SpriteRenderer::default());
    let attach = skin_op(entity, Some(authored.clone()));
    let missing = SceneOp::SetSpriteSkin2D { entity_bits: u64::MAX, value: None };
    let failed = tx("Failed batch", vec![add.clone(), attach.clone(), missing]);
    assert!(!log.dry_run(&world, &failed).valid);
    assert!(log.apply(&mut world, failed).is_err());
    assert_eq!(log.undo_len(), 0);
    assert!(world.get::<SpriteRenderer>(entity).is_none());
    assert_eq!(binding(&world, entity), None);

    log.apply(&mut world, tx("Attach without renderer", vec![attach])).unwrap();
    assert!(world.get::<SpriteRenderer>(entity).is_none());
    log.apply(&mut world, tx("Add SpriteRenderer", vec![add])).unwrap();
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&SpriteRenderer::default()));
    log.undo(&mut world).unwrap();
    assert!(world.get::<SpriteRenderer>(entity).is_none());
    assert_eq!(binding(&world, entity), Some(authored.clone()));

    let tiled = SpriteRenderer { draw_mode: SpriteDrawMode::Tiled, size: Some([3.0, 4.0]), order_in_layer: 7, ..SpriteRenderer::default() };
    world.entity_mut(entity).insert(tiled.clone());
    let simple = SpriteRenderer { draw_mode: SpriteDrawMode::Simple, ..tiled.clone() };
    log.apply(&mut world, tx("Switch Draw Mode to Simple", vec![renderer_op(simple.clone())])).unwrap();
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&simple));
    assert_eq!(binding(&world, entity), Some(authored));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&tiled));
}

#[test]
fn sprite_skin_2d_shared_fields_roundtrip_and_restore_scene_record_ids() {
    let old = load_scene_ron(&fixture("sprite_skin_v18.ron")).unwrap();
    assert!(old.entities.iter().all(|row| row.shared_sprite_skeleton_2d.is_none()));
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &old);
    let root = SharedSpriteSkeleton2D { library_guid: AssetGuid([17; 16]), library_path: "assets/Arm.spriteparts.ron".into() };
    let member = me_render::SpritePartMember2D { group_root_id: 11, category_id: 20, part_id: 202 };
    world.entity_mut(entities[&11]).insert(root.clone());
    world.entity_mut(entities[&33]).insert(SpriteSkin2D { shared_member: Some(member), ..Default::default() });
    let scene = capture_scene_document(&mut world, "Shared");
    let ron = ron::to_string(&scene).unwrap();
    let from_ron = upgrade_scene(ron::from_str(&ron).unwrap()).unwrap();
    let bin = encode_scene_bin(&from_ron).unwrap();
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    let from_bin = super::binary::decode_scene_bin(&bin).unwrap();
    assert_eq!(from_bin, from_ron);
    let mut reopened = World::new();
    let ids = restore_scene_snapshot(&mut reopened, &from_bin);
    assert_eq!(reopened.get::<SharedSpriteSkeleton2D>(ids[&11]), Some(&root));
    assert_eq!(binding(&reopened, ids[&33]).unwrap().shared_member, Some(member));
    assert_eq!(scene_record_id(&reopened, ids[&11]), Some(member.group_root_id));
}
