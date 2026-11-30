use super::*;
use crate::{LocalTransform, ParentEntity, World, WorldTransform};
use me_base::{AssetGuid, Mat4, Quat, Vec3, Vec4};

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord::new(x, y)
}

fn tile(id: u8) -> TileRef {
    TileRef { tile_guid: AssetGuid::from_bytes([id; 16]), tile_path: format!("assets/{id}.tile.ron") }
}

#[test]
fn layer_geometry_uses_direct_grid_and_identity_local_trs() {
    let mut world = World::new();
    let grid_world = WorldTransform { matrix: Mat4::from_translation(Vec3::new(4.0, 8.0, 2.0)).to_cols_array() };
    let grid = world.spawn((Grid2D::default(), grid_world)).id();
    let intermediate = world.spawn(ParentEntity(grid)).id();
    let layer = world.spawn((Tilemap::default(), ParentEntity(intermediate))).id();
    assert_eq!(layer_grid_geometry(&world, layer), Err(GridError2D::MissingParentGrid));

    world.entity_mut(layer).insert(ParentEntity(grid));
    let geometry = layer_grid_geometry(&world, layer).unwrap();
    assert_eq!(geometry.cell_world_center(cell(0, 0)), Some(Vec3::new(4.5, 8.5, 2.0)));
    for local in [
        LocalTransform::from_translation(Vec3::X),
        LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(0.1), Vec3::ONE),
        LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(2.0)),
    ] {
        world.entity_mut(layer).insert(local);
        assert_eq!(layer_grid_geometry(&world, layer), Err(GridError2D::NonIdentityLayerTransform));
    }
    world.entity_mut(layer).insert(LocalTransform { rotation: [0.0, 0.0, 0.0, -1.0], ..LocalTransform::IDENTITY });
    assert_eq!(layer_grid_geometry(&world, layer), Ok(geometry));
}

#[test]
fn euclidean_indices_match_negative_and_positive_vectors() {
    let axes = [(-17, -2, 15), (-16, -1, 0), (-1, -1, 15), (0, 0, 0), (15, 0, 15), (16, 1, 0), (CELL_MIN, -65_536, 0), (CELL_MAX, 65_535, 15)];
    for (x, cx, lx) in axes {
        for (y, cy, ly) in axes {
            let index = ly * 16 + lx;
            assert_eq!(cell(x, y).split(), Some(([cx, cy], index)));
            assert_eq!(CellCoord::from_chunk_index([cx, cy], index), Some(cell(x, y)));
        }
    }
    for invalid in [CELL_MIN - 1, CELL_MAX + 1, i32::MIN, i32::MAX] {
        assert_eq!(cell(invalid, 0).split(), None);
        assert_eq!(cell(0, invalid).split(), None);
        assert_eq!(CellCoord::from_chunk_index([invalid, 0], 255), None);
        assert_eq!(CellCoord::from_chunk_index([0, invalid], 0), None);
    }
    assert_eq!(cell(CELL_MAX, 0).offset([1, 0]), None);
    assert_eq!(cell(CELL_MIN, 0).offset([i32::MIN, 0]), None);
}

#[test]
fn half_open_boundaries_and_cell_limits_use_floor() {
    let geometry = Grid2D::default().geometry(Mat4::IDENTITY).unwrap();
    let lookup = |x, y| geometry.world_to_cell(Vec3::new(x, y, 0.0));
    assert_eq!(lookup(-0.125, 0.5), Some(cell(-1, 0)));
    assert_eq!(lookup(0.0, 0.5), Some(cell(0, 0)));
    assert_eq!(lookup(-16.0, -16.0), Some(cell(-16, -16)));
    assert_eq!(lookup(16.0_f32.next_down(), 16.0), Some(cell(15, 16)));
    assert_eq!(lookup(16.0, 16.0), Some(cell(16, 16)));
    assert_eq!(lookup(CELL_MIN as f32, CELL_MAX as f32), Some(cell(CELL_MIN, CELL_MAX)));
    assert_eq!(lookup((CELL_MIN as f32).next_down(), 0.0), None);
    assert_eq!(lookup(0.0, (CELL_MAX + 1) as f32), None);
    assert_eq!(lookup(0.0, f32::MAX), None);
    assert_eq!(lookup(f32::NAN, 0.0), None);
    assert_eq!(lookup(0.0, f32::INFINITY), None);
}

