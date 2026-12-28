use super::*;
use crate::{CanvasEntityBinding as Saved, PrefabSourceRef, RuntimeCanvasEntityBinding as Runtime, ScrollbarAxis, SerializedUiScrollbar, UiScrollbar};
use crate::{SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id};
use crate::prefab_diff::{PrefabFieldId, copy_prefab_field, diff_prefab_instance};
use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantOp};

const LEGACY_RON: &str = include_str!("../../../me-scene/src/format/fixtures/scrollbar_v39.ron");
const LEGACY_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/scrollbar_v39.bin");

fn record(document: &SceneAsset, id: u64) -> &EntityRecord {
    document.entities.iter().find(|record| record.stable_id == id).unwrap()
}

fn scene() -> SceneAsset {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    scene.entities[0].rect_transform = Some(RectTransform::default());
    let mut owner = record(&scene, 30).clone();
    owner.stable_id = 40;
    owner.parent_id = Some(10);
    owner.name = "Scrollbar".into();
    owner.rect_transform = Some(RectTransform::default());
    owner.ui_scrollbar = Some(SerializedUiScrollbar {
        interactable: false, axis: ScrollbarAxis::Horizontal, handle_rect: Saved::Entity(50),
        scroll_rect: Saved::Entity(10), value: 0.375, size: 0.625,
    });
    let mut handle = record(&scene, 30).clone();
    handle.stable_id = 50;
    handle.parent_id = Some(40);
    handle.name = "Handle".into();
    handle.ui_image = Some(UiImage::default());
    handle.rect_transform = Some(RectTransform::default());
    let mut missing = owner.clone();
    missing.stable_id = 60;
    missing.name = "Detached".into();
    missing.ui_scrollbar = Some(SerializedUiScrollbar { handle_rect: Saved::Missing(50), scroll_rect: Saved::Missing(10), ..Default::default() });
    scene.entities.extend([owner, handle, missing]);
    scene
}

fn runtime(world: &World, e: Entity) -> UiScrollbar { *world.get::<UiScrollbar>(e).unwrap() }

#[test]
fn legacy_scrollbar_archive_has_no_bar_and_preserves_scroll_rect() {
    let ron = decode_scene_ron(LEGACY_RON).unwrap();
    assert_eq!(&LEGACY_BIN[..8], b"MSCENE39");
    assert_eq!(decode_scene_bin(LEGACY_BIN).unwrap(), ron);
    assert!(ron.entities.iter().all(|row| row.ui_scrollbar.is_none()));
    let scroll = record(&ron, 10).ui_scroll_rect.unwrap();
    assert_eq!((scroll.viewport, scroll.content), (Saved::Entity(20), Saved::Entity(30)));
    assert_eq!((scroll.horizontal, scroll.vertical, scroll.scroll_sensitivity, scroll.drag_threshold_px), (true, false, 31.0, 7.0));
    assert_eq!(scroll.normalized_position, [0.125, 0.75]);
    let text = ron::to_string(&ron).unwrap();
    assert!(!text.contains("ui_scrollbar"));
    assert!(encode_scene_bin(&ron).unwrap().starts_with(binary::SCENE_BIN_MAGIC));
}

#[test]
fn scrollbar_archive_ron_bin_and_play_remap_live_bindings_only() {
    let authored = scene();
    let ron = ron::to_string(&authored).unwrap();
    let bytes = encode_scene_bin(&authored).unwrap();
    assert_eq!(&bytes[..8], binary::SCENE_BIN_MAGIC);
    assert_eq!(decode_scene_ron(&ron).unwrap(), authored);
    let decoded = decode_scene_bin(&bytes).unwrap();
    assert_eq!(decoded, authored);

    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &decoded);
    let snapshot = capture_scene_snapshot(&mut world, "Play");
    world.get_mut::<UiScrollbar>(ids[&40]).unwrap().value = 0.875;
    world.entity_mut(ids[&60]).remove::<UiScrollbar>();
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    let find = |id| restored[&ids[&id].to_bits()];
    let bar = runtime(&world, find(40));
    assert_ne!(find(50), ids[&50]);
    assert_eq!((bar.axis, bar.value, bar.size, bar.interactable), (ScrollbarAxis::Horizontal, 0.375, 0.625, false));
    assert_eq!(bar.handle_rect, Runtime::Entity { entity: find(50), stable_id: 50 });
    assert_eq!(bar.scroll_rect, Runtime::Entity { entity: find(10), stable_id: 10 });
    let detached = runtime(&world, find(60));
    assert_eq!((detached.handle_rect, detached.scroll_rect), (Runtime::Missing(50), Runtime::Missing(10)));
    assert_eq!(capture_scene_document(&mut world, &authored.name), authored);
}

