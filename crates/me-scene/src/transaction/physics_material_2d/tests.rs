use super::{AssetGuid, CanvasComponentEdit, Collider2D, Entity, TilemapCollider2D, TxError, World, read};
use crate::{
    EntityRecord, NOOP_TRANSACTION_ID, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, PrefabSourceRegistry,
    SCENE_SCHEMA_VERSION, SceneOp, TransactionBatch, TransactionLog, capture_scene_document, capture_scene_subtree,
    instantiate_linked_prefab, scene_record_id,
};
use me_base::Vec3;
use me_ecs::LocalTransform;
use me_physics::ComputedTileColliderChunks2D;

const ICE: AssetGuid = AssetGuid([1; 16]);
const GRIP: AssetGuid = AssetGuid([2; 16]);
const ICE_PATH: &str = "assets/Materials/Ice.pmat2d.ron";
const GRIP_PATH: &str = "assets/Grip.pmat2d.ron";

fn set(entity: Entity, tilemap: bool, material: Option<AssetGuid>, path: &str) -> SceneOp {
    SceneOp::SetPhysicsMaterial2D { entity_bits: entity.to_bits(), tilemap, material, path: path.into() }
}

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Edit Physics Material 2D".into(), ops } }

fn assert_binding(world: &World, entity: Entity, tilemap: bool, material: Option<AssetGuid>, path: &str) {
    let binding = read(world, entity, tilemap).unwrap();
    assert_eq!((binding.material, binding.path), (material, path));
}

#[test]
fn physics_material_2d_assign_rebind_clear_and_replay_preserve_inline_values() {
    let mut world = World::new();
    let collider = Collider2D { friction: -0.0, restitution: 0.35, density: 1.75, ..Default::default() };
    let tilemap = TilemapCollider2D { friction: 0.65, restitution: 0.25, ..Default::default() };
    let entity = world.spawn((LocalTransform::IDENTITY, collider.clone(), tilemap)).id();
    let mut log = TransactionLog::default();
    for tile in [false, true] {
        for (material, path) in [(Some(ICE), ICE_PATH), (Some(GRIP), GRIP_PATH), (None, "")] {
            let edit = batch(vec![set(entity, tile, material, path)]);
            let dry = log.dry_run(&world, &edit);
            assert!(dry.valid && dry.mutations == 1, "{dry:?}");
            assert_ne!(log.apply(&mut world, edit.clone()).unwrap().0, NOOP_TRANSACTION_ID);
            assert_binding(&world, entity, tile, material, path);
            assert_eq!(log.apply(&mut world, edit).unwrap().0, NOOP_TRANSACTION_ID);
        }
        for (material, path) in [(Some(GRIP), GRIP_PATH), (Some(ICE), ICE_PATH), (None, "")] {
            log.undo(&mut world).unwrap();
            assert_binding(&world, entity, tile, material, path);
        }
        for (material, path) in [(Some(ICE), ICE_PATH), (Some(GRIP), GRIP_PATH), (None, "")] {
            log.redo(&mut world).unwrap();
            assert_binding(&world, entity, tile, material, path);
        }
    }
    let live = world.get::<Collider2D>(entity).unwrap();
    assert_eq!((live.friction.to_bits(), live.restitution.to_bits(), live.density.to_bits()),
        (collider.friction.to_bits(), collider.restitution.to_bits(), collider.density.to_bits()));
    assert_eq!(world.get::<TilemapCollider2D>(entity), Some(&tilemap));
    assert!(world.get::<crate::PhysicsMaterial2DPaths>(entity).is_none());
    assert_eq!(log.undo_labels().len(), 6);
}