#[test]
fn transformed_picking_and_shared_corners_support_rotation_and_mirrors() {
    let grid = Grid2D::default();
    let position = Vec3::new(3.0, 5.0, 2.0);
    for mirror in [1.0, -1.0] {
        let world = Mat4::from_scale_rotation_translation(Vec3::new(2.0 * mirror, 3.0, 1.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), position);
        let geometry = grid.geometry(world).unwrap();
        let fixture_point = Vec3::new(1.5, 5.0 - mirror, 2.0);
        assert_eq!(geometry.world_to_cell(fixture_point), Some(cell(-1, 0)));
        assert_eq!(geometry.ray_to_cell(fixture_point + 10.0 * Vec3::Z, -Vec3::Z), Some(cell(-1, 0)));
        assert_eq!(geometry.ray_to_cell(fixture_point + Vec3::Z, Vec3::Z), None);
        assert_eq!(geometry.ray_to_cell(fixture_point, Vec3::X), None);
        assert_eq!(geometry.ray_to_cell(fixture_point, Vec3::splat(f32::NAN)), None);
        assert_eq!(geometry.ray_to_cell(Vec3::new(1e10, 0.0, 4.0), -Vec3::Z), None);
        assert_eq!(geometry.world_z(), 2.0);
        for x in [-17, -16, -1, 0, 15, 16] {
            let center = geometry.cell_world_center(cell(x, -1)).unwrap();
            assert_eq!(geometry.world_to_cell(center), Some(cell(x, -1)));
            let a = geometry.cell_world_corners(cell(x, -1)).unwrap();
            let b = geometry.cell_world_corners(cell(x + 1, -1)).unwrap();
            let c = geometry.cell_world_corners(cell(x, 0)).unwrap();
            assert_eq!([a[1], a[2]], [b[0], b[3]]);
            assert_eq!([a[3], a[2]], [c[0], c[1]]);
        }
    }
    // An exact 90-degree basis keeps the transformed boundary itself representable.
    let quarter_turn = Mat4::from_cols(2.0 * Vec4::Y, -3.0 * Vec4::X, Vec4::Z, position.extend(1.0));
    let geometry = grid.geometry(quarter_turn).unwrap();
    assert_eq!(geometry.world_to_cell(Vec3::new(1.5, 5.0, 2.0)), Some(cell(0, 0)));
    assert_eq!(geometry.world_to_cell(Vec3::new(1.5, 5.0_f32.next_down(), 2.0)), Some(cell(-1, 0)));
    assert_eq!(geometry.ray_to_cell(Vec3::new(0.5, 3.0, 4.0), Vec3::new(0.5, 1.0, -1.0)), Some(cell(0, 0)));

    let grid = Grid2D { cell_size: [0.25, 3.5], ..grid };
    let world = Mat4::from_scale_rotation_translation(Vec3::new(-3.0, 2.0, 1.0), Quat::from_rotation_z(0.75), position);
    let geometry = grid.geometry(world).unwrap();
    for edge in [cell(CELL_MIN, CELL_MIN), cell(CELL_MAX, CELL_MAX)] {
        let center = geometry.cell_world_center(edge).unwrap();
        assert_eq!(geometry.world_to_cell(center), Some(edge));
        assert!(geometry.cell_world_corners(edge).is_some());
    }
}

