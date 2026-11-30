//! Derives Tilemap-local collision shapes immediately before Rapier synchronizes.

mod geometry;
mod outline;
#[cfg(test)]
mod tests;

use geometry::{cell_in_chunk, merged_rectangles, representable};
use me_app::{App, Plugin};
use me_asset::{TileAssetIndex, TileCollision};
use me_base::{AssetGuid, Mat4};
use me_ecs::bevy_ecs::{lifecycle::Discard, observer::On};
use me_ecs::tilemap::{CHUNK_CAPACITY, CellCoord, Grid2D, Tilemap};
use me_ecs::{Entity, LocalTransform, ParentEntity, ResMut, Resource, World, bevy_ecs};
use me_physics::{ComputedTileColliderChunks2D, TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TileColliderProvider2D, TilemapCollider2D, live_physics_transform_2d};
use outline::Outlines;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

type ChunkCoord = [i32; 2];
type SolidMask = [bool; CHUNK_CAPACITY];
const EMPTY: SolidMask = [false; CHUNK_CAPACITY];

pub struct TilemapPhysicsPlugin;

impl Plugin for TilemapPhysicsPlugin {
    fn name(&self) -> &'static str { "me.scene.tilemap_physics" }

    fn build(&self, app: &mut App) {
        app.insert_resource(TilePhysicsAssets::default()).insert_resource(TileColliderProvider2D(derive_tile_colliders));
        app.world.add_observer(|discard: On<Discard<Tilemap>>, mut assets: ResMut<TilePhysicsAssets>| {
            if let Some(layer) = assets.layers.get_mut(&discard.entity) { layer.source_replaced = true; }
        });
    }
}

#[derive(Default, Resource)]
struct TilePhysicsAssets {
    project: Option<PathBuf>,
    revision: u64,
    dirty: bool,
    index: Option<TileAssetIndex>,
    solids: HashSet<AssetGuid>,
    next_shape_revision: u64,
    layers: HashMap<Entity, TileCollisionCache>,
}

/// Select the host's project and asset-index revision. Editor reimport advances the revision.
/// The physics provider opens the index lazily once a Tilemap collider needs it.
pub fn set_tilemap_physics_project(world: &mut World, project: &Path, revision: u64) {
    if let Some(mut assets) = world.get_resource_mut::<TilePhysicsAssets>()
        && (assets.project.as_deref() != Some(project) || assets.revision != revision)
    {
        assets.project = Some(project.to_owned());
        assets.revision = revision;
        assets.dirty = true;
    }
}

/// Keep Edit Mode queries current without stepping the solver.
pub fn sync_edit_tilemap_physics(world: &mut World) {
    let Some(assets) = world.get_resource::<TilePhysicsAssets>() else { return };
    let has_derived = !assets.layers.is_empty();
    let has_layers = world.query::<(&Tilemap, &TilemapCollider2D)>().iter(world).any(|(map, config)| map.enabled && config.enabled);
    if has_derived || has_layers { me_physics::sync_bodies_and_colliders_2d(world); }
}

impl TilePhysicsAssets {
    fn refresh(&mut self) -> HashSet<AssetGuid> {
        if !std::mem::take(&mut self.dirty) { return HashSet::new(); }
        self.index = self.project.as_deref().and_then(|root| match TileAssetIndex::scan(root) {
            Ok(index) => Some(index),
            Err(error) => {
                tracing::warn!(project = %root.display(), %error, "Tilemap collision asset scan failed");
                None
            }
        });
        let solids = self.index.iter().flat_map(TileAssetIndex::iter)
            .filter(|source| source.asset.collision == TileCollision::SolidCell)
            .map(|source| source.meta.guid).collect::<HashSet<_>>();
        let changed = self.solids.symmetric_difference(&solids).copied().collect();
        self.solids = solids;
        changed
    }
}

struct SourceChunk {
    revision: u64,
    tile_guids: HashSet<AssetGuid>,
    solid: SolidMask,
    representable: bool,
}

impl SourceChunk {
    fn effective(&self) -> SolidMask { if self.representable { self.solid } else { EMPTY } }
}

struct TileCollisionCache {
    grid: Grid2D,
    grid_world: Mat4,
    mode: TileColliderGeometryMode,
    source_replaced: bool,
    chunks: HashMap<ChunkCoord, SourceChunk>,
    outlines: Outlines,
}

fn derive_tile_colliders(world: &mut World) {
    let mut candidates = world.query::<(Entity, &TilemapCollider2D, &Tilemap)>();
    let candidates: Vec<_> = candidates.iter(world).filter(|(_, config, map)| config.enabled && map.enabled)
        .map(|(entity, config, _)| (entity, config.geometry_mode)).collect();
    let mut active = HashSet::new();
    world.resource_scope(|world, mut assets: me_ecs::Mut<TilePhysicsAssets>| {
        let changed_assets = if candidates.is_empty() { HashSet::new() } else { assets.refresh() };
        let TilePhysicsAssets { index, next_shape_revision, layers, .. } = &mut *assets;
        for (entity, mode) in candidates {
            let Some((grid, grid_world)) = eligible_grid(world, entity) else { continue };
            active.insert(entity);
            let reset = layers.get(&entity).is_none_or(|cache| cache.mode != mode);
            if reset { layers.remove(&entity); }
            let cache = layers.entry(entity).or_insert_with(|| TileCollisionCache {
                grid, grid_world, mode, source_replaced: false, chunks: HashMap::new(), outlines: Outlines::default(),
            });
            let map = world.get::<Tilemap>(entity).unwrap();
            let changes = cache.update(map, grid, grid_world, index.as_ref(), &changed_assets);
            publish(world, entity, reset, changes, next_shape_revision);
        }
        layers.retain(|&entity, _| {
            if active.contains(&entity) { return true; }
            if let Ok(mut entity) = world.get_entity_mut(entity) { entity.remove::<ComputedTileColliderChunks2D>(); }
            false
        });
    });
}

