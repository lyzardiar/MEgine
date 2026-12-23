use super::*;
use crate::{RectTransform, ScenePlugin, capture_scene_document, restore_scene_snapshot, scene_preorder, scene_record_id};
use me_app::{App, Stage};
use me_ecs::{HierarchyOrder, tilemap::Grid2D};
use me_render::SortingGroup;

fn spawn(world: &mut World, parent: Option<Entity>, sibling: Option<u32>, local: LocalTransform) -> Entity {
    let mut entity = world.spawn((local, WorldTransform::IDENTITY));
    if let Some(parent) = parent { entity.insert(ParentEntity(parent)); }
    if let Some(index) = sibling { entity.insert(SiblingIndex(index)); }
    entity.id()
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "sorting group".into(), ops } }
fn add(entity: Entity, group: SortingGroup) -> SceneOp { SceneOp::AddSortingGroup { entity_bits: entity.to_bits(), group } }
fn update(entity: Entity, group: SortingGroup) -> SceneOp { SceneOp::UpdateSortingGroup { entity_bits: entity.to_bits(), group } }
fn remove(entity: Entity) -> SceneOp { SceneOp::RemoveSortingGroup { entity_bits: entity.to_bits() } }
fn delete(entity: Entity) -> SceneOp { SceneOp::Despawn { entity_bits: entity.to_bits() } }
fn reorder(entity: Entity, index: u32) -> SceneOp { SceneOp::ReorderSibling { entity_bits: entity.to_bits(), new_sibling_index: index } }
fn reparent(world: &World, entity: Entity, parent: Option<Entity>, index: u32) -> SceneOp {
    SceneOp::ReparentEntity { entity_bits: entity.to_bits(), new_parent_bits: parent.map(Entity::to_bits),
        new_sibling_index: index, new_local: reparent_local_preserving_world(world, entity, parent).unwrap() }
}
fn parent(world: &World, entity: Entity) -> Option<Entity> { world.get::<ParentEntity>(entity).map(|parent| parent.0) }
fn index(world: &World, entity: Entity) -> Option<u32> { world.get::<SiblingIndex>(entity).map(|index| index.0) }
fn order(world: &World, entity: Entity) -> u32 { world.get::<HierarchyOrder>(entity).unwrap().0 }

#[test]
fn spawned_parent_preserves_order_and_rebinds_after_redo_and_delete() {
    let mut world = App::new().world;
    let mut log = TransactionLog::default();
    let a = spawn(&mut world, None, Some(10), LocalTransform::IDENTITY);
    let b = spawn(&mut world, None, Some(11), LocalTransform::from_translation(Vec3::X));
    let c = spawn(&mut world, None, Some(12), LocalTransform::IDENTITY);
    let ops = batch(vec![
        SceneOp::SpawnCanvas(vec![CanvasSpawn { name: "Wrapper".into(), sibling_index: 13, local: LocalTransform::from_translation(Vec3::X), ..Default::default() }]),
        SceneOp::ReparentToSpawned { entity_bits: b.to_bits(), parent_index: 0, new_sibling_index: 0, new_local: LocalTransform::IDENTITY },
        SceneOp::ReorderSpawned { index: 0, new_sibling_index: 1 },
    ]);
    let report = log.dry_run(&world, &ops);
    assert!(report.valid && report.spawns == 1 && report.mutations == 2);
    let (_, created) = log.apply(&mut world, ops).unwrap();
    let original = created[0];
    assert_eq!(scene_preorder(&mut world), [a, original, b, c]);
    assert_eq!(parent(&world, b), Some(original));
    log.apply(&mut world, batch(vec![delete(b)])).unwrap();
    let restored = log.undo_with_remap(&mut world).unwrap().remapped[&b.to_bits()];
    assert_ne!(restored, b);
    log.undo(&mut world).unwrap();
    assert_eq!(parent(&world, restored), None);
    assert_eq!(world.get::<LocalTransform>(restored).unwrap().translation, Vec3::X.to_array());
    assert_eq!([index(&world, a), index(&world, restored), index(&world, c)], [Some(10), Some(11), Some(12)]);
    let occupant = world.spawn_empty().id();
    let wrapper = log.redo_with_remap(&mut world).unwrap().remapped[&original.to_bits()];
    assert_ne!(wrapper, original);
    assert_eq!(parent(&world, restored), Some(wrapper));
    assert_eq!(scene_preorder(&mut world), [a, wrapper, restored, c]);
    assert_eq!(world.get::<LocalTransform>(restored), Some(&LocalTransform::IDENTITY));
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(restored).is_err() && world.get_entity(occupant).is_ok());
}

