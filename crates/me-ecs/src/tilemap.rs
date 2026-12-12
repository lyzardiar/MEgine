//! Tilemap geometry, sparse authoring data, and neighbor lookup.

mod grid;
mod hexagonal;
mod isometric;
mod storage;
mod stroke;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod topology_tests;

pub use grid::{CellPolygon2D, Grid2D, GridError2D, GridGeometry2D, GridLayout2D, LatticeEdge2D, LatticeVertex, MIN_GRID_CELL_SIZE, layer_grid_geometry};
pub use hexagonal::{CubeCoord, HEX_CUBE_BIAS_Q, HEX_CUBE_BIAS_R, HEX_CUBE_BIAS_S, deterministic_cube_round};
pub use isometric::{GRID_BOUNDARY_TIE_EPSILON, floor_lattice_coord, iso_lattice_corner_local};
pub use storage::{TileCellEdit, TileChunk, TileRef, TileVariantInput, Tilemap, TilemapChanges, TilemapError};
pub use stroke::interpolate_stroke;

pub const CHUNK_SIZE: i32 = 16;
pub const CHUNK_CAPACITY: usize = (CHUNK_SIZE * CHUNK_SIZE) as usize;
pub const CELL_MIN: i32 = -1_048_576;
pub const CELL_MAX: i32 = 1_048_575;

/// Neighbor slots in ascending row order: SW, S, SE, W, E, NW, N, NE.
pub const NEIGHBOR_OFFSETS: [[i32; 2]; 8] = [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]];

/// Maps RuleTile slots (NW, N, NE, W, E, SW, S, SE) onto NEIGHBOR_OFFSETS.
pub const ECS_FROM_VISUAL: [usize; 8] = [5, 6, 7, 3, 4, 0, 1, 2];

/// Read a logical neighborhood from any cell query, including a virtual paint or erase overlay.
/// Invalid centers and out-of-range neighbors are empty and never reach the query.
pub fn rule_neighbors_with<T>(cell: CellCoord, mut query: impl FnMut(CellCoord) -> Option<T>) -> [Option<T>; 8] {
    ECS_FROM_VISUAL.map(|slot| query(cell.offset(NEIGHBOR_OFFSETS[slot])?))
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct CellCoord {
    pub x: i32,
    pub y: i32,
}

impl CellCoord {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn is_valid(self) -> bool {
        self.x >= CELL_MIN && self.x <= CELL_MAX && self.y >= CELL_MIN && self.y <= CELL_MAX
    }

    pub fn offset(self, [dx, dy]: [i32; 2]) -> Option<Self> {
        let cell = Self::new(self.x.checked_add(dx)?, self.y.checked_add(dy)?);
        (self.is_valid() && cell.is_valid()).then_some(cell)
    }

    /// Map a cell to its chunk and row-major slot, including at negative coordinates.
    pub fn split(self) -> Option<([i32; 2], u8)> {
        if !self.is_valid() {
            return None;
        }
        let chunk = [self.x.div_euclid(CHUNK_SIZE), self.y.div_euclid(CHUNK_SIZE)];
        let index = self.y.rem_euclid(CHUNK_SIZE) * CHUNK_SIZE + self.x.rem_euclid(CHUNK_SIZE);
        Some((chunk, index as u8))
    }

    pub fn from_chunk_index([cx, cy]: [i32; 2], index: u8) -> Option<Self> {
        let index = i32::from(index);
        let x = cx.checked_mul(CHUNK_SIZE)?.checked_add(index % CHUNK_SIZE)?;
        let y = cy.checked_mul(CHUNK_SIZE)?.checked_add(index / CHUNK_SIZE)?;
        let cell = Self::new(x, y);
        cell.is_valid().then_some(cell)
    }
}
