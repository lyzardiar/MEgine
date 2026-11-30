//! Tilemap extraction shared by the Editor and Player.

mod pass;
mod visual;

use crate::LightMode2D;
pub use pass::{TileSamplingStats, TileSurface, TileSurfaceRevision, TilemapStats, tile_quad, tile_quad_from_corners};
pub use visual::{tile_visual_local_bounds, tile_visual_world_corners};
pub(crate) use pass::{TilemapCache, WorldStream};

use crate::sprite_pass::{World2dDrawKind, World2dOrder, World2dSortKey, world_sort_key};
use me_base::{AssetGuid, Vec3};
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::tilemap::{CellCoord, Grid2D, GridGeometry2D, GridLayout2D, TileChunk, TileRef, Tilemap};
use me_ecs::{DetectChanges, Entity, HierarchyOrder, LocalTransform, ParentEntity, Query, Ref, SceneHierarchy, WorldTransform};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

pub type TileAssetRef = (AssetGuid, String);

#[derive(Clone, Copy, Debug)]
pub struct TileUse {
    pub layer: Entity,
    pub cell: CellCoord,
}

/// Identity shared by all camera extractions of one live scene.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TilemapSceneInstance(u64);

impl TilemapSceneInstance {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Default)]
pub struct ExtractedTilemaps {
    pub layers: Vec<ExtractedTilemap>,
    instance: Option<TilemapSceneInstance>,
    used: Arc<BTreeMap<TileAssetRef, TileUse>>,
    invalid_grids: HashSet<InvalidGridKey>,
    /// Per-view exclusions for an editor preview. The authored chunks stay shared.
    pub(crate) preview_mask: Option<(Entity, Arc<PreviewMask>)>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct InvalidGridKey {
    entity: Entity,
    layout: GridLayout2D,
    size: [u32; 2],
}

pub(crate) type PreviewMask = HashMap<[i32; 2], HashSet<u8>>;

#[derive(Clone)]
pub struct ExtractedTilemap {
    pub entity: Entity,
    pub grid_entity: Option<Entity>,
    pub visible: bool,
    pub light_mode: LightMode2D,
    pub sort_key: World2dSortKey,
    color: [f32; 4],
    grid: Option<GridGeometry2D>,
    pub issue: Option<String>,
    chunks: Arc<BTreeMap<(i32, i32), Arc<ExtractedChunk>>>,
}

struct ExtractedChunk {
    revision: u64,
    cells: Vec<(u8, TileRef)>,
    references: BTreeMap<TileAssetRef, u8>,
    bounds: [CellCoord; 2],
}

impl ExtractedChunk {
    fn new(coord: [i32; 2], chunk: &TileChunk) -> Self {
        let mut bounds = [CellCoord::new(i32::MAX, i32::MAX), CellCoord::new(i32::MIN, i32::MIN)];
        let mut references = BTreeMap::new();
        let cells = chunk.cells().map(|(index, tile)| {
            let cell = CellCoord::from_chunk_index(coord, index).expect("validated Tilemap coordinate");
            bounds[0].x = bounds[0].x.min(cell.x);
            bounds[0].y = bounds[0].y.min(cell.y);
            bounds[1].x = bounds[1].x.max(cell.x);
            bounds[1].y = bounds[1].y.max(cell.y);
            references.entry((tile.tile_guid, tile.tile_path.clone())).or_insert(index);
            (index, tile.clone())
        }).collect();
        Self { revision: chunk.revision(), cells, references, bounds }
    }
}

impl ExtractedTilemap {
    pub fn tile_at(&self, cell: CellCoord) -> Option<&TileRef> {
        let ([x, y], index) = cell.split()?;
        let chunk = self.chunks.get(&(y, x))?;
        let slot = chunk.cells.binary_search_by_key(&index, |&(index, _)| index).ok()?;
        Some(&chunk.cells[slot].1)
    }
}

impl ExtractedTilemaps {
    pub fn mask_preview_cells(&mut self, layer: Entity, cells: impl IntoIterator<Item = CellCoord>) {
        let mut chunks = PreviewMask::new();
        for (chunk, index) in cells.into_iter().filter_map(CellCoord::split) {
            chunks.entry(chunk).or_default().insert(index);
        }
        self.preview_mask = (!chunks.is_empty()).then(|| (layer, Arc::new(chunks)));
    }

    pub fn scene_instance(&self) -> Option<TilemapSceneInstance> { self.instance }

    /// Call when replacing a scene in a reused ECS world, before the next render extraction.
    pub fn begin_scene(&mut self) {
        *self = Self { instance: Some(TilemapSceneInstance::new()), ..Self::default() };
    }

    /// Includes all occupied references, including disabled, invalid and offscreen layers.
    pub fn used_references(&self) -> &BTreeMap<TileAssetRef, TileUse> { &self.used }

