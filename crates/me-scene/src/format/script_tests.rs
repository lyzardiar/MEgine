use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_scene_subtree};
use me_asset::{AssetMeta, ImporterKind, ScriptAssetIndex};
use me_base::AssetGuid;
use me_script::model::{ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue};
use std::path::PathBuf;

fn test_artifact(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_8e75d9f6");
    dir.join(format!("{name}-{}", std::process::id()))
}

fn field(name: &str, value: ScriptFieldValue) -> ScriptFieldEntry { ScriptFieldEntry { name: name.into(), value } }

fn script(guid: Option<AssetGuid>, path: &str, fields: Vec<ScriptFieldEntry>) -> ScriptSlot {
    ScriptSlot { script_guid: guid, script_path: path.into(), fields, ..Default::default() }
}

fn reference(world: &World, owner: Entity, field_index: usize) -> ScriptEntityRef {
    let ScriptFieldValue::EntityRef(reference) = world.get::<ScriptComponents>(owner).unwrap().slots[0].fields[field_index].value else {
        panic!("expected script entity reference");
    };
    reference
}

fn replace_scripts(log: &mut TransactionLog, world: &mut World, entity: Entity, before: ScriptComponents, after: ScriptComponents) {
    let batch = TransactionBatch {
        label: "edit_script_slot".into(),
        ops: vec![SceneOp::SetScripts { entity_bits: entity.to_bits(), before, after }],
    };
    assert!(log.dry_run(world, &batch).valid);
    log.apply(world, batch).unwrap();
}

