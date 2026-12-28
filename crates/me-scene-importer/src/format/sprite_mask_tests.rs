use super::*;
use crate::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree};
use crate::prefab_diff::{PrefabFieldValue, write_prefab_field};
use crate::record_keys::SceneRecordId;
use me_render::{SpriteMask2D, SpriteMaskInteraction as Interaction};

fn mask() -> SpriteMask2D {
    let mut mask = SpriteMask2D { enabled: false, sprite_guid: Some(me_base::AssetGuid::from_hash(b"missing-mask")),
        sprite_path: "Legacy/MissingMask.png".into(), sprite_slice_id: 37, alpha_cutoff: 1.25,
        flip_x: true, flip_y: true, range_enabled: true, ..Default::default() };
    mask.lower.sorting_layer = "Custom Layer Not Registered".into();
    mask.lower.order_in_layer = 30;
    mask.upper.sorting_layer = "Background".into();
    mask.upper.order_in_layer = -20;
    mask
}

fn assert_components(world: &World, mask_entity: Entity, receiver: Entity, authored: &SpriteMask2D, interaction: Interaction) {
    assert_eq!(world.get::<SpriteMask2D>(mask_entity), Some(authored));
    assert!(world.get::<SpriteRenderer>(mask_entity).is_none());
    assert!(world.get::<SpriteMask2D>(receiver).is_none());
    assert_eq!(world.get::<SpriteRenderer>(receiver).unwrap().mask_interaction, interaction);
}

#[test]
fn sprite_mask_acceptance_fixtures_load_through_scene_reader() {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sprite-mask-2d/assets/scenes");
    for name in ["Range", "Ties", "Overlap", "Mirror", "Threshold", "Mixed", "Legacy"] {
        let path = fixtures.join(format!("{name}.mscene.ron"));
        let scene = load_scene_ron(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let masks = scene.entities.iter().filter_map(|entity| entity.sprite_mask_2d.as_ref()).collect::<Vec<_>>();
        assert_eq!(masks.is_empty(), name == "Legacy", "{name}");
        for mask in masks {
            assert!(mask.range_enabled, "{name}");
            assert_eq!((mask.lower.order_in_layer, mask.upper.order_in_layer), (-2, 2), "{name}");
        }
    }
}

#[test]
fn sprite_mask_reads_original_mscene33_and_omits_default_ron_fields() {
    let legacy = include_bytes!("../../../me-scene/src/format/fixtures/sprite_mask_v33.bin");
    let ron = include_str!("../../../me-scene/src/format/fixtures/sprite_mask_v33.ron");
    assert_eq!(&legacy[..8], b"MSCENE33");
    let from_ron = decode_scene_ron(ron).unwrap();
    let from_bin = binary::decode_scene_bin(legacy).unwrap();
    assert_eq!(from_bin, from_ron);
    let archived = &from_bin.entities[0];
    assert_eq!(archived.sprite.as_ref().unwrap().mask_interaction, Interaction::None);
    assert_eq!(archived.sprite.as_ref().unwrap().normal_scale, 1.75);
    assert_eq!(archived.ui_mask.unwrap().alpha_cutoff, 0.625);
    assert_eq!(archived.particle_system_2d.as_ref().unwrap().collision.radius_scale, 0.25);
    assert!(from_bin.entities.iter().all(|row| row.sprite_mask_2d.is_none()));
    let roundtrip = ron::to_string(&from_bin).unwrap();
    assert!(!roundtrip.contains("sprite_mask_2d"));
    assert!(!roundtrip.contains("mask_interaction"));
    assert_eq!(binary::decode_scene_bin(&encode_scene_bin(&from_bin).unwrap()).unwrap(), from_bin);
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &from_bin);
    assert!(world.get::<SpriteMask2D>(ids[&10]).is_none());
    assert_eq!(world.get::<SpriteRenderer>(ids[&10]).unwrap().mask_interaction, Interaction::None);
}

