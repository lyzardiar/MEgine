use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, transaction::CanvasComponentEdit};
use std::fs;

fn artifacts() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-7d59fc86").join(std::process::id().to_string())
}

const AUTHORED: OneWayPlatform2D = OneWayPlatform2D { enabled: false, local_up: [-1.0, 0.0], surface_arc_deg: 85.0, max_penetration: 0.25 };

#[test]
fn one_way_scene_prefab_and_subtree_round_trip() {
    let mut world = World::new();
    let root = world.spawn((SceneName("Platform".into()), LocalTransform::IDENTITY, AUTHORED)).id();
    world.spawn((SceneName("Unconfigured".into()), LocalTransform::IDENTITY, ParentEntity(root)));
    let scene = capture_scene_document(&mut world, "One Way");
    let dir = artifacts();
    let ron = dir.join("one_way.mscene.ron");
    let bin = dir.join("one_way.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    assert_eq!(fs::read_to_string(&ron).unwrap().matches("one_way_platform_2d:").count(), 1);
    assert!(fs::read(&bin).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);

    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
    let serialized = ron::to_string(&prefab).unwrap();
    let prefab = ron::from_str::<PrefabAsset>(&serialized).unwrap();
    let mut another_world = World::new();
    let instances = instantiate_prefab(&mut another_world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(instances.len(), 2);
    assert_eq!(instances.iter().filter_map(|&e| another_world.get::<OneWayPlatform2D>(e)).copied().collect::<Vec<_>>(), [AUTHORED]);

    let mut log = TransactionLog::default();
    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let op = SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [2.0, 0.0, 0.0] };
    let duplicate = log.apply(&mut world, TransactionBatch { label: "Duplicate".into(), ops: vec![op] }).unwrap().1;
    assert_eq!(duplicate.len(), 2);
    assert_eq!(world.get::<OneWayPlatform2D>(duplicate[0]), Some(&AUTHORED));
    assert!(world.get::<OneWayPlatform2D>(duplicate[1]).is_none());
    log.undo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    assert_eq!(world.query::<&OneWayPlatform2D>().iter(&world).copied().collect::<Vec<_>>(), [AUTHORED, AUTHORED]);
}

#[test]
fn one_way_invalid_values_load_safely_and_preserve_repair_source_in_snapshots() {
    let mut world = World::new();
    let raw = OneWayPlatform2D { local_up: [f32::NAN, 0.0], surface_arc_deg: -20.0, max_penetration: 8.0, ..AUTHORED };
    let root = world.spawn((LocalTransform::IDENTITY, AUTHORED)).id();
    let mut scene = capture_scene_document(&mut world, "One Way");
    let id = scene.entities[0].stable_id;
    let dir = artifacts();
    fs::create_dir_all(&dir).unwrap();
    let ron = dir.join("invalid.mscene.ron");
    let bin = dir.join("invalid.mscene.bin");
    let text = ron::to_string(&scene).unwrap()
        .replace("local_up:(-1.0,0.0)", "local_up:(NaN,0.0)")
        .replace("surface_arc_deg:85.0", "surface_arc_deg:-20.0")
        .replace("max_penetration:0.25", "max_penetration:8.0");
    fs::write(&ron, &text).unwrap();
    scene.entities[0].one_way_platform_2d = Some(raw);
    let unchecked = rkyv::to_bytes::<rkyv::rancor::Error>(&scene).unwrap();
    fs::write(&bin, [binary::SCENE_BIN_MAGIC.as_slice(), &unchecked].concat()).unwrap();

    for loaded in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(loaded.entities[0].one_way_platform_2d, Some(raw.sanitized()));
        assert!(loaded.entities[0].one_way_platform_2d_source.unwrap().local_up[0].is_nan());
        let mut live = World::new();
        let e = restore_scene_snapshot(&mut live, &loaded)[&id];
        let actual = live.get::<OneWayPlatform2D>(e).unwrap();
        assert_eq!(actual.sanitized(), raw.sanitized());
        assert!(actual.local_up[0].is_nan());
        assert_eq!(actual.surface_arc_deg, -20.0);
        assert_eq!(actual.max_penetration, 8.0);
        let edit = |platform| SceneOp::SetCanvasComponent { entity_bits: e.to_bits(), component: Box::new(CanvasComponentEdit::OneWayPlatform2D(platform)) };
        let mut history = TransactionLog::default();
        history.apply(&mut live, TransactionBatch { label: "Repair".into(), ops: vec![edit(Some(raw.sanitized()))] }).unwrap();
        assert_eq!(live.get::<OneWayPlatform2D>(e), Some(&raw.sanitized()));
        history.undo(&mut live).unwrap();
        assert!(live.get::<OneWayPlatform2D>(e).unwrap().local_up[0].is_nan());
        history.redo(&mut live).unwrap();
        assert_eq!(live.get::<OneWayPlatform2D>(e), Some(&raw.sanitized()));
    }
    assert_eq!(fs::read_to_string(&ron).unwrap(), text);
    world.entity_mut(root).insert(raw);
    let snapshot = capture_scene_snapshot(&mut world, "One Way");
    let restored = restore_scene_snapshot(&mut world, &snapshot)[&root.to_bits()];
    assert!(world.get::<OneWayPlatform2D>(restored).unwrap().local_up[0].is_nan());
    save_scene_ron(&ron, &snapshot).unwrap();
    save_scene_bin(&bin, &snapshot).unwrap();
    for canonical in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(canonical.entities[0].one_way_platform_2d, Some(raw.sanitized()));
        assert!(canonical.entities[0].one_way_platform_2d_source.is_none());
    }
    let prefab = PrefabAsset { schema_version: snapshot.schema_version, name: snapshot.name, entities: snapshot.entities };
    let reopened = ron::from_str::<PrefabAsset>(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(reopened.entities[0].one_way_platform_2d, Some(raw.sanitized()));
}