#[test]
fn scripts_roundtrip_every_field_and_rebind_scene_references() {
    let mut world = World::new();
    let owner = world.spawn((LocalTransform::IDENTITY, SiblingIndex(0))).id();
    let target = world.spawn((LocalTransform::IDENTITY, SiblingIndex(1))).id();
    let missing = world.spawn(LocalTransform::IDENTITY).id();
    let saved_missing_id = 873;
    let guid = AssetGuid::from_hash(b"script");
    let fields = vec![
        field("target", ScriptFieldValue::EntityRef(ScriptEntityRef::bind(target))),
        field("stale", ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(missing, saved_missing_id))),
        field("unassigned", ScriptFieldValue::EntityRef(ScriptEntityRef::Unassigned)),
        field("bool", ScriptFieldValue::Bool(false)),
        field("historical_i32", ScriptFieldValue::I32(i32::MIN)),
        field("f32", ScriptFieldValue::F32(-32.5)),
        field("vec2", ScriptFieldValue::Vec2([1.25, -1.0])),
        field("vec3", ScriptFieldValue::Vec3([1.0, 2.0, 3.0])),
        field("color", ScriptFieldValue::Color([0.125, 0.5, 0.75, 1.0])),
        field("text", ScriptFieldValue::Str("旧字段 🚀".into())),
        field("asset", ScriptFieldValue::AssetRef { guid: Some(guid), path: "assets/old-missing.png".into() }),
    ];
    let mut scripts = ScriptComponents::default();
    assert_eq!(scripts.add_slot(script(Some(guid), "assets/missing.js", fields)), Some(1));
    scripts.slots[0].enabled = false;
    assert_eq!(scripts.add_slot(ScriptSlot::default()), Some(2));
    scripts.slots.pop();
    world.entity_mut(owner).insert(scripts);
    world.despawn(missing);
    let replacement = world.spawn(LocalTransform::IDENTITY).id();
    assert_ne!(replacement, missing);
    let scene = capture_scene_snapshot(&mut world, "Scripts");
    assert_eq!(scene.entities[0].scripts_next_slot_id, Some(3));
    assert_eq!(scene.entities[0].scripts[0].fields[1].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(saved_missing_id)));
    assert!(scene.entities[1].scripts.is_empty() && scene.entities[1].scripts_next_slot_id.is_none());

    let dir = test_artifact("roundtrip");
    let ron = dir.join("Scripts.mscene.ron");
    let bin = dir.join("Scripts.mscene.bin");
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert_eq!(text.matches("scripts:").count(), 1);
    assert_eq!(text.matches("scripts_next_slot_id:").count(), 1);
    assert!(text.contains("Missing(873)") && !text.contains("Bound"));
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    let loaded = load_scene_bin(&bin).unwrap();
    assert_eq!(loaded, scene);

    let restored = restore_scene_snapshot(&mut world, &loaded);
    let new_owner = restored[&owner.to_bits()];
    let new_target = restored[&target.to_bits()];
    assert_ne!(new_target, target);
    assert_eq!(reference(&world, new_owner, 0).target(&world), Some(new_target));
    assert_eq!(reference(&world, new_owner, 1), ScriptEntityRef::Missing(saved_missing_id));
    world.despawn(new_target);
    let recaptured = capture_scene_snapshot(&mut world, "Scripts");
    assert_eq!(recaptured.entities[0].scripts[0].fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(target.to_bits())));

    world.get_mut::<ScriptComponents>(new_owner).unwrap().slots.clear();
    let cleared = capture_scene_snapshot(&mut world, "Cleared");
    save_scene_ron(&ron, &cleared).unwrap();
    save_scene_bin(&bin, &cleared).unwrap();
    assert_eq!(load_scene_ron(&ron).unwrap(), cleared);
    let reloaded = restore_scene_snapshot(&mut world, &load_scene_bin(&bin).unwrap());
    let mut scripts = world.get_mut::<ScriptComponents>(reloaded[&new_owner.to_bits()]).unwrap();
    assert!(scripts.slots.is_empty());
    assert_eq!(scripts.add_slot(ScriptSlot::default()), Some(3));
    std::fs::remove_file(ron).unwrap();
    std::fs::remove_file(bin).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn script_documents_use_authored_ids_for_live_and_copied_references() {
    let mut world = World::new();
    let owner = world.spawn((LocalTransform::IDENTITY, SceneRecordId(42))).id();
    let target = world.spawn((LocalTransform::IDENTITY, SceneRecordId(99))).id();
    let mut scripts = ScriptComponents::default();
    scripts.add_slot(script(None, "", vec![field("target", ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(target, 99)))]));
    world.entity_mut(owner).insert(scripts);

    let scene = capture_scene_document(&mut world, "Authored script references");
    let authored = scene.entities.iter().find(|record| record.stable_id == 42).unwrap();
    assert_eq!(authored.scripts[0].fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(99)));

    let subtree = capture_scene_subtree(&mut world, owner).unwrap();
    let mut other = World::new();
    let copy = TransactionLog::default().apply(&mut other, TransactionBatch { label: "Paste script".into(), ops: vec![
        SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] },
    ] }).unwrap().1[0];
    assert_eq!(reference(&other, copy, 0), ScriptEntityRef::Missing(99));
}

#[test]
fn script_transactions_keep_slot_ids_fields_and_water_mark() {
    let mut world = World::new();
    let owner = world.spawn(LocalTransform::IDENTITY).id();
    let mut history = TransactionLog::default();
    let empty = ScriptComponents::default();
    let mut initial = empty.clone();
    initial.add_slot(script(None, "assets/first.js", vec![field("orphan", ScriptFieldValue::I32(-72))]));
    initial.add_slot(script(None, "assets/second.js", vec![field("drift", ScriptFieldValue::Str("saved".into()))]));
    replace_scripts(&mut history, &mut world, owner, empty, initial.clone());
    let mut edited = initial.clone();
    edited.slots.swap(0, 1);
    edited.slots[0].enabled = false;
    edited.slots[0].fields[0].value = ScriptFieldValue::F32(4.0);
    edited.slots[1].fields.clear();
    // A continuous edit can preview the final value in the World before committing.
    world.entity_mut(owner).insert(edited.clone());
    replace_scripts(&mut history, &mut world, owner, initial.clone(), edited.clone());
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&initial));
    history.redo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&edited));

    replace_scripts(&mut history, &mut world, owner, edited.clone(), ScriptComponents::default());
    let cleared = ScriptComponents { next_slot_id: 3, ..Default::default() };
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&cleared));
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&edited));
    history.redo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&cleared));
    let mut added = cleared.clone();
    assert_eq!(added.add_slot(ScriptSlot::default()), Some(3));
    let bad = TransactionBatch { label: "rollback".into(), ops: vec![
        SceneOp::SetScripts { entity_bits: owner.to_bits(), before: cleared.clone(), after: added.clone() },
        SceneOp::SetScripts { entity_bits: u64::MAX, before: cleared.clone(), after: added.clone() },
    ] };
    assert!(history.apply(&mut world, bad).is_err());
    assert_eq!(world.get::<ScriptComponents>(owner), Some(&cleared));
    replace_scripts(&mut history, &mut world, owner, cleared, added);
    history.undo(&mut world).unwrap();
    history.redo(&mut world).unwrap();
    assert_eq!(world.get::<ScriptComponents>(owner).unwrap().slots[0].slot_id, 3);
    history.undo(&mut world).unwrap();
    let mut scripts = world.get_mut::<ScriptComponents>(owner).unwrap();
    assert!(scripts.slots.is_empty());
    assert_eq!(scripts.add_slot(ScriptSlot::default()), Some(4));
}

