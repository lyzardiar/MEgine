use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree};
use std::{fs, path::PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/format/fixtures").join(name)
}

fn artifacts(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(format!("subtask-f3ddc635-{name}-{}", std::process::id()))
}

#[test]
fn sorting_group_frozen_history_migrates_without_group_and_reopens() {
    let dir = artifacts("history");
    // MSCENE18: unchanged save_scene_bin at 213b2a2, delivered by 8727670.
    // MSCENE19: unchanged save_scene_bin at 105decf with the adjacent RON, from b4a2e0a.
    for (version, name) in [(17, "canvas_group_v17"), (18, "joints_v18"), (19, "sprite_skin_v19")] {
        let bin = fixture(&format!("{name}.bin"));
        let ron = fixture(&format!("{name}.ron"));
        let bytes = fs::read(&bin).unwrap();
        assert!(bytes.starts_with(format!("MSCENE{version:02}").as_bytes()));
        let scene = load_scene_bin(&bin).unwrap();
        assert_eq!(scene, load_scene_ron(&ron).unwrap(), "{name}");
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert!(scene.entities.iter().all(|record| record.sorting_group.is_none()));
        let saved = dir.join(format!("{name}.mscene.bin"));
        save_scene_bin(&saved, &scene).unwrap();
        assert!(fs::read(&saved).unwrap().starts_with(SCENE_BIN_MAGIC));
        assert_eq!(load_scene_bin(&saved).unwrap(), scene);
        assert_eq!(fs::read(bin).unwrap(), bytes);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sorting_group_ron_binary_defaults_unknown_names_and_guid() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-group/scenes");
    let old_ron = source.join("Main.mscene.ron");
    let old_meta = source.join("Main.mscene.ron.meta");
    let (old_bytes, sidecar) = (fs::read(&old_ron).unwrap(), fs::read(&old_meta).unwrap());
    let mut scene = load_scene_ron(&old_ron).unwrap();
    assert!(scene.entities.iter().all(|record| record.sorting_group.is_none()));

    let defaults: SerializedSortingGroup = ron::from_str("()").unwrap();
    assert_eq!(defaults, SerializedSortingGroup {
        enabled: true, sorting_layer: "Default".into(), order_in_layer: 0, sort_at_root: false,
    });
    let authored = SerializedSortingGroup { enabled: false, sorting_layer: " Unknown 层 ".into(), order_in_layer: i32::MIN, sort_at_root: true };
    scene.entities[0].sorting_group = Some(authored.clone());
    scene.entities[1].sorting_group = Some(SerializedSortingGroup { sorting_layer: " \t ".into(), order_in_layer: i32::MAX, ..defaults.clone() });
    let dir = artifacts("roundtrip");
    let ron = dir.join("Main.mscene.ron");
    let bin = dir.join("Main.mscene.bin");
    let meta = dir.join("Main.mscene.ron.meta");
    fs::create_dir_all(&dir).unwrap();
    fs::copy(&old_meta, &meta).unwrap();

    let mut world = World::new();
    let live = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(world.get::<SerializedSortingGroup>(live[&scene.entities[1].stable_id]).unwrap().sorting_layer, "Default");
    // Exercise the upgrade path on externally authored RON before saving the live scene.
    let text = ron::to_string(&scene).unwrap();
    fs::write(&ron, text).unwrap();
    let mut expected = scene.clone();
    expected.entities[1].sorting_group.as_mut().unwrap().sorting_layer = "Default".into();
    assert_eq!(load_scene_ron(&ron).unwrap(), expected);

    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = fs::read_to_string(&ron).unwrap();
    assert_eq!(text.matches("sorting_group:").count(), 2);
    assert_eq!(load_scene_ron(&ron).unwrap(), expected);
    assert_eq!(load_scene_bin(&bin).unwrap(), expected);
    assert_eq!(fs::read(&meta).unwrap(), sidecar);
    assert_eq!(fs::read(&old_meta).unwrap(), sidecar);
    assert_eq!(fs::read(&old_ron).unwrap(), old_bytes);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sorting_group_nested_prefab_and_clipboard_preserve_fields() {
    let mut world = World::new();
    let outer = SerializedSortingGroup { order_in_layer: -12, ..Default::default() };
    let inner = SerializedSortingGroup { sort_at_root: true, sorting_layer: " Unknown ".into(), ..Default::default() };
    let root = world.spawn(outer.clone()).id();
    let child = world.spawn((inner.clone(), ParentEntity(root))).id();
    let scene = capture_scene_document(&mut world, "nested");
    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
    let instances = instantiate_prefab(&mut world, &prefab, Vec3::X, &[]);
    let instance = instances.iter().copied().find(|&entity| world.get::<SerializedSortingGroup>(entity) == Some(&inner)).unwrap();
    let parent = world.get::<ParentEntity>(instance).unwrap().0;
    assert!(instances.contains(&parent));
    assert_eq!(world.get::<SerializedSortingGroup>(parent), Some(&outer));

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut log = TransactionLog::default();
    let (_, copies) = log.apply(&mut world, TransactionBatch {
        label: "paste sorting group".into(), ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }],
    }).unwrap();
    assert_eq!(copies.len(), 2);
    assert_eq!(world.get::<SerializedSortingGroup>(copies[0]), Some(&outer));
    assert_eq!(world.get::<SerializedSortingGroup>(copies[1]), Some(&inner));
    assert_eq!(world.get::<ParentEntity>(copies[1]), Some(&ParentEntity(copies[0])));
    assert_eq!(world.get::<ParentEntity>(child), Some(&ParentEntity(root)));
}
