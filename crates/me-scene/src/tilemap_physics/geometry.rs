use super::{ChunkCoord, SolidMask};
use me_ecs::tilemap::{CHUNK_CAPACITY, CHUNK_SIZE, CellCoord, Grid2D, GridGeometry2D};
use me_physics::TileChunkCollisionShape2D;

pub(super) fn cell_in_chunk(chunk: ChunkCoord, index: usize) -> CellCoord {
    CellCoord::from_chunk_index(chunk, index as u8).expect("validated Tilemap chunk")
}

pub(super) fn representable(coords: ChunkCoord, mask: &SolidMask, grid: GridGeometry2D) -> bool {
    mask.iter().enumerate().all(|(index, &solid)| !solid || grid.cell_world_corners(cell_in_chunk(coords, index)).is_some())
}

pub(super) fn merged_rectangles(coords: ChunkCoord, mut remaining: SolidMask, grid: Grid2D) -> TileChunkCollisionShape2D {
    let size = CHUNK_SIZE as usize;
    let mut rectangles = Vec::new();
    for index in 0..CHUNK_CAPACITY {
        if !remaining[index] { continue; }
        let row_end = (index / size + 1) * size;
        let width = remaining[index..row_end].iter().take_while(|&&solid| solid).count();
        let mut end = index;
        while end + size < CHUNK_CAPACITY && remaining[end + size..end + size + width].iter().all(|&solid| solid) {
            end += size;
        }
        for row in (index..=end).step_by(size) {
            remaining[row..row + width].fill(false);
        }
        let lower = cell_in_chunk(coords, index);
        let upper = cell_in_chunk(coords, end + width - 1);
        let [min, max] = grid.local_cell_bounds(lower, upper).expect("validated Grid and cell bounds");
        let center = std::array::from_fn(|axis| ((min[axis] + max[axis]) * 0.5) as f32);
        let half_extents = std::array::from_fn(|axis| ((max[axis] - min[axis]) * 0.5) as f32);
        rectangles.push((center, half_extents));
    }
    TileChunkCollisionShape2D::Rectangles(rectangles)
}
