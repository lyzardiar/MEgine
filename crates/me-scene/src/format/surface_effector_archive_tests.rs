use super::*;
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog};
use me_asset::{AssetMeta, ImporterKind};
use std::fs;

const OLD_RON: &str = include_str!("../../tests/fixtures/edge-collider-round3/legacy61.mscene.ron");
const OLD_BIN: &[u8] = include_bytes!("../../tests/fixtures/edge-collider-round3/legacy61.mscene.bin");
const PREDECESSOR_BIN: &[u8] = include_bytes!("fixtures/surface_effector_legacy_v65.bin");

fn artifact_dir(label: &str) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/subtask_ec38f766/{label}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

fn edit(entity: Entity, label: &str, value: Option<SurfaceEffector2D>) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::SurfaceEffector2D(value)),
    }] }
}

#[test]
fn surface_effector_archive_opens_frozen_scenes_and_preserves_source_and_meta() {
    let root = artifact_dir("legacy");
    let source = root.join("legacy.mscene.ron");
    fs::write(&source, OLD_RON).unwrap();
    let meta = AssetMeta::for_path("legacy.mscene.ron", ImporterKind::Scene);
    meta.write(&source).unwrap();
    let meta_path = AssetMeta::sidecar_path(&source);
    let meta_bytes = fs::read(&meta_path).unwrap();
    assert!(PREDECESSOR_BIN.starts_with(b"MSCENE65"));
    assert!(OLD_BIN.starts_with(b"MSCENE61"));
    let ron = load_scene_ron(&source).unwrap();
    assert_eq!(ron.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(ron.entities.len(), 5);
    assert!(ron.entities.iter().all(|entity| entity.surface_effector_2d.is_none()));
    let mut world = World::new();
    let play = |world: &mut World, scene: &SceneAsset| {
        try_restore_scene_snapshot(world, scene).unwrap();
        let play = capture_scene_snapshot(world, &scene.name);
        try_restore_scene_snapshot(world, &play).unwrap();
        assert_eq!(world.query::<&SurfaceEffector2D>().iter(world).count(), 0);
    };
    play(&mut world, &ron);
    for (name, bytes) in [("legacy61.mscene.bin", OLD_BIN), ("legacy65.mscene.bin", PREDECESSOR_BIN)] {
        let path = root.join(name);
        fs::write(&path, bytes).unwrap();
        let migrated = binary::load_scene_bin(&path).unwrap();
        assert_eq!(migrated, ron);
        play(&mut world, &migrated);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(fs::read(&source).unwrap(), OLD_RON.as_bytes());
    assert_eq!(fs::read(&meta_path).unwrap(), meta_bytes);
    save_scene_ron(&source, &ron).unwrap();
    let saved = fs::read_to_string(&source).unwrap();
    assert!(saved.contains("schema_version: 66"));
    assert!(!saved.contains("surface_effector_2d"));
    assert_eq!(load_scene_ron(&source).unwrap(), ron);
    assert_eq!(fs::read(&meta_path).unwrap(), meta_bytes);
    assert_eq!(AssetMeta::read(&source, "legacy.mscene.ron", ImporterKind::Scene).unwrap().guid, meta.guid);
}

#[test]
fn surface_effector_archive_roundtrips_author_fields_through_cook_and_play_snapshot() {
    let root = artifact_dir("roundtrip");
    let source = root.join("surface.mscene.ron");
    let cooked = root.join("surface.mscene.bin");
    let mut scene = decode_scene_ron(OLD_RON).unwrap();
    let authored = SurfaceEffector2D { enabled: false, speed: -1.25, affect_layers: 0x8000_0002 };
    scene.entities[0].surface_effector_2d = Some(authored);
    scene.entities[1].surface_effector_2d = Some(SurfaceEffector2D { enabled: true, speed: f32::INFINITY, affect_layers: 0 });
    save_scene_ron(&source, &scene).unwrap();
    let reopened = load_scene_ron(&source).unwrap();
    assert_eq!(reopened.entities[0].surface_effector_2d, Some(authored));
    assert_eq!(reopened.entities[1].surface_effector_2d, Some(SurfaceEffector2D { enabled: true, speed: 0.0, affect_layers: 0 }));
    binary::save_scene_bin(&cooked, &reopened).unwrap();
    let cooked_bytes = fs::read(&cooked).unwrap();
    assert!(cooked_bytes.starts_with(b"MSCENE66"));
    assert_eq!(binary::decode_scene_bin(&binary::encode_scene_bin(&scene).unwrap()).unwrap(), reopened);
    assert_eq!(binary::load_scene_bin(&cooked).unwrap(), reopened);
    for scene in [reopened, binary::load_scene_bin(&cooked).unwrap()] {
        let mut world = World::new();
        let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
        let entity = ids[&1];
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&authored));
        let mut history = TransactionLog::default();
        let edited = SurfaceEffector2D { enabled: true, ..authored };
        history.apply(&mut world, edit(entity, "Enable", Some(edited))).unwrap();
        let play = capture_scene_snapshot(&mut world, "Play");
        world.entity_mut(entity).insert(SurfaceEffector2D { speed: 7.0, ..edited });
        let restored = try_restore_scene_snapshot(&mut world, &play).unwrap();
        history.rebind_scene_entities(&restored);
        let entity = restored[&entity.to_bits()];
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&edited));
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&authored));
        history.redo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(entity), Some(&edited));
    }
}

#[test]
fn surface_effector_archive_transactions_restore_fields_and_deleted_subtree() {
    let mut world = World::new();
    let parent = world.spawn((SceneName("Root".into()), LocalTransform::IDENTITY)).id();
    let child = world.spawn((SceneName("Belt".into()), LocalTransform::IDENTITY, ParentEntity(parent))).id();
    let mut history = TransactionLog::default();
    let add = SurfaceEffector2D::default();
    let speed = SurfaceEffector2D { speed: -1000.0, ..add };
    let mask = SurfaceEffector2D { affect_layers: 0x8000_0000, ..speed };
    for (label, input, before, after) in [
        ("Add", Some(add), None, Some(add)),
        ("Speed", Some(SurfaceEffector2D { speed: -1500.0, ..add }), Some(add), Some(speed)),
        ("Layers", Some(mask), Some(speed), Some(mask)),
        ("Remove", None, Some(mask), None),
    ] {
        history.apply(&mut world, edit(child, label, input)).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), after);
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), before);
        history.redo(&mut world).unwrap();
        assert_eq!(world.get::<SurfaceEffector2D>(child).copied(), after);
    }
    history.undo(&mut world).unwrap();
    history.apply(&mut world, TransactionBatch { label: "Delete subtree".into(), ops: [child, parent].map(|entity| SceneOp::Despawn { entity_bits: entity.to_bits() }).into() }).unwrap();
    assert!(world.get_entity(child).is_err() && world.get_entity(parent).is_err());
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    let belt = *restored.iter().find(|&&entity| world.get::<SurfaceEffector2D>(entity).is_some()).unwrap();
    let root = world.get::<ParentEntity>(belt).unwrap().0;
    assert!(restored.contains(&root));
    assert_eq!(world.get::<SurfaceEffector2D>(belt), Some(&mask));
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(belt).is_err() && world.get_entity(root).is_err());
}
