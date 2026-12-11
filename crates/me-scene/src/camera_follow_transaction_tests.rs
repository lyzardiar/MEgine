use super::*;
use crate::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, SceneName, capture_scene_document, capture_scene_snapshot, instantiate_prefab, restore_scene_snapshot, scene_record_id};
use me_render::{CameraClearFlags, CameraProjection, RuntimeEntityBinding as Binding, SceneEntityBinding, SerializedCameraFollow2D};

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: "Follow test".into(), ops }
}

fn bind(entity: Entity, stable_id: u64) -> Binding { Binding::Entity { entity, stable_id } }

fn follow(world: &World, camera: Entity) -> CameraFollow2D {
    world.get::<CameraFollow2D>(camera).unwrap().clone()
}

fn update(camera: Entity, target: Binding) -> SceneOp {
    SceneOp::UpdateCameraFollow2D { entity_bits: camera.to_bits(), follow: CameraFollow2D { target, ..Default::default() } }
}

fn despawn(entity: Entity) -> SceneOp { SceneOp::Despawn { entity_bits: entity.to_bits() } }

fn named(world: &mut World, name: &str) -> Entity {
    world.query::<(Entity, &SceneName)>().iter(world).find(|(_, item)| item.0 == name).unwrap().0
}

fn document(rows: &[(u64, Option<u64>)]) -> SceneAsset {
    let entities: Vec<_> = rows.iter().map(|(id, parent)| format!(
        r#"(stable_id: {id}, name: "{id}", tag: "", parent_id: {parent:?}, sibling_index: {id}, translation: (0.0, 0.0, 10.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#
    )).collect();
    ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "", entities: [{}])"#, entities.join(","))).unwrap()
}

fn camera(doc: &mut SceneAsset, id: u64, target: SceneEntityBinding) {
    let record = doc.entities.iter_mut().find(|record| record.stable_id == id).unwrap();
    record.camera = Some(Camera3D::default());
    record.camera_follow_2d = Some(SerializedCameraFollow2D { target, ..Default::default() });
}

#[test]
fn camera_follow_delete_undo_redo_handles_removed_camera_and_parent_chain() {
    for order in [[20, 30, 10], [10, 30, 20]] {
        let mut scene = document(&[(10, None), (20, Some(10)), (30, Some(10)), (40, None), (50, None), (60, Some(30))]);
        camera(&mut scene, 30, SceneEntityBinding::Entity(20));
        camera(&mut scene, 40, SceneEntityBinding::Entity(30));
        camera(&mut scene, 50, SceneEntityBinding::Missing(20));
        let mut world = World::new();
        let ids = restore_scene_snapshot(&mut world, &scene);
        let mut log = TransactionLog::default();
        log.apply(&mut world, batch(order.map(|id| despawn(ids[&id])).to_vec())).unwrap();
        assert_eq!(follow(&world, ids[&40]).target, Binding::Missing(30));
        log.undo(&mut world).unwrap();
        let parent = named(&mut world, "10");
        let target = named(&mut world, "20");
        let restored_camera = named(&mut world, "30");
        assert_ne!(target, ids[&20]);
        assert_ne!(restored_camera, ids[&30]);
        assert_eq!(follow(&world, restored_camera).target, bind(target, 20));
        assert_eq!(follow(&world, ids[&40]).target, bind(restored_camera, 30));
        assert_eq!(follow(&world, ids[&50]).target, Binding::Missing(20));
        assert_eq!(world.get::<ParentEntity>(target).unwrap().0, parent);
        assert_eq!(world.get::<ParentEntity>(restored_camera).unwrap().0, parent);
        assert_eq!(world.get::<ParentEntity>(ids[&60]).unwrap().0, restored_camera);
        assert_eq!(capture_scene_document(&mut world, ""), scene);
        log.redo(&mut world).unwrap();
        assert!(world.get_entity(target).is_err());
        assert_eq!(follow(&world, ids[&40]).target, Binding::Missing(30));
        assert_eq!(follow(&world, ids[&50]).target, Binding::Missing(20));
    }
}