    fn refresh_used_references(&mut self) {
        let mut used = BTreeMap::new();
        for layer in &self.layers {
            for (&(y, x), chunk) in layer.chunks.iter() {
                for (reference, &index) in &chunk.references {
                    let cell = CellCoord::from_chunk_index([x, y], index).expect("validated Tilemap coordinate");
                    used.entry(reference.clone()).or_insert(TileUse { layer: layer.entity, cell });
                }
            }
        }
        self.used = Arc::new(used);
    }
}

/// Startup may run before the first transform propagation or render extraction.
pub fn authored_tile_references(world: &mut me_ecs::World) -> BTreeMap<TileAssetRef, TileUse> {
    let mut used = BTreeMap::new();
    let mut layers: Vec<_> = world.query::<(Entity, &Tilemap)>().iter(world).collect();
    layers.sort_unstable_by_key(|(layer, _)| layer.to_bits());
    for (layer, tilemap) in layers {
        let mut chunks: Vec<_> = tilemap.chunks().collect();
        chunks.sort_unstable_by_key(|([x, y], _)| (*y, *x));
        for (coord, chunk) in chunks {
            for (index, tile) in chunk.cells() {
                let cell = CellCoord::from_chunk_index(coord, index).expect("validated Tilemap coordinate");
                used.entry((tile.tile_guid, tile.tile_path.clone())).or_insert(TileUse { layer, cell });
            }
        }
    }
    used
}

type TilemapLayerQuery = (Entity, Ref<'static, Tilemap>, Option<&'static ParentEntity>, Option<&'static LocalTransform>, Option<&'static HierarchyOrder>, Option<&'static LightMode2D>);

#[derive(SystemParam)]
pub struct TilemapQueries<'w, 's> {
    layers: Query<'w, 's, TilemapLayerQuery>,
    grids: Query<'w, 's, (&'static Grid2D, &'static WorldTransform)>,
}

impl TilemapQueries<'_, '_> {
    pub(crate) fn extract(&self, out: &mut ExtractedTilemaps, hierarchy: &SceneHierarchy) {
        out.instance.get_or_insert_with(TilemapSceneInstance::new);
        let mut old: HashMap<_, _> = out.layers.drain(..).map(|layer| (layer.entity, layer.chunks)).collect();
        let had_layers = !old.is_empty();
        let mut retained_layer = false;
        let mut changed = false;
        out.invalid_grids.clear();
        for (entity, tilemap, parent, local, order, light_mode) in &self.layers {
            let previous = old.remove(&entity);
            retained_layer |= previous.is_some();
            let previous = previous.filter(|_| !tilemap.is_added());
            let chunks = match previous {
                Some(chunks) if !tilemap.is_changed() => chunks,
                previous => {
                    changed = true;
                    Arc::new(tilemap.chunks().map(|(coord @ [x, y], chunk)| {
                        let prior = previous.as_ref().and_then(|old| old.get(&(y, x)))
                            .filter(|old| old.revision == chunk.revision() && chunk.cells().eq(old.cells.iter().map(|(index, tile)| (*index, tile))));
                        ((y, x), prior.cloned().unwrap_or_else(|| Arc::new(ExtractedChunk::new(coord, chunk))))
                    }).collect())
                }
            };
            let active = tilemap.enabled && hierarchy.is_active(entity);
            let grid_entity = parent.map(|parent| parent.0);
            let invalid_grid = grid_entity.and_then(|entity| {
                let (grid, _) = self.grids.get(entity).ok()?;
                grid.validate().err()?;
                Some(InvalidGridKey { entity, layout: grid.layout, size: grid.cell_size.map(f32::to_bits) })
            });
            let (grid, issue) = if let Some(invalid) = invalid_grid {
                out.invalid_grids.insert(invalid);
                (None, None)
            } else if active {
                match self.geometry(&tilemap, grid_entity, local) {
                    Ok(grid) => (Some(grid), None),
                    Err(error) => (None, Some(error)),
                }
            } else { (None, None) };
            let z = grid.map_or(0.0, |grid| grid.world_z());
            out.layers.push(ExtractedTilemap { entity, grid_entity, visible: active, sort_key: world_sort_key(&tilemap.sorting_layer, tilemap.order_in_layer, z, entity, order),
                color: tilemap.color, light_mode: light_mode.copied().unwrap_or_default(), grid, issue, chunks });
        }
        if had_layers && !retained_layer { out.instance = Some(TilemapSceneInstance::new()); }
        out.layers.sort_unstable_by_key(|layer| World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap));
        if changed || !old.is_empty() { out.refresh_used_references(); }
    }

    fn geometry(&self, tilemap: &Tilemap, parent: Option<Entity>, local: Option<&LocalTransform>) -> Result<GridGeometry2D, String> {
        let (grid, world) = parent.and_then(|entity| self.grids.get(entity).ok()).ok_or("Tilemap requires a direct Grid2D parent with a world transform")?;
        if let Some(local) = local
            && (local.translation_vec() != Vec3::ZERO || local.scale_vec() != Vec3::ONE || !matches!(local.rotation, [0.0, 0.0, 0.0, 1.0 | -1.0]))
        {
            return Err("Tilemap local transform must be identity".into());
        }
        if !tilemap.has_valid_color() { return Err("Tilemap color must be finite RGBA in [0, 1]".into()); }
        grid.geometry(world.to_mat4()).map_err(|error| error.to_string())
    }
}
