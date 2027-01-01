use super::*;
use crate::{CanvasComponentEdit, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, PrefabSourceState, instantiate_linked_prefab};
use crate::prefab_diff::{PrefabFieldValue, prefab_field_ids, read_prefab_field, reconcile_scene_prefabs};
use crate::transaction::{NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog, TxError};
use std::collections::BTreeSet;

const LEGACY_RON: &str = include_str!("../../../me-scene/src/format/fixtures/canvas_effects_v30.ron");

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Canvas effects".into(), ops } }

fn edit(entity: Entity, value: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(value) }
}

fn apply(log: &mut TransactionLog, world: &mut World, op: SceneOp) -> u64 { log.apply(world, batch(vec![op])).unwrap().0 }

fn keys(world: &World, entity: Entity) -> &BTreeSet<String> { &world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields }

fn linked_fixture(shadow: UiShadow) -> (World, PrefabAsset, PrefabSourceRef, Entity, Entity) {
    let mut graphic = decode_scene_ron(LEGACY_RON).unwrap().entities.remove(1);
    graphic.parent_id = None;
    graphic.prefab_link = None;
    graphic.ui_shadow = Some(shadow);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Effects".into(), entities: vec![graphic] };
    let source = PrefabSourceRef { guid: None, path: "assets/Effects.prefab.ron".into() };
    let mut world = World::new();
    let a = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::NEG_X).unwrap()[0];
    let b = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap()[0];
    (world, prefab, source, a, b)
}

#[test]
fn canvas_effects_legacy_mscene30_and_ron_match() {
    let raw = include_bytes!("../../../me-scene/src/format/fixtures/canvas_effects_v30.bin");
    assert_eq!(&raw[..8], b"MSCENE30");
    let legacy = binary::decode_scene_bin(raw).unwrap();
    assert_eq!(legacy, decode_scene_ron(LEGACY_RON).unwrap());
    assert_eq!(legacy.schema_version, SCENE_SCHEMA_VERSION);
    assert!(legacy.entities.iter().all(|row| row.ui_shadow.is_none() && row.ui_outline.is_none()));
    let label = &legacy.entities[1];
    let text = label.ui_text.as_ref().unwrap();
    assert_eq!(text.font.as_ref().unwrap().path, "assets/fonts/Primary.ttf");
    assert_eq!(text.fallback_fonts[0].path, "assets/fonts/Fallback.ttc");
    assert_eq!(label.prefab_link.as_ref().unwrap().source_entity_id, 17);
    let ron = ron::to_string(scene_for_save(&legacy).unwrap().as_ref()).unwrap();
    assert!(!ron.contains("ui_shadow") && !ron.contains("ui_outline"));
    assert_eq!(&encode_scene_bin(&legacy).unwrap()[..8], binary::SCENE_BIN_MAGIC);
}

#[test]
fn canvas_effects_archive_materialized_prefab_snapshot_and_delete() {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    let shadow = UiShadow { enabled: false, offset: [-0.0, -32.0], ..Default::default() };
    let outline = UiOutline::default();
    scene.entities[1].ui_shadow = Some(shadow);
    scene.entities[1].ui_outline = Some(outline);
    let binary = encode_scene_bin(&scene).unwrap();
    let materialized = binary::decode_scene_bin(&binary).unwrap();
    let ron = ron::to_string(scene_for_save(&scene).unwrap().as_ref()).unwrap();
    assert_eq!(decode_scene_ron(&ron).unwrap(), materialized);
    let row = &materialized.entities[1];
    assert_eq!(row.ui_shadow, Some(shadow.normalized()));
    assert_eq!(row.ui_shadow.unwrap().offset[0].to_bits(), 0);
    assert_eq!(row.ui_outline, Some(outline));

    let mut world = World::new();
    let label = restore_scene_snapshot(&mut world, &materialized)[&2];
    assert_eq!(world.get::<PrefabInstanceNode>(label).unwrap().source_state, PrefabSourceState::MissingAsset);
    assert_eq!(world.get::<UiShadow>(label), Some(&shadow.normalized()));
    let prefab = crate::capture_prefab_subtree(&mut world, label).unwrap().prefab;
    let prefab = crate::upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    let copy = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[])[&prefab.entities[0].stable_id];
    assert_eq!(world.get::<UiOutline>(copy), Some(&outline));
    let snapshot = capture_scene_snapshot(&mut world, "Play author state");
    world.entity_mut(copy).remove::<UiOutline>();
    let copy = restore_scene_snapshot(&mut world, &snapshot)[&copy.to_bits()];
    assert_eq!(world.get::<UiShadow>(copy), Some(&shadow.normalized()));
    assert_eq!(world.get::<UiOutline>(copy), Some(&outline));
    let mut log = TransactionLog::default();
    apply(&mut log, &mut world, SceneOp::Despawn { entity_bits: copy.to_bits() });
    let restored = log.undo_with_restored(&mut world).unwrap().1[0];
    assert_eq!(world.get::<UiShadow>(restored), Some(&shadow.normalized()));
    assert_eq!(world.get::<UiOutline>(restored), Some(&outline));
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(restored).is_err());
}

