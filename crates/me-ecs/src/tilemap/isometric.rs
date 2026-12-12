use super::{CELL_MAX, CELL_MIN, CellCoord};
use glam::DVec2;

pub const GRID_BOUNDARY_TIE_EPSILON: f64 = 1.0e-12;

fn lattice_to_local(u: f64, v: f64, size: DVec2) -> DVec2 {
    0.5 * size * DVec2::new(u - v, u + v)
}

pub fn iso_lattice_corner_local(u: i64, v: i64, size: [f32; 2]) -> [f32; 2] {
    lattice_to_local(u as f64, v as f64, DVec2::from_array(size.map(f64::from))).as_vec2().to_array()
}

pub(super) fn corner_local(super::LatticeVertex(u, v): super::LatticeVertex, size: DVec2) -> DVec2 {
    // Widen before arithmetic so externally supplied lattice keys cannot overflow.
    let (u, v) = (i128::from(u), i128::from(v));
    size * 0.5 * DVec2::new((u - v) as f64, (u + v) as f64)
}

pub(super) fn center(cell: CellCoord, size: DVec2) -> DVec2 {
    lattice_to_local(f64::from(cell.x) + 0.5, f64::from(cell.y) + 0.5, size)
}

pub(super) fn corners(min: CellCoord, max: CellCoord, size: [f32; 2]) -> [DVec2; 4] {
    let [u0, v0] = [i64::from(min.x), i64::from(min.y)];
    let [u1, v1] = [i64::from(max.x) + 1, i64::from(max.y) + 1];
    let size = DVec2::from_array(size.map(f64::from));
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]].map(|[u, v]| lattice_to_local(u as f64, v as f64, size))
}

pub(super) fn cell_at(local: DVec2, size: DVec2) -> Option<CellCoord> {
    let DVec2 { x, y } = local / size;
    Some(CellCoord::new(floor_lattice_coord(x + y)?, floor_lattice_coord(y - x)?))
}

pub fn floor_lattice_coord(value: f64) -> Option<i32> {
    let nearest = value.round();
    let index = if (value - nearest).abs() < GRID_BOUNDARY_TIE_EPSILON { nearest } else { value.floor() };
    (f64::from(CELL_MIN)..=f64::from(CELL_MAX)).contains(&index).then(|| index as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tilemap::{Grid2D, GridError2D, GridLayout2D, MIN_GRID_CELL_SIZE};
    use glam::DVec3;
    use me_base::{Mat4, Quat, Vec3};

    #[test]
    fn isometric_a1_centers_edges_vertices_and_mirrored_rays() {
        let grid = Grid2D { layout: GridLayout2D::Isometric, cell_size: [2.0, 1.0] };
        let cases = [
            ([0.0, 0.5], [0, 0], [0, 0], 0), ([-1.0, 0.0], [-1, 0], [-1, 0], 15),
            ([1.0, 0.0], [0, -1], [0, -1], 240), ([0.0, -0.5], [-1, -1], [-1, -1], 255),
            ([-16.0, -8.5], [-17, -1], [-2, -1], 255), ([17.0, 8.0], [16, -1], [1, -1], 240),
            ([0.5, 0.25], [0, 0], [0, 0], 0), ([-0.5, 0.25], [0, 0], [0, 0], 0),
            ([0.5, 0.75], [1, 0], [0, 0], 1), ([-0.5, 0.75], [0, 1], [0, 0], 16),
            ([0.0, 0.0], [0, 0], [0, 0], 0), ([-16.0, -8.0], [-16, 0], [-1, 0], 0),
            ([16.0, 8.0], [16, 0], [1, 0], 0),
        ];
        let quarter_turn = Mat4::from_cols_array_2d(&[[0.0, 1.5, 0.0, 0.0], [-2.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [4.0, -3.0, 0.0, 1.0]]);
        let mirrored = Mat4::from_scale_rotation_translation(Vec3::new(-1.5, 2.0, 1.0), Quat::from_rotation_z(0.73), Vec3::new(4.0, -3.0, 0.0));
        for world in [Mat4::IDENTITY, quarter_turn, mirrored] {
            let transform = world.as_dmat4();
            let geometry = grid.geometry(world).unwrap();
            for (case, ([x, y], [u, v], chunk, slot)) in cases.into_iter().enumerate() {
                let point = transform.transform_point3(DVec3::new(x, y, 0.0));
                let expected = CellCoord::new(u, v);
                assert_eq!(geometry.world_to_cell_f64(point), Some(expected), "A1-{:02}", case + 1);
                let direction = DVec3::new(1.0, -1.0, -4.0);
                assert_eq!(geometry.ray_to_cell_f64(point - direction, direction), Some(expected));
                assert_eq!(geometry.ray_to_cell_f64(point - direction, -direction), None);
                assert_eq!(expected.split(), Some((chunk, slot)));
                if case < 6 { assert_eq!(geometry.cell_local_center(expected), Some([x as f32, y as f32])); }
            }
        }
    }

    #[test]
    fn isometric_shared_vertices_aabb_and_cell_range() {
        let grid = Grid2D { layout: GridLayout2D::Isometric, cell_size: [1.1, 0.6] };
        let geometry = grid.geometry(Mat4::IDENTITY).unwrap();
        let at = CellCoord::new(CELL_MIN, CELL_MAX - 1);
        let diagonal = CellCoord::new(at.x + 1, at.y + 1);
        let polygon = geometry.cell_local_polygon(at).unwrap();
        assert_eq!(polygon[2].map(f32::to_bits), geometry.cell_local_polygon(diagonal).unwrap()[0].map(f32::to_bits));
        assert_eq!(geometry.chunk_local_aabb([]), None);
        let bounds = geometry.chunk_local_aabb([at, diagonal]).unwrap();
        for cell in [at, diagonal] {
            let cell_bounds = geometry.cell_visual_local_bounds(cell, None).unwrap();
            assert!(bounds[0][0] <= cell_bounds[0][0] && bounds[1][1] >= cell_bounds[1][1]);
        }
        assert_eq!(floor_lattice_coord(-16.0 - 4.0e-13), Some(-16));
        assert_eq!(floor_lattice_coord(-16.0 - 4.0e-12), Some(-17));
        assert_eq!(floor_lattice_coord(f64::from(CELL_MIN)), Some(CELL_MIN));
        assert_eq!(floor_lattice_coord(f64::from(CELL_MAX) + 1.0), None);
        assert_eq!(floor_lattice_coord(f64::NAN), None);
        for invalid in [MIN_GRID_CELL_SIZE, 0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(Grid2D { cell_size: [invalid, 1.0], ..grid }.validate(), Err(GridError2D::InvalidCellSize));
        }
    }
}
