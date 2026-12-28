use super::*;
use crate::{PrefabInstanceNode, PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, camera_stack_overlay_binding, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id, transaction::NOOP_TRANSACTION_ID};
use me_render::{CameraProjection, CameraStack2D, CameraStackOverlay2D, RuntimeEntityBinding as Runtime, SceneEntityBinding as Disk};

fn camera() -> Camera3D { Camera3D { projection: CameraProjection::Orthographic, ..Camera3D::default() } }

fn record(id: u64, parent: Option<u64>) -> EntityRecord {
    let mut row: EntityRecord = ron::from_str(&format!(r#"(
        stable_id: {id}, name: "Camera", tag: "", translation: (0.0,0.0,10.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
    )"#)).unwrap();
    row.parent_id = parent;
    row.camera = Some(camera());
    row
}

fn scene() -> SceneAsset {
    let mut base = record(10, None);
    base.camera_stack_2d = Some(SerializedCameraStack2D { enabled: true, base_layer_mask: 3, overlays: vec![
        SerializedCameraStackOverlay2D { camera: Disk::Entity(30), layer_mask: 16 },
        SerializedCameraStackOverlay2D { camera: Disk::Entity(20), layer_mask: 8 },
        SerializedCameraStackOverlay2D { camera: Disk::Missing(20), layer_mask: 4 },
    ] });
    SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Stack".into(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![base, record(20, Some(10)), record(30, None)] }
}

fn stack(world: &World, owner: Entity) -> &CameraStack2D { world.get(owner).unwrap() }

fn bound(entity: Entity, stable_id: u64) -> Runtime { Runtime::Entity { entity, stable_id } }

fn op(op: SceneOp) -> TransactionBatch { TransactionBatch { label: "Camera stack test".into(), ops: vec![op] } }

#[test]
fn camera_stack_v33_cs08_reads_old_ron_and_binary() {
    let ron = load_scene_ron(Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/camera_stack_v33.ron").as_path()).unwrap();
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/camera_stack_v33.bin");
    assert_eq!(&bytes[..8], b"MSCENE33");
    let bin = decode_scene_bin(bytes).unwrap();
    assert_eq!(ron, bin);
    assert!(bin.entities.iter().all(|entity| entity.camera_stack_2d.is_none()));
    assert_eq!(bin.entities.iter().filter(|entity| entity.camera.is_some()).count(), 1);
    let camera = bin.entities[0].camera.unwrap();
    assert_eq!(camera.projection, CameraProjection::Orthographic);
    assert_eq!(camera.clear_color, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(camera.pixel_perfect_2d.unwrap().reference_resolution, [320, 180]);
    assert_eq!(bin.entities[1].sprite.as_ref().unwrap().color, [0.0, 0.0, 1.0, 1.0]);
    assert!(bin.entities[3].ui_button.is_some());
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &bin);
    assert!(world.get::<CameraStack2D>(ids[&101]).is_none());
    assert_eq!(world.get::<Camera3D>(ids[&101]), Some(&camera));
    let saved = capture_scene_document(&mut world, &bin.name);
    assert!(!ron::to_string(&saved).unwrap().contains("camera_stack_2d"));
    assert_eq!(decode_scene_bin(&encode_scene_bin(&saved).unwrap()).unwrap(), saved);
}

#[test]
fn camera_stack_ron_bin_and_play_snapshot_preserve_order_and_missing() {
    let mut authored = scene();
    authored.entities[0].collider_2d = Some(Collider2D {
        shape: me_physics::ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]] }, ..Collider2D::default()
    });
    authored.entities[1].rect_transform = Some(SerializedRectTransform::default());
    authored.entities[1].ui_text = Some(UiText { text: "<link=open>Open <sprite=coin></link>".into(), rich_text: true, inline_sprites_enabled: true,
        inline_sprite_bindings: vec![crate::InlineSpriteBinding { key: "coin".into(), alt: "Coin".into(), ..Default::default() }], ..Default::default() });
    authored.entities[1].ui_text_links = Some(UiTextLinks { interactable: false, ..Default::default() });
    let text = ron::to_string(scene_for_save(&authored).unwrap().as_ref()).unwrap();
    assert!(text.contains("camera_stack_2d"));
    let decoded = upgrade_scene(ron::from_str(&text).unwrap()).unwrap();
    let bytes = encode_scene_bin(&authored).unwrap();
    assert_eq!(&bytes[..8], SCENE_BIN_MAGIC);
    assert_eq!(decode_scene_bin(&bytes).unwrap(), decoded);
    assert_eq!(decoded, authored);
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &decoded);
    let initial = stack(&world, ids[&10]);
    assert_eq!((initial.overlays[0].camera, initial.overlays[1].camera), (bound(ids[&30], 30), bound(ids[&20], 20)));
    assert_eq!(initial.overlays[2].camera, Runtime::Missing(20));

    let snapshot = capture_scene_snapshot(&mut world, "Play");
    world.get_mut::<CameraStack2D>(ids[&10]).unwrap().overlays.swap(0, 1);
    let restored = restore_scene_snapshot(&mut world, &snapshot);
    let owner = restored[&ids[&10].to_bits()];
    let restored_stack = stack(&world, owner);
    assert_eq!(restored_stack.overlays[0].camera, bound(restored[&ids[&30].to_bits()], 30));
    assert_eq!(restored_stack.overlays[2].camera, Runtime::Missing(20));
    assert_eq!(capture_scene_document(&mut world, "Stack"), authored);
}

