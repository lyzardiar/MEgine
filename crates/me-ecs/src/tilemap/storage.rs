use super::{CHUNK_CAPACITY, CellCoord, NEIGHBOR_OFFSETS, rule_neighbors_with};
use bevy_ecs::prelude::Component;
use me_base::AssetGuid;
use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileRef {
    pub tile_guid: AssetGuid,
    pub tile_path: String,
}

/// The authored tile and logical neighbors for one occupied cell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TileVariantInput<'a> {
    pub cell: CellCoord,
    pub tile: &'a TileRef,
    /// In NEIGHBOR_OFFSETS order. Empty and out-of-range slots are None.
    pub neighbors: [Option<AssetGuid>; 8],
}

#[derive(Clone, Debug)]
pub struct TileChunk {
    cells: Box<[Option<TileRef>]>,
    occupied: usize,
    revision: u64,
}

impl TileChunk {
    fn new() -> Self {
        Self { cells: vec![None; CHUNK_CAPACITY].into_boxed_slice(), occupied: 0, revision: 0 }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn occupied_count(&self) -> usize {
        self.occupied
    }

    pub fn tile_at(&self, index: u8) -> Option<&TileRef> {
        self.cells[usize::from(index)].as_ref()
    }

    /// Occupied slots in ascending row-major order.
    pub fn cells(&self) -> impl Iterator<Item = (u8, &TileRef)> {
        self.cells.iter().enumerate().filter_map(|(i, tile)| Some((i as u8, tile.as_ref()?)))
    }
}

#[derive(Clone, Component, Debug)]
pub struct Tilemap {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub color: [f32; 4],
    chunks: HashMap<[i32; 2], TileChunk>,
    occupied: usize,
    revision: u64,
}

impl Default for Tilemap {
    fn default() -> Self {
        Self {
            enabled: true,
            sorting_layer: "Default".into(),
            order_in_layer: 0,
            color: [1.0; 4],
            chunks: HashMap::new(),
            occupied: 0,
            revision: 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileCellEdit {
    pub coord: CellCoord,
    pub before: Option<TileRef>,
    pub after: Option<TileRef>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TilemapError {
    InvalidCell(CellCoord),
    DuplicateCell(CellCoord),
    CellConflict(CellCoord),
    RevisionExhausted,
}

impl fmt::Display for TilemapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCell(cell) => write!(f, "tile cell ({}, {}) is out of range", cell.x, cell.y),
            Self::DuplicateCell(cell) => write!(f, "patch repeats tile cell ({}, {})", cell.x, cell.y),
            Self::CellConflict(cell) => write!(f, "tile cell ({}, {}) changed before patch application", cell.x, cell.y),
            Self::RevisionExhausted => f.write_str("tilemap revision counter is exhausted"),
        }
    }
}

impl std::error::Error for TilemapError {}

/// Deterministic, deduplicated write and rule invalidation sets, all sorted by (y, x).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TilemapChanges {
    pub cells: Vec<CellCoord>,
    pub chunks: Vec<[i32; 2]>,
    pub affected_cells: Vec<CellCoord>,
    pub affected_chunks: Vec<[i32; 2]>,
}

impl TilemapChanges {
    /// Expand actual writes by one valid cell in all directions.
    pub fn from_cells(cells: impl IntoIterator<Item = CellCoord>) -> Self {
        Self::from_occupied_cells(cells, |_| true)
    }