#[test]
fn physics_material_2d_dry_run_and_failed_batches_preserve_previous_binding() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, Collider2D::default())).id();
    let mut log = TransactionLog::default();
    let add_tile = edit(entity, CanvasComponentEdit::TilemapCollider2D(Some(TilemapCollider2D::default())));
    let assign_tile = set(entity, true, Some(ICE), ICE_PATH);
    let add_and_bind = batch(vec![add_tile, assign_tile.clone()]);
    let dry = log.dry_run(&world, &add_and_bind);
    assert!(dry.valid && dry.mutations == 2, "{dry:?}");
    log.apply(&mut world, add_and_bind).unwrap();
    log.undo(&mut world).unwrap();
    assert!(world.get::<TilemapCollider2D>(entity).is_none());
    assert!(world.get::<crate::PhysicsMaterial2DPaths>(entity).is_none());
    log.redo(&mut world).unwrap();

    let remove_tile = edit(entity, CanvasComponentEdit::TilemapCollider2D(None));
    let invalid = batch(vec![set(entity, false, Some(GRIP), GRIP_PATH), remove_tile, assign_tile]);
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(matches!(log.apply(&mut world, invalid), Err(TxError::MissingPhysicsMaterial2DCollider { .. })));
    assert_binding(&world, entity, true, Some(ICE), ICE_PATH);
    assert_binding(&world, entity, false, None, "");

    let invalid_paths = ["assets/../Escape.pmat2d.ron", "C:/Ice.pmat2d.ron", "assets/Wrong.png", "assets//Ice.pmat2d.ron"];
    for path in invalid_paths {
        let invalid = batch(vec![set(entity, false, Some(ICE), path)]);
        assert!(!log.dry_run(&world, &invalid).valid);
        assert!(matches!(log.apply(&mut world, invalid), Err(TxError::InvalidPhysicsMaterial2DPath)));
    }
    let runtime = world.spawn((crate::TransientSceneEntity, Collider2D::default())).id();
    assert!(matches!(log.apply(&mut world, batch(vec![set(runtime, false, Some(ICE), ICE_PATH)])),
        Err(TxError::TransientEntityUnsupported(_))));
    assert_eq!(log.undo_labels().len(), 1);
}

#[test]
fn physics_material_2d_removal_and_copy_keep_each_slot_authored_state() {
    let mut world = World::new();
    let entity = world.spawn((LocalTransform::IDENTITY, Collider2D::default(), TilemapCollider2D::default(),
        ComputedTileColliderChunks2D::default())).id();
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![set(entity, false, Some(ICE), ICE_PATH), set(entity, true, Some(GRIP), GRIP_PATH)])).unwrap();
    log.apply(&mut world, batch(vec![edit(entity, CanvasComponentEdit::Collider2D(None))])).unwrap();
    assert_eq!(world.get::<crate::PhysicsMaterial2DPaths>(entity).unwrap().collider, "");
    assert_binding(&world, entity, true, Some(GRIP), GRIP_PATH);
    log.undo(&mut world).unwrap();
    assert_binding(&world, entity, false, Some(ICE), ICE_PATH);
    log.redo(&mut world).unwrap();
    assert!(world.get::<Collider2D>(entity).is_none());
    log.undo(&mut world).unwrap();

    let subtree = capture_scene_subtree(&mut world, entity).unwrap();
    let (_, pasted) = log.apply(&mut world, batch(vec![SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3],
    }])).unwrap();
    assert_binding(&world, pasted[0], false, Some(ICE), ICE_PATH);
    assert_binding(&world, pasted[0], true, Some(GRIP), GRIP_PATH);
    assert!(world.get::<ComputedTileColliderChunks2D>(pasted[0]).is_none());
    log.undo(&mut world).unwrap();

    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let restored = restored[0];
    assert_binding(&world, restored, false, Some(ICE), ICE_PATH);
    assert_binding(&world, restored, true, Some(GRIP), GRIP_PATH);
    assert!(world.get::<ComputedTileColliderChunks2D>(restored).is_none());
    log.undo(&mut world).unwrap();
    assert_binding(&world, restored, false, None, "");
    assert_binding(&world, restored, true, None, "");
    log.redo(&mut world).unwrap();
    assert_binding(&world, restored, false, Some(ICE), ICE_PATH);
    assert_binding(&world, restored, true, Some(GRIP), GRIP_PATH);
}

