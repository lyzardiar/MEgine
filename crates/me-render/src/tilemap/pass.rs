//! Persistent chunk geometry and per-camera world-stream selection.

use super::{ExtractedChunk, ExtractedTilemaps, TileAssetRef, TilemapSceneInstance};
use crate::sprite_pass::{ExtractedSprite, SpriteTexture, World2dDrawKind, World2dOrder, append_extracted_sprites};
use crate::frame_2d::World2dDraw;
use crate::lighting_frame_2d::{LightingPlan2D, LitQuadRange, rank_bit};
use crate::sprite_assets::SpriteSampling;
use crate::frame_camera::FrameProjection;
use crate::tile_assets::{ReadyTile, tile_tint};
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::Entity;
use me_ecs::tilemap::{CellCoord, GridGeometry2D, TileRef};
use me_gpu::{BindlessTextureTable, GpuDevice, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadSource, QuadBlend};
use std::collections::{HashMap, HashSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TilemapStats {
    pub visible_chunks: usize,
    pub culled_chunks: usize,
    pub uploaded_chunks: usize,
    pub quads: usize,
    pub batches: usize,
    /// Samples of submitted Tile quads by their actual asset origin.
    pub sampling: TileSamplingStats,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TileSamplingStats {
    pub source: usize,
    pub atlas: usize,
    pub source_fallback: usize,
    pub missing: usize,
}

impl TileSamplingStats {
    fn add(&mut self, other: Self) {
        self.source += other.source;
        self.atlas += other.atlas;
        self.source_fallback += other.source_fallback;
        self.missing += other.missing;
    }
}

/// Runtime content identity for comparing surfaces across frames in the same scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct TileSurfaceRevision {
    pub chunk: u64,
    signature: u64,
}

/// One occupied cell in a live layer. Corners go bottom-left, bottom-right, top-right, top-left.
pub struct TileSurface<'a> {
    pub scene: TilemapSceneInstance,
    /// Generational layer entity, stable within the scene instance.
    pub entity: Entity,
    pub cell: CellCoord,
    pub chunk: [i32; 2],
    pub index: u8,
    pub world_quad: [Vec3; 4],
    pub order: World2dOrder,
    pub tile: &'a TileRef,
    /// The exact Sprite source, UV region and GPU binding. Missing samples use the Editor placeholder.
    pub sample: Option<&'a ReadyTile>,
    /// Layer times Tile asset color, in linear RGBA.
    pub color: [f32; 4],
    pub revision: TileSurfaceRevision,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct ChunkKey {
    scene: TilemapSceneInstance,
    layer: Entity,
    coord: [i32; 2],
    revision: u64,
}
type SamplesByGuid = HashMap<AssetGuid, HashMap<String, Arc<ReadyTile>>>;

#[derive(Default)]
pub(crate) struct TilemapCache {
    blocks: HashMap<ChunkKey, CachedBlock>,
    scene: Option<TilemapSceneInstance>,
    samples: SamplesByGuid,
    sample_revision: u64,
    issues: HashSet<(Entity, Option<[i32; 2]>, String)>,
    new_issues: Vec<String>,
    batches: Vec<WorldBatch>,
}

struct CachedBlock {
    source: Arc<ExtractedChunk>,
    grid: GridGeometry2D,
    grid_entity: Option<Entity>,
    color: [f32; 4],
    samples: Vec<Option<Arc<ReadyTile>>>,
    sample_revision: u64,
    buffer: Option<OrderedQuadBuffer>,
    lit_buffer: Option<(u8, OrderedQuadBuffer)>,
    sampling: TileSamplingStats,
}

enum WorldItem<'a> {
    Tilemap(&'a super::ExtractedTilemap),
    External(usize),
}

enum WorldBatch {
    Stream(Range<usize>, QuadBlend),
    TileBlock(ChunkKey, Option<i32>),
    External(usize),
}

pub(crate) struct WorldStream<'a> {
    pub(crate) gpu: &'a GpuDevice,
    pub(crate) textures: &'a BindlessTextureTable,
    pub(crate) layers: &'a ExtractedTilemaps,
    pub(crate) sprites: &'a [ExtractedSprite],
    pub(crate) sprite_textures: &'a HashMap<(AssetGuid, u32), SpriteTexture>,
    pub(crate) projection: &'a FrameProjection,
    pub(crate) external: &'a [World2dDraw<'a>],
    pub(crate) capture_sources: bool,
    pub(crate) lit_external: &'a HashSet<u64>,
}

