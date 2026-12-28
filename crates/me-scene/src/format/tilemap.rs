//! Persistent Tilemap data. Runtime chunk revisions and resolved assets are rebuilt on load.

use super::{EntityRecord, SceneFormatError, default_true};
use me_base::AssetGuid;
use me_render::LightMode2D;
use me_ecs::tilemap::{CHUNK_CAPACITY, CellCoord, Grid2D, GridLayout2D, TileRef, Tilemap};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SerializedGridLayout2D {
    #[default]
    Rectangular,
    Isometric,
    HexagonalPointyTop,
    HexagonalFlatTop,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedGrid2D {
    #[serde(default)]
    pub layout: SerializedGridLayout2D,
    #[serde(default = "default_cell_size")]
    pub cell_size: [f32; 2],
}

impl Default for SerializedGrid2D {
    fn default() -> Self { Grid2D::default().into() }
}

impl From<Grid2D> for SerializedGrid2D {
    fn from(grid: Grid2D) -> Self {
        let layout = match grid.layout {
            GridLayout2D::Rectangular => SerializedGridLayout2D::Rectangular,
            GridLayout2D::Isometric => SerializedGridLayout2D::Isometric,
            GridLayout2D::HexagonalPointyTop => SerializedGridLayout2D::HexagonalPointyTop,
            GridLayout2D::HexagonalFlatTop => SerializedGridLayout2D::HexagonalFlatTop,
        };
        Self { layout, cell_size: grid.cell_size }
    }
}

impl From<SerializedGrid2D> for Grid2D {
    fn from(grid: SerializedGrid2D) -> Self {
        let layout = match grid.layout {
            SerializedGridLayout2D::Rectangular => GridLayout2D::Rectangular,
            SerializedGridLayout2D::Isometric => GridLayout2D::Isometric,
            SerializedGridLayout2D::HexagonalPointyTop => GridLayout2D::HexagonalPointyTop,
            SerializedGridLayout2D::HexagonalFlatTop => GridLayout2D::HexagonalFlatTop,
        };
        Self { layout, cell_size: grid.cell_size }
    }
}

fn default_cell_size() -> [f32; 2] { Grid2D::default().cell_size }
fn default_sorting_layer() -> String { "Default".into() }
fn default_color() -> [f32; 4] { [1.0; 4] }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTileRef {
    pub tile_guid: AssetGuid,
    #[serde(default)]
    pub tile_path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTileCell {
    pub index: u8,
    pub tile_index: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTileChunk {
    pub coord: [i32; 2],
    pub cells: Vec<SerializedTileCell>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedTilemap {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_sorting_layer")]
    pub sorting_layer: String,
    #[serde(default)]
    pub order_in_layer: i32,
    #[serde(default = "default_color")]
    pub color: [f32; 4],
    #[serde(default, skip_serializing_if = "LightMode2D::is_lit")]
    pub light_mode: LightMode2D,
    #[serde(default)]
    pub tiles: Vec<SerializedTileRef>,
    #[serde(default)]
    pub chunks: Vec<SerializedTileChunk>,
}

impl Default for SerializedTilemap {
    fn default() -> Self { Self::from(&Tilemap::default()) }
}

impl From<&Tilemap> for SerializedTilemap {
    fn from(map: &Tilemap) -> Self {
        let mut files = BTreeMap::<AssetGuid, &str>::new();
        for (_, chunk) in map.chunks() {
            for (_, tile) in chunk.cells() {
                files.entry(tile.tile_guid).and_modify(|path| {
                    // The same GUID may have both old and new hints after an asset move.
                    if !tile.tile_path.is_empty() && (path.is_empty() || tile.tile_path.as_str() < *path) { *path = &tile.tile_path; }
                }).or_insert(&tile.tile_path);
            }
        }
        let tiles = files.into_iter().map(|(tile_guid, tile_path)| SerializedTileRef { tile_guid, tile_path: tile_path.into() }).collect::<Vec<_>>();
        let indices = tiles.iter().enumerate().map(|(i, tile)| (tile.tile_guid, i as u32)).collect::<BTreeMap<_, _>>();
        let mut chunks = map.chunks().map(|(coord, chunk)| SerializedTileChunk {
            coord,
            cells: chunk.cells().map(|(index, tile)| SerializedTileCell { index, tile_index: indices[&tile.tile_guid] }).collect(),
        }).collect::<Vec<_>>();
        me_base::sort::sort_unstable_by_key(&mut chunks, |chunk| (chunk.coord[1], chunk.coord[0]));
        Self { enabled: map.enabled, sorting_layer: map.sorting_layer.clone(), order_in_layer: map.order_in_layer, color: map.color, light_mode: LightMode2D::Lit, tiles, chunks }
    }
}

impl SerializedTilemap {
    pub fn validate(&self) -> Result<(), String> {
        if !self.color.into_iter().all(|channel| (0.0..=1.0).contains(&channel)) { return Err("Tilemap color must be finite and in [0, 1]".into()); }
        let mut guids = HashSet::with_capacity(self.tiles.len());
        for tile in &self.tiles {
            validate_tile_ref(tile.tile_guid, &tile.tile_path)?;
            if !guids.insert(tile.tile_guid) { return Err(format!("duplicate Tile GUID {}", tile.tile_guid)); }
        }
        let mut chunks = HashSet::with_capacity(self.chunks.len());
        for chunk in &self.chunks {
            if !chunks.insert(chunk.coord) { return Err(format!("duplicate Tilemap chunk {:?}", chunk.coord)); }
            if CellCoord::from_chunk_index(chunk.coord, 0).is_none() { return Err(format!("Tilemap chunk {:?} is out of range", chunk.coord)); }
            let mut slots = [false; CHUNK_CAPACITY];
            for cell in &chunk.cells {
                if std::mem::replace(&mut slots[usize::from(cell.index)], true) { return Err(format!("duplicate index {} in Tilemap chunk {:?}", cell.index, chunk.coord)); }
                if cell.tile_index as usize >= self.tiles.len() { return Err(format!("invalid Tile index {} in chunk {:?} at slot {}", cell.tile_index, chunk.coord, cell.index)); }
            }
        }
        Ok(())
    }

    pub(super) fn is_canonical(&self) -> bool {
        if !self.tiles.is_sorted_by(|left, right| left.tile_guid < right.tile_guid)
            || !self.chunks.is_sorted_by(|left, right| (left.coord[1], left.coord[0]) < (right.coord[1], right.coord[0]))
        {
            return false;
        }
        let mut used = vec![false; self.tiles.len()];
        for chunk in &self.chunks {
            if chunk.cells.is_empty() || !chunk.cells.is_sorted_by(|left, right| left.index < right.index) { return false; }
            for cell in &chunk.cells { used[cell.tile_index as usize] = true; }
        }
        used.into_iter().all(|used| used)
    }

    pub(crate) fn canonicalize(&mut self) {
        let mut used = vec![false; self.tiles.len()];
        self.chunks.retain(|chunk| !chunk.cells.is_empty());
        me_base::sort::sort_unstable_by_key(&mut self.chunks, |chunk| (chunk.coord[1], chunk.coord[0]));
        for chunk in &mut self.chunks {
            me_base::sort::sort_unstable_by_key(&mut chunk.cells, |cell| cell.index);
            for cell in &chunk.cells { used[cell.tile_index as usize] = true; }
        }
        let mut tiles = std::mem::take(&mut self.tiles).into_iter().enumerate().filter(|(old, _)| used[*old]).collect::<Vec<_>>();
        me_base::sort::sort_unstable_by_key(&mut tiles, |(_, tile)| tile.tile_guid);
        let mut remap = vec![0; used.len()];
        for (new, (old, tile)) in tiles.into_iter().enumerate() {
            remap[old] = new as u32;
            self.tiles.push(tile);
        }
        for chunk in &mut self.chunks {
            for cell in &mut chunk.cells { cell.tile_index = remap[cell.tile_index as usize]; }
        }
    }

    pub fn to_component(&self) -> Result<Tilemap, String> {
        self.validate()?;
        let mut map = Tilemap::default();
        map.enabled = self.enabled;
        map.sorting_layer.clone_from(&self.sorting_layer);
        map.order_in_layer = self.order_in_layer;
        map.color = self.color;
        for chunk in &self.chunks {
            for cell in &chunk.cells {
                let coord = CellCoord::from_chunk_index(chunk.coord, cell.index).expect("validated chunk");
                let tile = &self.tiles[cell.tile_index as usize];
                map.set_tile(coord, Some(TileRef { tile_guid: tile.tile_guid, tile_path: tile.tile_path.clone() })).map_err(|err| err.to_string())?;
            }
        }
        Ok(map)
    }
}

pub(crate) fn validate_tile_ref(guid: AssetGuid, path: &str) -> Result<(), String> {
    if guid.is_zero() { return Err("Tile GUID must be nonzero".into()); }
    if path.is_empty() { return Ok(()); }
    // As with Sprite sources, accept the asset mount and portable separators.
    let portable = path.replace('\\', "/");
    let mut parts = Path::new(&portable).components();
    if portable.contains([':', '\0']) || parts.next() != Some(Component::Normal("assets".as_ref()))
        || !parts.all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().starts_with('.')))
    {
        return Err(format!("invalid project-relative Tile path {path:?}"));
    }
    Ok(())
}

pub(super) fn validate_records(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    for record in records {
        if let Some(map) = &record.tilemap { map.validate().map_err(|err| invalid(record, err))?; }
    }
    Ok(())
}

pub(super) fn validate_grid_sizes_for_save(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    for record in records {
        if let Some(grid) = record.grid_2d { Grid2D::from(grid).validate().map_err(|err| invalid(record, err))?; }
    }
    Ok(())
}

pub(super) fn prepare_records(records: &[EntityRecord]) -> Result<Vec<Option<Tilemap>>, SceneFormatError> {
    records.iter().map(|record| {
        record.tilemap.as_ref().map(SerializedTilemap::to_component).transpose().map_err(|err| invalid(record, err))
    }).collect()
}

fn invalid(record: &EntityRecord, error: impl std::fmt::Display) -> SceneFormatError {
    SceneFormatError::InvalidTilemap { entity: record.stable_id, reason: error.to_string() }
}
