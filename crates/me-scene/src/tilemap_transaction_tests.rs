use super::*;
use crate::format::{capture_scene_snapshot, restore_scene_snapshot};
use me_base::AssetGuid;
use me_ecs::SceneActive;
use me_ecs::tilemap::{CELL_MAX, CellCoord, TileRef};

#[derive(Resource, Default)]
struct Changes(Vec<TileCellsChanged>);

fn fixture() -> (World, TransactionLog, Entity, Entity) {
    let mut world = World::new();
    world.init_resource::<Changes>();
    world.add_observer(|event: On<TileCellsChanged>, mut changes: ResMut<Changes>| changes.0.push(event.event().clone()));
    let mut log = TransactionLog::default();
    let (_, created) = log.apply(&mut world, batch("Create Tilemap", vec![SceneOp::SpawnTilemap { grid: None, layout: GridLayout2D::Rectangular }])).unwrap();
    (world, log, created[0], created[1])
}

fn batch(label: &str, ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: label.into(), ops } }

fn tile(guid: u8, path: &str) -> TileRef {
    TileRef { tile_guid: AssetGuid([guid; 16]), tile_path: format!("assets/Tiles/{path}.tile.ron") }
}

fn edit(x: i32, before: Option<TileRef>, after: Option<TileRef>) -> TileCellEdit {
    TileCellEdit { coord: CellCoord::new(x, -1), before, after }
}

fn patch(layer: Entity, edits: Vec<TileCellEdit>) -> SceneOp { SceneOp::PatchTileCells { entity_bits: layer.to_bits(), edits } }
fn layer(world: &World, layer: Entity) -> &Tilemap { world.get::<Tilemap>(layer).unwrap() }
fn changes(world: &World) -> &[TileCellsChanged] { &world.resource::<Changes>().0 }