#[test]
fn camera_stack_delete_undo_redo_only_rebinds_rows_detached_by_the_transaction() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene());
    let (owner, target) = (ids[&10], ids[&20]);
    let mut log = TransactionLog::default();
    log.apply(&mut world, op(SceneOp::Despawn { entity_bits: target.to_bits() })).unwrap();
    assert_eq!(stack(&world, owner).overlays[1].camera, Runtime::Missing(20));
    // Bevy batches freed IDs before making them available to the allocator.
    let placeholders: Vec<_> = (0..256).map(|_| world.spawn_empty().id()).collect();
    for placeholder in placeholders { world.despawn(placeholder); }
    let replacement = (0..256).map(|_| world.spawn_empty().id()).find(|entity| entity.index() == target.index())
        .expect("allocator reused the deleted camera index");
    world.entity_mut(replacement).insert((LocalTransform::IDENTITY, camera(), SceneName("Camera".into())));
    assert_ne!(replacement, target);
    let saved = capture_scene_document(&mut world, "Missing");
    assert_eq!(saved.entities.iter().find(|row| row.stable_id == 10).unwrap().camera_stack_2d.as_ref().unwrap().overlays[1].camera, Disk::Missing(20));
    assert_ne!(scene_record_id(&world, replacement), Some(20));
    log.undo(&mut world).unwrap();
    let Runtime::Entity { entity, stable_id: 20 } = stack(&world, owner).overlays[1].camera else { panic!("target not restored"); };
    assert_ne!(entity, replacement);
    assert_eq!(scene_record_id(&world, entity), Some(20));
    assert_eq!(stack(&world, owner).overlays[2].camera, Runtime::Missing(20));
    log.redo(&mut world).unwrap();
    assert_eq!(stack(&world, owner).overlays[1].camera, Runtime::Missing(20));
    assert!(world.get_entity(replacement).is_ok());
}