#[test]
fn camera_follow_play_snapshot_rebinds_undo_redo_targets_and_removed_owners() {
    let mut scene = document(&[(10, None), (20, None), (30, None), (50, None)]);
    camera(&mut scene, 30, SceneEntityBinding::Entity(10));
    camera(&mut scene, 50, SceneEntityBinding::Missing(10));
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let mut log = TransactionLog::default();
    let owner = ids[&30];
    log.apply(&mut world, batch(vec![update(owner, bind(ids[&20], 20))])).unwrap();
    log.apply(&mut world, batch(vec![despawn(ids[&20])])).unwrap();
    let edit = capture_scene_document(&mut world, "");
    let mut play_log = TransactionLog::default();
    play_log.apply(&mut world, batch(vec![update(owner, Binding::Unassigned)])).unwrap();
    world.get_mut::<LocalTransform>(owner).unwrap().translation[0] = 8.0;
    let restored = restore_scene_snapshot(&mut world, &edit);
    let map = ids.iter().filter_map(|(id, old)| restored.get(id).map(|&new| (old.to_bits(), new))).collect();
    log.rebind_scene_entities(&map);
    let owner = restored[&30];
    assert_eq!(capture_scene_document(&mut world, ""), edit);
    assert_eq!(follow(&world, owner).target, Binding::Missing(20));
    log.undo(&mut world).unwrap();
    let target = named(&mut world, "20");
    assert_eq!(follow(&world, owner).target, bind(target, 20));
    log.undo(&mut world).unwrap();
    assert_eq!(follow(&world, owner).target, bind(restored[&10], 10));
    assert_eq!(follow(&world, restored[&50]).target, Binding::Missing(10));

    // The handle-keyed snapshot entry point also keeps authored IDs. The redo stack has both rebinding and deletion.
    let snapshot = capture_scene_snapshot(&mut world, "");
    let map = restore_scene_snapshot(&mut world, &snapshot);
    log.rebind_scene_entities(&map);
    let owner = map[&owner.to_bits()];
    let target = map[&target.to_bits()];
    log.redo(&mut world).unwrap();
    assert_eq!(follow(&world, owner).target, bind(target, 20));
    log.redo(&mut world).unwrap();
    assert_eq!(follow(&world, owner).target, Binding::Missing(20));
    log.undo(&mut world).unwrap();
    let revived = named(&mut world, "20");
    assert_eq!(follow(&world, owner).target, bind(revived, 20));
}

#[test]
fn camera_follow_copy_and_prefab_distinguish_internal_external_and_missing() {
    let mut scene = document(&[(10, None), (20, Some(10)), (30, Some(10)), (40, Some(10)), (50, None), (60, Some(10))]);
    camera(&mut scene, 30, SceneEntityBinding::Entity(20));
    camera(&mut scene, 40, SceneEntityBinding::Entity(50));
    camera(&mut scene, 60, SceneEntityBinding::Missing(20));
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let subtree = capture_scene_subtree(&mut world, ids[&10]).unwrap();
    let mut log = TransactionLog::default();
    let paste = || batch(vec![SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] }]);
    let (_, pasted) = log.apply(&mut world, paste()).unwrap();
    let cloned = pasted[1];
    let cloned_id = scene_record_id(&world, cloned).unwrap();
    assert_ne!(cloned_id, 20);
    assert_eq!(follow(&world, pasted[2]).target, bind(cloned, cloned_id));
    assert_eq!(follow(&world, pasted[3]).target, bind(ids[&50], 50));
    assert_eq!(follow(&world, pasted[4]).target, Binding::Missing(20));
    log.undo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    let mut rows = world.query::<(Entity, &SceneName)>();
    let target = rows.iter(&world).find(|&(entity, _)| scene_record_id(&world, entity) == Some(cloned_id)).unwrap().0;
    let clone = rows.iter(&world).find(|&(entity, name)| name.0 == "30" && entity != ids[&30]).unwrap().0;
    assert_eq!(follow(&world, clone).target, bind(target, cloned_id));
    log.undo(&mut world).unwrap();
    log.apply(&mut world, batch(vec![despawn(ids[&50])])).unwrap();
    let (_, pasted) = log.apply(&mut world, paste()).unwrap();
    assert_eq!(follow(&world, pasted[3]).target, Binding::Missing(50));

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Follow".into(),
        entities: scene.entities.into_iter().filter(|record| record.stable_id != 50).collect() };
    let mut other = World::new();
    restore_scene_snapshot(&mut other, &document(&[(50, None)]));
    let created = instantiate_prefab(&mut other, &prefab, Vec3::ZERO, &[]);
    let find = |name| created.iter().copied().find(|&entity| other.get::<SceneName>(entity).unwrap().0 == name).unwrap();
    assert_eq!(follow(&other, find("30")).target, bind(find("20"), scene_record_id(&other, find("20")).unwrap()));
    assert_eq!(follow(&other, find("40")).target, Binding::Missing(50));
    assert_eq!(follow(&other, find("60")).target, Binding::Missing(20));
}

#[test]
fn camera_follow_preflight_refuses_invalid_commands_without_partial_mutations() {
    let mut world = World::new();
    let parent = world.spawn(LocalTransform::IDENTITY).id();
    let owner = world.spawn((LocalTransform::IDENTITY, Camera3D::default())).id();
    let child = world.spawn((LocalTransform::IDENTITY, ParentEntity(owner))).id();
    let add = |entity: Entity, follow| SceneOp::AddCameraFollow2D { entity_bits: entity.to_bits(), follow };
    let invalid = [
        vec![add(parent, CameraFollow2D::default())],
        vec![add(owner, CameraFollow2D::default()), add(owner, CameraFollow2D::default())],
        vec![add(owner, CameraFollow2D { target: bind(owner, 0), ..Default::default() })],
        vec![add(owner, CameraFollow2D { target: bind(child, 0), ..Default::default() })],
        vec![add(owner, CameraFollow2D { offset: [f32::NAN, 0.0], ..Default::default() })],
        vec![add(owner, CameraFollow2D { dead_zone: [-1.0, 2.0], ..Default::default() })],
        vec![despawn(parent), add(owner, CameraFollow2D { target: bind(parent, 0), ..Default::default() })],
        vec![SceneOp::SetParent { entity_bits: parent.to_bits(), parent_bits: Some(child.to_bits()) },
            add(owner, CameraFollow2D { target: bind(parent, 0), ..Default::default() })],
    ];
    let mut log = TransactionLog::default();
    for ops in invalid {
        let batch = batch(ops);
        assert!(!log.dry_run(&world, &batch).valid);
        assert!(log.apply(&mut world, batch).is_err());
        assert!(world.get::<CameraFollow2D>(owner).is_none());
        assert!(world.get_entity(parent).is_ok());
        assert!(world.get::<ParentEntity>(parent).is_none());
        assert_eq!(log.undo_len(), 0);
        assert!(scene_record_id(&world, owner).is_none());
    }
}