#[test]
fn one_way_component_and_entity_removals_restore_authored_values() {
    let mut world = World::new();
    let root = world.spawn(LocalTransform::IDENTITY).id();
    let mut history = TransactionLog::default();
    let edit = |platform| SceneOp::SetCanvasComponent { entity_bits: root.to_bits(), component: Box::new(CanvasComponentEdit::OneWayPlatform2D(platform)) };
    history.apply(&mut world, TransactionBatch { label: "Attach".into(), ops: vec![edit(Some(AUTHORED))] }).unwrap();
    history.undo(&mut world).unwrap();
    assert!(world.get::<OneWayPlatform2D>(root).is_none());
    history.redo(&mut world).unwrap();
    assert_eq!(world.get::<OneWayPlatform2D>(root), Some(&AUTHORED));
    history.apply(&mut world, TransactionBatch { label: "Remove".into(), ops: vec![edit(None)] }).unwrap();
    assert!(world.get::<OneWayPlatform2D>(root).is_none());
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<OneWayPlatform2D>(root), Some(&AUTHORED));
    history.redo(&mut world).unwrap();
    assert!(world.get::<OneWayPlatform2D>(root).is_none());
    history.undo(&mut world).unwrap();
    history.apply(&mut world, TransactionBatch { label: "Delete".into(), ops: vec![SceneOp::Despawn { entity_bits: root.to_bits() }] }).unwrap();
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    assert_eq!(world.get::<OneWayPlatform2D>(restored[0]), Some(&AUTHORED));
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(restored[0]).is_err());
}

#[test]
fn one_way_reads_frozen_mscene11_through_mscene20_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Real output from 3aa4e86 (MSCENE11), 213b2a2 (MSCENE18) and 105decf (MSCENE19).
    for (magic, base, archive, ron) in [
        (binary::SCENE_BIN_MAGIC_V11, "tests/fixtures", "canvas-navigation-v11.bin", "legacy-v11.ron"),
        (binary::SCENE_BIN_MAGIC_V18, "src/format/fixtures", "joints_v18.bin", "joints_v18.ron"),
        (binary::SCENE_BIN_MAGIC_V19, "src/format/fixtures", "sprite_skin_v19.bin", "sprite_skin_v19.ron"),
    ] {
        let fixtures = root.join(base);
        let path = fixtures.join(archive);
        assert!(fs::read(&path).unwrap().starts_with(magic));
        let migrated = load_scene_bin(&path).unwrap();
        assert_eq!(migrated, load_scene_ron(&fixtures.join(ron)).unwrap());
        assert_eq!(migrated.schema_version, SCENE_SCHEMA_VERSION);
        assert!(!migrated.entities.is_empty());
        assert!(migrated.entities.iter().all(|record| record.one_way_platform_2d.is_none() && record.one_way_platform_2d_source.is_none()));
    }
}

#[test]
fn one_way_migrates_original_mscene20_sprite_skin_archive() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Original d059c32 writer output from the committed SpriteSkin "Bend" scene.
    let path = root.join("src/format/fixtures/one_way_v20.bin");
    assert!(fs::read(&path).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V20));
    let migrated = load_scene_bin(&path).unwrap();
    let expected = load_scene_ron(&root.join("../../assets/sprite-skinning-2d/scenes/Bend.mscene.ron")).unwrap();
    assert_eq!(migrated, expected);
    let skin = migrated.entities.iter().find_map(|record| record.sprite_skin_2d.as_ref()).unwrap();
    assert!(skin.enabled && skin.rig_guid.is_some() && skin.rig_path.ends_with("TwoJointArm.spriterig.ron"));
    assert!(migrated.entities.iter().all(|record| record.one_way_platform_2d.is_none() && record.one_way_platform_2d_source.is_none()));
}