impl TilemapCache {
    pub(crate) fn set_sample(&mut self, (guid, path): &TileAssetRef, sample: Option<Arc<ReadyTile>>) {
        if self.samples.get(guid).and_then(|paths| paths.get(path)) == sample.as_ref() { return; }
        if let Some(sample) = sample {
            self.samples.entry(*guid).or_default().insert(path.clone(), sample);
        } else if let Some(paths) = self.samples.get_mut(guid) {
            paths.remove(path);
            if paths.is_empty() { self.samples.remove(guid); }
        }
        self.sample_revision = self.sample_revision.wrapping_add(1);
    }

    pub(crate) fn sync_scene(&mut self, scene: &ExtractedTilemaps) {
        let Some(instance) = scene.scene_instance() else { return };
        if self.scene != Some(instance) {
            self.scene = Some(instance);
            self.blocks.clear();
            self.issues.clear();
            self.new_issues.clear();
        }
        if scene.layers.is_empty() && self.blocks.is_empty() && self.issues.is_empty() { return; }
        let layers: HashMap<_, _> = scene.layers.iter().map(|layer| (layer.entity, layer)).collect();
        self.blocks.retain(|key, block| {
            let [x, y] = key.coord;
            key.scene == instance && layers.get(&key.layer).and_then(|layer| layer.chunks.get(&(y, x)))
                .is_some_and(|live| key.revision == live.revision && Arc::ptr_eq(live, &block.source))
        });
        self.issues.retain(|(entity, coord, issue)| layers.get(entity).is_some_and(|layer| match coord {
            None => layer.issue.as_ref() == Some(issue),
            Some([x, y]) => layer.chunks.contains_key(&(*y, *x)),
        }));
        for layer in &scene.layers {
            if let Some(issue) = &layer.issue { self.report(layer.entity, None, issue); }
        }
    }

    pub(crate) fn take_warnings(&mut self) -> Vec<String> { std::mem::take(&mut self.new_issues) }

    fn report(&mut self, entity: Entity, coord: Option<[i32; 2]>, issue: &str) {
        if self.issues.insert((entity, coord, issue.to_owned())) {
            let location = coord.map_or_else(String::new, |[x, y]| format!(" chunk ({x},{y})"));
            let message = format!("Tilemap {entity:?}{location}: {issue}");
            tracing::warn!("{message}");
            self.new_issues.push(message);
        }
    }

    pub(crate) fn has_visible_layers(scene: &ExtractedTilemaps) -> bool {
        scene.layers.iter().any(|layer| layer.visible && layer.grid.is_some() && !layer.chunks.is_empty())
    }

