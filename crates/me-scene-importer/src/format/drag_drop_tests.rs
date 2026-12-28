use super::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, binary, capture_scene_document, decode_scene_ron, instantiate_prefab_with_map, scene_for_save, try_restore_scene_snapshot, upgrade_scene};
use crate::{CanvasBindingSlot, CanvasComponentEdit, CanvasEntityBinding, PrefabSourceRef, RectTransform, SceneOp, TransactionBatch, TransactionLog, UiDragSource, UiDropZone, instantiate_linked_prefab};
use bevy_ecs::{entity::Entity, world::World};
use me_base::Vec3;
use me_ecs::LocalTransform;

const SLOTS: [CanvasBindingSlot; 4] = [
    CanvasBindingSlot::DragSourcePreviewEntity, CanvasBindingSlot::DragSourceEventTarget,
    CanvasBindingSlot::DropZoneTargetGraphic, CanvasBindingSlot::DropZoneEventTarget,
];

fn scene(fields: &str) -> SceneAsset {
    ron::from_str(&format!(r#"(
        schema_version: 57, name: "Drag and drop", entities: [
            (stable_id: 11, name: "Host", tag: "", ui_canvas: Some(()), translation: (0.0, 0.0, 0.0),
                rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {fields}),
            (stable_id: 15, name: "Target", tag: "", parent_id: Some(11), translation: (0.0, 0.0, 0.0),
                rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), ui_image: Some(())),
        ],
    )"#)).unwrap()
}

const COMPONENTS: &str = r#"
    ui_drag_source: Some((channel: " item ", preview_mode: CustomEntity, preview_entity: Entity(15),
        on_drag_event: SetEntityActive(target: Entity(15)))),
    ui_drop_zone: Some((accepted_channels: [" ", " item ", "item"], target_graphic: Entity(15),
        on_drop_event: ReparentSourceToZone(target_parent: Entity(15)))),
"#;

fn assert_targets(world: &World, owner: Entity, target: Entity) {
    for slot in SLOTS {
        assert_eq!(slot.binding(world, owner).unwrap().target(), Some(target), "{slot:?}");
    }
}

#[test]
fn previous_archives_and_new_bindings_roundtrip() {
    let old = upgrade_scene(scene("")).unwrap();
    let old_ron = ron::to_string(&old).unwrap();
    assert!(!old_ron.contains("ui_drag_source") && !old_ron.contains("ui_drop_zone"));

    let old_bin = include_bytes!("../../../me-scene/src/format/fixtures/render_texture_v57.mscene.bin");
    let decoded = binary::decode_scene_bin(old_bin).unwrap();
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(decoded.entities[0].ui_image.as_ref().unwrap().sprite_path, "assets/legacy.png");
    assert!(decoded.entities[0].ui_drag_source.is_none() && decoded.entities[0].ui_drop_zone.is_none());

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &upgrade_scene(scene(COMPONENTS)).unwrap()).unwrap();
    assert_targets(&world, ids[&11], ids[&15]);
    assert!(world.get::<RectTransform>(ids[&11]).is_some());

    let document = capture_scene_document(&mut world, "Authored");
    let ron = ron::to_string(scene_for_save(&document).unwrap().as_ref()).unwrap();
    assert_eq!(ron.matches("ui_drag_source:").count(), 1);
    assert_eq!(ron.matches("ui_drop_zone:").count(), 1);
    let authored = decode_scene_ron(&ron).unwrap();
    let bytes = binary::encode_scene_bin(&document).unwrap();
    assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC));
    let binary = binary::decode_scene_bin(&bytes).unwrap();
    assert_eq!(authored, binary);
    let host = binary.entities.iter().find(|row| row.stable_id == 11).unwrap();
    assert_eq!(host.ui_drag_source.as_ref().unwrap().channel, "item");
    assert_eq!(host.ui_drop_zone.as_ref().unwrap().accepted_channels, ["item"]);
    let ids = try_restore_scene_snapshot(&mut world, &binary).unwrap();
    assert_targets(&world, ids[&11], ids[&15]);
}

