use super::*;
use crate::{CanvasRenderMode, RectTransform, RuntimeCanvasCameraBinding as Binding, UiCanvas, capture_scene_snapshot, restore_scene_snapshot};
use me_render::Camera3D;

fn apply(log: &mut TransactionLog, world: &mut World, op: SceneOp) -> Vec<Entity> {
    log.apply(world, TransactionBatch { label: "Canvas binding".into(), ops: vec![op] }).unwrap().1
}

fn camera(world: &mut World) -> Entity {
    world.spawn((LocalTransform::IDENTITY, Camera3D::default())).id()
}

fn bindings(world: &World, owner: Entity) -> Binding {
    world.get::<UiCanvas>(owner).unwrap().camera_binding
}

#[test]
fn delete_undo_and_redo_reconnect_only_affected_canvases_after_snapshot_restore() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let camera = camera(&mut world);
    let owner = world.spawn(UiCanvas {
        render_mode: CanvasRenderMode::ScreenSpaceCamera,
        camera_binding: Binding::Entity { entity: camera, stable_id: 1 }, ..Default::default()
    }).id();
    let already_missing = world.spawn(UiCanvas { camera_binding: Binding::Missing(1), ..Default::default() }).id();
    apply(&mut log, &mut world, SceneOp::Despawn { entity_bits: camera.to_bits() });
    assert_eq!(bindings(&world, owner), Binding::Missing(1));
    assert!(world.get_entity(camera).is_err());

    let snapshot = capture_scene_snapshot(&mut world, "Camera deleted");
    let remapped = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&remapped);
    let [owner, already_missing] = [owner, already_missing].map(|entity| remapped[&entity.to_bits()]);
    for _ in 0..2 {
        log.undo(&mut world).unwrap();
        let restored = bindings(&world, owner).target().unwrap();
        assert_ne!(restored, camera);
        assert!(world.get::<Camera3D>(restored).is_some());
        assert_eq!(bindings(&world, already_missing), Binding::Missing(1));
        log.redo(&mut world).unwrap();
        assert_eq!(bindings(&world, owner), Binding::Missing(1));
        assert!(world.get_entity(restored).is_err());
    }
}

#[test]
fn batch_rollback_and_canvas_edit_history_remap_camera_handles() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let camera = camera(&mut world);
    let owner = world.spawn(UiCanvas::default()).id();
    apply(&mut log, &mut world, SceneOp::SetCanvasComponent {
        entity_bits: owner.to_bits(),
        component: Box::new(CanvasComponentEdit::Canvas(Some(UiCanvas {
            camera_binding: Binding::bind(camera), render_mode: CanvasRenderMode::WorldSpace, world_pixels_per_unit: 64.0, ..Default::default()
        }))),
    });
    let batch = TransactionBatch {
        label: "Fail after delete".into(),
        ops: vec![SceneOp::Despawn { entity_bits: camera.to_bits() },
            SceneOp::SetName { entity_bits: camera.to_bits(), name: "Cannot rename".into() }],
    };
    assert!(log.apply(&mut world, batch).is_err());
    assert_eq!(log.undo_len(), 1);
    let restored = bindings(&world, owner).target().unwrap();
    assert_ne!(restored, camera);
    assert!(world.get::<Camera3D>(restored).is_some());

    let snapshot = capture_scene_snapshot(&mut world, "Bound");
    let remapped = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&remapped);
    let owner = remapped[&owner.to_bits()];
    let restored = remapped[&restored.to_bits()];
    log.undo(&mut world).unwrap();
    assert_eq!(bindings(&world, owner), Binding::Unassigned);
    log.redo(&mut world).unwrap();
    assert_eq!(bindings(&world, owner).target(), Some(restored));
    assert_eq!(world.get::<UiCanvas>(owner).unwrap().world_pixels_per_unit, 64.0);

    apply(&mut log, &mut world, SceneOp::SetCanvasComponent {
        entity_bits: owner.to_bits(),
        component: Box::new(CanvasComponentEdit::Rect(Some(RectTransform { rotation_degrees: 540.0, ..Default::default() }))),
    });
    assert_eq!(world.get::<RectTransform>(owner).unwrap().rotation_degrees, -180.0);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<RectTransform>(owner).unwrap().rotation_degrees, 0.0);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<RectTransform>(owner).unwrap().rotation_degrees, -180.0);
}

#[test]
fn subtree_paste_remaps_internal_cameras_and_only_keeps_verified_external_handles() {
    let mut source = World::new();
    let external = camera(&mut source);
    let root = source.spawn((SceneName("Copy root".into()), LocalTransform::IDENTITY)).id();
    let internal = source.spawn((SceneName("Internal camera".into()), ParentEntity(root), LocalTransform::IDENTITY, Camera3D::default(), crate::SiblingIndex(0))).id();
    source.spawn((SceneName("Internal owner".into()), ParentEntity(root), crate::SiblingIndex(1),
        UiCanvas { camera_binding: Binding::bind(internal), ..Default::default() }));
    source.spawn((SceneName("External owner".into()), ParentEntity(root), crate::SiblingIndex(2),
        UiCanvas { camera_binding: Binding::bind(external), ..Default::default() }));
    let subtree = capture_scene_subtree(&mut source, root).unwrap();
    let paste = SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] };
    let mut log = TransactionLog::default();
    let same = apply(&mut log, &mut source, paste.clone());
    assert_ne!(same[1], internal);
    assert_eq!(bindings(&source, same[2]).target(), Some(same[1]));
    assert_eq!(bindings(&source, same[3]).target(), Some(external));
    log.undo(&mut source).unwrap();
    log.redo(&mut source).unwrap();

    let mut destination = World::new();
    assert_eq!(camera(&mut destination).to_bits(), external.to_bits());
    let cross = apply(&mut TransactionLog::default(), &mut destination, paste.clone());
    assert_eq!(bindings(&destination, cross[2]).target(), Some(cross[1]));
    assert_eq!(bindings(&destination, cross[3]), Binding::Missing(external.to_bits()));

    // The editor also replaces scenes in-place, where the WorldId stays the same.
    assert!(source.despawn(external));
    let impostor = camera(&mut source);
    assert_ne!(impostor, external);
    let after_reload = apply(&mut TransactionLog::default(), &mut source, paste);
    assert_eq!(bindings(&source, after_reload[3]), Binding::Missing(external.to_bits()));
}