    /// Expand actual writes by one cell, keeping only occupied neighbors.
    /// The changed cells themselves are included even when erased.
    pub fn from_occupied_cells(cells: impl IntoIterator<Item = CellCoord>, mut occupied: impl FnMut(CellCoord) -> bool) -> Self {
        let cells: HashSet<_> = cells.into_iter().filter(|cell| cell.is_valid()).collect();
        let mut affected = cells.clone();
        for &cell in &cells {
            affected.extend(NEIGHBOR_OFFSETS.into_iter().filter_map(|offset| cell.offset(offset)).filter(|&neighbor| {
                !cells.contains(&neighbor) && occupied(neighbor)
            }));
        }
        let (cells, chunks) = sorted_cells_and_chunks(cells);
        let (affected_cells, affected_chunks) = sorted_cells_and_chunks(affected);
        Self { cells, chunks, affected_cells, affected_chunks }
    }
}

fn sorted_cells_and_chunks(cells: HashSet<CellCoord>) -> (Vec<CellCoord>, Vec<[i32; 2]>) {
    let chunks: HashSet<_> = cells.iter().filter_map(|cell| cell.split().map(|(chunk, _)| chunk)).collect();
    let mut chunks: Vec<_> = chunks.into_iter().collect();
    sort_chunks(&mut chunks);
    let mut cells: Vec<_> = cells.into_iter().collect();
    cells.sort_unstable_by_key(|cell| (cell.y, cell.x));
    (cells, chunks)
}

fn sort_chunks(chunks: &mut [[i32; 2]]) {
    chunks.sort_unstable_by_key(|[x, y]| (*y, *x));
}

impl Tilemap {
    pub fn has_valid_color(&self) -> bool {
        self.color.into_iter().all(|channel| (0.0..=1.0).contains(&channel))
    }

    pub fn occupied_count(&self) -> usize {
        self.occupied
    }

    pub fn tile_at(&self, cell: CellCoord) -> Option<&TileRef> {
        let (chunk, index) = cell.split()?;
        self.chunk(chunk)?.tile_at(index)
    }

    pub fn chunk(&self, coord: [i32; 2]) -> Option<&TileChunk> {
        self.chunks.get(&coord)
    }

    /// Nonempty chunks by coordinate. Consumers that need a stable order sort by (y, x).
    pub fn chunks(&self) -> impl ExactSizeIterator<Item = ([i32; 2], &TileChunk)> {
        self.chunks.iter().map(|(&coord, chunk)| (coord, chunk))
    }

    /// Set a logical tile. Returns false for an unchanged tile or a repeated erase.
    pub fn set_tile(&mut self, cell: CellCoord, tile: Option<TileRef>) -> Result<bool, TilemapError> {
        let (chunk, index) = cell.split().ok_or(TilemapError::InvalidCell(cell))?;
        if self.tile_at(cell) == tile.as_ref() {
            return Ok(false);
        }
        let revision = self.next_revision()?;
        self.write_slot(chunk, index, tile, revision);
        for offset in NEIGHBOR_OFFSETS {
            if let Some((neighbor_chunk, neighbor_index)) = cell.offset(offset).and_then(CellCoord::split)
                && neighbor_chunk != chunk
                && let Some(neighbor) = self.chunks.get_mut(&neighbor_chunk)
                && neighbor.tile_at(neighbor_index).is_some()
            {
                neighbor.revision = revision;
            }
        }
        self.revision = revision;
        Ok(true)
    }

    /// Check the entire patch against the current layer before any writes.
    pub fn validate_patch(&self, edits: &[TileCellEdit]) -> Result<(), TilemapError> {
        let mut seen = HashSet::with_capacity(edits.len());
        for edit in edits {
            if !edit.coord.is_valid() {
                return Err(TilemapError::InvalidCell(edit.coord));
            }
            if !seen.insert(edit.coord) {
                return Err(TilemapError::DuplicateCell(edit.coord));
            }
            if self.tile_at(edit.coord) != edit.before.as_ref() {
                return Err(TilemapError::CellConflict(edit.coord));
            }
        }
        if edits.iter().any(|edit| edit.before != edit.after) {
            self.next_revision()?;
        }
        Ok(())
    }

    /// Apply authoring changes atomically and return the cells and chunks to refresh.
    pub fn apply_patch(&mut self, edits: &[TileCellEdit]) -> Result<TilemapChanges, TilemapError> {
        self.validate_patch(edits)?;
        let mut changed = edits.iter().filter(|edit| edit.before != edit.after).peekable();
        if changed.peek().is_none() { return Ok(TilemapChanges::default()); }
        let revision = self.next_revision()?;
        let mut cells = Vec::new();
        for edit in changed {
            let (chunk, index) = edit.coord.split().expect("validated cell");
            self.write_slot(chunk, index, edit.after.clone(), revision);
            cells.push(edit.coord);
        }
        let changes = TilemapChanges::from_occupied_cells(cells, |cell| self.tile_at(cell).is_some());
        self.mark_chunks(&changes.affected_chunks, revision);
        Ok(changes)
    }

