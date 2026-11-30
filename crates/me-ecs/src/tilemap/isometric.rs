use super::{CELL_MAX, CELL_MIN, CellCoord, LatticeVertex};
use glam::DVec2;

pub const GRID_BOUNDARY_TIE_EPSILON: f64 = 1.0e-12;

/// Evaluate a shared integer corner in the same operation order for every incident cell.
pub fn iso_lattice_corner_local(u: i64, v: i64, size: [f32; 2]) -> [f32; 2] {
    corner_local(LatticeVertex(u, v), DVec2::from_array(size.map(f64::from))).as_vec2().to_array()
}

pub(super) fn corner_local(LatticeVertex(u, v): LatticeVertex, size: DVec2) -> DVec2 {
    // Widen before arithmetic so externally supplied lattice keys cannot overflow.
    let (u, v) = (i128::from(u), i128::from(v));
    size * 0.5 * DVec2::new((u - v) as f64, (u + v) as f64)
}

pub(super) fn center_local(CellCoord { x, y }: CellCoord, size: DVec2) -> DVec2 {
    let (x, y) = (i64::from(x), i64::from(y));
    size * 0.5 * DVec2::new((x - y) as f64, (x + y + 1) as f64)
}

pub fn floor_lattice_coord(value: f64) -> Option<i32> {
    let nearest = value.round();
    let floored = if (value - nearest).abs() < GRID_BOUNDARY_TIE_EPSILON { nearest } else { value.floor() };
    (f64::from(CELL_MIN)..=f64::from(CELL_MAX)).contains(&floored).then(|| floored as i32)
}

pub(super) fn cell_at(normalized: DVec2) -> Option<CellCoord> {
    let DVec2 { x, y } = normalized;
    Some(CellCoord::new(floor_lattice_coord(x + y)?, floor_lattice_coord(y - x)?))
}