type ChunkChange = (ChunkCoord, Option<TileChunkCollisionShape2D>);

fn publish(world: &mut World, entity: Entity, reset: bool, changes: Vec<ChunkChange>, revision: &mut u64) {
    if !reset && changes.is_empty() { return; }
    let mut entity = world.entity_mut(entity);
    if reset { entity.remove::<ComputedTileColliderChunks2D>(); }
    if changes.is_empty() { return; }
    let mut computed = entity.entry::<ComputedTileColliderChunks2D>().or_default().into_mut();
    for (coords, shape) in changes {
        if let Some(shape) = shape {
            if computed.chunks.get(&coords).is_some_and(|chunk| chunk.shape == shape) { continue; }
            *revision = revision.checked_add(1).expect("tile collider revision exhausted");
            computed.chunks.insert(coords, TileColliderChunk2D { revision: *revision, shape });
        } else {
            computed.chunks.remove(&coords);
        }
    }
    let empty = computed.chunks.is_empty();
    if empty { entity.remove::<ComputedTileColliderChunks2D>(); }
}

fn eligible_grid(world: &World, entity: Entity) -> Option<(Grid2D, Mat4)> {
    let local = world.get::<LocalTransform>(entity)?;
    if Mat4::from(local.to_affine()) != Mat4::IDENTITY { return None; }
    let parent = world.get::<ParentEntity>(entity)?.0;
    let grid = *world.get::<Grid2D>(parent)?;
    world.get::<LocalTransform>(parent)?;
    let (matrix, active) = live_physics_transform_2d(world, entity);
    active.then_some(())?;
    grid.geometry(matrix).ok()?;
    Some((grid, matrix))
}

impl TileCollisionCache {
    fn update(
        &mut self, map: &Tilemap, grid: Grid2D, grid_world: Mat4, assets: Option<&TileAssetIndex>,
        changed_assets: &HashSet<AssetGuid>,
    ) -> Vec<ChunkChange> {
        let geometry = grid.geometry(grid_world).expect("validated live grid");
        let local_geometry = grid.geometry(Mat4::IDENTITY).expect("validated grid size");
        let cell_size_changed = self.grid != grid;
        let grid_changed = cell_size_changed || self.grid_world != grid_world;
        let source_replaced = std::mem::take(&mut self.source_replaced);
        self.grid = grid;
        self.grid_world = grid_world;
        let mut dirty_chunks = BTreeSet::new();
        let mut changed_cells = Vec::new();
        let mut mark = |coords, before: SolidMask, after: SolidMask| {
            if before == after { return; }
            dirty_chunks.insert(coords);
            if self.mode == TileColliderGeometryMode::OutlinePolylines {
                changed_cells.extend((0..CHUNK_CAPACITY).filter(|&i| before[i] != after[i]).map(|i| cell_in_chunk(coords, i)));
            }
        };
        self.chunks.retain(|&coords, cached| {
            if map.chunk(coords).is_some() { return true; }
            mark(coords, cached.effective(), EMPTY);
            false
        });
        for (coords, chunk) in map.chunks() {
            let cached = self.chunks.entry(coords).or_insert_with(|| SourceChunk {
                revision: 0, tile_guids: HashSet::new(), solid: EMPTY, representable: true,
            });
            let resolve = source_replaced || cached.revision != chunk.revision() || !cached.tile_guids.is_disjoint(changed_assets);
            if !resolve && !grid_changed { continue; }
            let before = cached.effective();
            if resolve {
                cached.revision = chunk.revision();
                cached.tile_guids.clear();
                cached.solid = EMPTY;
                for (index, tile) in chunk.cells() {
                    cached.tile_guids.insert(tile.tile_guid);
                    cached.solid[usize::from(index)] = assets.and_then(|assets| assets.resolve(tile.tile_guid, &tile.tile_path).ok())
                        .is_some_and(|tile| tile.source.asset.collision == TileCollision::SolidCell);
                }
            }
            cached.representable = representable(coords, &cached.solid, geometry) && representable(coords, &cached.solid, local_geometry);
            mark(coords, before, cached.effective());
        }
        if self.mode == TileColliderGeometryMode::OutlinePolylines {
            let chunks = &self.chunks;
            dirty_chunks = self.outlines.update(&changed_cells, |cell: CellCoord| {
                cell.split().and_then(|(coords, index)| {
                    chunks.get(&coords).map(|chunk| chunk.representable && chunk.solid[usize::from(index)])
                }).unwrap_or(false)
            });
        }
        if cell_size_changed {
            match self.mode {
                TileColliderGeometryMode::MergedRects => dirty_chunks.extend(self.chunks.keys().copied()),
                TileColliderGeometryMode::OutlinePolylines => dirty_chunks.extend(self.outlines.owners()),
            }
        }
        dirty_chunks.into_iter().map(|coords| {
            let shape = match self.mode {
                TileColliderGeometryMode::MergedRects => self.chunks.get(&coords).filter(|chunk| chunk.representable && chunk.solid.contains(&true))
                    .map(|chunk| merged_rectangles(coords, chunk.solid, grid)),
                TileColliderGeometryMode::OutlinePolylines => self.outlines.shape(coords, grid.cell_size),
            };
            (coords, shape)
        }).collect()
    }
}