    pub(crate) fn prepare(&mut self, stream: WorldStream<'_>, quads: &mut Vec<OrderedQuad>, mut lighting: Option<&mut Vec<LitQuadRange>>) -> TilemapStats {
        self.batches.clear();
        quads.clear();
        let mut stats = TilemapStats::default();
        let mut sprites = stream.sprites;
        let view_proj = stream.projection.view_proj();
        let instance = stream.layers.scene_instance();
        let layers = stream.layers.layers.iter().filter(|layer| layer.visible && layer.grid.is_some() && !layer.chunks.is_empty());
        let mut items: Vec<_> = layers.map(|layer| (World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap), WorldItem::Tilemap(layer)))
            .chain(stream.external.iter().enumerate().filter(|(_, draw)| !draw.draw.is_empty()).map(|(index, draw)| (draw.order, WorldItem::External(index)))).collect();
        if !stream.external.is_empty() { items.sort_by_key(|(order, _)| *order); }
        for (order, item) in items {
            let split = sprites.partition_point(|sprite| sprite_order(sprite) < order);
            self.append_sprites(&stream, quads, &sprites[..split], lighting.as_deref_mut());
            sprites = &sprites[split..];
            let layer = match item {
                WorldItem::Tilemap(layer) => layer,
                WorldItem::External(index) => {
                    let external = &stream.external[index];
                    let source = match external.draw {
                        OrderedQuadDraw::Stream(quads) => Some((quads, QuadBlend::Alpha)),
                        OrderedQuadDraw::Additive(quads) => Some((quads, QuadBlend::Additive)),
                        OrderedQuadDraw::Cached(_) => None,
                    };
                    if stream.lit_external.contains(&order.entity_bits()) && let Some(ranges) = lighting.as_deref_mut() && let Some((source, blend)) = source {
                        let start = quads.len();
                        quads.extend_from_slice(source);
                        let range = start..quads.len();
                        ranges.push(LitQuadRange { rank: order.key.0, quads: range.clone() });
                        self.batches.push(WorldBatch::Stream(range, blend));
                    } else { self.batches.push(WorldBatch::External(index)); }
                    continue;
                }
            };
            let grid = layer.grid.expect("world item has valid Grid geometry");
            let instance = instance.expect("extracted Tilemap scene instance");
            for (&(y, x), chunk) in layer.chunks.iter() {
                let key = ChunkKey { scene: instance, layer: layer.entity, coord: [x, y], revision: chunk.revision };
                let [min, max] = chunk.bounds;
                let Some(bounds) = grid.world_rect_corners(min, max) else {
                    self.report(layer.entity, Some([x, y]), "bounds collapsed at draw precision");
                    continue;
                };
                if !intersects_clip(view_proj, bounds) {
                    stats.culled_chunks += 1;
                    continue;
                }
                if let Some((entity, mask)) = &stream.layers.preview_mask
                    && *entity == layer.entity && let Some(hidden) = mask.get(&key.coord)
                {
                    let cells = chunk.cells.iter().filter(|(index, _)| !hidden.contains(index));
                    if let Some((geometry, sampling)) = cell_quads(key.coord, cells.clone(), grid, layer.color, &self.samples) && !geometry.is_empty() {
                        let start = quads.len();
                        stats.visible_chunks += 1;
                        stats.quads += geometry.len();
                        stats.sampling.add(sampling);
                        quads.extend(geometry);
                        if layer.light_mode.is_lit() && layer.color[3] > 0.0 && let Some(ranges) = lighting.as_deref_mut() {
                            for (i, (_, tile)) in cells.enumerate() {
                                if sample_for(&self.samples, tile).is_some() {
                                    ranges.push(LitQuadRange { rank: layer.sort_key.0, quads: start + i..start + i + 1 });
                                }
                            }
                        }
                        self.batches.push(WorldBatch::Stream(start..quads.len(), QuadBlend::Alpha));
                    }
                    continue;
                }
                let block = self.blocks.entry(key).or_insert_with(|| CachedBlock {
                    source: Arc::clone(chunk), grid, grid_entity: layer.grid_entity, color: layer.color, samples: Vec::new(),
                    sample_revision: self.sample_revision, buffer: None, lit_buffer: None, sampling: TileSamplingStats::default(),
                });
                if block.sample_revision != self.sample_revision || block.samples.is_empty() {
                    let current: Vec<_> = chunk.references.keys().map(|(guid, path)| self.samples.get(guid).and_then(|paths| paths.get(path)).cloned()).collect();
                    if block.samples != current {
                        block.samples = current;
                        block.buffer = None;
                        block.lit_buffer = None;
                    }
                    block.sample_revision = self.sample_revision;
                }
                let rebuilt = block.buffer.as_ref().is_none_or(|buffer| !buffer.is_compatible(stream.textures))
                    || block.grid != grid || block.grid_entity != layer.grid_entity || block.color != layer.color;
                if rebuilt {
                    block.grid = grid;
                    block.grid_entity = layer.grid_entity;
                    block.color = layer.color;
                    let (mut geometry, sampling) = chunk_quads([x, y], chunk, grid, layer.color, &self.samples).unwrap_or_default();
                    tag_cell_quads(&mut geometry, chunk, &self.samples, layer.entity, None);
                    block.lit_buffer = None;
                    // An empty compatible buffer remembers a failed build.
                    block.buffer = Some(OrderedQuadBuffer::upload(stream.gpu, stream.textures, &geometry));
                    block.sampling = sampling;
                    if !geometry.is_empty() { stats.uploaded_chunks += 1; }
                }
                let buffer = block.buffer.as_ref().expect("cached Tilemap buffer initialized");
                if buffer.is_empty() {
                    self.report(layer.entity, Some([x, y]), "cell collapsed at draw precision");
                    continue;
                }
                self.issues.retain(|(entity, coord, _)| (*entity, *coord) != (layer.entity, Some([x, y])));
                stats.visible_chunks += 1;
                stats.quads += buffer.len();
                stats.batches += buffer.batches();
                stats.sampling.add(block.sampling);
                let rank = (lighting.is_some() && layer.light_mode.is_lit() && layer.color[3] > 0.0 && block.sampling.missing < buffer.len()).then_some(layer.sort_key.0);
                self.batches.push(WorldBatch::TileBlock(key, rank));
            }
        }
        self.append_sprites(&stream, quads, sprites, lighting);
        stats
    }

    fn append_sprites(&mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, sprites: &[ExtractedSprite], lighting: Option<&mut Vec<LitQuadRange>>) {
        let start = quads.len();
        append_extracted_sprites(sprites, stream.sprite_textures, quads, stream.projection.grid, stream.capture_sources, lighting.map(|ranges| (stream.projection.view_proj(), ranges)));
        if quads.len() > start { self.batches.push(WorldBatch::Stream(start..quads.len(), QuadBlend::Alpha)); }
    }

    pub(crate) fn lit_layers(&self) -> u8 {
        self.batches.iter().fold(0, |bits, batch| match batch {
            WorldBatch::TileBlock(_, Some(rank)) => bits | rank_bit(*rank),
            _ => bits,
        })
    }

    /// Keep the original persistent geometry for unlit viewports. A visible block caches
    /// at most one additional GPU buffer, keyed by the physical slice selected this frame.
    pub(crate) fn prepare_lit_blocks(&mut self, gpu: &GpuDevice, textures: &BindlessTextureTable, plan: &LightingPlan2D) -> usize {
        let mut uploaded = 0;
        for batch in &self.batches {
            let WorldBatch::TileBlock(key, Some(rank)) = batch else { continue; };
            let Some(slice) = plan.slice(*rank) else { continue; };
            let block = self.blocks.get_mut(key).expect("prepared Tilemap block");
            if block.lit_buffer.as_ref().is_some_and(|(previous, _)| *previous == slice) { continue; }
            let (mut geometry, _) = chunk_quads(key.coord, &block.source, block.grid, block.color, &self.samples).unwrap_or_default();
            tag_cell_quads(&mut geometry, &block.source, &self.samples, key.layer, Some(slice));
            block.lit_buffer = Some((slice, OrderedQuadBuffer::upload(gpu, textures, &geometry)));
            uploaded += 1;
        }
        uploaded
    }

    pub(crate) fn draws<'a>(&'a self, quads: &'a [OrderedQuad], external: &[World2dDraw<'a>], plan: &LightingPlan2D) -> Vec<OrderedQuadDraw<'a>> {
        self.batches.iter().map(|batch| match batch {
            WorldBatch::Stream(range, blend) => OrderedQuadDraw::stream(&quads[range.clone()], *blend),
            WorldBatch::TileBlock(key, rank) => {
                let block = &self.blocks[key];
                let lit = rank.and_then(|rank| plan.slice(rank)).and_then(|slice| block.lit_buffer.as_ref().filter(|(cached, _)| *cached == slice));
                OrderedQuadDraw::Cached(lit.map_or_else(|| block.buffer.as_ref().expect("prepared Tilemap buffer"), |(_, buffer)| buffer))
            }
            WorldBatch::External(index) => external[*index].draw,
        }).collect()
    }

    pub(crate) fn visit_surfaces(&self, tilemaps: &ExtractedTilemaps, mut visit: impl FnMut(TileSurface<'_>)) {
        let Some(scene) = tilemaps.scene_instance() else { return };
        for layer in tilemaps.layers.iter().filter(|layer| layer.visible) {
            let Some(grid) = layer.grid else { continue };
            let order = World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap);
            for (&(y, x), chunk) in layer.chunks.iter() {
                for (index, tile) in &chunk.cells {
                    let Some((cell, world_quad, _)) = cell_quad([x, y], *index, grid) else { continue };
                    let sample = sample_for(&self.samples, tile);
                    let color = sample.map_or([1.0, 0.0, 1.0, 1.0], |sample| std::array::from_fn(|channel| layer.color[channel] * sample.tint[channel]));
                    let mut surface = TileSurface { scene, entity: layer.entity, cell, chunk: [x, y], index: *index, world_quad, order, tile,
                        sample, color, revision: TileSurfaceRevision { chunk: chunk.revision, signature: 0 } };
                    surface.revision.signature = surface_signature(&surface, layer.grid_entity);
                    visit(surface);
                }
            }
        }
    }
}