#[test]
fn canvas_effects_invalid_author_edit_rolls_back_and_undo_keeps_raw_bits() {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    let invalid = UiShadow { offset: [-0.0, f32::from_bits(0x7fc0_0031)], ..Default::default() };
    let outline = UiOutline { width: 0.0, ..Default::default() };
    scene.entities[1].prefab_link = None;
    scene.entities[1].ui_shadow = Some(invalid);
    scene.entities[1].ui_outline = Some(outline);
    let scene = binary::decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    assert_eq!(scene.entities[1].ui_shadow, Some(invalid));
    let mut world = World::new();
    let label = restore_scene_snapshot(&mut world, &scene)[&2];
    let mut log = TransactionLog::default();
    let ops = vec![edit(label, CanvasComponentEdit::Shadow(Some(UiShadow::default()))),
        edit(label, CanvasComponentEdit::Outline(Some(UiOutline { width: 17.0, ..outline })))];
    assert!(matches!(log.apply(&mut world, batch(ops)), Err(TxError::InvalidCanvasGraphicEffect("Outline"))));
    assert_eq!(world.get::<UiShadow>(label), Some(&invalid));
    assert_eq!(world.get::<UiOutline>(label), Some(&outline));
    assert_eq!(log.undo_len(), 0);
    let negative_zero = UiOutline { width: -0.0, color: [-0.0, 0.0, 0.0, 1.0], ..outline };
    assert_eq!(apply(&mut log, &mut world, edit(label, CanvasComponentEdit::Outline(Some(negative_zero)))), NOOP_TRANSACTION_ID);
    apply(&mut log, &mut world, edit(label, CanvasComponentEdit::Shadow(Some(UiShadow::default()))));
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiShadow>(label), Some(&invalid));
    log.redo(&mut world).unwrap();
    assert!(world.get::<UiShadow>(label).unwrap().is_valid());
}

