use super::*;
use crate::{PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry, UiImageGradientDirection, UiImageLinearGradient, UI_IMAGE_LINEAR_GRADIENT_KEY, instantiate_linked_prefab};
use crate::prefab_diff::{PrefabFieldValue, reconcile_scene_prefabs};
use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantField, PrefabVariantOp, PrefabVariantPatch};
use crate::transaction::{NOOP_TRANSACTION_ID, SceneOp, TransactionBatch, TransactionLog};

const KEY: &str = UI_IMAGE_LINEAR_GRADIENT_KEY;
const OLD_RON: &str = r#"(
    schema_version: 65, name: "Legacy Image", entities: [
        (stable_id: 1, name: "Canvas", tag: "", translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0)),
        (stable_id: 2, name: "Image", tag: "", parent_id: Some(1), translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
         ui_image: Some((color: (0.125,0.25,0.5,0.75), alpha_hit_threshold: Some(0.375), render_texture_path: "assets/Output.rendertexture.ron"))),
    ],
)"#;

const GRADIENT: UiImageLinearGradient = UiImageLinearGradient {
    direction: UiImageGradientDirection::Vertical, reverse: true,
    start_color: [0.125, 0.25, 0.5, 0.75], end_color: [0.625, 0.875, 0.375, 0.5],
};

fn source() -> PrefabSourceRef { PrefabSourceRef { guid: None, path: "assets/Legacy.prefab.ron".into() } }

fn prefab(gradient: Option<UiImageLinearGradient>) -> PrefabAsset {
    let mut row = decode_scene_ron(OLD_RON).unwrap().entities.remove(1);
    row.parent_id = None;
    row.ui_image.as_mut().unwrap().linear_gradient = gradient;
    PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Image".into(), entities: vec![row] }
}

fn bin_roundtrip(scene: &SceneAsset) -> SceneAsset { decode_scene_bin(&encode_scene_bin(scene).unwrap()).unwrap() }

#[test]
fn image_linear_gradient_old_bin_and_missing_ron_field() {
    let raw = include_bytes!("../../../me-scene/src/format/fixtures/image_linear_gradient_v65.bin");
    assert_eq!(&raw[..8], b"MSCENE65");
    let bin = decode_scene_bin(raw).unwrap();
    let ron = decode_scene_ron(OLD_RON).unwrap();
    for scene in [&bin, &ron] {
        assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
        let images: Vec<_> = scene.entities.iter().filter_map(|row| row.ui_image.as_ref()).collect();
        assert!(!images.is_empty() && images.iter().all(|image| image.linear_gradient.is_none()));
        let saved = ron::to_string(scene_for_save(scene).unwrap().as_ref()).unwrap();
        assert!(!saved.contains("linear_gradient"));
        assert_eq!(decode_scene_ron(&saved).unwrap(), *scene);
        assert_eq!(bin_roundtrip(scene), *scene);
    }
    let find = |id| bin.entities.iter().find(|row| row.stable_id == id).unwrap();
    let monitor = find(23);
    assert_eq!(monitor.parent_id, Some(20));
    let image = monitor.ui_image.as_ref().unwrap();
    assert!(image.preserve_aspect && !image.raycast_target);
    assert!(image.render_texture_guid.is_some());
    assert_eq!(image.render_texture_path, "assets/camera-render-texture/MiniMap256.rendertexture.ron");
    let sliced = find(24).ui_image.as_ref().unwrap();
    assert_eq!(sliced.draw_mode, me_base::SpriteDrawMode::Sliced);
    assert_eq!(sliced.sprite_slice_id, 2);
    assert_eq!(find(21).ui_image.as_ref().unwrap().color, [1.0, 0.0, 1.0, 1.0]);
    assert_eq!(ron.entities[1].ui_image.as_ref().unwrap().alpha_hit_threshold, Some(0.375));
}