#[test]
fn scrollbar_archive_prefab_export_patch_and_instantiation_preserve_identity() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene());
    let exported = capture_prefab_subtree(&mut world, ids[&10]).unwrap();
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&exported.prefab).unwrap()).unwrap();
    let row = |id| prefab.entities.iter().find(|row| row.stable_id == id).unwrap();
    assert_eq!(row(60).ui_scrollbar.unwrap().scroll_rect, Saved::Missing(10));
    let exported_bar = capture_prefab_subtree(&mut world, ids[&40]).unwrap();
    assert_eq!(exported_bar.prefab.entities[0].ui_scrollbar.unwrap().scroll_rect, Saved::Missing(10));

    let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Narrow".into(),
        base: PrefabSourceRef { guid: None, path: "assets/Scroll.prefab.ron".into() }, patches: Vec::new() };
    let field: PrefabFieldId = "ui_scrollbar.value".parse().unwrap();
    let binding: PrefabFieldId = "ui_scrollbar.scroll_rect".parse().unwrap();
    let changed = crate::prefab_diff::PrefabFieldValue::new(&0.75_f32).unwrap();
    variant.set_patch(40, &field, Some(PrefabVariantOp::set(&changed).unwrap())).unwrap();
    let variant = variant.materialize(&prefab).unwrap().template;
    assert_eq!(variant.entities.iter().find(|row| row.stable_id == 40).unwrap().ui_scrollbar.unwrap().value, 0.75);

    let nodes = instantiate_linked_prefab(&mut world, &variant, PrefabSourceRef { guid: None, path: "assets/Narrow.prefab.ron".into() }, Vec3::ZERO).unwrap();
    let entity = |id| nodes[variant.entities.iter().position(|row| row.stable_id == id).unwrap()];
    let bar = runtime(&world, entity(40));
    assert_ne!(entity(50), ids[&50]);
    assert_eq!(bar.handle_rect.resolve(&world), Some(entity(50)));
    assert_eq!(bar.scroll_rect.resolve(&world), Some(entity(10)));
    assert_eq!(bar.value, 0.75);
    assert_eq!(runtime(&world, entity(60)).scroll_rect, Runtime::Missing(10));

    let instance = capture_document_record(&mut world, entity(40)).unwrap();
    let remap = variant.entities.iter().zip(&nodes).map(|(row, &e)| (row.stable_id, scene_record_id(&world, e).unwrap())).collect();
    let keys = diff_prefab_instance(&instance, Some(row(40)), &remap).unwrap();
    assert!(keys.iter().any(|change| change.field == field));
    assert!(!keys.iter().any(|change| change.field == binding));
    let mut patched = instance.clone();
    copy_prefab_field(&mut patched, row(40), &remap, &field).unwrap();
    let live_ids = nodes.iter().map(|&e| (scene_record_id(&world, e).unwrap(), e)).collect();
    apply_record_patch(&mut world, entity(40), &instance, &patched, &live_ids, None);
    assert_eq!(runtime(&world, entity(40)).value, 0.375);
    assert_eq!(runtime(&world, entity(40)).scroll_rect, bar.scroll_rect);
    let target_id = scene_record_id(&world, entity(10)).unwrap();
    let mut detached = patched.clone();
    detached.ui_scrollbar.as_mut().unwrap().scroll_rect = Saved::Missing(target_id);
    apply_record_patch(&mut world, entity(40), &patched, &detached, &live_ids, None);
    assert_eq!(runtime(&world, entity(40)).scroll_rect, Runtime::Missing(target_id));
    apply_record_patch(&mut world, entity(40), &detached, &patched, &live_ids, None);
    assert_eq!(runtime(&world, entity(40)).scroll_rect, bar.scroll_rect);
}

#[test]
fn scrollbar_archive_cross_scene_paste_keeps_external_record_as_missing() {
    let mut source = World::new();
    let ids = restore_scene_snapshot(&mut source, &scene());
    let subtree = capture_scene_subtree(&mut source, ids[&40]).unwrap();
    let mut target = World::new();
    restore_scene_snapshot(&mut target, &decode_scene_ron(LEGACY_RON).unwrap());
    let (_, pasted) = TransactionLog::default().apply(&mut target, TransactionBatch { label: "Paste scrollbar".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }] }).unwrap();
    let bar = runtime(&target, pasted[0]);
    assert_eq!(bar.handle_rect.resolve(&target), Some(pasted[1]));
    assert_eq!(bar.scroll_rect, Runtime::Missing(10));
}