#[test]
fn sprite_mask_author_data_roundtrips_documents_snapshots_prefab_and_paste() {
    let mut world = World::new();
    let mask = mask();
    let root = world.spawn((LocalTransform::IDENTITY, SceneName("Mask".into()), SceneRecordId(100), mask.clone())).id();
    let child = world.spawn((LocalTransform::IDENTITY, SceneName("Receiver".into()), SceneRecordId(200), ParentEntity(root),
        SpriteRenderer { mask_interaction: Interaction::VisibleInside, ..Default::default() })).id();
    let doc = capture_scene_document(&mut world, "Mask document");
    let (root_id, child_id) = (crate::scene_record_id(&world, root).unwrap(), crate::scene_record_id(&world, child).unwrap());
    let bytes = encode_scene_bin(&doc).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(binary::decode_scene_bin(&bytes).unwrap(), doc);
    assert_eq!(decode_scene_ron(&ron::to_string(&doc).unwrap()).unwrap(), doc);
    let play = capture_scene_snapshot(&mut world, "Play");
    world.get_mut::<SpriteMask2D>(root).unwrap().sprite_path.clear();
    world.get_mut::<SpriteRenderer>(child).unwrap().mask_interaction = Interaction::None;
    let ids = restore_scene_snapshot(&mut world, &play);
    let (root, child) = (ids[&root.to_bits()], ids[&child.to_bits()]);
    assert_components(&world, root, child, &mask, Interaction::VisibleInside);
    assert_eq!(crate::scene_record_id(&world, root), Some(root_id));
    assert_eq!(crate::scene_record_id(&world, child), Some(child_id));

    let prefab = capture_prefab_subtree(&mut world, root).unwrap().prefab;
    let prefab = crate::upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    let prefab_ids = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_components(&world, prefab_ids[&root_id], prefab_ids[&child_id], &mask, Interaction::VisibleInside);

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut log = TransactionLog::default();
    let (_, pasted) = log.apply(&mut world, batch(vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [3.0, 0.0, 0.0] }])).unwrap();
    assert_components(&world, pasted[0], pasted[1], &mask, Interaction::VisibleInside);
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(pasted[0]).is_err() && world.get_entity(pasted[1]).is_err());
    log.redo(&mut world).unwrap();
    let mut masks = world.query::<(Entity, &SpriteMask2D)>();
    assert_eq!(masks.iter(&world).filter(|(_, value)| *value == &mask).count(), 3);

    for cutoff in [-0.0, f32::NEG_INFINITY, f32::from_bits(0x7fc0_0145)] {
        world.get_mut::<SpriteMask2D>(root).unwrap().alpha_cutoff = cutoff;
        let snapshot = capture_scene_snapshot(&mut world, "Raw cutoff");
        let decoded = binary::decode_scene_bin(&encode_scene_bin(&snapshot).unwrap()).unwrap();
        let stored = decoded.entities.iter().find(|row| row.stable_id == root.to_bits()).unwrap();
        assert_eq!(stored.sprite_mask_2d.as_ref().unwrap().alpha_cutoff.to_bits(), cutoff.to_bits());
    }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Sprite Mask".into(), ops } }

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

#[test]
fn sprite_mask_transactions_and_prefab_fields_restore_exact_author_values() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, SpriteRenderer::default())).id();
    let authored = mask();
    let mut log = TransactionLog::default();
    let renderer = SpriteRenderer { mask_interaction: Interaction::VisibleOutside, ..Default::default() };
    let attach = batch(vec![edit(entity, CanvasComponentEdit::SpriteMask2D(Some(authored.clone()))), edit(entity, CanvasComponentEdit::Sprite(Some(renderer.clone())))]);
    log.apply(&mut world, attach).unwrap();
    assert_eq!(world.get::<SpriteMask2D>(entity), Some(&authored));
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&renderer));
    log.undo(&mut world).unwrap();
    assert!(world.get::<SpriteMask2D>(entity).is_none());
    assert_eq!(world.get::<SpriteRenderer>(entity).unwrap().mask_interaction, Interaction::None);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteMask2D>(entity), Some(&authored));
    assert_eq!(world.get::<SpriteRenderer>(entity), Some(&renderer));

    let record = capture_document_record(&mut world, entity).unwrap();
    let mut changed = record.clone();
    let path = "sprite_mask_2d.sprite_path".parse().unwrap();
    let bound = "sprite_mask_2d.lower.sorting_layer".parse().unwrap();
    let mode = "sprite.mask_interaction".parse().unwrap();
    let new_path = "Missing/Renamed.png";
    write_prefab_field(&mut changed, &path, Some(&PrefabFieldValue::new(&new_path).unwrap())).unwrap();
    write_prefab_field(&mut changed, &bound, Some(&PrefabFieldValue::new(&"Still unknown").unwrap())).unwrap();
    write_prefab_field(&mut changed, &mode, Some(&PrefabFieldValue::new(&Interaction::VisibleInside).unwrap())).unwrap();
    apply_record_patch(&mut world, entity, &record, &changed, &HashMap::new(), None);
    let updated = world.get::<SpriteMask2D>(entity).unwrap();
    assert_eq!(updated.sprite_path, new_path);
    assert_eq!(updated.lower.sorting_layer, "Still unknown");
    assert_eq!(updated.sprite_guid, authored.sprite_guid);
    assert_eq!(world.get::<SpriteRenderer>(entity).unwrap().mask_interaction, Interaction::VisibleInside);

    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let entity = restored[0];
    assert_eq!(world.get::<SpriteMask2D>(entity), changed.sprite_mask_2d.as_ref());
    assert_eq!(world.get::<SpriteRenderer>(entity), changed.sprite.as_ref());
}