#[test]
fn image_linear_gradient_scene_prefab_variant_and_cook_data_roundtrip() {
    let mut scene = decode_scene_ron(OLD_RON).unwrap();
    scene.entities[1].ui_image.as_mut().unwrap().linear_gradient = Some(GRADIENT);
    let mut sibling = scene.entities[1].clone();
    sibling.stable_id = 3;
    sibling.ui_image.as_mut().unwrap().linear_gradient = None;
    scene.entities.push(sibling);
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(super::SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bytes).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);

    let base = prefab(Some(GRADIENT));
    let base = crate::upgrade_prefab(ron::from_str(&ron::to_string(&base).unwrap()).unwrap()).unwrap();
    assert_eq!(base.entities[0].ui_image.as_ref().unwrap().linear_gradient, Some(GRADIENT));
    let override_gradient = UiImageLinearGradient { direction: UiImageGradientDirection::Horizontal, reverse: false, ..GRADIENT };
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_b2092f96");
    std::fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let base_asset = me_asset::create_prefab_asset(stage.path(), &source().path, ron::to_string(&base).unwrap().as_bytes()).unwrap();
    let historical = UiImageLinearGradient { end_color: [0.0, 0.0, 0.0, 1.5], ..GRADIENT };
    for (path, value) in [("assets/Gradient.prefab.ron", Some(override_gradient)), ("assets/Disabled.prefab.ron", None),
        ("assets/Historical.prefab.ron", Some(historical))] {
        let document = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Derived".into(), base: PrefabSourceRef::from(&base_asset),
            patches: vec![PrefabVariantPatch { source_entity_id: 2, fields: vec![PrefabVariantField { key: KEY.into(),
                op: PrefabVariantOp::set(&PrefabFieldValue::new(&value).unwrap()).unwrap() }] }] };
        let encoded = document.to_ron().unwrap();
        let document = PrefabVariantDocument::from_ron(&encoded).unwrap();
        let variant_asset = me_asset::create_prefab_asset(stage.path(), path, encoded.as_bytes()).unwrap();
        let effective = document.materialize(&base).unwrap();
        assert_eq!(effective.effective_keys[&2].iter().map(|key| key.as_str()).collect::<Vec<_>>(), [KEY]);
        let mut world = World::new();
        let reference = PrefabSourceRef::from(&variant_asset);
        let entity = instantiate_linked_prefab(&mut world, &effective.template, reference, Vec3::ZERO).unwrap()[0];
        assert_eq!(world.get::<UiImage>(entity).unwrap().linear_gradient, value);
        let mut cooked = capture_scene_document(&mut world, "Cook data");
        cooked.entities[0].ui_image.as_mut().unwrap().linear_gradient = Some(GRADIENT);
        let mut registry = PrefabSourceRegistry::scan(stage.path()).unwrap();
        assert_eq!(crate::materialize_scene_prefabs(&mut cooked, &mut registry).unwrap().resolved_instances, 1);
        assert_eq!(bin_roundtrip(&cooked).entities[0].ui_image.as_ref().unwrap().linear_gradient, value);
    }
}

fn apply(log: &mut TransactionLog, world: &mut World, op: SceneOp) -> u64 {
    log.apply(world, TransactionBatch { label: "Canvas Image gradient".into(), ops: vec![op] }).unwrap().0
}

fn set_gradient(entity: Entity, value: Option<UiImageLinearGradient>) -> SceneOp {
    SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: KEY.into(), value: Some(PrefabFieldValue::new(&value).unwrap()) }
}

fn keys(world: &World, entity: Entity) -> &std::collections::BTreeSet<String> {
    &world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields
}