fn sprite_order(sprite: &ExtractedSprite) -> World2dOrder {
    World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite)
}

fn intersects_clip(view_proj: Mat4, corners: [Vec3; 4]) -> bool {
    let clip = corners.map(|point| view_proj * point.extend(1.0));
    if clip.iter().any(|point| !point.is_finite()) { return false; }
    !clip.iter().all(|p| p.x < -p.w) && !clip.iter().all(|p| p.x > p.w)
        && !clip.iter().all(|p| p.y < -p.w) && !clip.iter().all(|p| p.y > p.w)
        && !clip.iter().all(|p| p.z < 0.0) && !clip.iter().all(|p| p.z > p.w)
}

fn sample_for<'a>(samples: &'a SamplesByGuid, tile: &TileRef) -> Option<&'a ReadyTile> {
    samples.get(&tile.tile_guid)?.get(&tile.tile_path).map(Arc::as_ref)
}

fn cell_quad(coord: [i32; 2], index: u8, grid: GridGeometry2D) -> Option<(CellCoord, [Vec3; 4], [[f32; 3]; 2])> {
    let cell = CellCoord::from_chunk_index(coord, index)?;
    let corners = grid.cell_world_corners(cell)?;
    let axes = [corners[2] - corners[3], corners[0] - corners[3]];
    axes.iter().all(|axis| axis.is_finite()).then(|| (cell, corners, axes.map(|axis| axis.to_array())))
}