#[test]
fn geometry_rejects_invalid_inputs_and_reports_draw_precision_collapse() {
    let grid = Grid2D::default();
    for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let invalid = Grid2D { cell_size: [1.0, size], ..grid };
        assert_eq!(invalid.geometry(Mat4::IDENTITY), Err(GridError2D::InvalidCellSize));
    }
    let mut matrix = Mat4::IDENTITY;
    matrix.w_axis.x = f32::INFINITY;
    assert_eq!(grid.geometry(matrix), Err(GridError2D::NonFiniteMatrix));
    let mut matrix = Mat4::IDENTITY;
    matrix.x_axis.w = 0.5;
    assert_eq!(grid.geometry(matrix), Err(GridError2D::NonAffineMatrix));
    let tilted = Mat4::from_quat(Quat::from_rotation_x(0.2));
    assert_eq!(grid.geometry(tilted), Err(GridError2D::TiltedPlane));
    let singular = Mat4::from_scale(Vec3::new(1.0, 1.0, 0.0));
    assert_eq!(grid.geometry(singular), Err(GridError2D::DegenerateMatrix));
    let singular = Mat4::from_cols(Vec4::X, Vec4::X, Vec4::Z, Vec4::W);
    assert_eq!(grid.geometry(singular), Err(GridError2D::DegenerateMatrix));
    let sheared = Mat4::from_cols(Vec4::X, Vec4::Y + 0.25 * Vec4::X, Vec4::Z, Vec4::W);
    assert_eq!(grid.geometry(sheared), Err(GridError2D::ShearedMatrix));
    let precision = grid.geometry(Mat4::from_translation(Vec3::splat(1e10))).unwrap();
    assert_eq!(precision.cell_world_corners(cell(0, 0)), None);
    let big_grid = Grid2D { cell_size: [f32::MAX, 1.0], ..grid };
    assert_eq!(big_grid.geometry(Mat4::IDENTITY).unwrap().cell_world_corners(cell(1, 0)), None);
    let grid = Grid2D { cell_size: [0.1, 0.3], ..grid };
    let [_, right] = grid.local_cell_bounds(cell(-16, -16), cell(-1, -1)).unwrap();
    let [left, _] = grid.local_cell_bounds(cell(0, 0), cell(15, 15)).unwrap();
    assert_eq!(left, right);
    assert_eq!(grid.local_cell_bounds(cell(1, 0), cell(0, 0)), None);
}

#[test]
fn sparse_edits_reclaim_chunks_and_advance_revisions_after_rebuild() {
    let mut map = Tilemap::default();
    let first = cell(-1, -1);
    let second = cell(-16, -16);
    assert!(!map.set_tile(first, None).unwrap());
    assert_eq!(map.chunks().len(), 0);
    assert!(map.set_tile(first, Some(tile(1))).unwrap());
    assert!(map.set_tile(second, Some(tile(2))).unwrap());
    let chunk = map.chunk([-1, -1]).unwrap();
    assert_eq!(chunk.occupied_count(), 2);
    assert_eq!(chunk.cells().map(|(index, _)| index).collect::<Vec<_>>(), [0, 255]);
    let revision = chunk.revision();
    assert!(!map.set_tile(second, Some(tile(2))).unwrap());
    assert_eq!(map.chunk([-1, -1]).unwrap().revision(), revision);
    assert!(map.set_tile(first, Some(tile(3))).unwrap());
    assert_eq!(map.occupied_count(), 2);
    assert!(map.chunk([-1, -1]).unwrap().revision() > revision);
    assert!(map.set_tile(first, None).unwrap());
    let last_revision = map.chunk([-1, -1]).unwrap().revision();
    assert!(map.set_tile(second, None).unwrap());
    assert_eq!(map.chunks().len(), 0);
    assert_eq!(map.occupied_count(), 0);
    assert!(!map.set_tile(first, None).unwrap());
    assert!(map.set_tile(first, Some(tile(3))).unwrap());
    assert_eq!(map.tile_at(first), Some(&tile(3)));
    assert!(map.chunk([-1, -1]).unwrap().revision() > last_revision);
    assert_eq!(map.set_tile(cell(CELL_MAX + 1, 0), Some(tile(1))), Err(TilemapError::InvalidCell(cell(CELL_MAX + 1, 0))));
}

