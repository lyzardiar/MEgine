//! Derives Tilemap-local collision shapes immediately before Rapier synchronizes.

mod assets;
mod geometry;
mod outline;
mod shadow;
#[cfg(test)]
mod tests;

use assets::CollisionAssets;
use geometry::{cell_in_chunk, merged_rectangles, representable};
use me_app::{App, Plugin, Stage};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::bevy_ecs::{lifecycle::Discard, observer::On};
use me_ecs::tilemap::{CHUNK_CAPACITY, CellCoord, Grid2D, GridLayout2D, Tilemap};
use me_ecs::{Component, Entity, LocalTransform, ParentEntity, ResMut, Resource, World, bevy_ecs};
use me_physics::{ComputedTileColliderChunks2D, TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TileColliderProvider2D, TilemapCollider2D, live_physics_transform_2d};
use outline::Outlines;
use me_render::{ShadowCaster2D, TilemapShadowOutlines2D};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

type ChunkCoord = [i32; 2];
type SolidMask = [bool; CHUNK_CAPACITY];
type Rings = Vec<Vec<[f32; 2]>>;
const EMPTY: SolidMask = [false; CHUNK_CAPACITY];

/// Insert on a Tilemap to derive SolidCell rings independently of its collider mode.
#[derive(Component, Default)]
pub struct TrackSolidCellOutlines2D;

/// The rings owned by one chunk. The revision includes changes to the world transform.
pub struct SolidCellOutlineChunk2D {
    pub revision: u64,
    /// Grid-local vertices, implicitly closed. Outer rings are CCW and holes are CW.
    pub rings: Vec<Vec<[f32; 2]>>,
}

#[derive(Component)]
pub struct SolidCellOutlines2D {
    world_from_grid: Mat4,
    chunks: BTreeMap<ChunkCoord, SolidCellOutlineChunk2D>,
}

impl SolidCellOutlines2D {
    pub fn chunks(&self) -> &BTreeMap<[i32; 2], SolidCellOutlineChunk2D> { &self.chunks }

    /// Transform a local ring to world XY, preserving winding even on a mirrored Grid.
    pub fn world_ring(&self, ring: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let matrix = self.world_from_grid;
        let x = matrix.x_axis.truncate().truncate().as_dvec2();
        let y = matrix.y_axis.truncate().truncate().as_dvec2();
        let mut points: Vec<_> = ring.iter().map(|&[x, y]| matrix.transform_point3(Vec3::new(x, y, 0.0)).truncate().to_array()).collect();
        if x.perp_dot(y) < 0.0 { points.reverse(); }
        points
    }
}

/// Read the last published SolidCell rings for a tracked Tilemap or an outline collider.
/// Call refresh_tilemap_geometry before extraction when no physics sync has run.
pub fn solid_cell_outlines(world: &World, entity: Entity) -> Option<&SolidCellOutlines2D> {
    world.get::<SolidCellOutlines2D>(entity)
}

pub struct TilemapPhysicsPlugin;

impl Plugin for TilemapPhysicsPlugin {
    fn name(&self) -> &'static str { "me.scene.tilemap_physics" }

    fn build(&self, app: &mut App) {
        app.insert_resource(TilePhysicsAssets::default()).insert_resource(TileColliderProvider2D(refresh_tilemap_geometry));
        app.add_systems(Stage::PostUpdate, shadow::refresh_before_extract);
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
    collision_assets: CollisionAssets,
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
    if !has_derived && candidates(world).is_empty() { return; }
    if world.contains_resource::<me_physics::PhysicsWorld2D>() {
        me_physics::sync_bodies_and_colliders_2d(world);
    } else {
        refresh_tilemap_geometry(world);
    }
}

struct SourceChunk {
    revision: u64,
    // Actual GUIDs of cells and the occupied neighbors read by their rules.
    asset_guids: HashSet<AssetGuid>,
    solid: SolidMask,
    representable: bool,
}

impl SourceChunk {
    fn effective(&self) -> SolidMask { if self.representable { self.solid } else { EMPTY } }
}

struct TileCollisionCache {
    grid: Grid2D,
    grid_world: Mat4,
    mode: Option<TileColliderGeometryMode>,
    source_replaced: bool,
    chunks: HashMap<ChunkCoord, SourceChunk>,
    outlines: Option<Outlines>,
}

#[cfg(feature = "physics-2d")]
pub(crate) struct NavigationSolidLayer<'a> {
    geometry: me_ecs::tilemap::GridGeometry2D,
    offset: me_base::Vec2,
    chunks: &'a HashMap<ChunkCoord, SourceChunk>,
}