#[test]
fn physics_material_2d_prefab_revert_and_inheritance_are_field_local() {
    let mut record: EntityRecord = ron::from_str(r#"(
        stable_id: 1, name: "Material Prefab", tag: "",
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
    )"#).unwrap();
    record.collider_2d = Some(Collider2D { material: Some(ICE), ..Default::default() });
    record.collider_2d_material_path = ICE_PATH.into();
    record.tilemap_collider_2d = Some(TilemapCollider2D { material: Some(ICE), ..Default::default() });
    record.tilemap_collider_2d_material_path = ICE_PATH.into();
    let mut prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Material Prefab".into(), entities: vec![record] };
    let source = PrefabSourceRef { guid: None, path: "assets/Material.prefab.ron".into() };
    let mut world = World::new();
    let owner = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let peer = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::X).unwrap()[0];
    let mut log = TransactionLog::default();
    let moved = "assets/MovedIce.pmat2d.ron";
    log.apply(&mut world, batch(vec![set(owner, false, Some(ICE), moved)])).unwrap();
    assert_binding(&world, owner, false, Some(ICE), moved);
    assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.is_empty());
    log.undo(&mut world).unwrap();
    assert_binding(&world, owner, false, Some(ICE), ICE_PATH);

    let mut inline = world.get::<Collider2D>(owner).unwrap().clone();
    inline.friction = 0.73;
    log.apply(&mut world, batch(vec![edit(owner, CanvasComponentEdit::Collider2D(Some(inline)))])).unwrap();
    assert_binding(&world, owner, false, Some(ICE), ICE_PATH);
    let mut inline = *world.get::<TilemapCollider2D>(owner).unwrap();
    inline.restitution = 0.35;
    log.apply(&mut world, batch(vec![edit(owner, CanvasComponentEdit::TilemapCollider2D(Some(inline)))])).unwrap();
    for tilemap in [false, true] {
        let field = if tilemap { "tilemap_collider_2d.material" } else { "collider_2d.material" };
        log.apply(&mut world, batch(vec![set(owner, tilemap, Some(GRIP), GRIP_PATH)])).unwrap();
        assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(field));
        assert_binding(&world, peer, tilemap, Some(ICE), ICE_PATH);
        log.apply(&mut world, batch(vec![SceneOp::RevertPrefabField { entity_bits: owner.to_bits(), field_key: field.into() }])).unwrap();
        assert_binding(&world, owner, tilemap, Some(ICE), ICE_PATH);
        assert!(!world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(field));
        log.undo(&mut world).unwrap();
        assert_binding(&world, owner, tilemap, Some(GRIP), GRIP_PATH);
        assert!(world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(field));
    }
    assert_eq!(world.get::<Collider2D>(owner).unwrap().friction.to_bits(), 0.73_f32.to_bits());
    assert_eq!(world.get::<TilemapCollider2D>(owner).unwrap().restitution.to_bits(), 0.35_f32.to_bits());

    let mut document = capture_scene_document(&mut world, "Scene");
    let owner_id = scene_record_id(&world, owner).unwrap();
    let peer_id = scene_record_id(&world, peer).unwrap();
    let mut registry = world.remove_resource::<PrefabSourceRegistry>().unwrap();
    let state = registry.get(&source).unwrap().state.clone();
    let upstream = AssetGuid([3; 16]);
    let upstream_path = "assets/Upstream.pmat2d.ron";
    prefab.entities[0].collider_2d.as_mut().unwrap().material = Some(upstream);
    prefab.entities[0].collider_2d_material_path = upstream_path.into();
    registry.remember(source, state, prefab);
    crate::prefab_diff::reconcile_scene_prefabs(&mut document, &mut registry).unwrap();
    let owner_record = document.entities.iter().find(|record| record.stable_id == owner_id).unwrap();
    assert_eq!(owner_record.collider_2d.as_ref().unwrap().material, Some(GRIP));
    assert_eq!(owner_record.collider_2d_material_path, GRIP_PATH);
    let peer_record = document.entities.iter().find(|record| record.stable_id == peer_id).unwrap();
    assert_eq!(peer_record.collider_2d.as_ref().unwrap().material, Some(upstream));
    assert_eq!(peer_record.collider_2d_material_path, upstream_path);
}