#[test]
fn patch_validation_is_atomic_and_invalidation_covers_both_sides_of_seams() {
    let mut map = Tilemap::default();
    let a = TileCellEdit { coord: cell(-1, -1), before: None, after: Some(tile(1)) };
    let b = TileCellEdit { coord: cell(0, 0), before: None, after: Some(tile(2)) };
    let conflict = TileCellEdit { before: Some(tile(3)), ..b.clone() };
    assert_eq!(map.apply_patch(&[a.clone(), conflict]), Err(TilemapError::CellConflict(b.coord)));
    assert_eq!(map.chunks().len(), 0);
    assert_eq!(map.apply_patch(&[a.clone(), a.clone()]), Err(TilemapError::DuplicateCell(a.coord)));
    assert_eq!(map.chunks().len(), 0);
    let changes = map.apply_patch(&[b.clone(), a.clone()]).unwrap();
    assert_eq!(changes.cells, [a.coord, b.coord]);
    assert_eq!(changes.chunks, [[-1, -1], [0, 0]]);
    assert_eq!(changes.affected_chunks, [[-1, -1], [0, 0]]);
    assert_eq!(changes.affected_cells, [a.coord, b.coord]);
    assert_eq!(changes, TilemapChanges::from_occupied_cells([b.coord, a.coord, b.coord], |coord| map.tile_at(coord).is_some()));
    let revision = map.chunk([-1, -1]).unwrap().revision();
    let unchanged = TileCellEdit { before: a.after.clone(), ..a.clone() };
    assert_eq!(map.apply_patch(&[unchanged]).unwrap(), TilemapChanges::default());
    assert_eq!(map.chunk([-1, -1]).unwrap().revision(), revision);
    let undo = TileCellEdit { coord: a.coord, before: a.after.clone(), after: a.before.clone() };
    map.apply_patch(&[undo]).unwrap();
    assert!(map.chunk([-1, -1]).is_none());
    map.apply_patch(&[a]).unwrap();
    assert!(map.chunk([-1, -1]).unwrap().revision() > revision);
}

#[test]
fn tilemap_patch_refreshes_occupied_edge_and_corner_neighbors_through_undo_redo() {
    let mut map = Tilemap::default();
    for (x, y) in [(-2, -2), (-1, 0), (0, -1), (0, 0), (1, 1), (16, 0)] {
        map.set_tile(cell(x, y), Some(tile(1))).unwrap();
    }
    let corner = cell(-1, -1);
    let add = TileCellEdit { coord: corner, before: None, after: Some(tile(2)) };
    let erase = TileCellEdit { coord: corner, before: add.after.clone(), after: None };
    let expected_chunks = [[-1, -1], [0, -1], [-1, 0], [0, 0]];
    let unaffected = map.chunk([1, 0]).unwrap().revision();
    for edit in [&add, &erase, &add] {
        let before = expected_chunks.map(|coord| map.chunk(coord).unwrap().revision());
        let changes = map.apply_patch(std::slice::from_ref(edit)).unwrap();
        assert_eq!(changes.affected_chunks, expected_chunks);
        assert_eq!(changes.affected_cells, [cell(-2, -2), corner, cell(0, -1), cell(-1, 0), cell(0, 0)]);
        let revisions = expected_chunks.map(|coord| map.chunk(coord).unwrap().revision());
        assert!(revisions.iter().zip(before).all(|(&after, before)| after > before && after == revisions[0]));
        assert_eq!(map.chunk([1, 0]).unwrap().revision(), unaffected);
    }
    let edge = cell(-1, 0);
    let edit = TileCellEdit { coord: edge, before: Some(tile(1)), after: None };
    assert_eq!(map.apply_patch(&[edit]).unwrap().affected_chunks, expected_chunks);
    assert!(map.chunk([-1, 0]).is_none());

    let mut map = Tilemap::default();
    map.set_tile(cell(0, 8), Some(tile(1))).unwrap();
    map.set_tile(cell(-4, 8), Some(tile(1))).unwrap();
    let left = map.chunk([-1, 0]).unwrap().revision();
    let edit = TileCellEdit { coord: cell(0, 8), before: Some(tile(1)), after: Some(tile(2)) };
    assert_eq!(map.apply_patch(std::slice::from_ref(&edit)).unwrap().affected_chunks, [[0, 0]]);
    assert_eq!(map.chunk([-1, 0]).unwrap().revision(), left);
    map.set_tile(cell(-1, 8), Some(tile(1))).unwrap();
    let reverse = TileCellEdit { coord: edit.coord, before: edit.after, after: edit.before };
    assert_eq!(map.apply_patch(&[reverse]).unwrap().affected_chunks, [[-1, 0], [0, 0]]);
}