#[cfg(feature = "physics-2d")]
impl NavigationSolidLayer<'_> {
    pub(crate) fn contains(&self, point: me_base::Vec2) -> bool {
        let point = (point - self.offset).extend(self.geometry.world_z());
        self.geometry.world_to_cell(point).and_then(CellCoord::split).is_some_and(|(chunk, index)| {
            self.chunks.get(&chunk).is_some_and(|source| source.representable && source.solid[usize::from(index)])
        })
    }
}

#[cfg(feature = "physics-2d")]
pub(crate) fn navigation_solid_layers<'a>(world: &'a World, grid: Entity, accepts: impl Fn(Entity, ChunkCoord) -> bool, budget: &mut usize) -> Option<Vec<NavigationSolidLayer<'a>>> {
    let Some(assets) = world.get_resource::<TilePhysicsAssets>() else { return Some(Vec::new()); };
    *budget = budget.checked_sub(assets.layers.len())?;
    Some(assets.layers.iter().filter_map(|(&entity, layer)| {
        if layer.mode.is_none() || world.get::<ParentEntity>(entity)?.0 != grid { return None; }
        let (&chunk, _) = world.get::<ComputedTileColliderChunks2D>(entity)?.chunks.first_key_value()?;
        if !accepts(entity, chunk) { return None; }
        let config = world.get::<TilemapCollider2D>(entity)?;
        if !config.enabled || config.is_sensor || !world.get::<Tilemap>(entity)?.enabled { return None; }
        let geometry = layer.grid.geometry(layer.grid_world).ok()?;
        let [x, y] = config.offset.map(|value| if value.is_finite() { value } else { 0.0 });
        let offset = layer.grid_world.transform_vector3(Vec3::new(x, y, 0.0)).truncate();
        Some(NavigationSolidLayer { geometry, offset, chunks: &layer.chunks })
    }).collect())
}

fn candidates(world: &mut World) -> Vec<(Entity, Option<TileColliderGeometryMode>, bool)> {
    world.query::<(Entity, &Tilemap, Option<&TilemapCollider2D>, Option<&TrackSolidCellOutlines2D>, Option<&ShadowCaster2D>)>()
        .iter(world).filter_map(|(entity, map, config, tracking, caster)| {
            let mode = config.filter(|config| config.enabled).map(|config| config.geometry_mode);
            let outlines = tracking.is_some() || caster.is_some_and(shadow::casts_solid_cells);
            (map.enabled && (mode.is_some() || outlines)).then_some((entity, mode, outlines))
        }).collect()
}