    /// Refresh chunks that contain the edited RuleTile, or an old/new group member
    /// when the group changed, plus their existing edge and corner neighbors.
    pub fn refresh_rule_tile<'a>(&mut self, guid: AssetGuid, old_group: &str, new_group: &str, mut group_of: impl FnMut(AssetGuid) -> &'a str) -> Result<Vec<[i32; 2]>, TilemapError> {
        let (old_group, new_group) = (old_group.trim(), new_group.trim());
        let group_changed = old_group != new_group;
        let mut affected = HashSet::new();
        for (coord, chunk) in self.chunks() {
            if chunk.cells().any(|(_, tile)| {
                if tile.tile_guid == guid { return true; }
                if !group_changed { return false; }
                let group = group_of(tile.tile_guid);
                !group.is_empty() && (group == old_group || group == new_group)
            }) {
                affected.insert(coord);
                affected.extend(NEIGHBOR_OFFSETS.into_iter().filter_map(|[dx, dy]| {
                    let neighbor = [coord[0] + dx, coord[1] + dy];
                    self.chunks.contains_key(&neighbor).then_some(neighbor)
                }));
            }
        }
        let mut affected: Vec<_> = affected.into_iter().collect();
        if !affected.is_empty() {
            sort_chunks(&mut affected);
            let revision = self.next_revision()?;
            self.mark_chunks(&affected, revision);
        }
        Ok(affected)
    }

    /// Logical tile identities in NEIGHBOR_OFFSETS order. Empty and out-of-range slots are None.
    pub fn neighbor_tiles(&self, cell: CellCoord) -> [Option<AssetGuid>; 8] {
        NEIGHBOR_OFFSETS.map(|offset| Some(self.tile_at(cell.offset(offset)?)?.tile_guid))
    }

    /// Logical identities in RuleTile order: NW, N, NE, W, E, SW, S, SE.
    pub fn rule_neighbors(&self, cell: CellCoord) -> [Option<AssetGuid>; 8] {
        rule_neighbors_with(cell, |neighbor| self.tile_at(neighbor).map(|tile| tile.tile_guid))
    }

    /// Read an occupied center and its eight neighbors, including across chunk boundaries.
    pub fn variant_input(&self, cell: CellCoord) -> Option<TileVariantInput<'_>> {
        Some(TileVariantInput { cell, tile: self.tile_at(cell)?, neighbors: self.neighbor_tiles(cell) })
    }

    /// Return the first derived key matched in author order for an occupied cell.
    /// The caller supplies rule matching and the key type, such as an asset crate's SpriteKey.
    pub fn resolve_rule_key<R, K>(&self, cell: CellCoord, rules: &[R], mut match_rule: impl FnMut(&R, &[Option<AssetGuid>; 8]) -> Option<K>) -> Option<K> {
        let input = self.variant_input(cell)?;
        rules.iter().find_map(|rule| match_rule(rule, &input.neighbors))
    }

    fn next_revision(&self) -> Result<u64, TilemapError> {
        // A layer-wide clock avoids tombstones and prevents reuse after deleting an empty chunk.
        self.revision.checked_add(1).ok_or(TilemapError::RevisionExhausted)
    }

    fn mark_chunks(&mut self, chunks: &[[i32; 2]], revision: u64) {
        for coord in chunks {
            if let Some(chunk) = self.chunks.get_mut(coord) { chunk.revision = revision; }
        }
        self.revision = revision;
    }

    fn write_slot(&mut self, coord: [i32; 2], index: u8, tile: Option<TileRef>, revision: u64) {
        let chunk = self.chunks.entry(coord).or_insert_with(TileChunk::new);
        let slot = &mut chunk.cells[usize::from(index)];
        match (slot.is_some(), tile.is_some()) {
            (false, true) => {
                chunk.occupied += 1;
                self.occupied += 1;
            }
            (true, false) => {
                chunk.occupied -= 1;
                self.occupied -= 1;
            }
            _ => {}
        }
        *slot = tile;
        chunk.revision = revision;
        if chunk.occupied == 0 {
            self.chunks.remove(&coord);
        }
    }
}