#[test]
fn tilemap_heat_refresh_targets_guid_group_changes_and_only_touching_chunks() {
    let mut map = Tilemap::default();
    for (x, y, id) in [
        (-20, -20, 3), (-1, -1, 1), (0, 0, 9), (0, -1, 9), (-1, 0, 9),
        (32, 32, 2), (48, 48, 9), (80, 80, 4), (96, 96, 9), (128, 128, 9),
    ] {
        map.set_tile(cell(x, y), Some(tile(id))).unwrap();
    }
    let group_of = |guid| match guid {
        g if g == tile(2).tile_guid => "New",
        g if g == tile(3).tile_guid => "Others",
        g if g == tile(4).tile_guid => "Old",
        _ => "",
    };
    let unrelated = map.chunk([8, 8]).unwrap().revision();
    assert_eq!(map.refresh_rule_tile(tile(1).tile_guid, "New", " New ", group_of).unwrap(), [[-2, -2], [-1, -1], [0, -1], [-1, 0], [0, 0]]);
    let touched = map.refresh_rule_tile(tile(1).tile_guid, "Old", "New", group_of).unwrap();
    assert_eq!(touched, [[-2, -2], [-1, -1], [0, -1], [-1, 0], [0, 0], [2, 2], [3, 3], [5, 5], [6, 6]]);
    let revision = map.chunk([-1, -1]).unwrap().revision();
    assert!(touched.iter().all(|&coord| map.chunk(coord).unwrap().revision() == revision));
    assert_eq!(map.chunk([8, 8]).unwrap().revision(), unrelated);
    assert!(map.refresh_rule_tile(tile(99).tile_guid, "", "", group_of).unwrap().is_empty());
    assert_eq!(map.occupied_count(), 10);
}

#[test]
fn eight_neighbors_and_author_order_derive_keys_without_changing_logical_tiles() {
    let mut map = Tilemap::default();
    let center = cell(-1, -1);
    map.set_tile(center, Some(tile(9))).unwrap();
    for (index, offset) in NEIGHBOR_OFFSETS.into_iter().enumerate() {
        map.set_tile(center.offset(offset).unwrap(), Some(tile(index as u8 + 1))).unwrap();
    }
    let expected = std::array::from_fn(|index| Some(tile(index as u8 + 1).tile_guid));
    assert_eq!(map.neighbor_tiles(center), expected);
    assert_eq!(map.rule_neighbors(center), ECS_FROM_VISUAL.map(|index| expected[index]));
    let nw = cell(-2, 0);
    let mut virtual_neighbors = map.rule_neighbors(center);
    virtual_neighbors[0] = None;
    virtual_neighbors[2] = Some(tile(99).tile_guid);
    assert_eq!(rule_neighbors_with(center, |coord| {
        if coord == nw { return None; }
        if coord == cell(0, 0) { return Some(tile(99).tile_guid); }
        map.tile_at(coord).map(|tile| tile.tile_guid)
    }), virtual_neighbors);
    assert_eq!(map.tile_at(nw), Some(&tile(6)));
    let input = map.variant_input(center).unwrap();
    assert_eq!(input.cell, center);
    assert_eq!(input.tile, &tile(9));
    assert_eq!(input.neighbors, expected);
    let mut visited = Vec::new();
    let hit = map.resolve_rule_key(center, &[0, 1, 2], |&rule, neighbors| {
        visited.push(rule);
        (rule != 0 && *neighbors == expected).then_some(("sprite", rule))
    });
    assert_eq!(hit, Some(("sprite", 1)));
    assert_eq!(visited, [0, 1]);
    assert_eq!(map.tile_at(center), Some(&tile(9)));
    assert_eq!(map.variant_input(cell(20, 20)), None);
    assert_eq!(map.resolve_rule_key(cell(20, 20), &[0], |_, _| Some(1)), None);
    let corner = cell(CELL_MAX, CELL_MAX);
    let changes = TilemapChanges::from_cells([corner]);
    assert_eq!(changes.affected_cells.len(), 4);
    assert_eq!(changes.affected_chunks, [[65_535, 65_535]]);
    for index in [2, 4, 5, 6, 7] {
        assert_eq!(map.neighbor_tiles(corner)[index], None);
    }
    assert_eq!(rule_neighbors_with(corner, |_| Some(1)), [None, None, None, Some(1), None, Some(1), Some(1), None]);
}
