use super::{CellCoord, CellPolygon2D, GridLayout2D, LatticeVertex};
use glam::DVec2;

pub const HEX_CUBE_BIAS_Q: f64 = 1.0e-8;
pub const HEX_CUBE_BIAS_R: f64 = 2.0e-8;
pub const HEX_CUBE_BIAS_S: f64 = -3.0e-8;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct CubeCoord {
    pub q: i32,
    pub r: i32,
    pub s: i32,
}

impl CubeCoord {
    pub fn from_cell(layout: GridLayout2D, cell: CellCoord) -> Option<Self> {
        cell.is_valid().then_some(())?;
        let CellCoord { x, y } = cell;
        let (q, r) = match layout {
            GridLayout2D::HexagonalPointyTop => (x - y.div_euclid(2), y),
            GridLayout2D::HexagonalFlatTop => (x, y - x.div_euclid(2)),
            _ => return None,
        };
        Some(Self { q, r, s: -q - r })
    }

    pub fn to_cell(self, layout: GridLayout2D) -> Option<CellCoord> {
        let (q, r, s) = (i64::from(self.q), i64::from(self.r), i64::from(self.s));
        if q + r + s != 0 {
            return None;
        }
        let (x, y) = match layout {
            GridLayout2D::HexagonalPointyTop => (q + r.div_euclid(2), r),
            GridLayout2D::HexagonalFlatTop => (q, r + q.div_euclid(2)),
            _ => return None,
        };
        let cell = CellCoord::new(i32::try_from(x).ok()?, i32::try_from(y).ok()?);
        cell.is_valid().then_some(cell)
    }

    pub fn distance(self, other: Self) -> u32 {
        self.q.abs_diff(other.q).max(self.r.abs_diff(other.r)).max(self.s.abs_diff(other.s))
    }
}

/// Round continuous cube coordinates using a translation-invariant, zero-sum bias.
/// The third component is derived from q and r to keep the biased point on the cube plane.
pub fn deterministic_cube_round(q: f64, r: f64) -> Option<CubeCoord> {
    let [q, r] = [q + HEX_CUBE_BIAS_Q, r + HEX_CUBE_BIAS_R];
    let s = -q - r;
    let [mut rq, mut rr, mut rs] = [q, r, s].map(f64::round);
    let [dq, dr, ds] = [(rq - q).abs(), (rr - r).abs(), (rs - s).abs()];
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    } else {
        rs = -rq - rr;
    }
    let range = f64::from(i32::MIN)..=f64::from(i32::MAX);
    if ![rq, rr, rs].into_iter().all(|value| range.contains(&value)) {
        return None;
    }
    Some(CubeCoord { q: rq as i32, r: rr as i32, s: rs as i32 })
}

pub(super) fn cell_at(layout: GridLayout2D, normalized: DVec2) -> Option<CellCoord> {
    let DVec2 { x, y } = normalized;
    let (q, r) = match layout {
        GridLayout2D::HexagonalPointyTop => (x - (2.0 / 3.0) * y, (4.0 / 3.0) * y),
        GridLayout2D::HexagonalFlatTop => ((4.0 / 3.0) * x, y - (2.0 / 3.0) * x),
        _ => return None,
    };
    deterministic_cube_round(q, r)?.to_cell(layout)
}

pub(super) fn neighbor_offsets(layout: GridLayout2D, cell: CellCoord) -> [[i32; 2]; 6] {
    match layout {
        GridLayout2D::HexagonalPointyTop => {
            let p = cell.y.rem_euclid(2);
            [[1, 0], [p, 1], [p - 1, 1], [-1, 0], [p - 1, -1], [p, -1]]
        }
        GridLayout2D::HexagonalFlatTop => {
            let p = cell.x.rem_euclid(2);
            [[0, 1], [1, p], [1, p - 1], [0, -1], [-1, p - 1], [-1, p]]
        }
        _ => unreachable!("hexagonal neighbors require a hexagonal layout"),
    }
}

pub(super) fn center_key(layout: GridLayout2D, cell: CellCoord) -> LatticeVertex {
    let (x, y) = (i64::from(cell.x), i64::from(cell.y));
    match layout {
        GridLayout2D::HexagonalPointyTop => LatticeVertex(2 * x + y.rem_euclid(2), 3 * y),
        GridLayout2D::HexagonalFlatTop => LatticeVertex(3 * x, 2 * y + x.rem_euclid(2)),
        _ => unreachable!("hexagonal vertices require a hexagonal layout"),
    }
}

pub(super) fn lattice_polygon(layout: GridLayout2D, cell: CellCoord) -> CellPolygon2D<LatticeVertex> {
    let LatticeVertex(u, v) = center_key(layout, cell);
    let offsets = match layout {
        GridLayout2D::HexagonalPointyTop => [[0, -2], [1, -1], [1, 1], [0, 2], [-1, 1], [-1, -1]],
        GridLayout2D::HexagonalFlatTop => [[-1, -1], [1, -1], [2, 0], [1, 1], [-1, 1], [-2, 0]],
        _ => unreachable!("hexagonal vertices require a hexagonal layout"),
    };
    CellPolygon2D::hexagon(offsets.map(|[du, dv]| LatticeVertex(u + du, v + dv)))
}

pub(super) fn corner_local(layout: GridLayout2D, LatticeVertex(u, v): LatticeVertex, size: DVec2) -> DVec2 {
    let scale = match layout {
        GridLayout2D::HexagonalPointyTop => DVec2::new(0.5, 0.25),
        GridLayout2D::HexagonalFlatTop => DVec2::new(0.25, 0.5),
        _ => unreachable!("hexagonal vertices require a hexagonal layout"),
    };
    size * scale * DVec2::new(u as f64, v as f64)
}