/// Publish active Tilemap geometry from live cell and asset data without advancing the solver.
/// The physics provider also calls this before each synchronization.
pub fn refresh_tilemap_geometry(world: &mut World) {
    if !world.contains_resource::<TilePhysicsAssets>() { return; }
    let candidates = candidates(world);
    let mut active = HashSet::new();
    world.resource_scope(|world, mut assets: me_ecs::Mut<TilePhysicsAssets>| {
        let TilePhysicsAssets { project, dirty, collision_assets, next_shape_revision, layers, .. } = &mut *assets;
        let changed_assets = if candidates.is_empty() { HashSet::new() } else { collision_assets.refresh(project.as_deref(), std::mem::take(dirty)) };
        for (entity, mode, outlines) in candidates {
            let Some((grid, grid_world)) = eligible_grid(world, entity) else { continue };
            let mode = mode.map(|mode| match grid.layout {
                GridLayout2D::Rectangular => mode,
                _ => TileColliderGeometryMode::OutlinePolylines,
            });
            let uses_polylines = mode == Some(TileColliderGeometryMode::OutlinePolylines);
            let outlines = outlines || uses_polylines;
            active.insert(entity);
            let cache = layers.entry(entity).or_insert_with(|| TileCollisionCache {
                grid, grid_world, mode: None, source_replaced: false, chunks: HashMap::new(), outlines: None,
            });
            let mode_changed = cache.mode != mode;
            let transform_changed = cache.grid_world != grid_world;
            cache.mode = mode;
            let map = world.get::<Tilemap>(entity).unwrap();
            let (rectangles, rings) = cache.update(map, grid, grid_world, mode_changed, outlines, collision_assets, &changed_assets);
            let collider_changes = if uses_polylines {
                rings.iter().map(|(coords, rings)| (*coords, rings.clone().map(TileChunkCollisionShape2D::Polylines))).collect()
            } else {
                rectangles
            };
            publish_colliders(world, entity, mode_changed, collider_changes, next_shape_revision);
            publish_outlines(world, entity, grid_world, outlines, transform_changed, rings, next_shape_revision);
            shadow::publish(world, entity, grid, cache.outlines.as_ref());
        }
        layers.retain(|&entity, _| {
            if active.contains(&entity) { return true; }
            if let Ok(mut entity) = world.get_entity_mut(entity) { entity.remove::<(ComputedTileColliderChunks2D, SolidCellOutlines2D, TilemapShadowOutlines2D)>(); }
            false
        });
    });
}

type ChunkChange = (ChunkCoord, Option<TileChunkCollisionShape2D>);
type RingChange = (ChunkCoord, Option<Rings>);

fn advance_revision(revision: &mut u64) -> u64 {
    *revision = revision.checked_add(1).expect("tile geometry revision exhausted");
    *revision
}

fn publish_colliders(world: &mut World, entity: Entity, reset: bool, changes: Vec<ChunkChange>, revision: &mut u64) {
    if !reset && changes.is_empty() { return; }
    let mut entity = world.entity_mut(entity);
    if reset { entity.remove::<ComputedTileColliderChunks2D>(); }
    if changes.is_empty() { return; }
    let mut computed = entity.entry::<ComputedTileColliderChunks2D>().or_default().into_mut();
    for (coords, shape) in changes {
        if let Some(shape) = shape {
            if computed.chunks.get(&coords).is_some_and(|chunk| chunk.shape == shape) { continue; }
            computed.chunks.insert(coords, TileColliderChunk2D { revision: advance_revision(revision), shape });
        } else {
            computed.chunks.remove(&coords);
        }
    }
    let empty = computed.chunks.is_empty();
    if empty { entity.remove::<ComputedTileColliderChunks2D>(); }
}