#[test]
fn value_cleanup_is_idempotent_at_utf8_boundary() {
    let channel = "界".repeat(21);
    let padded = format!("{channel} 外");
    let mut source = UiDragSource { channel: padded.clone(), drag_threshold_px: Some(f32::NAN), ..Default::default() };
    let mut zone = UiDropZone { accepted_channels: vec![padded, channel.clone()], ..Default::default() };
    source.normalize_values();
    zone.normalize_values();
    assert_eq!(source.channel, channel);
    assert_eq!(source.drag_threshold_px, None);
    assert_eq!(zone.accepted_channels, vec![channel]);
    let (mut source_again, mut zone_again) = (source.clone(), zone.clone());
    source_again.normalize_values();
    zone_again.normalize_values();
    assert_eq!(source_again, source);
    assert_eq!(zone_again, zone);
    zone.accepted_channels = vec![" ".into()];
    zone.normalize_values();
    assert_eq!(zone.accepted_channels, ["default"]);
}

#[test]
fn clipboard_reconnects_external_drag_drop_targets_only_in_the_original_scene() {
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene(COMPONENTS)).unwrap();
    let (host, target) = (ids[&11], ids[&15]);
    world.entity_mut(target).remove::<me_ecs::ParentEntity>();
    let mut subtree = crate::SceneSubtree::capture_selection(&mut world, &[host]).unwrap();
    let paste = |world: &mut World, tree: &crate::SceneSubtree| {
        let op = SceneOp::PasteSubtree { subtree: Box::new(tree.clone()), parent: None, root_offset: [0.0; 3] };
        TransactionLog::default().apply(world, TransactionBatch { label: "Paste".into(), ops: vec![op] }).unwrap().1[0]
    };
    let copy = paste(&mut world, &subtree);
    assert_targets(&world, copy, target);
    subtree.detach_scene();
    let detached = paste(&mut world, &subtree);
    for slot in SLOTS {
        assert_eq!(slot.binding(&world, detached).unwrap().status(&world), CanvasEntityBinding::Missing(15));
    }
}

#[test]
fn prefab_copies_and_delete_undo_keep_instance_bindings_local() {
    let prefab = PrefabAsset { schema_version: 2, name: "Drag and drop".into(), entities: scene(COMPONENTS).entities };
    let mut world = World::new();
    let source = PrefabSourceRef { guid: None, path: "assets/DragDrop.prefab.ron".into() };
    let linked_a = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let linked_b = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    assert_targets(&world, linked_a[0], linked_a[1]);
    assert_targets(&world, linked_b[0], linked_b[1]);

    let a = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    let b = instantiate_prefab_with_map(&mut world, &prefab, Vec3::X, &[]);
    assert_targets(&world, a[&11], a[&15]);
    assert_targets(&world, b[&11], b[&15]);

    let target_id = crate::scene_record_id(&world, a[&15]).unwrap();
    assert_ne!(Some(target_id), crate::scene_record_id(&world, b[&15]));
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Delete target".into(), ops: vec![SceneOp::Despawn { entity_bits: a[&15].to_bits() }] }).unwrap();
    let assert_missing = |world: &World| {
        for slot in SLOTS {
            assert_eq!(slot.binding(world, a[&11]).unwrap().status(world), CanvasEntityBinding::Missing(target_id), "{slot:?}");
        }
        assert_targets(world, b[&11], b[&15]);
    };
    assert_missing(&world);
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(crate::scene_record_id(&world, restored[0]), Some(target_id));
    assert_targets(&world, a[&11], restored[0]);
    log.redo(&mut world).unwrap();
    assert_missing(&world);
}

#[test]
fn component_attachment_replays_rect_dependency_in_one_transaction() {
    let mut world = World::new();
    for edit in [CanvasComponentEdit::DragSource(Some(UiDragSource::default())), CanvasComponentEdit::DropZone(Some(UiDropZone::default()))] {
        let entity = world.spawn(LocalTransform::default()).id();
        let mut log = TransactionLog::default();
        log.apply(&mut world, TransactionBatch { label: "Attach drag/drop component".into(), ops: vec![
            SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(edit) },
        ] }).unwrap();
        let attached = |world: &World| {
            assert!(world.get::<RectTransform>(entity).is_some());
            assert!(world.get::<UiDragSource>(entity).is_some() || world.get::<UiDropZone>(entity).is_some());
        };
        attached(&world);
        assert_eq!(log.undo_len(), 1);
        log.undo(&mut world).unwrap();
        assert!(world.get::<RectTransform>(entity).is_none());
        assert!(world.get::<UiDragSource>(entity).is_none() && world.get::<UiDropZone>(entity).is_none());
        log.redo(&mut world).unwrap();
        attached(&world);
    }
}