#[test]
fn script_history_rebinds_after_target_deletion_and_scene_restore() {
    let mut world = World::new();
    let owner = world.spawn(LocalTransform::IDENTITY).id();
    let target = world.spawn(LocalTransform::IDENTITY).id();
    let mut history = TransactionLog::default();
    let mut scripts = ScriptComponents::default();
    scripts.add_slot(script(None, "", vec![field("ref", ScriptFieldValue::EntityRef(ScriptEntityRef::bind(target)))]));
    replace_scripts(&mut history, &mut world, owner, ScriptComponents::default(), scripts);
    history.apply(&mut world, TransactionBatch {
        label: "delete_target".into(),
        ops: vec![SceneOp::Despawn { entity_bits: target.to_bits() }],
    }).unwrap();
    assert_eq!(reference(&world, owner, 0), ScriptEntityRef::Missing(target.to_bits()));
    history.undo(&mut world).unwrap();
    let restored_target = reference(&world, owner, 0).target(&world).unwrap();
    assert_ne!(restored_target, target);
    history.redo(&mut world).unwrap();
    assert_eq!(reference(&world, owner, 0), ScriptEntityRef::Missing(target.to_bits()));
    history.undo(&mut world).unwrap();
    let restored_target = reference(&world, owner, 0).target(&world).unwrap();
    let scene = capture_scene_snapshot(&mut world, "Script history");
    let map = restore_scene_snapshot(&mut world, &scene);
    history.rebind_scene_entities(&map);
    let owner = map[&owner.to_bits()];
    let target = map[&restored_target.to_bits()];
    history.undo(&mut world).unwrap();
    assert!(world.get::<ScriptComponents>(owner).unwrap().slots.is_empty());
    history.redo(&mut world).unwrap();
    assert_eq!(reference(&world, owner, 0).target(&world), Some(target));
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(target).is_err());
    assert!(matches!(reference(&world, owner, 0), ScriptEntityRef::Missing(_)));
}