#[test]
fn tilemap_cross_chunk_stroke_undo_redo_and_erase_last_cell() {
    let (mut world, mut log, _, target) = fixture();
    let red = tile(1, "Red");
    let edits = (-17..=16).map(|x| edit(x, None, Some(red.clone()))).collect();
    let stroke = batch("Paint Tiles", vec![patch(target, edits)]);
    let report = log.dry_run(&world, &stroke);
    assert!(report.valid);
    assert_eq!(report.mutations, 1);
    assert_ne!(log.apply(&mut world, stroke).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(log.undo_len(), 2);
    let map = layer(&world, target);
    assert_eq!((map.occupied_count(), map.chunks().len()), (34, 4));
    let first_revision = map.chunk([1, -1]).unwrap().revision();
    let expected = [[-2, -1], [-1, -1], [0, -1], [1, -1]];
    assert_eq!(changes(&world).len(), 1);
    assert_eq!(changes(&world)[0].entity, target);
    assert_eq!(changes(&world)[0].changes.chunks, expected);
    assert_eq!(changes(&world)[0].changes.cells, (-17..=16).map(|x| CellCoord::new(x, -1)).collect::<Vec<_>>());

    log.undo(&mut world).unwrap();
    assert_eq!(layer(&world, target).chunks().len(), 0);
    assert_eq!(changes(&world).len(), 2);
    assert_eq!(changes(&world)[1].changes.chunks, expected);
    world.clear_trackers();
    let no_change = batch("Erase Tiles", vec![patch(target, vec![edit(16, None, None)])]);
    assert_eq!(log.dry_run(&world, &no_change).mutations, 0);
    assert_eq!(log.apply(&mut world, no_change).unwrap().0, NOOP_TRANSACTION_ID);
    assert!(!world.entity(target).get_ref::<Tilemap>().unwrap().is_changed());
    assert_eq!((log.undo_len(), log.redo_len(), changes(&world).len()), (1, 1, 2));

    log.redo(&mut world).unwrap();
    let redo_revision = layer(&world, target).chunk([1, -1]).unwrap().revision();
    assert!(redo_revision > first_revision);
    assert_eq!(changes(&world)[2].changes.chunks, expected);
    log.apply(&mut world, batch("Erase Tiles", vec![patch(target, vec![edit(16, Some(red.clone()), None)])])).unwrap();
    assert_eq!(layer(&world, target).chunks().len(), 3);
    assert_eq!(changes(&world)[3].changes.chunks, [[1, -1]]);
    log.undo(&mut world).unwrap();
    assert!(layer(&world, target).chunk([1, -1]).unwrap().revision() > redo_revision);
    assert_eq!(layer(&world, target).tile_at(CellCoord::new(16, -1)), Some(&red));
}

#[test]
fn tilemap_bad_layer_and_conflicting_patch_leave_cells_and_history_untouched() {
    let (mut world, mut log, grid, target) = fixture();
    let red = tile(1, "Red");
    let blue = tile(2, "Blue");
    let seed = batch("Seed", vec![patch(target, vec![edit(0, None, Some(red.clone()))])]);
    log.apply(&mut world, seed).unwrap();
    let revision = layer(&world, target).chunk([0, -1]).unwrap().revision();
    let rejected = [
        batch("Bad before", vec![patch(target, vec![edit(-1, None, Some(red.clone())), edit(0, None, Some(blue.clone()))])]),
        batch("Duplicate", vec![patch(target, vec![edit(-1, None, Some(red.clone())), edit(-1, None, None)])]),
        batch("Range", vec![patch(target, vec![edit(CELL_MAX + 1, None, Some(red.clone()))])]),
        batch("Generation", vec![SceneOp::PatchTileCells { entity_bits: target.to_bits() ^ (1 << 32), edits: vec![edit(-1, None, Some(red.clone()))] }]),
        batch("Repeated conflict", vec![patch(target, vec![edit(-1, None, Some(red.clone()))]), patch(target, vec![edit(-1, None, Some(blue.clone()))])]),
    ];
    world.clear_trackers();
    for batch in rejected {
        assert!(!log.dry_run(&world, &batch).valid, "{}", batch.label);
        assert!(log.apply(&mut world, batch).is_err());
        assert!(!world.entity(target).get_ref::<Tilemap>().unwrap().is_changed());
    }
    let valid = batch("Paint Tiles", vec![patch(target, vec![edit(-1, None, Some(red.clone()))])]);
    let invalid_tail = batch("Rollback without revision", vec![
        valid.ops[0].clone(), SceneOp::SetPhysicsSettings2D(PhysicsSettings2D { gravity: [f32::NAN, 0.0] }),
    ]);
    assert!(log.apply(&mut world, invalid_tail).is_err());
    assert_eq!(layer(&world, target).chunk([0, -1]).unwrap().revision(), revision);
    assert_eq!(layer(&world, target).chunks().len(), 1);
    assert_eq!(layer(&world, target).occupied_count(), 1);
    assert_eq!((log.undo_len(), changes(&world).len()), (2, 1));

    let tilt = Quat::from_rotation_x(0.5).to_array();
    let transform = SceneOp::SetTransform { entity_bits: grid.to_bits(), translation: [0.0; 3], rotation: tilt, scale: [1.0; 3] };
    assert!(log.apply(&mut world, batch("Tilt Grid", vec![transform])).is_err());
    world.get_mut::<LocalTransform>(grid).unwrap().rotation = tilt;
    assert!(!log.dry_run(&world, &valid).valid);
    assert!(log.apply(&mut world, valid.clone()).is_err());
    world.get_mut::<LocalTransform>(grid).unwrap().rotation = Quat::IDENTITY.to_array();
    world.entity_mut(grid).insert(SceneActive(false));
    assert!(log.apply(&mut world, valid.clone()).is_err());
    world.entity_mut(grid).insert(SceneActive(true));
    world.get_mut::<LocalTransform>(target).unwrap().translation[0] = 1.0;
    assert!(log.apply(&mut world, valid.clone()).is_err());
    *world.get_mut::<LocalTransform>(target).unwrap() = LocalTransform::IDENTITY;
    world.get_mut::<Tilemap>(target).unwrap().enabled = false;
    assert!(log.apply(&mut world, valid).is_err());
    world.get_mut::<Tilemap>(target).unwrap().enabled = true;
    assert_eq!((log.undo_len(), changes(&world).len()), (2, 1));

    world.get_mut::<Tilemap>(target).unwrap().set_tile(CellCoord::new(0, -1), Some(blue.clone())).unwrap();
    assert!(log.undo(&mut world).is_err());
    assert_eq!(layer(&world, target).tile_at(CellCoord::new(0, -1)), Some(&blue));
    assert_eq!((log.undo_len(), log.redo_len(), changes(&world).len()), (2, 0, 1));
    world.get_mut::<Tilemap>(target).unwrap().set_tile(CellCoord::new(0, -1), Some(red)).unwrap();
    log.undo(&mut world).unwrap();
    world.get_mut::<Tilemap>(target).unwrap().set_tile(CellCoord::new(0, -1), Some(blue.clone())).unwrap();
    assert!(log.redo(&mut world).is_err());
    assert_eq!(layer(&world, target).tile_at(CellCoord::new(0, -1)), Some(&blue));
    assert_eq!((log.undo_len(), log.redo_len(), changes(&world).len()), (1, 1, 2));
}

#[test]
fn tilemap_grid_layer_creation_edit_clear_delete_copy_and_play_restore() {
    let (mut world, mut log, grid, target) = fixture();
    let (grid, target) = {
        assert_eq!(world.get::<ParentEntity>(target), Some(&ParentEntity(grid)));
        assert_eq!(log.undo_len(), 1);
        log.undo(&mut world).unwrap();
        assert!(world.get_entity(grid).is_err() && world.get_entity(target).is_err());
        log.redo(&mut world).unwrap();
        let grid = world.query_filtered::<Entity, With<Grid2D>>().single(&world).unwrap();
        let target = world.query_filtered::<Entity, With<Tilemap>>().single(&world).unwrap();
        (grid, target)
    };
    let style = TilemapStyle { sorting_layer: "Foreground".into(), order_in_layer: -6, color: [0.25, 0.5, 1.0, 1.0], ..Default::default() };
    log.apply(&mut world, batch("Edit Grid and Tilemap", vec![
        SceneOp::SetGridCellSize { entity_bits: grid.to_bits(), cell_size: [2.0, 3.0] },
        SceneOp::SetTilemapStyle { entity_bits: target.to_bits(), style: style.clone() },
    ])).unwrap();
    log.undo(&mut world).unwrap();
    assert_eq!(TilemapStyle::from(layer(&world, target)), TilemapStyle::default());
    assert_eq!(world.get::<Grid2D>(grid).unwrap().cell_size, [1.0, 1.0]);
    log.redo(&mut world).unwrap();
    assert_eq!(TilemapStyle::from(layer(&world, target)), style);
    assert_eq!(world.get::<Grid2D>(grid).unwrap().cell_size, [2.0, 3.0]);
    let (_, extra) = log.apply(&mut world, batch("Add Layer", vec![SceneOp::SpawnTilemap { grid: Some(grid), layout: GridLayout2D::Rectangular }])).unwrap();
    assert_eq!(extra.len(), 1);
    assert_eq!(world.get::<ParentEntity>(extra[0]), Some(&ParentEntity(grid)));
    log.undo(&mut world).unwrap();

    let red = tile(1, "Red");
    let moved = tile(1, "RedMoved");
    let stroke = batch("Paint Tiles", vec![patch(target, vec![edit(-1, None, Some(red.clone())), edit(16, None, Some(moved.clone()))])]);
    log.apply(&mut world, stroke).unwrap();
    log.apply(&mut world, batch("Clear layer", vec![patch(target, vec![edit(-1, Some(red.clone()), None), edit(16, Some(moved), None)])])).unwrap();
    assert_eq!(layer(&world, target).occupied_count(), 0);
    log.undo(&mut world).unwrap();
    let revision = layer(&world, target).chunk([1, -1]).unwrap().revision();
    let scene = capture_scene_snapshot(&mut world, "Play");

    log.apply(&mut world, batch("Delete Grid", vec![
        SceneOp::Despawn { entity_bits: target.to_bits() }, SceneOp::Despawn { entity_bits: grid.to_bits() },
    ])).unwrap();
    log.undo(&mut world).unwrap();
    let grid = world.query_filtered::<Entity, With<Grid2D>>().single(&world).unwrap();
    let target = world.query_filtered::<Entity, With<Tilemap>>().single(&world).unwrap();
    assert_eq!(world.get::<ParentEntity>(target), Some(&ParentEntity(grid)));
    assert_eq!(layer(&world, target).chunk([1, -1]).unwrap().revision(), revision);
    assert_eq!(TilemapStyle::from(layer(&world, target)), style);

    let copy = capture_scene_subtree(&mut world, grid).unwrap();
    let (_, pasted) = log.apply(&mut world, batch("Copy Grid", vec![
        SceneOp::PasteSubtree { subtree: Box::new(copy), parent: None, root_offset: [2.0, 0.0, 0.0] },
    ])).unwrap();
    assert_eq!(world.get::<ParentEntity>(pasted[1]), Some(&ParentEntity(pasted[0])));
    assert_eq!(layer(&world, pasted[1]).occupied_count(), 2);
    log.undo(&mut world).unwrap();
    let copy = capture_scene_subtree(&mut world, target).unwrap();
    let (_, pasted) = log.apply(&mut world, batch("Copy Layer", vec![
        SceneOp::PasteSubtree { subtree: Box::new(copy), parent: Some(grid), root_offset: [2.0, 0.0, 0.0] },
    ])).unwrap();
    assert_eq!(world.get::<LocalTransform>(pasted[0]), Some(&LocalTransform::IDENTITY));
    assert!(tilemap_target_geometry(&world, pasted[0]).is_ok());
    assert_eq!(layer(&world, pasted[0]).occupied_count(), 2);
    log.undo(&mut world).unwrap();

    let play = capture_scene_snapshot(&mut world, "Play");
    assert_eq!(play.entities.len(), scene.entities.len());
    world.get_mut::<Tilemap>(target).unwrap().set_tile(CellCoord::new(16, -1), None).unwrap();
    let rebind = restore_scene_snapshot(&mut world, &play);
    let restored = rebind[&target.to_bits()];
    assert_ne!(restored, target);
    assert_eq!(layer(&world, restored).tile_at(CellCoord::new(16, -1)), Some(&red));
    log.rebind_scene_entities(&rebind);
    assert_eq!(log.undo(&mut world).unwrap(), "Paint Tiles");
    assert_eq!(layer(&world, restored).occupied_count(), 0);
    log.redo(&mut world).unwrap();
    assert_eq!(layer(&world, restored).occupied_count(), 2);
    assert_eq!(changes(&world).last().unwrap().entity, restored);
}

#[test]
fn tilemap_mixed_patch_batches_restore_in_order() {
    let (mut world, mut log, grid, target) = fixture();
    let red = tile(1, "Red");
    let blue = tile(2, "Blue");
    let stroke = batch("Patch and delete", vec![
        patch(target, vec![edit(16, None, Some(red.clone()))]),
        patch(target, vec![edit(16, Some(red), Some(blue))]),
        SceneOp::Despawn { entity_bits: grid.to_bits() },
        SceneOp::Despawn { entity_bits: target.to_bits() },
    ]);
    assert!(log.dry_run(&world, &stroke).valid);
    log.apply(&mut world, stroke).unwrap();
    assert!(world.get_entity(target).is_err());
    assert_eq!(changes(&world).len(), 1);
    log.undo(&mut world).unwrap();
    let restored = world.query_filtered::<Entity, With<Tilemap>>().single(&world).unwrap();
    assert_eq!(layer(&world, restored).occupied_count(), 0);
    assert_eq!(changes(&world)[1].entity, restored);
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(restored).is_err());
    assert_eq!(changes(&world)[2].changes.cells, [CellCoord::new(16, -1)]);
}
