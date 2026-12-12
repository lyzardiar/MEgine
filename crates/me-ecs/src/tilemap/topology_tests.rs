use super::*;
use glam::{DVec2, DVec3};
use me_base::{AssetGuid, Mat4, Quat, Vec3};
use std::collections::{BTreeMap, HashSet};

use GridLayout2D::{HexagonalFlatTop as Flat, HexagonalPointyTop as Pointy, Isometric, Rectangular};

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord::new(x, y)
}

#[test]
fn table_a_pick_41_vectors_under_identity_and_trs() {
    // System specification Table A. Each entry supplies local XY, cell XY, chunk XY and slot.
    let isometric = [
        ([0.0, 0.5], [0, 0], [0, 0], 0),
        ([-1.0, 0.0], [-1, 0], [-1, 0], 15),
        ([1.0, 0.0], [0, -1], [0, -1], 240),
        ([0.0, -0.5], [-1, -1], [-1, -1], 255),
        ([-16.0, -8.5], [-17, -1], [-2, -1], 255),
        ([17.0, 8.0], [16, -1], [1, -1], 240),
        ([0.5, 0.25], [0, 0], [0, 0], 0),
        ([-0.5, 0.25], [0, 0], [0, 0], 0),
        ([0.5, 0.75], [1, 0], [0, 0], 1),
        ([-0.5, 0.75], [0, 1], [0, 0], 16),
        ([0.0, 0.0], [0, 0], [0, 0], 0),
        ([-16.0, -8.0], [-16, 0], [-1, 0], 0),
        ([16.0, 8.0], [16, 0], [1, 0], 0),
    ];
    let pointy = [
        ([0.0, 0.0], [0, 0], [0, 0], 0),
        ([1.0, 1.5], [0, 1], [0, 0], 16),
        ([1.0, -1.5], [0, -1], [0, -1], 240),
        ([-2.0, -3.0], [-1, -2], [-1, -1], 239),
        ([-33.0, -1.5], [-17, -1], [-2, -1], 255),
        ([32.0, 3.0], [16, 2], [1, 0], 32),
        ([1.0, 0.0], [1, 0], [0, 0], 1),
        ([-1.0, 0.0], [0, 0], [0, 0], 0),
        ([0.5, 0.75], [0, 1], [0, 0], 16),
        ([-0.5, -0.75], [0, 0], [0, 0], 0),
        ([1.0, 0.5], [0, 1], [0, 0], 16),
        ([0.0, 1.0], [0, 1], [0, 0], 16),
        ([0.0, -1.0], [0, 0], [0, 0], 0),
        ([-33.0, -0.5], [-16, 0], [-1, 0], 0),
    ];
    let flat = [
        ([0.0, 0.0], [0, 0], [0, 0], 0),
        ([1.5, 1.0], [1, 0], [0, 0], 1),
        ([-1.5, 1.0], [-1, 0], [-1, 0], 15),
        ([-3.0, -2.0], [-2, -1], [-1, -1], 254),
        ([-25.5, -1.0], [-17, -1], [-2, -1], 255),
        ([24.0, 0.0], [16, 0], [1, 0], 0),
        ([0.0, 1.0], [0, 1], [0, 0], 16),
        ([0.0, -1.0], [0, 0], [0, 0], 0),
        ([0.75, 0.5], [1, 0], [0, 0], 1),
        ([-0.75, -0.5], [0, 0], [0, 0], 0),
        ([1.0, 0.0], [1, 0], [0, 0], 1),
        ([0.5, 1.0], [0, 1], [0, 0], 16),
        ([-0.5, -1.0], [0, 0], [0, 0], 0),
        ([-25.0, 0.0], [-17, 0], [-2, 0], 15),
    ];
    let trs = Mat4::from_scale_rotation_translation(Vec3::new(1.5, 2.0, 1.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(4.0, -3.0, 0.0));
    let mirrored = Mat4::from_scale_rotation_translation(Vec3::new(-1.5, 2.0, -1.0), Quat::from_rotation_z(0.43), Vec3::new(-6.0, 2.0, 7.0));
    for (layout, cell_size, vectors) in [(Isometric, [2.0, 1.0], isometric.as_slice()), (Pointy, [2.0, 2.0], &pointy), (Flat, [2.0, 2.0], &flat)] {
        for matrix in [Mat4::IDENTITY, trs, mirrored] {
            let grid = Grid2D { layout, cell_size }.geometry(matrix).unwrap();
            for (index, &(local, [x, y], chunk, slot)) in vectors.iter().enumerate() {
                let world = matrix.as_dmat4().transform_point3(DVec2::from_array(local).extend(0.0));
                let expected = cell(x, y);
                let actual = grid.world_to_cell_f64(world);
                assert_eq!(actual, Some(expected), "{layout:?} A-{} at {world:?}", index + 1);
                assert_eq!(actual.unwrap().split(), Some((chunk, slot)));
                let offset = DVec3::new(0.25, -0.5, 4.0);
                assert_eq!(grid.ray_to_cell_f64(world + offset, -offset), Some(expected), "{layout:?} A-{} ray", index + 1);
            }
        }
    }
}

#[test]
fn neighbors_and_lattice_edges_agree_at_negative_seams_and_limits() {
    let fixtures = [
        (Pointy, cell(-17, -2), [cell(-16, -2), cell(-17, -1), cell(-18, -1), cell(-18, -2), cell(-18, -3), cell(-17, -3)]),
        (Pointy, cell(-17, -1), [cell(-16, -1), cell(-16, 0), cell(-17, 0), cell(-18, -1), cell(-17, -2), cell(-16, -2)]),
        (Flat, cell(-16, -17), [cell(-16, -16), cell(-15, -17), cell(-15, -18), cell(-16, -18), cell(-17, -18), cell(-17, -17)]),
        (Flat, cell(-17, -17), [cell(-17, -16), cell(-16, -16), cell(-16, -17), cell(-17, -18), cell(-18, -17), cell(-18, -16)]),
    ];
    for (layout, center, neighbors) in fixtures {
        assert!(layout.face_neighbors(center).eq(neighbors));
        assert!(layout.neighbors(center).eq(neighbors));
    }

    let mirror = Mat4::from_scale_rotation_translation(Vec3::new(-1.25, 2.5, 1.0), Quat::from_rotation_z(0.35), Vec3::new(7.0, 3.0, -2.0));
    for layout in [Rectangular, Isometric, Pointy, Flat] {
        let grid = Grid2D { layout, cell_size: [0.7, 1.3] };
        let geometry = grid.geometry(mirror).unwrap();
        for center in [cell(-16, -1), cell(15, 16), cell(CELL_MIN, CELL_MAX), cell(CELL_MAX, CELL_MIN)] {
            let keys = layout.cell_lattice_polygon(center).unwrap();
            let local = grid.cell_local_polygon(center).unwrap();
            let world = geometry.cell_world_polygon(center).unwrap();
            assert_eq!(keys.as_slice().len(), if layout.is_hexagonal() { 6 } else { 4 });
            assert!(is_ccw(local.as_slice()));
            assert!(is_ccw(&world.as_slice().iter().map(|point| [point.x, point.y]).collect::<Vec<_>>()));
            for neighbor in layout.face_neighbors(center) {
                if layout.is_hexagonal() {
                    let cube = CubeCoord::from_cell(layout, neighbor).unwrap();
                    assert_eq!(cube.to_cell(layout), Some(neighbor));
                    assert_eq!(CubeCoord::from_cell(layout, center).unwrap().distance(cube), 1);
                }
                let other_keys = layout.cell_lattice_polygon(neighbor).unwrap();
                let other_local = grid.cell_local_polygon(neighbor).unwrap();
                let other_world = geometry.cell_world_polygon(neighbor).unwrap();
                let shared: Vec<_> = keys.edges().filter(|edge| other_keys.edges().any(|other| edge.key() == other.key())).collect();
                assert_eq!(shared.len(), 1);
                let edge = shared[0];
                assert!(other_keys.edges().any(|other| other.from == edge.to && other.to == edge.from));
                for key in edge.key() {
                    let local_bits = grid.lattice_vertex_local(key).unwrap().map(f32::to_bits);
                    let world_bits = geometry.lattice_vertex_world(key).unwrap().to_array().map(f32::to_bits);
                    for polygon in [local, other_local] {
                        assert!(polygon.as_slice().iter().any(|point| point.map(f32::to_bits) == local_bits));
                    }
                    for polygon in [world, other_world] {
                        assert!(polygon.as_slice().iter().any(|point| point.to_array().map(f32::to_bits) == world_bits));
                    }
                }
            }
        }
    }
}

fn is_ccw(polygon: &[[f32; 2]]) -> bool {
    let anchor = DVec2::from_array(polygon[0].map(f64::from));
    polygon[1..].windows(2).all(|pair| {
        let a = DVec2::from_array(pair[0].map(f64::from)) - anchor;
        let b = DVec2::from_array(pair[1].map(f64::from)) - anchor;
        a.perp_dot(b) > 0.0
    })
}

#[test]
fn table_b_strokes_are_contiguous_and_reclaim_terminal_chunks() {
    let cases = [
        (Isometric, cell(16, -1), 34, &[([-2, -1], 1), ([-1, -1], 16), ([0, -1], 16), ([1, -1], 1)][..]),
        (Pointy, cell(16, 2), 35, &[([-2, -1], 1), ([-1, -1], 5), ([-1, 0], 12), ([0, 0], 16), ([1, 0], 1)][..]),
    ];
    let from = cell(-17, -1);
    let tile = TileRef { tile_guid: AssetGuid::from_bytes([1; 16]), tile_path: "stroke.tile.ron".into() };
    for (layout, to, total, chunks) in cases {
        let mut path = Vec::new();
        layout.interpolate_stroke(from, to, |cell| path.push(cell));
        assert_eq!(path.len(), total);
        assert_eq!(path.first(), Some(&from));
        assert_eq!(path.last(), Some(&to));
        assert_eq!(path.iter().collect::<HashSet<_>>().len(), total);
        assert!(path.windows(2).all(|pair| layout.face_neighbors(pair[0]).any(|neighbor| neighbor == pair[1])));
        let expected: Vec<_> = if layout == Isometric {
            (-17..=16).map(|x| cell(x, -1)).collect()
        } else {
            [(-17..=-12, -1), (-11..=-1, 0), (-1..=10, 1), (11..=16, 2)].into_iter()
                .flat_map(|(range, y)| range.map(move |x| cell(x, y))).collect()
        };
        assert_eq!(path, expected);

        let mut layer = Tilemap::default();
        let edits: Vec<_> = path.into_iter().map(|coord| TileCellEdit { coord, before: None, after: Some(tile.clone()) }).collect();
        layer.apply_patch(&edits).unwrap();
        assert_eq!(layer.occupied_count(), total);
        let painted: BTreeMap<_, _> = layer.chunks().map(|(key, chunk)| (key, chunk.occupied_count())).collect();
        assert_eq!(painted, chunks.iter().copied().collect());
        assert!(layer.set_tile(to, None).unwrap());
        assert!(layer.chunk(to.split().unwrap().0).is_none());
        assert_eq!(layer.occupied_count(), total - 1);
    }
}

#[test]
fn hex_strokes_keep_shortest_legal_paths_at_the_coordinate_limits() {
    for layout in [Pointy, Flat] {
        let cells: Vec<_> = [CELL_MIN..=CELL_MIN + 5, CELL_MAX - 5..=CELL_MAX].into_iter().flat_map(|strip| {
            strip.clone().flat_map(move |x| (CELL_MIN..=CELL_MIN + 5).chain(CELL_MAX - 5..=CELL_MAX).map(move |y| cell(x, y)))
        }).collect();
        for &from in &cells {
            for &to in &cells {
                if from.x.abs_diff(to.x) > 8 || from.y.abs_diff(to.y) > 8 {
                    continue;
                }
                let distance = CubeCoord::from_cell(layout, from).unwrap().distance(CubeCoord::from_cell(layout, to).unwrap());
                let mut path = Vec::new();
                layout.interpolate_stroke(from, to, |cell| path.push(cell));
                assert_eq!(path.len(), distance as usize + 1);
                assert_eq!(path.first(), Some(&from));
                assert_eq!(path.last(), Some(&to));
                assert!(path.windows(2).all(|pair| layout.face_neighbors(pair[0]).any(|neighbor| neighbor == pair[1])));
            }
        }
    }
    let mut path = Vec::new();
    Rectangular.interpolate_stroke(cell(0, 0), cell(2, 1), |cell| path.push(cell));
    assert_eq!(path, [cell(0, 0), cell(1, 1), cell(2, 1)]);
    Rectangular.interpolate_stroke(cell(i32::MIN, 0), cell(0, 0), |_| panic!("invalid endpoint was visited"));
    Pointy.interpolate_stroke(cell(0, 0), cell(i32::MAX, 0), |_| panic!("invalid endpoint was visited"));
}

#[test]
fn presets_sizes_chunk_bounds_and_extreme_inputs() {
    let expected_presets = [[1.0, 1.0], [1.0, 0.5], [1.0, 1.1547005], [1.1547005, 1.0]];
    for (layout, preset) in [Rectangular, Isometric, Pointy, Flat].into_iter().zip(expected_presets) {
        assert_eq!(Grid2D::preset(layout).cell_size, preset);
        let valid = Grid2D { layout, cell_size: [MIN_GRID_CELL_SIZE.next_up(), 19.75] };
        assert!(valid.validate().is_ok());
        for invalid in [MIN_GRID_CELL_SIZE, MIN_GRID_CELL_SIZE.next_down(), f32::NAN, f32::INFINITY] {
            assert_eq!(Grid2D { cell_size: [preset[0], invalid], ..valid }.validate(), Err(GridError2D::InvalidCellSize));
            assert_eq!(Grid2D { cell_size: [invalid, preset[1]], ..valid }.validate(), Err(GridError2D::InvalidCellSize));
        }
        let grid = valid.geometry(Mat4::IDENTITY).unwrap();
        for edge in [cell(CELL_MIN, CELL_MAX), cell(CELL_MAX, CELL_MIN)] {
            let local = grid.cell_local_center_f64(edge).unwrap();
            assert_eq!(grid.world_to_cell_f64(grid.local_to_world_f64(local).unwrap()), Some(edge));
            assert_eq!(grid.world_to_cell(grid.cell_world_center(edge).unwrap()), Some(edge));
        }
        assert!(grid.cell_local_polygon(cell(CELL_MAX + 1, 0)).is_none());
        assert!(grid.cell_world_polygon(cell(i32::MIN, i32::MAX)).is_none());
        assert!(grid.world_to_cell_f64(DVec3::splat(f64::MAX)).is_none());
        assert!(grid.ray_to_cell_f64(DVec3::Z, DVec3::X).is_none());
        assert!(grid.ray_to_cell_f64(DVec3::Z, -f64::MIN_POSITIVE * DVec3::Z).is_some());
        assert!(grid.ray_to_cell_f64(DVec3::Z, -f64::MIN_POSITIVE * DVec3::Z / 16.0).is_none());
        assert!(grid.ray_to_cell_f64(DVec3::Z, DVec3::Z).is_none());
        let imprecise = valid.geometry(Mat4::from_translation(Vec3::splat(1e10))).unwrap();
        assert!(imprecise.cell_world_polygon(cell(0, 0)).is_none());
    }
    assert_eq!(deterministic_cube_round(f64::NAN, 0.0), None);
    assert_eq!(deterministic_cube_round(f64::MAX, f64::MAX), None);
    assert_eq!(CubeCoord { q: i32::MAX, r: i32::MAX, s: i32::MAX }.to_cell(Flat), None);
    assert_eq!(floor_lattice_coord(-16.0 - 0.5e-12), Some(-16));
    assert_eq!(floor_lattice_coord(-16.0 - 2.0e-12), Some(-17));
    assert_eq!(floor_lattice_coord(f64::from(CELL_MAX + 1)), None);

    let mut layer = Tilemap::default();
    let tile = TileRef { tile_guid: AssetGuid::from_bytes([2; 16]), tile_path: "bounds.tile.ron".into() };
    for coord in [cell(-16, -16), cell(-1, -1)] {
        layer.set_tile(coord, Some(tile.clone())).unwrap();
    }
    let chunk = layer.chunk([-1, -1]).unwrap();
    for (layout, expected) in [
        (Rectangular, [[-32.0, -32.0], [0.0, 0.0]]),
        (Isometric, [[-1.0, -32.0], [1.0, 0.0]]),
        (Pointy, [[-33.0, -25.0], [0.0, -0.5]]),
        (Flat, [[-25.0, -33.0], [-0.5, 0.0]]),
    ] {
        let grid = Grid2D { layout, cell_size: [2.0, 2.0] };
        assert_eq!(grid.chunk_local_aabb([-1, -1], chunk), Some(expected));
        assert_eq!(grid.chunk_local_aabb([i32::MAX, 0], chunk), None);
    }
    assert_eq!(Isometric.painter_key(cell(-3, 7)), Some((-4, -3)));
    assert_eq!(Pointy.painter_key(cell(-3, 7)), Some((-7, -3)));
    assert_eq!(Flat.painter_key(cell(-3, 7)), Some((-15, -3)));
    assert_eq!(Rectangular.painter_key(cell(-3, 7)), None);
}