#[test]
fn spawned_parent_rejects_cycles_invalid_indices_and_transient_children_atomically() {
    let mut world = App::new().world;
    let mut log = TransactionLog::default();
    let root = spawn(&mut world, None, None, LocalTransform::IDENTITY);
    let child = spawn(&mut world, Some(root), Some(8), LocalTransform::IDENTITY);
    let peer = spawn(&mut world, None, Some(10), LocalTransform::IDENTITY);
    let temp = world.spawn((crate::TransientSceneEntity, LocalTransform::IDENTITY)).id();
    let before = scene_preorder(&mut world);
    let wrap = |e: Entity, i| SceneOp::ReparentToSpawned { entity_bits: e.to_bits(), parent_index: i, new_sibling_index: 0, new_local: LocalTransform::IDENTITY };
    for invalid in [wrap(root, 1), wrap(child, 0), wrap(peer, 2), wrap(temp, 1), SceneOp::ReorderSpawned { index: 2, new_sibling_index: 1 }] {
        let ops = batch(vec![SceneOp::SpawnCanvas(vec![
            CanvasSpawn { parent: Some(CanvasSpawnParent::Existing(child)), ..Default::default() },
            CanvasSpawn { parent: Some(CanvasSpawnParent::Earlier(0)), ..Default::default() },
        ]), wrap(peer, 0), invalid]);
        assert!(!log.dry_run(&world, &ops).valid);
        assert!(log.apply(&mut world, ops).is_err());
        assert_eq!(scene_preorder(&mut world), before);
        assert!(world.get::<crate::TransientSceneEntity>(temp).is_some());
        assert_eq!(parent(&world, child), Some(root));
        assert_eq!(parent(&world, peer), None);
        assert_eq!([index(&world, root), index(&world, child), index(&world, peer)], [None, Some(8), Some(10)]);
        assert_eq!(log.undo_len(), 0);
    }
}

#[test]
fn sorting_group_attach_validation_undo_redo_and_rollback() {
    let mut world = World::new();
    let bare = world.spawn_empty().id();
    let holder = spawn(&mut world, None, None, LocalTransform::IDENTITY);
    let child = spawn(&mut world, Some(holder), None, LocalTransform::IDENTITY);
    let group = SortingGroup { sorting_layer: " Custom ".into(), order_in_layer: -3, sort_at_root: true, ..Default::default() };
    let mut log = TransactionLog::default();
    let add_twice = batch(vec![add(bare, group.clone()), add(bare, group.clone())]);
    assert!(!log.dry_run(&world, &add_twice).valid);
    assert!(matches!(log.apply(&mut world, add_twice), Err(TxError::DuplicateSortingGroup { entity_bits }) if entity_bits == bare.to_bits()));
    assert!(world.get::<SortingGroup>(bare).is_none());
    assert!(world.get::<LocalTransform>(bare).is_none());
    assert!(world.get::<WorldTransform>(bare).is_none());
    assert_eq!(log.undo_len(), 0);

    let attach = batch(vec![add(holder, group.clone())]);
    assert!(log.dry_run(&world, &attach).valid);
    assert_ne!(log.apply(&mut world, attach).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<SortingGroup>(holder), Some(&group));
    assert!(world.get::<HierarchyOrder>(holder).is_some());
    assert!(world.get::<RectTransform>(holder).is_none());
    let update_same = batch(vec![update(holder, group.clone())]);
    assert_eq!(log.apply(&mut world, update_same).unwrap().0, NOOP_TRANSACTION_ID);

    log.apply(&mut world, batch(vec![remove(holder)])).unwrap();
    assert_eq!(parent(&world, child), Some(holder));
    assert!(world.get::<HierarchyOrder>(holder).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SortingGroup>(holder), Some(&group));
    for layer in [" ".into(), "界".repeat(22)] {
        let invalid = batch(vec![update(holder, SortingGroup { sorting_layer: layer, ..group.clone() })]);
        assert!(!log.dry_run(&world, &invalid).valid);
        assert!(matches!(log.apply(&mut world, invalid), Err(TxError::InvalidSortingGroupLayer { .. })));
    }
    assert_eq!(log.redo_len(), 1);
    log.redo(&mut world).unwrap();
    assert!(matches!(log.apply(&mut world, batch(vec![remove(holder)])), Err(TxError::MissingSortingGroup { .. })));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SortingGroup>(holder), Some(&group));
}

