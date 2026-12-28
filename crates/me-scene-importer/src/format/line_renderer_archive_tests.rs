use super::*;
use crate::{PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree, instantiate_linked_prefab, save_prefab_subtree};
use bevy_ecs::system::RunSystemOnce;
use me_ecs::{HierarchyBuckets, WorldTransform, propagate_transforms_system};

const LEGACY_RON: &str = include_str!("../../../me-scene/src/format/fixtures/line-renderer-legacy-v61.ron");
const LEGACY_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/line-renderer-legacy-v61.bin");

fn authored_line() -> LineRenderer2D {
    LineRenderer2D {
        enabled: false, points: vec![[-4.0, 0.0], [-2.0, -2.0], [0.0, 4.0]], closed: true,
        width: 0.75, color: [0.2, 0.4, 0.6, 0.8], sorting_layer: "Historical layer".into(), order_in_layer: -17,
    }
}

fn authored_world() -> (World, Entity, Entity) {
    let mut world = World::new();
    let parent = world.spawn((SceneName("Parent".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let child = world.spawn((SceneName("Line".into()), LocalTransform { translation: [0.0, 0.0, 3.0], ..LocalTransform::IDENTITY },
        WorldTransform::IDENTITY, ParentEntity(parent), authored_line())).id();
    (world, parent, child)
}

fn test_dir(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("me-scene-line-{}-{label}", std::process::id()))
}

#[test]
fn line_renderer_archive_migrates_real_v61_scene() {
    assert!(LEGACY_BIN.starts_with(b"MSCENE61"));
    let source: SceneAsset = ron::from_str(LEGACY_RON).unwrap();
    assert_eq!(source.schema_version, 61);
    let ron = decode_scene_ron(LEGACY_RON).unwrap();
    let bin = binary::decode_scene_bin(LEGACY_BIN).unwrap();
    assert_eq!(ron.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(ron, bin);
    assert_eq!(source.entities, bin.entities);
    assert_eq!(bin.entities.len(), 16);
    assert!(bin.entities.iter().all(|record| record.line_renderer_2d.is_none()));
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &bin).unwrap();
    assert_eq!(ids.len(), 16);
    assert_eq!(world.query::<&LineRenderer2D>().iter(&world).count(), 0);
}

#[test]
fn line_renderer_archive_roundtrips_points_and_hierarchy() {
    let (mut world, parent, child) = authored_world();
    let before = LineRenderer2D { enabled: true, ..authored_line() };
    world.entity_mut(child).insert(before.clone());
    for (entity, translation, rotation, scale) in [
        (parent, [13.0, -7.0, 0.0], [0.0, 0.0, 0.6, 0.8], [2.0, 3.0, 1.0]),
        (child, [4.0, 5.0, 3.0], [0.0, 0.0, 0.8, 0.6], [3.0, 2.0, 1.0]),
    ] {
        world.entity_mut(entity).insert(LocalTransform { translation, rotation, scale, ..LocalTransform::IDENTITY });
    }
    assert_eq!(world.get::<LineRenderer2D>(child), Some(&before));
    let document = capture_scene_document(&mut world, "Archive");
    let owner = document.entities.iter().find(|record| record.name == "Line").unwrap();
    let dir = test_dir("roundtrip");
    let ron_path = dir.join("line.mscene.ron");
    let bin_path = dir.join("line.mscene.bin");
    save_scene_ron(&ron_path, &document).unwrap();
    binary::save_scene_bin(&bin_path, &document).unwrap();
    assert!(std::fs::read(&bin_path).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
    for restored in [load_scene_ron(&ron_path).unwrap(), binary::load_scene_bin(&bin_path).unwrap()] {
        assert_eq!(document, restored);
        let mut app = me_app::App::new();
        let reopened = &mut app.world;
        let ids = try_restore_scene_snapshot(reopened, &restored).unwrap();
        let entity = ids[&owner.stable_id];
        assert_eq!(reopened.get::<LineRenderer2D>(entity), Some(&before));
        assert_eq!(reopened.get::<ParentEntity>(entity).unwrap().0, ids[&owner.parent_id.unwrap()]);
        reopened.init_resource::<HierarchyBuckets>();
        reopened.run_system_once(propagate_transforms_system).unwrap();
        assert_eq!(reopened.get::<WorldTransform>(entity).unwrap().matrix[14], 3.0);
    }
    std::fs::remove_file(ron_path).unwrap();
    std::fs::remove_file(bin_path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn line_renderer_archive_copy_delete_undo_and_prefab_share_the_snapshot() {
    let (mut world, parent, child) = authored_world();
    let line = authored_line();
    let subtree = capture_scene_subtree(&mut world, parent).unwrap();
    let mut history = TransactionLog::default();
    let (_, copied) = history.apply(&mut world, TransactionBatch { label: "Duplicate".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [10.0, 0.0, 0.0] },
    ] }).unwrap();
    assert_eq!(world.get::<LineRenderer2D>(copied[1]), Some(&line));
    history.apply(&mut world, TransactionBatch { label: "Delete".into(), ops: vec![SceneOp::Despawn { entity_bits: child.to_bits() }] }).unwrap();
    assert!(world.get_entity(child).is_err());
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    assert_eq!(world.get::<LineRenderer2D>(restored[0]), Some(&line));
    assert_eq!(world.get::<ParentEntity>(restored[0]).unwrap().0, parent);
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(restored[0]).is_err());

    let dir = test_dir("prefab");
    std::fs::create_dir_all(&dir).unwrap();
    let relative = "assets/Line.prefab.ron";
    let saved = save_prefab_subtree(&mut world, copied[0], &dir, relative).unwrap();
    let prefab: PrefabAsset = ron::from_str(&std::fs::read_to_string(dir.join(relative)).unwrap()).unwrap();
    let mut instance = World::new();
    let linked = instantiate_linked_prefab(&mut instance, &prefab, PrefabSourceRef::from(&saved.asset), Vec3::ZERO).unwrap();
    assert_eq!(instance.get::<LineRenderer2D>(linked[1]), Some(&line));
    std::fs::remove_file(&saved.asset.path).unwrap();
    std::fs::remove_file(me_asset::AssetMeta::sidecar_path(&saved.asset.path)).unwrap();
    std::fs::remove_dir(dir.join("assets")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn line_renderer_archive_rejects_invalid_values_before_world_changes() {
    let (mut world, parent, child) = authored_world();
    let mut invalid = capture_scene_document(&mut world, "Invalid");
    let owner = invalid.entities.iter_mut().find(|record| record.line_renderer_2d.is_some()).unwrap();
    let owner_id = owner.stable_id;
    owner.line_renderer_2d.as_mut().unwrap().width = -1.0;
    let ron = ron::to_string(&invalid).unwrap();
    let mut bytes = binary::SCENE_BIN_MAGIC.to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&invalid).unwrap());

    let assert_invalid = |error: SceneFormatError| {
        assert!(matches!(error, SceneFormatError::InvalidLineRenderer2D { entity, reason, .. } if entity == owner_id && reason.starts_with("width:")));
    };
    assert_invalid(decode_scene_ron(&ron).unwrap_err());
    assert_invalid(binary::decode_scene_bin(&bytes).unwrap_err());
    assert_invalid(scene_for_save(&invalid).unwrap_err());
    assert_invalid(try_restore_scene_snapshot(&mut world, &invalid).unwrap_err());
    assert_eq!(world.get::<LineRenderer2D>(child), Some(&authored_line()));
    assert_eq!(world.get::<ParentEntity>(child).unwrap().0, parent);

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: invalid.name, entities: invalid.entities };
    let mut target = World::new();
    let target_entity_count = target.entities().len();
    assert!(instantiate_prefab_with_map(&mut target, &prefab, Vec3::ZERO, &[]).is_empty());
    assert_eq!(target.entities().len(), target_entity_count);

    world.get_mut::<LineRenderer2D>(child).unwrap().width = -1.0;
    let subtree = capture_scene_subtree(&mut world, parent).unwrap();
    let batch = TransactionBatch { label: "Invalid paste".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] },
    ] };
    let mut history = TransactionLog::default();
    let world_entity_count = world.entities().len();
    assert!(!history.dry_run(&world, &batch).valid);
    assert!(history.apply(&mut world, batch).unwrap_err().to_string().contains("line_renderer_2d.width"));
    assert_eq!(world.entities().len(), world_entity_count);
    assert_eq!(history.undo_len(), 0);
}