#[test]
fn image_linear_gradient_override_propagation_revert_and_missing_source() {
    let mut base = prefab(Some(GRADIENT));
    let mut world = World::new();
    let a = instantiate_linked_prefab(&mut world, &base, source(), Vec3::NEG_X).unwrap()[0];
    let b = instantiate_linked_prefab(&mut world, &base, source(), Vec3::X).unwrap()[0];
    let mut log = TransactionLog::default();
    let tint = [0.25_f32, 0.5, 0.75, 1.0];
    apply(&mut log, &mut world, SceneOp::SetPrefabField { entity_bits: a.to_bits(), field_key: "ui_image.color".into(), value: Some(PrefabFieldValue::new(&tint).unwrap()) });
    let alpha_edit = UiImageLinearGradient { start_color: [0.125, 0.25, 0.5, 0.375], ..GRADIENT };
    apply(&mut log, &mut world, set_gradient(a, Some(alpha_edit)));
    assert_eq!(log.undo_len(), 2);
    assert_eq!(*keys(&world, a), [KEY.into(), "ui_image.color".into()].into());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, Some(GRADIENT));
    assert!(!keys(&world, a).contains(KEY));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, Some(alpha_edit));
    assert!(keys(&world, a).contains(KEY));

    let upstream = UiImageLinearGradient::DEFAULT;
    base.entities[0].ui_image.as_mut().unwrap().linear_gradient = Some(upstream);
    let a_id = crate::scene_record_id(&world, a).unwrap();
    let b_id = crate::scene_record_id(&world, b).unwrap();
    let mut scene = capture_scene_document(&mut world, "Propagation");
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source()).unwrap().state.clone();
    registry.remember(source(), state, base);
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut registry).unwrap().resolved_instances, 2);
    world.insert_resource(registry);
    let ids = restore_scene_snapshot(&mut world, &scene);
    let a = ids[&a_id];
    let b = ids[&b_id];
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, Some(alpha_edit));
    assert_eq!(world.get::<UiImage>(b).unwrap().linear_gradient, Some(upstream));

    let mut log = TransactionLog::default();
    apply(&mut log, &mut world, SceneOp::RevertPrefabField { entity_bits: a.to_bits(), field_key: KEY.into() });
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, Some(upstream));
    assert_eq!(world.get::<UiImage>(a).unwrap().color, tint);
    assert_eq!(*keys(&world, a), ["ui_image.color".into()].into());
    apply(&mut log, &mut world, set_gradient(a, None));
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, None);
    assert!(keys(&world, a).contains(KEY));
    apply(&mut log, &mut world, set_gradient(a, Some(upstream)));
    assert_eq!(*keys(&world, a), ["ui_image.color".into()].into());
    assert_eq!(apply(&mut log, &mut world, set_gradient(a, Some(upstream))), NOOP_TRANSACTION_ID);

    apply(&mut log, &mut world, set_gradient(a, Some(alpha_edit)));
    let mut scene = capture_scene_document(&mut world, "Missing source");
    let mut missing = PrefabSourceRegistry::default();
    assert_eq!(reconcile_scene_prefabs(&mut scene, &mut missing).unwrap().unresolved_instances, 2);
    crate::materialize_scene_prefabs(&mut scene, &mut missing).unwrap();
    let baked = bin_roundtrip(&scene);
    let a = baked.entities.iter().find(|row| row.stable_id == a_id).unwrap();
    assert_eq!(a.ui_image.as_ref().unwrap().linear_gradient, Some(alpha_edit));
    assert_eq!(a.ui_image.as_ref().unwrap().color, tint);
    assert_eq!(a.prefab_link.as_ref().unwrap().source, source());
    assert!(a.prefab_link.as_ref().unwrap().overridden_fields.contains(KEY));
}

#[test]
fn image_linear_gradient_invalid_archive_and_atomic_repair() {
    let unknown: UiImageLinearGradient = ron::from_str(&ron::to_string(&GRADIENT).unwrap().replace("Vertical", "FutureDirection")).unwrap();
    assert_eq!(unknown.direction, UiImageGradientDirection::Unknown);
    assert!(unknown.normalized_for_authoring().is_none());
    let invalid = UiImageLinearGradient { start_color: [f32::from_bits(0x7fc0_0042), 1.5, 0.0, -0.25], ..GRADIENT };
    assert!(!invalid.is_valid());
    let mut legacy = decode_scene_ron(OLD_RON).unwrap();
    legacy.entities[1].ui_image.as_mut().unwrap().linear_gradient = Some(invalid);
    let restored = bin_roundtrip(&legacy).entities[1].ui_image.as_ref().unwrap().linear_gradient.unwrap();
    assert_eq!(restored, invalid);
    let restored_ron = decode_scene_ron(&ron::to_string(&legacy).unwrap()).unwrap();
    let restored = restored_ron.entities[1].ui_image.as_ref().unwrap().linear_gradient.unwrap();
    assert!(restored.start_color[0].is_nan() && !restored.is_valid());
    assert_eq!(restored.start_color[1..], invalid.start_color[1..]);

    let mut world = World::new();
    let a = instantiate_linked_prefab(&mut world, &prefab(Some(invalid)), source(), Vec3::ZERO).unwrap()[0];
    let mut log = TransactionLog::default();
    let rejected = set_gradient(a, Some(UiImageLinearGradient { end_color: [0.0, 0.0, 0.0, 1.5], ..GRADIENT }));
    assert!(log.apply(&mut world, TransactionBatch { label: "Invalid gradient".into(), ops: vec![rejected] }).is_err());
    assert_eq!(log.undo_len(), 0);
    let edited = UiImageLinearGradient { start_color: [-0.0, 0.25, 0.5, 0.75], ..GRADIENT };
    apply(&mut log, &mut world, set_gradient(a, Some(edited)));
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient.unwrap().start_color[0].to_bits(), 0);
    assert!(keys(&world, a).contains(KEY));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(a).unwrap().linear_gradient, Some(invalid));
    assert!(keys(&world, a).is_empty());
}
