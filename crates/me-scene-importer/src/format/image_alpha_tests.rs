use super::*;
use crate::{CanvasComponentEdit, PrefabInstanceNode, SceneOp, TransactionBatch, TransactionLog, instantiate_linked_prefab,
    transaction::NOOP_TRANSACTION_ID, PrefabSourceRef, PrefabSourceRegistry, SerializedPrefabLink, materialize_scene_variants,
    prefab_diff::{PrefabFieldValue, read_prefab_field, write_prefab_field}, prefab_variant::{PrefabVariantDocument, PrefabVariantOp}};
use me_asset::{AssetMeta, ImporterKind};
use std::{fs, path::PathBuf};

const LEGACY_RON: &str = include_str!("../../../me-scene/src/format/fixtures/image_alpha_hit_v44.ron");
const LEGACY_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/image_alpha_hit_v44.bin");
const IMAGE: u64 = 20;
const KEY: &str = "ui_image.alpha_hit_threshold";

fn scratch(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/canvas-image-alpha-hit/subtask_dce5d014")
        .join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn row(scene: &SceneAsset, id: u64) -> &EntityRecord {
    scene.entities.iter().find(|record| record.stable_id == id).unwrap()
}

fn image(scene: &SceneAsset, id: u64) -> &UiImage { row(scene, id).ui_image.as_ref().unwrap() }

#[test]
fn image_alpha_reads_prior_writer_archives_and_legacy_prefab_records() {
    // The 46 writer cooked the RON saved by the 45 writer.
    let v45_ron = include_str!("../../../me-scene/src/format/fixtures/image_alpha_hit_v45.ron");
    for (bin, ron, magic, softness) in [
        (LEGACY_BIN, LEGACY_RON, b"MSCENE44", [9, 0]),
        (include_bytes!("../../../me-scene/src/format/fixtures/image_alpha_hit_v45.bin").as_slice(), v45_ron, b"MSCENE45", [15, 9]),
        (include_bytes!("../../../me-scene/src/format/fixtures/image_alpha_hit_v46.bin").as_slice(), v45_ron, b"MSCENE46", [15, 9]),
    ] {
        assert!(bin.starts_with(magic));
        let scene = decode_scene_bin(bin).unwrap_or_else(|error| panic!("{}: {error}", std::str::from_utf8(magic).unwrap()));
        assert_eq!(scene, decode_scene_ron(ron).unwrap());
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        assert_eq!(image(&scene, IMAGE).alpha_hit_threshold, None);
        assert!(image(&scene, IMAGE).raycast_target);
        assert_eq!(row(&scene, 30).ui_rect_mask_2d.as_ref().unwrap().softness, softness);
        assert!(row(&scene, 10).ui_image.is_none());
    }

    let prefab = ron::from_str(include_str!("../../../../assets/prefab-instance-overrides/Prefabs/LegacyV4Unit.prefab.ron")).unwrap();
    let prefab = crate::prefab_instance::upgrade_prefab(prefab).unwrap();
    assert_eq!(prefab.entities.iter().find(|record| record.stable_id == 43).unwrap().ui_image.as_ref().unwrap().alpha_hit_threshold, None);

    let linked = decode_scene_bin(include_bytes!("../../../me-scene/src/format/fixtures/prefab_apply_v27.bin")).unwrap();
    assert!(linked.entities.iter().any(|record| record.prefab_link.is_some() && record.ui_image.is_some()));
    assert!(linked.entities.iter().filter_map(|record| record.ui_image.as_ref()).all(|image| image.alpha_hit_threshold.is_none()));
}

#[test]
fn image_alpha_roundtrips_ron_and_binary_in_all_draw_modes() {
    let project = scratch("roundtrip");
    let ron = project.join("alpha.mscene.ron");
    let bin = project.join("alpha.mscene.bin");
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    for (threshold, mode, raycast) in [
        (None, me_base::SpriteDrawMode::Simple, true), (Some(0.0), me_base::SpriteDrawMode::Sliced, true),
        (Some(128.0 / 255.0), me_base::SpriteDrawMode::Tiled, true), (Some(1.0), me_base::SpriteDrawMode::Filled, false),
        (Some(1.5), me_base::SpriteDrawMode::Simple, true),
    ] {
        let image = scene.entities.iter_mut().find(|record| record.stable_id == IMAGE).unwrap().ui_image.as_mut().unwrap();
        image.alpha_hit_threshold = threshold;
        image.draw_mode = mode;
        image.raycast_target = raycast;
        save_scene_ron(&ron, &scene).unwrap();
        assert_eq!(fs::read_to_string(&ron).unwrap().contains("alpha_hit_threshold:"), threshold.is_some());
        let source = load_scene_ron(&ron).unwrap();
        assert_eq!(source, scene);
        save_scene_bin(&bin, &source).unwrap();
        assert!(fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
        let cooked = load_scene_bin(&bin).unwrap();
        assert_eq!(cooked, source);
        let mut world = World::new();
        let ids = restore_scene_snapshot(&mut world, &cooked);
        assert_eq!(world.get::<UiImage>(ids[&IMAGE]), row(&cooked, IMAGE).ui_image.as_ref());
    }
}

#[test]
fn image_alpha_cook_materializes_prefab_variant_and_keeps_explicit_none_override() {
    let root = scratch("prefab-cook");
    fs::create_dir_all(root.join("assets")).unwrap();
    let base_path = "assets/Alpha.prefab.ron";
    let variant_path = "assets/AlphaVariant.prefab.ron";
    let reference = |path: &str| {
        let meta = AssetMeta::for_path(path, ImporterKind::Prefab);
        meta.write(&root.join(path)).unwrap();
        PrefabSourceRef { guid: Some(meta.guid), path: path.into() }
    };
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    let mut member = row(&scene, IMAGE).clone();
    member.parent_id = None;
    member.ui_image.as_mut().unwrap().alpha_hit_threshold = Some(0.75);
    let base = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Alpha base".into(), entities: vec![member.clone()] };
    fs::write(root.join(base_path), ron::to_string(&base).unwrap()).unwrap();
    let base_source = reference(base_path);

    let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Alpha variant".into(), base: base_source, patches: Vec::new() };
    let key = KEY.parse().unwrap();
    variant.set_patch(IMAGE, &key, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&Some(0.125_f32)).unwrap()).unwrap())).unwrap();
    fs::write(root.join(variant_path), variant.to_ron().unwrap()).unwrap();
    let source = reference(variant_path);

    let instance = |stable_id, threshold, overrides| {
        let mut record = member.clone();
        record.stable_id = stable_id;
        record.ui_image.as_mut().unwrap().alpha_hit_threshold = threshold;
        record.prefab_link = Some(SerializedPrefabLink { source: source.clone(), instance_root_id: stable_id, source_entity_id: IMAGE,
            overridden_fields: overrides });
        record
    };
    scene.entities = vec![instance(100, None, Default::default()), instance(101, None, [KEY.into()].into())];
    let report = materialize_scene_variants(&mut scene, &mut PrefabSourceRegistry::scan(&root).unwrap()).unwrap();
    assert_eq!(report.resolved_instances, 2);
    let bin = root.join("cooked.mscene.bin");
    save_scene_bin(&bin, &scene).unwrap();
    let cooked = load_scene_bin(&bin).unwrap();
    assert_eq!(cooked, scene);
    assert_eq!(image(&cooked, 100).alpha_hit_threshold, Some(0.125));
    assert_eq!(image(&cooked, 101).alpha_hit_threshold, None);
    assert!(row(&cooked, 100).prefab_link.as_ref().unwrap().overridden_fields.is_empty());
    assert_eq!(row(&cooked, 101).prefab_link.as_ref().unwrap().overridden_fields, std::collections::BTreeSet::from([KEY.into()]));

    // A variant can also explicitly replace a base threshold with Rectangle.
    variant.set_patch(IMAGE, &key, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&None::<f32>).unwrap()).unwrap())).unwrap();
    let reopened = PrefabVariantDocument::from_ron(&variant.to_ron().unwrap()).unwrap();
    assert_eq!(reopened.materialize(&base).unwrap().template.entities[0].ui_image.as_ref().unwrap().alpha_hit_threshold, None);
}