fn tag_cell_quads(quads: &mut [OrderedQuad], chunk: &ExtractedChunk, samples: &SamplesByGuid, entity: Entity, slice: Option<u8>) {
    for (quad, (_, tile)) in quads.iter_mut().zip(&chunk.cells) {
        let sprite = sample_for(samples, tile).map(|sample| sample.sprite);
        if let Some(slice) = slice && sprite.is_some() { *quad = quad.with_light_slice(slice); }
        *quad = quad.with_debug_source(OrderedQuadSource { entity_bits: entity.to_bits(), sprite_guid: sprite.map(|key| key.guid),
            sprite_slice_id: sprite.map_or(0, |key| key.slice_id), sprite_sort_key: None });
    }
}

fn chunk_quads(coord: [i32; 2], chunk: &ExtractedChunk, grid: GridGeometry2D, color: [f32; 4], samples: &SamplesByGuid) -> Option<(Vec<OrderedQuad>, TileSamplingStats)> {
    cell_quads(coord, chunk.cells.iter(), grid, color, samples)
}

fn cell_quads<'a>(coord: [i32; 2], cells: impl Iterator<Item = &'a (u8, TileRef)>, grid: GridGeometry2D, color: [f32; 4], samples: &SamplesByGuid) -> Option<(Vec<OrderedQuad>, TileSamplingStats)> {
    let mut stats = TileSamplingStats::default();
    let quads = cells.map(|(index, tile)| {
        let (_, corners, axes) = cell_quad(coord, *index, grid)?;
        let origin = corners[3].to_array();
        let Some(sample) = sample_for(samples, tile) else {
            stats.missing += 1;
            return Some(OrderedQuad::world_solid(origin, axes, [1.0, 0.0, 1.0, 1.0]));
        };
        match &sample.sampling {
            SpriteSampling::Source { .. } => stats.source += 1,
            SpriteSampling::Atlas(_) => stats.atlas += 1,
            SpriteSampling::SourceFallback { .. } => stats.source_fallback += 1,
        }
        let texture = sample.texture;
        let tint = tile_tint(color, sample.tint);
        let quad = OrderedQuad::world_sprite(origin, axes, texture.uv_rect(), tint, texture.texture, texture.filter);
        let region = texture.source_rect();
        Some(texture.isolate_sampling(quad, region, region))
    }).collect::<Option<_>>()?;
    Some((quads, stats))
}

fn surface_signature(surface: &TileSurface<'_>, grid: Option<Entity>) -> u64 {
    let mut hash = DefaultHasher::new();
    grid.hash(&mut hash);
    surface.order.hash(&mut hash);
    surface.tile.tile_guid.hash(&mut hash);
    surface.tile.tile_path.hash(&mut hash);
    surface.world_quad.map(|point| point.to_array().map(f32::to_bits)).hash(&mut hash);
    surface.color.map(f32::to_bits).hash(&mut hash);
    if let Some(sample) = surface.sample {
        sample.sprite.hash(&mut hash);
        sample.sampling.hash(&mut hash);
        sample.texture.rect_px.hash(&mut hash);
        sample.texture.texture_size.hash(&mut hash);
        (sample.texture.filter as u32).hash(&mut hash);
        sample.gpu.hash(&mut hash);
    }
    hash.finish()
}

#[cfg(test)]
mod tests;