#[test]
fn script_refs_copy_and_instantiate_only_within_the_correct_scene() {
    let mut world = World::new();
    let root = world.spawn((LocalTransform::IDENTITY, SceneName("Root".into()))).id();
    let child = world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SceneName("Target".into()))).id();
    let external = world.spawn(LocalTransform::IDENTITY).id();
    let mut scripts = ScriptComponents::default();
    scripts.add_slot(script(None, "", vec![
        field("child", ScriptFieldValue::EntityRef(ScriptEntityRef::bind(child))),
        field("external", ScriptFieldValue::EntityRef(ScriptEntityRef::bind(external))),
    ]));
    world.entity_mut(root).insert(scripts);
    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let paste = |world: &mut World| TransactionLog::default().apply(world, TransactionBatch {
        label: "paste_script".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] }],
    }).unwrap().1;
    let same_scene = paste(&mut world);
    assert_eq!(reference(&world, same_scene[0], 0).target(&world), Some(same_scene[1]));
    assert_eq!(reference(&world, same_scene[0], 1).target(&world), Some(external));

    let mut second_world = World::new();
    for _ in 0..3 { second_world.spawn(LocalTransform::IDENTITY); }
    let other_scene = paste(&mut second_world);
    assert_eq!(reference(&second_world, other_scene[0], 0).target(&second_world), Some(other_scene[1]));
    assert_eq!(reference(&second_world, other_scene[0], 1), ScriptEntityRef::Missing(external.to_bits()));

    let scene = capture_scene_snapshot(&mut world, "Prefab");
    let prefab = PrefabAsset {
        schema_version: scene.schema_version,
        name: scene.name,
        entities: scene.entities.into_iter().filter(|record| [root.to_bits(), child.to_bits()].contains(&record.stable_id)).collect(),
    };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let copy = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    let new_root = *copy.iter().find(|&&entity| world.get::<ScriptComponents>(entity).is_some()).unwrap();
    let new_child = reference(&world, new_root, 0).target(&world).unwrap();
    assert_ne!(new_child, child);
    assert_eq!(world.get::<ParentEntity>(new_child), Some(&ParentEntity(new_root)));
    assert_eq!(reference(&world, new_root, 1), ScriptEntityRef::Missing(external.to_bits()));
}

#[test]
fn explicit_save_repairs_only_guid_verified_script_paths() {
    let dir = test_artifact("assets");
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let moved = "assets/Moved.mjs";
    let old = "assets/Old.js";
    let guid = AssetGuid::from_hash(old.as_bytes());
    let original = AssetMeta::for_path(old, ImporterKind::Script);
    std::fs::write(dir.join(moved), "export default {};").unwrap();
    original.write(&dir.join(moved)).unwrap();
    let conflicting = AssetMeta::for_path("replacement", ImporterKind::Script);
    std::fs::write(dir.join(old), "export default {};").unwrap();
    conflicting.write(&dir.join(old)).unwrap();
    let missing_guid = AssetGuid::from_hash(b"missing");
    let drift = vec![field("orphan", ScriptFieldValue::AssetRef { guid: Some(guid), path: "old_field_path".into() })];
    let mut scripts = ScriptComponents::default();
    scripts.add_slot(script(Some(guid), "assets\\Old.js", drift.clone()));
    scripts.add_slot(script(Some(missing_guid), old, drift.clone()));
    scripts.add_slot(script(None, "../../outside.js", drift.clone()));
    let mut world = World::new();
    world.spawn((LocalTransform::IDENTITY, scripts));
    let mut scene = capture_scene_snapshot(&mut world, "Paths");
    let initial = scene.clone();
    let index = ScriptAssetIndex::scan(&dir).unwrap();
    assert_eq!(scene.refresh_script_paths(&index), 1);
    assert_eq!(scene.entities[0].scripts[0].script_path, moved);
    assert_eq!(scene.entities[0].scripts[0].fields, drift);
    assert_eq!(scene.entities[0].scripts[1..], initial.entities[0].scripts[1..]);
    let path = dir.join("paths.mscene.ron");
    save_scene_ron(&path, &scene).unwrap();
    assert_eq!(load_scene_ron(&path).unwrap(), scene);
    conflicting.write(&dir.join(moved)).unwrap();
    let mut scene = initial.clone();
    assert_eq!(scene.refresh_script_paths(&index), 0);
    assert_eq!(scene, initial);
    original.write(&dir.join(moved)).unwrap();
    original.write(&dir.join(old)).unwrap();
    assert_eq!(scene.refresh_script_paths(&ScriptAssetIndex::scan(&dir).unwrap()), 0);
    assert_eq!(scene, initial);
    for asset in [dir.join(old), dir.join(moved)] {
        std::fs::remove_file(AssetMeta::sidecar_path(&asset)).unwrap();
        std::fs::remove_file(asset).unwrap();
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(assets).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