#[test]
fn image_alpha_preserves_historical_nonfinite_prefab_values() {
    let scene = decode_scene_ron(LEGACY_RON).unwrap();
    let mut record = row(&scene, IMAGE).clone();
    let bits = 0x7fc0_0007;
    let mut source = record.clone();
    source.ui_image.as_mut().unwrap().alpha_hit_threshold = Some(f32::from_bits(bits));
    for field in [KEY, "ui_image"] {
        let key = field.parse().unwrap();
        let value = read_prefab_field(&source, &key).unwrap().unwrap();
        write_prefab_field(&mut record, &key, Some(&value)).unwrap();
        assert_eq!(record.ui_image.as_ref().unwrap().alpha_hit_threshold.unwrap().to_bits(), bits);
    }
}

#[test]
fn image_alpha_prefab_undo_and_restore_switch_between_none_and_explicit_threshold() {
    let source = PrefabSourceRef { guid: None, path: "assets/Alpha.prefab.ron".into() };
    for (initial, override_value) in [(None, Some(0.0)), (Some(0.375), None)] {
        let mut root = row(&decode_scene_ron(LEGACY_RON).unwrap(), IMAGE).clone();
        root.parent_id = None;
        root.ui_image.as_mut().unwrap().alpha_hit_threshold = initial;
        let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Alpha".into(), entities: vec![root] };
        let mut world = World::new();
        let entity = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
        let mut log = TransactionLog::default();
        let mut image = world.get::<UiImage>(entity).unwrap().clone();
        image.alpha_hit_threshold = override_value;
        let threshold = |world: &World| world.get::<UiImage>(entity).unwrap().alpha_hit_threshold;
        let keys = |world: &World| world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.clone();
        let apply = |log: &mut TransactionLog, world: &mut World, op| log.apply(world, TransactionBatch { label: "Alpha threshold".into(), ops: vec![op] }).unwrap().0;
        let edit = |image| SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::Image(Some(image))) };
        let revert = SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: KEY.into() };
        let changed = std::collections::BTreeSet::from([KEY.into()]);

        apply(&mut log, &mut world, edit(image.clone()));
        assert_eq!(threshold(&world), override_value);
        assert_eq!(keys(&world), changed);
        assert_eq!(apply(&mut log, &mut world, edit(image)), NOOP_TRANSACTION_ID);
        assert_eq!(log.undo_len(), 1);

        apply(&mut log, &mut world, revert);
        assert_eq!(threshold(&world), initial);
        assert!(keys(&world).is_empty());
        log.undo(&mut world).unwrap();
        assert_eq!(threshold(&world), override_value);
        assert_eq!(keys(&world), changed);
        log.redo(&mut world).unwrap();
        assert_eq!(threshold(&world), initial);
        assert!(keys(&world).is_empty());
    }
}