#[test]
fn camera_follow_preset_projection_align_and_host_removal_are_atomic() {
    let mut world = World::new();
    let parent = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::default();
    let create = TransactionBatch::create_camera_follow_2d(Some(parent), [2.0, -3.0], 4);
    let mut bad_create = create.clone();
    let missing = world.spawn_empty().id();
    world.despawn(missing);
    bad_create.ops.push(SceneOp::SetName { entity_bits: missing.to_bits(), name: "bad".into() });
    assert!(log.apply(&mut world, bad_create).is_err());
    assert_eq!(world.query::<&LocalTransform>().iter(&world).count(), 1);
    assert_eq!(world.query::<&CameraFollow2D>().iter(&world).count(), 0);
    assert!(scene_record_id(&world, parent).is_none());
    assert_eq!(log.undo_len(), 0);
    assert!(log.dry_run(&world, &create).valid);
    let (_, spawned) = log.apply(&mut world, create).unwrap();
    let owner = spawned[0];
    assert_eq!(world.get::<ParentEntity>(owner).unwrap().0, parent);
    assert_eq!(world.get::<LocalTransform>(owner).unwrap().translation, [2.0, -3.0, 10.0]);
    let camera = *world.get::<Camera3D>(owner).unwrap();
    assert_eq!((camera.projection, camera.orthographic_size, camera.clear_flags), (CameraProjection::Orthographic, 5.0, CameraClearFlags::SolidColor));
    assert_eq!((camera.clear_color, camera.near, camera.far, camera.active), ([0.08, 0.10, 0.15, 1.0], 0.1, 100.0, true));
    assert_eq!(follow(&world, owner), CameraFollow2D::default());
    let id = scene_record_id(&world, owner).unwrap();
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(owner).is_err());
    log.redo(&mut world).unwrap();
    let owner = named(&mut world, "Follow Camera 2D");
    assert_eq!(scene_record_id(&world, owner), Some(id));
    let remove = SceneOp::RemoveCamera3D { entity_bits: owner.to_bits() };
    assert!(matches!(log.apply(&mut world, batch(vec![remove.clone()])), Err(TxError::CameraFollowBlocksCameraRemoval)));

    let mut perspective = camera;
    perspective.projection = CameraProjection::Perspective;
    perspective.orthographic_size = -3.0;
    world.entity_mut(owner).insert(perspective);
    log.apply(&mut world, batch(vec![SceneOp::SwitchCameraFollow2DToOrthographic { entity_bits: owner.to_bits() }])).unwrap();
    assert_eq!(world.get::<Camera3D>(owner), Some(&camera));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Camera3D>(owner), Some(&perspective));

    let local = *world.get::<LocalTransform>(owner).unwrap();
    log.apply(&mut world, batch(vec![update(owner, bind(parent, 0))])).unwrap();
    assert_eq!(world.get::<LocalTransform>(owner), Some(&local));
    log.apply(&mut world, batch(vec![SceneOp::SetTransform { entity_bits: owner.to_bits(),
        translation: [9.0, 8.0, local.translation[2]], rotation: local.rotation, scale: local.scale }])).unwrap();
    assert_eq!(world.get::<LocalTransform>(owner).unwrap().translation, [9.0, 8.0, 10.0]);
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<LocalTransform>(owner), Some(&local));

    let remove_both = batch(vec![SceneOp::RemoveCameraFollow2D { entity_bits: owner.to_bits() }, remove]);
    assert!(log.dry_run(&world, &remove_both).valid);
    log.apply(&mut world, remove_both).unwrap();
    assert!(world.get::<Camera3D>(owner).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Camera3D>(owner), Some(&perspective));
    assert_eq!(follow(&world, owner).target, bind(parent, scene_record_id(&world, parent).unwrap()));

    let bare = world.spawn(Camera3D::default()).id();
    let add = SceneOp::AddCameraFollow2D { entity_bits: bare.to_bits(), follow: CameraFollow2D::default() };
    log.apply(&mut world, batch(vec![add])).unwrap();
    assert!(world.get::<LocalTransform>(bare).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<LocalTransform>(bare).is_none());
    assert!(world.get::<WorldTransform>(bare).is_none());
    assert!(world.get::<Camera3D>(bare).is_some());
}