#[test]
fn canvas_effects_prefab_field_presence_and_source_propagation() {
    let source_shadow = UiShadow::default();
    let (mut world, mut prefab, source, a, b) = linked_fixture(source_shadow);
    let shadow = UiShadow { offset: [-0.0, 8.0], color: [1.0, 0.25, 0.0, 1.0], enabled: false, softness: 0.0 };
    let outline = UiOutline { width: 2.5, ..Default::default() };
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![edit(a, CanvasComponentEdit::Shadow(Some(shadow))), edit(a, CanvasComponentEdit::Outline(Some(outline)))])).unwrap();
    let all = BTreeSet::from(["ui_shadow.enabled".into(), "ui_shadow.color".into(), "ui_shadow.offset".into(), "ui_outline".into()]);
    assert_eq!(keys(&world, a), &all);
    assert_eq!(world.get::<UiShadow>(a).unwrap().offset[0].to_bits(), 0);
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert!(keys(&world, a).is_empty() && world.get::<UiOutline>(a).is_none());
    assert_eq!(world.get::<UiShadow>(a), Some(&source_shadow));
    log.redo(&mut world).unwrap();
    assert_eq!(keys(&world, a), &all);
    assert_eq!(world.get::<UiOutline>(a), Some(&outline));
    assert_eq!(world.get::<UiShadow>(b), Some(&source_shadow));
    assert!(keys(&world, b).is_empty() && world.get::<UiOutline>(b).is_none());

    apply(&mut log, &mut world, SceneOp::RevertPrefabField { entity_bits: a.to_bits(), field_key: "ui_shadow.offset".into() });
    assert_eq!(world.get::<UiShadow>(a).unwrap().offset, source_shadow.offset);
    assert_eq!(world.get::<UiShadow>(a).unwrap().color, shadow.color);
    assert!(!keys(&world, a).contains("ui_shadow.offset"));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiShadow>(a), Some(&shadow.normalized()));
    assert_eq!(keys(&world, a), &all);
    apply(&mut log, &mut world, SceneOp::RevertPrefabComponent { entity_bits: a.to_bits(), component_key: "ui_outline".into() });
    assert!(world.get::<UiOutline>(a).is_none() && !keys(&world, a).contains("ui_outline"));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiOutline>(a), Some(&outline));
    assert_eq!(keys(&world, a), &all);

    prefab.entities[0].ui_shadow = Some(UiShadow { offset: [1.0, 4.0], color: shadow.color, ..source_shadow });
    prefab.entities[0].ui_outline = Some(UiOutline { width: 9.0, ..Default::default() });
    let a_id = crate::scene_record_id(&world, a).unwrap();
    let b_id = crate::scene_record_id(&world, b).unwrap();
    let mut scene = capture_scene_document(&mut world, "propagation");
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source).unwrap().state.clone();
    registry.remember(source, state, prefab.clone());
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().resolved_instances, 2);
    let a = scene.entities.iter().find(|row| row.stable_id == a_id).unwrap();
    let b = scene.entities.iter().find(|row| row.stable_id == b_id).unwrap();
    assert_eq!(a.ui_shadow, Some(shadow.normalized()));
    assert_eq!(a.ui_outline, Some(outline));
    assert!(!a.prefab_link.as_ref().unwrap().overridden_fields.contains("ui_shadow.color"));
    assert_eq!((b.ui_shadow, b.ui_outline), (prefab.entities[0].ui_shadow, prefab.entities[0].ui_outline));
    let registered = prefab_field_ids(a);
    for key in ["ui_shadow", "ui_shadow.enabled", "ui_shadow.color", "ui_shadow.offset", "ui_outline", "ui_outline.enabled", "ui_outline.color", "ui_outline.width"] {
        let key = key.parse().unwrap();
        assert!(registered.contains(&key));
        assert!(read_prefab_field(a, &key).unwrap().is_some());
    }
}

#[test]
fn canvas_effects_prefab_repair_and_revert_preserve_invalid_source_bits() {
    let invalid = UiShadow { offset: [f32::from_bits(0x7fc0_0085), 35.0], ..Default::default() };
    let (mut world, _, _, a, b) = linked_fixture(invalid);
    let mut log = TransactionLog::default();
    let set_offset = |offset| SceneOp::SetPrefabField {
        entity_bits: a.to_bits(), field_key: "ui_shadow.offset".into(), value: Some(PrefabFieldValue::new(&offset).unwrap()),
    };
    assert!(log.apply(&mut world, batch(vec![set_offset([0.0_f32, 33.0])])).is_err());
    assert_eq!(log.undo_len(), 0);
    apply(&mut log, &mut world, set_offset([-0.0_f32, 4.5]));
    assert_eq!(world.get::<UiShadow>(a).unwrap().offset[0].to_bits(), 0);
    assert!(keys(&world, a).contains("ui_shadow.offset"));
    assert_eq!(world.get::<UiShadow>(b), Some(&invalid));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiShadow>(a), Some(&invalid));
    assert!(keys(&world, a).is_empty());
    log.redo(&mut world).unwrap();
    apply(&mut log, &mut world, SceneOp::RevertPrefabComponent { entity_bits: a.to_bits(), component_key: "ui_shadow".into() });
    assert_eq!(world.get::<UiShadow>(a), Some(&invalid));
    assert!(keys(&world, a).is_empty());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiShadow>(a).unwrap().offset, [0.0, 4.5]);
    assert!(keys(&world, a).contains("ui_shadow.offset"));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiShadow>(a), Some(&invalid));
    assert!(keys(&world, a).is_empty());
}