#[test]
fn sorting_group_reparent_pose_cycle_noop_and_peer_rollback() {
    let mut world = World::new();
    let a = spawn(&mut world, None, Some(5), LocalTransform::from_translation(Vec3::X));
    let b = spawn(&mut world, None, Some(17), LocalTransform::from_trs(Vec3::new(-2.0, 3.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::splat(2.0)));
    let child = spawn(&mut world, Some(a), Some(7), LocalTransform::from_translation(Vec3::new(0.0, -3.0, 0.0)));
    let a_peer = spawn(&mut world, Some(a), None, LocalTransform::IDENTITY);
    let b_peer = spawn(&mut world, Some(b), Some(9), LocalTransform::IDENTITY);
    let mut log = TransactionLog::default();
    let group = SortingGroup::default();
    log.apply(&mut world, batch(vec![add(a, group.clone()), add(b, group.clone()), add(child, group.clone()), add(a_peer, group.clone()), add(b_peer, group.clone())])).unwrap();
    let pose = *world.get::<WorldTransform>(child).unwrap();
    let original = *world.get::<LocalTransform>(child).unwrap();
    let move_child = reparent(&world, child, Some(b), 0);
    let invalid = SceneOp::ReparentEntity {
        entity_bits: b.to_bits(), new_parent_bits: Some(child.to_bits()), new_sibling_index: 0, new_local: LocalTransform::IDENTITY,
    };
    let rejected = batch(vec![move_child.clone(), invalid.clone()]);
    assert!(!log.dry_run(&world, &rejected).valid);
    assert!(matches!(log.apply(&mut world, rejected), Err(TxError::InvalidParent(bits)) if bits == b.to_bits()));
    assert_eq!(parent(&world, child), Some(a));
    assert_eq!(*world.get::<LocalTransform>(child).unwrap(), original);
    assert_eq!([index(&world, child), index(&world, a_peer), index(&world, b_peer)], [Some(7), None, Some(9)]);
    assert!(order(&world, a) < order(&world, child) && order(&world, child) < order(&world, b));

    log.apply(&mut world, batch(vec![move_child])).unwrap();
    assert!(matches!(validate_reparent(&world, b, Some(child)), Err(TxError::InvalidParent(_))));
    assert!(matches!(validate_reparent(&world, b, Some(b)), Err(TxError::InvalidParent(_))));
    assert_eq!(parent(&world, child), Some(b));
    assert_eq!([index(&world, a_peer), index(&world, child), index(&world, b_peer)], [Some(0), Some(0), Some(1)]);
    for (&before, &after) in pose.matrix.iter().zip(&world.get::<WorldTransform>(child).unwrap().matrix) {
        assert!((before - after).abs() <= 1e-6, "world matrix changed from {before} to {after}");
    }
    assert!(order(&world, b) < order(&world, child) && order(&world, child) < order(&world, b_peer));
    let detach = reparent(&world, child, None, u32::MAX);
    log.apply(&mut world, batch(vec![detach])).unwrap();
    assert_eq!(parent(&world, child), None);
    assert!((pose.translation() - world.get::<WorldTransform>(child).unwrap().translation()).length() <= 1e-6);
    log.undo(&mut world).unwrap();

    let local_before_reorder = *world.get::<LocalTransform>(child).unwrap();
    log.apply(&mut world, batch(vec![reorder(child, 1)])).unwrap();
    assert!(order(&world, b_peer) < order(&world, child));
    assert_eq!(*world.get::<LocalTransform>(child).unwrap(), local_before_reorder);
    assert_eq!(parent(&world, child), Some(b));
    log.undo(&mut world).unwrap();
    assert!(order(&world, child) < order(&world, b_peer));
    let lengths = (log.undo_len(), log.redo_len());
    assert_eq!(log.apply(&mut world, batch(vec![reorder(child, 0)])).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((log.undo_len(), log.redo_len()), lengths);
    log.undo(&mut world).unwrap();
    assert_eq!([index(&world, child), index(&world, a_peer), index(&world, b_peer)], [Some(7), None, Some(9)]);
    assert_eq!(parent(&world, child), Some(a));
    log.redo(&mut world).unwrap();
    assert_eq!(parent(&world, child), Some(b));
}

#[test]
fn sorting_group_reparent_preserves_position_under_rotated_nonuniform_scale() {
    let mut world = World::new();
    let target = spawn(&mut world, None, None, LocalTransform::from_trs(Vec3::new(3.0, -2.0, 0.0), Quat::from_rotation_z(0.7), Vec3::new(-2.0, 4.0, 0.0)));
    let child = spawn(&mut world, None, None, LocalTransform::from_trs(Vec3::new(-1.0, 3.0, 2.0), Quat::from_rotation_z(0.7), Vec3::new(1.0, 2.0, 7.0)));
    let local = reparent_local_preserving_world(&world, child, Some(target)).unwrap();
    assert_eq!(local.translation[2], 0.0);
    assert_eq!(local.scale[2], 7.0);
    world.get_mut::<LocalTransform>(target).unwrap().scale[2] = 1.0;
    world.get_mut::<LocalTransform>(target).unwrap().rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array();
    world.get_mut::<LocalTransform>(child).unwrap().rotation = Quat::IDENTITY.to_array();
    let original = world.get::<LocalTransform>(child).unwrap().to_affine();
    let op = reparent(&world, child, Some(target), 0);
    TransactionLog::default().apply(&mut world, batch(vec![op])).unwrap();
    let actual = world.get::<WorldTransform>(child).unwrap();
    assert!((actual.translation() - Vec3::new(-1.0, 3.0, 2.0)).length() <= 1e-6);
    for (before, after) in me_base::Mat4::from(original).to_cols_array().into_iter().zip(actual.matrix) {
        assert!((before - after).abs() <= 1e-6, "world matrix changed from {before} to {after}");
    }
}

#[test]
fn sorting_group_postupdate_orders_transformless_tilemaps_before_extract() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    let root = app.world.spawn((Grid2D::default(), SortingGroup::default(), LocalTransform::from_translation(Vec3::X))).id();
    let tile = app.world.spawn((Tilemap::default(), ParentEntity(root), SiblingIndex(9))).id();
    let nested = app.world.spawn((SortingGroup::default(), ParentEntity(root), SiblingIndex(3))).id();
    let leaf = app.world.spawn((SortingGroup::default(), ParentEntity(nested))).id();
    let mut frame = 0;
    app.add_systems(Stage::RenderExtract, move |orders: Query<&HierarchyOrder>, transforms: Query<&WorldTransform>| {
        let get = |e| orders.get(e).unwrap().0;
        if frame == 0 { assert!(get(root) < get(nested) && get(nested) < get(leaf) && get(leaf) < get(tile)); }
        if frame == 1 { assert!(get(root) < get(tile) && get(tile) < get(nested) && get(nested) < get(leaf)); }
        if frame == 2 {
            assert!(orders.get(tile).is_err());
            assert_eq!(transforms.get(leaf).unwrap().translation(), Vec3::ZERO);
        }
        frame += 1;
    });
    app.tick_edit_only();
    assert!(app.world.get::<LocalTransform>(tile).is_none());
    app.world.entity_mut(tile).insert(SiblingIndex(0));
    app.tick_edit_only();
    app.world.entity_mut(tile).remove::<Tilemap>();
    app.world.entity_mut(leaf).remove::<ParentEntity>();
    app.tick_edit_only();
}

#[test]
fn sorting_group_postorder_delete_restore_and_play_stop_rebind() {
    let mut world = World::new();
    let group = SortingGroup { sorting_layer: " Custom ".into(), ..Default::default() };
    let outer = world.spawn((SceneName("root".into()), crate::record_keys::SceneRecordId(77), group.clone())).id();
    let nested = world.spawn((ParentEntity(outer), group.clone(), Grid2D::default(), SiblingIndex(2))).id();
    world.spawn((Tilemap::default(), ParentEntity(nested), SiblingIndex(4)));
    world.spawn((ParentEntity(nested), group.clone(), SiblingIndex(8)));
    let mut log = TransactionLog::default();
    let ops = scene_preorder(&mut world).into_iter().rev().map(delete).collect();
    log.apply(&mut world, batch(ops)).unwrap();
    assert_eq!(log.undo_len(), 1);
    assert!(scene_preorder(&mut world).is_empty());
    log.undo(&mut world).unwrap();
    let restored = scene_preorder(&mut world);
    assert_eq!(restored.len(), 4);
    let (root, nested, tile, leaf) = (restored[0], restored[1], restored[2], restored[3]);
    assert_eq!(parent(&world, nested), Some(root));
    assert_eq!(parent(&world, tile), Some(nested));
    assert_eq!(parent(&world, leaf), Some(nested));
    assert_eq!(world.get::<SortingGroup>(nested), Some(&group));
    assert!(world.get::<LocalTransform>(tile).is_none());
    assert!(order(&world, root) < order(&world, tile));
    log.redo(&mut world).unwrap();
    assert!(scene_preorder(&mut world).is_empty());
    log.undo(&mut world).unwrap();

    let restored = scene_preorder(&mut world);
    let (root, nested, tile, leaf) = (restored[0], restored[1], restored[2], restored[3]);
    world.despawn(tile);
    let peer = world.spawn((ParentEntity(root), group.clone(), SiblingIndex(9))).id();
    let edit = SortingGroup { order_in_layer: 3, ..group.clone() };
    let move_leaf = reparent(&world, leaf, Some(root), 0);
    log.apply(&mut world, batch(vec![update(root, edit.clone()), move_leaf])).unwrap();
    let edit_snapshot = capture_scene_document(&mut world, "edit");
    let authored: Vec<_> = [root, nested, leaf, peer].into_iter().map(|entity| (entity.to_bits(), scene_record_id(&world, entity).unwrap())).collect();
    world.get_mut::<SortingGroup>(root).unwrap().order_in_layer = 5;
    let restored = restore_scene_snapshot(&mut world, &edit_snapshot);
    let stop = authored.into_iter().map(|(bits, id)| (bits, restored[&id])).collect();
    log.rebind_scene_entities(&stop);
    let (root, nested, leaf, peer) = (stop[&root.to_bits()], stop[&nested.to_bits()], stop[&leaf.to_bits()], stop[&peer.to_bits()]);
    assert_eq!(scene_record_id(&world, root), Some(77));
    assert_eq!(world.get::<SortingGroup>(root), Some(&edit));
    assert_eq!(parent(&world, leaf), Some(root));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SortingGroup>(root), Some(&group));
    assert_eq!(parent(&world, leaf), Some(nested));
    assert_eq!([index(&world, nested), index(&world, leaf), index(&world, peer)], [Some(2), Some(8), Some(9)]);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SortingGroup>(root), Some(&edit));
    assert_eq!(parent(&world, leaf), Some(root));
    assert_eq!([index(&world, leaf), index(&world, nested), index(&world, peer)], [Some(0), Some(1), Some(2)]);
}