fn publish_outlines(world: &mut World, entity: Entity, grid_world: Mat4, enabled: bool, transform_changed: bool, changes: Vec<RingChange>, revision: &mut u64) {
    if !enabled {
        if world.get::<SolidCellOutlines2D>(entity).is_some() { world.entity_mut(entity).remove::<SolidCellOutlines2D>(); }
        return;
    }
    if !transform_changed && changes.is_empty() { return; }
    let mut entity = world.entity_mut(entity);
    let mut computed = entity.entry::<SolidCellOutlines2D>().or_insert_with(|| SolidCellOutlines2D { world_from_grid: grid_world, chunks: BTreeMap::new() }).into_mut();
    if transform_changed {
        computed.world_from_grid = grid_world;
        let world_revision = advance_revision(revision);
        for chunk in computed.chunks.values_mut() { chunk.revision = world_revision; }
    }
    for (coords, rings) in changes {
        if let Some(rings) = rings {
            if computed.chunks.get(&coords).is_some_and(|chunk| chunk.rings == rings) { continue; }
            computed.chunks.insert(coords, SolidCellOutlineChunk2D { revision: advance_revision(revision), rings });
        } else {
            computed.chunks.remove(&coords);
        }
    }
    if computed.chunks.is_empty() { entity.remove::<SolidCellOutlines2D>(); }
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
        &mut self, map: &Tilemap, grid: Grid2D, grid_world: Mat4, mode_changed: bool, need_outlines: bool, assets: &CollisionAssets,
        changed_assets: &HashSet<AssetGuid>,
    ) -> (Vec<ChunkChange>, Vec<RingChange>) {
        let geometry = grid.geometry(grid_world).expect("validated live grid");
        let local_geometry = grid.geometry(Mat4::IDENTITY).expect("validated grid size");
        let cell_size_changed = self.grid != grid;
        let layout_changed = self.grid.layout != grid.layout;
        let grid_changed = cell_size_changed || self.grid_world != grid_world;
        let source_replaced = std::mem::take(&mut self.source_replaced);
        self.grid = grid;
        self.grid_world = grid_world;
        let merged = self.mode == Some(TileColliderGeometryMode::MergedRects);
        let previous_owners: Vec<_> = if layout_changed {
            self.outlines.take().map_or_else(Vec::new, |outlines| outlines.owners().collect())
        } else { Vec::new() };
        let initial_outlines = need_outlines && self.outlines.is_none();
        let mut dirty_rects = BTreeSet::new();
        let mut changed_cells = Vec::new();
        let mut mark = |coords, before: SolidMask, after: SolidMask| {
            if before == after { return; }
            if merged { dirty_rects.insert(coords); }
            if need_outlines && !initial_outlines {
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
                revision: 0, asset_guids: HashSet::new(), solid: EMPTY, representable: true,
            });
            let resolve = source_replaced || cached.revision != chunk.revision() || !cached.asset_guids.is_disjoint(changed_assets);
            if !resolve && !grid_changed { continue; }
            let before = cached.effective();
            if resolve {
                cached.revision = chunk.revision();
                cached.asset_guids.clear();
                cached.solid = EMPTY;
                for (index, tile) in chunk.cells() {
                    cached.asset_guids.insert(tile.tile_guid);
                    let cell = cell_in_chunk(coords, usize::from(index));
                    cached.solid[usize::from(index)] = assets.solid_at(tile, cell, |neighbor| {
                        let guid = map.tile_at(neighbor)?.tile_guid;
                        cached.asset_guids.insert(guid);
                        Some(guid)
                    });
                }
            }
            cached.representable = representable(coords, &cached.solid, geometry) && representable(coords, &cached.solid, local_geometry);
            mark(coords, before, cached.effective());
        }
        let mut ring_changes = Vec::new();
        if need_outlines {
            let chunks = &self.chunks;
            if initial_outlines {
                changed_cells.extend(chunks.iter().filter(|(_, chunk)| chunk.representable).flat_map(|(&coords, chunk)| {
                    chunk.solid.iter().enumerate().filter(|&(_, &solid)| solid).map(move |(i, _)| cell_in_chunk(coords, i))
                }));
            }
            let outlines = self.outlines.get_or_insert_with(Outlines::default);
            let mut dirty = outlines.update(&changed_cells, grid.layout, |cell: CellCoord| {
                cell.split().and_then(|(coords, index)| {
                    chunks.get(&coords).map(|chunk| chunk.representable && chunk.solid[usize::from(index)])
                }).unwrap_or(false)
            });
            dirty.extend(previous_owners);
            if cell_size_changed || mode_changed && self.mode == Some(TileColliderGeometryMode::OutlinePolylines) { dirty.extend(outlines.owners()); }
            ring_changes.extend(dirty.into_iter().map(|owner| (owner, outlines.rings(owner, grid))));
        } else {
            self.outlines = None;
        }
        if merged && (cell_size_changed || mode_changed) {
            dirty_rects.extend(self.chunks.keys().copied());
        }
        let rect_changes = dirty_rects.into_iter().map(|coords| {
            let shape = self.chunks.get(&coords).filter(|chunk| chunk.representable && chunk.solid.contains(&true))
                .map(|chunk| merged_rectangles(coords, chunk.solid, grid));
            (coords, shape)
        }).collect();
        (rect_changes, ring_changes)
    }
}