#[test]
fn camera_stack_edit_is_single_history_step_and_validates_new_bindings() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene());
    let owner = ids[&10];
    let before = stack(&world, owner).clone();
    let mut log = TransactionLog::default();
    assert_eq!(log.apply(&mut world, TransactionBatch::set_camera_stack_2d(owner, Some(before.clone()))).unwrap().0, NOOP_TRANSACTION_ID);
    let mut edit = before.clone();
    edit.overlays.rotate_left(1);
    edit.overlays[0].layer_mask = 1;
    let apply = TransactionBatch::set_camera_stack_2d(owner, Some(edit.clone()));
    assert!(log.dry_run(&world, &apply).errors.is_empty());
    log.apply(&mut world, apply).unwrap();
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert_eq!(stack(&world, owner), &before);
    log.redo(&mut world).unwrap();
    assert_eq!(stack(&world, owner), &edit);

    let wrong = world.spawn((LocalTransform::IDENTITY, Camera3D::default())).id();
    assert!(camera_stack_overlay_binding(&world, owner, wrong).is_none());
    let inactive = world.spawn((LocalTransform::IDENTITY, SceneActive(false))).id();
    let inactive_target = world.spawn((LocalTransform::IDENTITY, ParentEntity(inactive), camera())).id();
    assert!(camera_stack_overlay_binding(&world, owner, inactive_target).is_none());
    let singular = world.spawn((LocalTransform { scale: [0.0, 1.0, 1.0], ..LocalTransform::IDENTITY }, camera())).id();
    assert!(camera_stack_overlay_binding(&world, owner, singular).is_none());
    let mut invalid = edit.clone();
    invalid.overlays.push(CameraStackOverlay2D { camera: bound(ids[&20], 999), layer_mask: 0 });
    let request = TransactionBatch::set_camera_stack_2d(owner, Some(invalid));
    assert!(!log.dry_run(&world, &request).errors.is_empty());
    assert!(log.apply(&mut world, request).is_err());
    assert_eq!(log.undo_len(), 1);
    assert_eq!(stack(&world, owner), &edit);
}

#[test]
fn camera_stack_copy_resolves_internal_and_same_world_external_targets_only() {
    let mut source = World::new();
    let ids = restore_scene_snapshot(&mut source, &scene());
    let subtree = capture_scene_subtree(&mut source, ids[&10]).unwrap();
    let paste = || op(SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] });
    let mut log = TransactionLog::default();
    let (_, local) = log.apply(&mut source, paste()).unwrap();
    let local_id = scene_record_id(&source, local[1]).unwrap();
    assert_ne!(local_id, 20);
    assert_eq!(stack(&source, local[0]).overlays[1].camera, bound(local[1], local_id));
    assert_eq!(stack(&source, local[0]).overlays[0].camera, bound(ids[&30], 30));
    log.undo(&mut source).unwrap();
    log.redo(&mut source).unwrap();
    let copied = capture_scene_document(&mut source, "Copy");
    assert!(copied.entities.iter().any(|row| row.stable_id != 10 && row.camera_stack_2d.as_ref().is_some_and(|stack| stack.overlays[1].camera == Disk::Entity(local_id))));

    let mut other = World::new();
    let foreign = restore_scene_snapshot(&mut other, &scene());
    assert_eq!(foreign[&30], ids[&30]);
    let (_, pasted) = TransactionLog::default().apply(&mut other, paste()).unwrap();
    assert_eq!(stack(&other, pasted[0]).overlays[0].camera, Runtime::Missing(30));
    assert_eq!(stack(&other, pasted[0]).overlays[1].camera, bound(pasted[1], scene_record_id(&other, pasted[1]).unwrap()));
    assert_eq!(stack(&other, pasted[0]).overlays[2].camera, Runtime::Missing(20));
}

#[test]
fn camera_stack_prefab_exports_stable_references_and_tracks_overlay_override() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene());
    let exported = capture_prefab_subtree(&mut world, ids[&10]).unwrap();
    let root = exported.prefab.entities[0].camera_stack_2d.as_ref().unwrap();
    assert_eq!((root.overlays[0].camera, root.overlays[1].camera, root.overlays[2].camera), (Disk::Missing(30), Disk::Entity(20), Disk::Missing(20)));
    let source = PrefabSourceRef { guid: None, path: "assets/camera-stack.prefab.ron".into() };
    let entities = instantiate_linked_prefab(&mut world, &exported.prefab, source, Vec3::ZERO).unwrap();
    let base = entities[0];
    let mut edit = stack(&world, base).clone();
    assert_eq!(edit.overlays[1].camera, bound(entities[1], scene_record_id(&world, entities[1]).unwrap()));
    edit.overlays[1].layer_mask = 1;
    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch::set_camera_stack_2d(base, Some(edit))).unwrap();
    assert!(world.get::<PrefabInstanceNode>(base).unwrap().overridden_fields.contains("camera_stack_2d.overlays"));
    log.undo(&mut world).unwrap();
    assert_eq!(stack(&world, base).overlays[1].layer_mask, 8);
    log.redo(&mut world).unwrap();
    assert_eq!(stack(&world, base).overlays[1].layer_mask, 1);
}
