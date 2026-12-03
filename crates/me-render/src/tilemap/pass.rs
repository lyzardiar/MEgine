//! Persistent chunk geometry and per-camera world-stream selection.

mod animation;
pub use animation::TilemapChunkStats;
use animation::{AnimatedCell, AnimationIssues, ChunkSamples};
use super::{ExtractedChunk, ExtractedTilemap, ExtractedTilemaps, TileAnimationClock, TileAssetRef, TilemapSceneInstance};
use crate::sprite_pass::{ExtractedSprite, SpriteQuadLighting, SpriteTexture, World2dDrawKind, World2dOrder, append_extracted_sprites};
use crate::frame_2d::{World2dDraw, sprite_normals};
use crate::lighting_frame_2d::{LightingPlan2D, LitQuadRange, rank_bit};
use crate::sprite_assets::SpriteSampling;
use crate::frame_camera::FrameProjection;
use crate::tile_assets::{ReadyTile, ReadyTileAnimation, RuleTileGroups, RuleTileState, TileAssetState, TileCellStatus, tile_tint};
use me_asset::QuadTransform2D;
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::Entity;
use me_ecs::tilemap::{CellCoord, GridGeometry2D, TileRef, rule_neighbors_with};
use me_gpu::{BindlessTextureTable, GpuDevice, OrderedPrimitive, OrderedQuad, OrderedQuadBuffer, OrderedQuadDraw, OrderedQuadSource, QuadBlend};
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
    fn count(&mut self, sample: Option<&ReadyTile>) {
        match sample.map(|sample| &sample.sampling) {
            Some(SpriteSampling::Source { .. }) => self.source += 1,
            Some(SpriteSampling::Atlas(_)) => self.atlas += 1,
            Some(SpriteSampling::SourceFallback { .. }) => self.source_fallback += 1,
            None => self.missing += 1,
        }
    }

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
    pub transform: QuadTransform2D,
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
type AssetsByGuid<T> = HashMap<AssetGuid, HashMap<String, Arc<T>>>;

#[derive(Clone, Default)]
struct TileSamples {
    static_tiles: AssetsByGuid<ReadyTile>,
    animations: AssetsByGuid<ReadyTileAnimation>,
    rules: AssetsByGuid<RuleTileState>,
    groups: RuleTileGroups,
}

#[derive(Clone, Default)]
struct CellSample {
    sample: Option<Arc<ReadyTile>>,
    transform: QuadTransform2D,
}

impl CellSample {
    fn same_geometry(&self, other: &Self) -> bool {
        self.transform == other.transform && match (&self.sample, &other.sample) {
            (Some(a), Some(b)) => a.sprite == b.sprite && a.tint == b.tint && a.texture == b.texture && a.normal == b.normal && a.gpu == b.gpu,
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Default)]
struct RuleIssues {
    reported: HashSet<(AssetGuid, Option<u32>, bool, u64, String)>,
    pending: Vec<String>,
}

impl RuleIssues {
    fn prune(&mut self, rules: &AssetsByGuid<RuleTileState>) {
        self.reported.retain(|(guid, id, is_override, generation, message)| rules.get(guid).is_some_and(|paths| paths.values().any(|state| {
            state.fault_generations.get(&(*id, *is_override)) == Some(generation)
                && state.output_failure(*guid, *id, *is_override).as_ref() == Some(message)
        })));
    }

    fn report(&mut self, tile: &TileRef, state: &RuleTileState, id: Option<u32>, is_override: bool) {
        let Some(&generation) = state.fault_generations.get(&(id, is_override)) else { return; };
        let Some(message) = state.output_failure(tile.tile_guid, id, is_override) else { return; };
        if self.reported.insert((tile.tile_guid, id, is_override, generation, message.clone())) {
            tracing::warn!("{message}");
            self.pending.push(message);
        }
    }
}

#[derive(Default)]
pub(crate) struct TilemapCache {
    blocks: HashMap<ChunkKey, CachedBlock>,
    scene: Option<TilemapSceneInstance>,
    samples: TileSamples,
    rule_issues: RuleIssues,
    animation_issues: AnimationIssues,
    issues: HashSet<(Entity, Option<[i32; 2]>, String)>,
    new_issues: Vec<String>,
    batches: Vec<WorldBatch>,
    primitives: Vec<OrderedPrimitive>,
    mask_receivers: HashMap<Entity, crate::SpriteMaskInteraction>,
    lit_normal_layers: u8,
    pub(crate) chunk_stats: Vec<TilemapChunkStats>,
}

struct CachedBlock {
    source: Arc<ExtractedChunk>,
    grid: GridGeometry2D,
    grid_entity: Option<Entity>,
    color: [f32; 4],
    samples: Vec<CellSample>,
    animated: Vec<AnimatedCell>,
    has_multi_frame: bool,
    clock: Option<TileAnimationClock>,
    own_assets: HashSet<AssetGuid>,
    neighbor_assets: HashSet<AssetGuid>,
    samples_dirty: bool,
    buffer: Option<OrderedQuadBuffer>,
    lit_buffer: Option<(u8, OrderedQuadBuffer)>,
    sampling: TileSamplingStats,
    has_normal: bool,
}

enum WorldItem<'a> {
    Tilemap(&'a super::ExtractedTilemap),
    External(usize),
}

enum WorldBatch {
    Stream(Range<usize>, QuadBlend, Option<crate::sprite_mask::MaskDraw>),
    Triangles(Range<usize>, Option<i32>, Option<crate::sprite_mask::MaskDraw>),
    TileBlock(ChunkKey, Option<i32>, usize),
    External(usize),
}

pub(crate) struct WorldStream<'a> {
    pub(crate) gpu: &'a GpuDevice,
    pub(crate) textures: &'a BindlessTextureTable,
    pub(crate) layers: &'a ExtractedTilemaps,
    pub(crate) sprites: &'a [ExtractedSprite],
    pub(crate) sorting_groups: &'a crate::SortingGroups2D,
    pub(crate) sprite_textures: &'a HashMap<(AssetGuid, u32), SpriteTexture>,
    pub(crate) sprite_normals: &'a HashMap<(AssetGuid, u32), SpriteTexture>,
    pub(crate) projection: &'a FrameProjection,
    pub(crate) external: &'a [World2dDraw<'a>],
    pub(crate) capture_sources: bool,
    pub(crate) lit_external: &'a HashSet<u64>,
}

impl TilemapCache {
    pub(crate) fn freeze_bindings(&self) -> Self { Self { samples: self.samples.clone(), ..Default::default() } }

    pub(crate) fn set_mask_receivers(&mut self, receivers: &HashMap<Entity, crate::SpriteMaskInteraction>) { self.mask_receivers.clone_from(receivers); }

    fn mask_draw(&self, sprite: &ExtractedSprite) -> Option<crate::sprite_mask::MaskDraw> {
        Some(crate::sprite_mask::MaskDraw::new(sprite.sort_key, *self.mask_receivers.get(&sprite.entity)?))
    }
    pub(crate) fn set_sample(&mut self, (guid, path): &TileAssetRef, sample: Option<Arc<ReadyTile>>) {
        if set_asset(&mut self.samples.static_tiles, *guid, path, sample) {
            self.invalidate_samples(*guid, false);
        }
    }

    pub(crate) fn set_rule(&mut self, (guid, path): &TileAssetRef, rule: Option<Arc<RuleTileState>>) {
        let previous = self.samples.rules.get(guid).and_then(|paths| paths.get(path));
        let neighborhood = match (previous, &rule) {
            (Some(old), Some(new)) => old.base.0 != new.base.0 || old.asset != new.asset,
            (None, None) => false,
            _ => true,
        };
        if set_asset(&mut self.samples.rules, *guid, path, rule) {
            self.invalidate_samples(*guid, neighborhood);
            self.rule_issues.prune(&self.samples.rules);
        }
    }

    pub(crate) fn set_groups(&mut self, groups: &RuleTileGroups) {
        if &self.samples.groups != groups {
            let changed: HashSet<_> = self.samples.groups.changed_guids(groups).collect();
            for block in self.blocks.values_mut() {
                block.samples_dirty |= !block.own_assets.is_disjoint(&changed) || !block.neighbor_assets.is_disjoint(&changed);
            }
            self.samples.groups.clone_from(groups);
        }
    }

    fn invalidate_samples(&mut self, guid: AssetGuid, neighborhood: bool) {
        for block in self.blocks.values_mut() {
            block.samples_dirty |= block.own_assets.contains(&guid) || neighborhood && block.neighbor_assets.contains(&guid);
        }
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

    pub(crate) fn take_warnings(&mut self) -> Vec<String> {
        self.new_issues.append(&mut self.rule_issues.pending);
        self.new_issues.append(&mut self.animation_issues.pending);
        std::mem::take(&mut self.new_issues)
    }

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
        self.primitives.clear();
        self.lit_normal_layers = 0;
        quads.clear();
        let mut stats = TilemapStats::default();
        let mut sprites = stream.sprites;
        let view_proj = stream.projection.view_proj();
        let instance = stream.layers.scene_instance();
        let layers = stream.layers.layers.iter().filter(|layer| layer.visible && layer.grid.is_some() && !layer.chunks.is_empty() && stream.sorting_groups.includes(layer.entity));
        let mut items: Vec<_> = layers.map(|layer| (World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap), WorldItem::Tilemap(layer)))
            .chain(stream.external.iter().enumerate().filter(|(_, draw)| !draw.draw.is_empty() && stream.sorting_groups.includes(Entity::from_bits(draw.order.entity_bits()))).map(|(index, draw)| (draw.order, WorldItem::External(index)))).collect();
        if !stream.external.is_empty() || !stream.sorting_groups.is_empty() { items.sort_by(|(a, _), (b, _)| stream.sorting_groups.compare(*a, *b)); }
        for (order, item) in items {
            let split = sprites.partition_point(|sprite| stream.sorting_groups.compare(sprite_order(sprite), order).is_lt());
            self.append_sprites(&stream, quads, &sprites[..split], lighting.as_deref_mut());
            sprites = &sprites[split..];
            let layer = match item {
                WorldItem::Tilemap(layer) => layer,
                WorldItem::External(index) => {
                    let external = &stream.external[index];
                    let source = match external.draw {
                        OrderedQuadDraw::Stream(quads) => Some((quads, QuadBlend::Alpha)),
                        OrderedQuadDraw::Additive(quads) => Some((quads, QuadBlend::Additive)),
                        OrderedQuadDraw::Cached(_) | OrderedQuadDraw::Primitives { .. } => None,
                    };
                    if let Some(ranges) = lighting.as_deref_mut() && let Some((source, blend)) = source
                        && external.light_mode.map_or_else(|| stream.lit_external.contains(&order.entity_bits()), |mode| mode.is_lit())
                    {
                        let start = quads.len();
                        quads.extend_from_slice(source);
                        let range = start..quads.len();
                        ranges.push(LitQuadRange { rank: stream.sorting_groups.root_layer_rank(order), quads: range.clone() });
                        self.batches.push(WorldBatch::Stream(range, blend, None));
                    } else { self.batches.push(WorldBatch::External(index)); }
                    continue;
                }
            };
            let grid = layer.grid.expect("world item has valid Grid geometry");
            let instance = instance.expect("extracted Tilemap scene instance");
            for (&(y, x), chunk) in layer.chunks.iter() {
                let key = ChunkKey { scene: instance, layer: layer.entity, coord: [x, y], revision: chunk.revision };
                let stats_index = self.chunk_stats.len();
                self.chunk_stats.push(TilemapChunkStats::inactive(layer.entity, key.coord));
                let [min, max] = chunk.bounds;
                let Some(bounds) = grid.world_rect_corners(min, max) else {
                    self.report(layer.entity, Some([x, y]), "bounds collapsed at draw precision");
                    continue;
                };
                if !intersects_clip(view_proj, bounds) {
                    stats.culled_chunks += 1;
                    continue;
                }
                let chunk_stats = &mut self.chunk_stats[stats_index];
                chunk_stats.visible = true;
                let mut samples = ChunkSamples { assets: &self.samples, clock: stream.layers.animation_clock,
                    rules: &mut self.rule_issues, animations: &mut self.animation_issues, stats: chunk_stats };
                if let Some((entity, mask)) = &stream.layers.preview_mask
                    && *entity == layer.entity && let Some(hidden) = mask.get(&key.coord)
                {
                    let cells: Vec<_> = chunk.cells.iter().filter(|(index, _)| !hidden.contains(index))
                        .map(|(index, tile)| (*index, samples.visible_cell(layer, key, *index, tile))).collect();
                    if !cells.is_empty() { chunk_stats.geometry_builds += 1; }
                    if let Some((geometry, sampling)) = cell_quads(key.coord, cells.iter().map(|(index, sample)| (*index, sample)), grid, layer.color) && !geometry.is_empty() {
                        let start = quads.len();
                        stats.visible_chunks += 1;
                        stats.quads += geometry.len();
                        stats.sampling.add(sampling);
                        quads.extend(geometry);
                        if layer.light_mode.is_lit() && layer.color[3] > 0.0 && let Some(ranges) = lighting.as_deref_mut() {
                            for (i, (_, sample)) in cells.iter().enumerate() {
                                if sample.sample.is_some() {
                                    ranges.push(LitQuadRange { rank: stream.sorting_groups.root_layer_rank(order), quads: start + i..start + i + 1 });
                                }
                            }
                        }
                        self.batches.push(WorldBatch::Stream(start..quads.len(), QuadBlend::Alpha, None));
                    }
                    continue;
                }
                let block = self.blocks.entry(key).or_insert_with(|| CachedBlock {
                    source: Arc::clone(chunk), grid, grid_entity: layer.grid_entity, color: layer.color, samples: Vec::new(),
                    animated: Vec::new(), has_multi_frame: false, clock: None,
                    own_assets: HashSet::new(), neighbor_assets: HashSet::new(), samples_dirty: true,
                    buffer: None, lit_buffer: None, sampling: TileSamplingStats::default(), has_normal: false,
                });
                block.refresh_samples(key, layer, &mut samples);
                let rebuilt = block.buffer.as_ref().is_none_or(|buffer| !buffer.is_compatible(stream.textures))
                    || block.grid != grid || block.grid_entity != layer.grid_entity || block.color != layer.color;
                if rebuilt {
                    block.grid = grid;
                    block.grid_entity = layer.grid_entity;
                    block.color = layer.color;
                    let (mut geometry, sampling) = chunk_quads([x, y], chunk, grid, layer.color, &block.samples).unwrap_or_default();
                    tag_cell_quads(&mut geometry, &block.samples, layer.entity, None);
                    block.lit_buffer = None;
                    // An empty compatible buffer remembers a failed build.
                    block.buffer = Some(OrderedQuadBuffer::upload(stream.gpu, stream.textures, &geometry));
                    block.sampling = sampling;
                    chunk_stats.geometry_builds += 1;
                    stats.uploaded_chunks += usize::from(chunk_stats.uploaded(geometry.len()));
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
                let rank = (lighting.is_some() && layer.light_mode.is_lit() && layer.color[3] > 0.0 && block.sampling.missing < buffer.len()).then(|| stream.sorting_groups.root_layer_rank(order));
                if let Some(rank) = rank && block.has_normal && self.lit_normal_layers & rank_bit(rank) == 0
                    && block.source.cells.iter().zip(&block.samples).any(|((index, _), cell)| {
                        let Some(sample) = cell.sample.as_deref().filter(|sample| sample.normal.is_some()) else { return false; };
                        let coord = CellCoord::from_chunk_index(key.coord, *index).expect("validated Tilemap coordinate");
                        tile_quad(grid, coord, layer.color, Some(sample), cell.transform)
                            .map(|quad| apply_cell_normal(quad, Some(sample)))
                            .is_some_and(|quad| sprite_normals::visible(&quad, stream.textures, view_proj))
                    })
                {
                    self.lit_normal_layers |= rank_bit(rank);
                }
                self.batches.push(WorldBatch::TileBlock(key, rank, stats_index));
            }
        }
        self.append_sprites(&stream, quads, sprites, lighting);
        stats
    }

    fn append_sprites(&mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, mut sprites: &[ExtractedSprite], mut lighting: Option<&mut Vec<LitQuadRange>>) {
        let has_receivers = !self.mask_receivers.is_empty();
        while let Some(index) = sprites.iter().position(|sprite| sprite.skin.is_some() || has_receivers && self.mask_receivers.contains_key(&sprite.entity)) {
            self.append_sprite_quads(stream, quads, &sprites[..index], lighting.as_deref_mut(), None);
            let sprite = &sprites[index];
            let mask = self.mask_draw(sprite);
            if let Some(skin) = sprite.texture(stream.sprite_textures).and_then(|texture| sprite.evaluate_skin(texture)) {
                let start = self.primitives.len();
                skin.append_primitives(sprite, stream.projection.view_proj(), stream.capture_sources, &mut self.primitives);
                if self.primitives.len() > start {
                    let rank = (lighting.is_some() && sprite.light_mode.is_lit() && sprite.color[3] > 0.0).then(|| stream.sorting_groups.root_layer_rank(sprite_order(sprite)));
                    self.batches.push(WorldBatch::Triangles(start..self.primitives.len(), rank, mask));
                }
            } else {
                self.append_sprite_quads(stream, quads, &sprites[index..=index], lighting.as_deref_mut(), mask);
            }
            sprites = &sprites[index + 1..];
        }
        self.append_sprite_quads(stream, quads, sprites, lighting, None);
    }

    fn append_sprite_quads(&mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, sprites: &[ExtractedSprite], lighting: Option<&mut Vec<LitQuadRange>>,
        mask: Option<crate::sprite_mask::MaskDraw>,
    ) {
        let start = quads.len();
        append_extracted_sprites(sprites, stream.sprite_textures, quads, stream.projection.grid, stream.capture_sources,
            lighting.map(|ranges| SpriteQuadLighting { view_proj: stream.projection.view_proj(), ranges, normals: stream.sprite_normals, sorting_groups: Some(stream.sorting_groups) }));
        if quads.len() > start { self.batches.push(WorldBatch::Stream(start..quads.len(), QuadBlend::Alpha, mask)); }
    }

    pub(crate) fn lit_layers(&self) -> u8 {
        self.batches.iter().fold(0, |bits, batch| match batch {
            WorldBatch::TileBlock(_, Some(rank), _) | WorldBatch::Triangles(_, Some(rank), _) => bits | rank_bit(*rank),
            _ => bits,
        })
    }

    pub(crate) fn lit_normal_layers(&self) -> u8 { self.lit_normal_layers }

    /// Keep the original persistent geometry for unlit viewports. A visible block caches
    /// at most one additional GPU buffer, keyed by the physical slice selected this frame.
    pub(crate) fn prepare_lit_blocks(&mut self, gpu: &GpuDevice, textures: &BindlessTextureTable, plan: &LightingPlan2D) -> usize {
        let mut uploaded = 0;
        for batch in &self.batches {
            let WorldBatch::TileBlock(key, Some(rank), index) = batch else { continue; };
            let Some(slice) = plan.slice(*rank) else { continue; };
            let block = self.blocks.get_mut(key).expect("prepared Tilemap block");
            if block.lit_buffer.as_ref().is_some_and(|(previous, buffer)| *previous == slice && buffer.is_compatible(textures)) { continue; }
            let (mut geometry, _) = chunk_quads(key.coord, &block.source, block.grid, block.color, &block.samples).unwrap_or_default();
            tag_cell_quads(&mut geometry, &block.samples, key.layer, Some(slice));
            block.lit_buffer = Some((slice, OrderedQuadBuffer::upload(gpu, textures, &geometry)));
            let stats = &mut self.chunk_stats[*index];
            stats.geometry_builds += 1;
            uploaded += usize::from(stats.uploaded(geometry.len()));
        }
        uploaded
    }

    pub(crate) fn draws<'a>(&'a self, quads: &'a [OrderedQuad], external: &[World2dDraw<'a>], plan: &LightingPlan2D) -> Vec<OrderedQuadDraw<'a>> {
        self.batches.iter().map(|batch| match batch {
            WorldBatch::Stream(range, blend, _) => OrderedQuadDraw::stream(&quads[range.clone()], *blend),
            WorldBatch::Triangles(range, rank, _) => OrderedQuadDraw::Primitives { primitives: &self.primitives[range.clone()], light_slice: rank.and_then(|rank| plan.slice(rank)) },
            WorldBatch::TileBlock(key, rank, _) => {
                let block = &self.blocks[key];
                let lit = rank.and_then(|rank| plan.slice(rank)).and_then(|slice| block.lit_buffer.as_ref().filter(|(cached, _)| *cached == slice));
                OrderedQuadDraw::Cached(lit.map_or_else(|| block.buffer.as_ref().expect("prepared Tilemap buffer"), |(_, buffer)| buffer))
            }
            WorldBatch::External(index) => external[*index].draw,
        }).collect()
    }

    pub(crate) fn mask_draws(&self) -> impl Iterator<Item = Option<crate::sprite_mask::MaskDraw>> + '_ {
        self.batches.iter().map(|batch| match batch { WorldBatch::Stream(_, _, mask) | WorldBatch::Triangles(_, _, mask) => *mask, _ => None })
    }

    pub(crate) fn visit_surfaces(&self, tilemaps: &ExtractedTilemaps, mut visit: impl FnMut(TileSurface<'_>)) {
        let Some(scene) = tilemaps.scene_instance() else { return };
        for layer in tilemaps.layers.iter().filter(|layer| layer.visible) {
            let Some(grid) = layer.grid else { continue };
            let order = World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap);
            for (&(y, x), chunk) in layer.chunks.iter() {
                for (index, tile) in &chunk.cells {
                    let Some(cell) = CellCoord::from_chunk_index([x, y], *index) else { continue };
                    let Some(world_quad) = grid.cell_world_corners(cell) else { continue };
                    let (sample, transform) = self.samples.select(layer, cell, tile, None);
                    let sample = sample.map(Arc::as_ref);
                    let color = sample.map_or([1.0, 0.0, 1.0, 1.0], |sample| std::array::from_fn(|channel| layer.color[channel] * sample.tint[channel]));
                    let mut surface = TileSurface { scene, entity: layer.entity, cell, chunk: [x, y], index: *index, world_quad, order, tile,
                        sample, transform, color, revision: TileSurfaceRevision { chunk: chunk.revision, signature: 0 } };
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

fn set_asset<T: PartialEq>(assets: &mut AssetsByGuid<T>, guid: AssetGuid, path: &str, value: Option<Arc<T>>) -> bool {
    if assets.get(&guid).and_then(|paths| paths.get(path)) == value.as_ref() { return false; }
    if let Some(value) = value {
        assets.entry(guid).or_default().insert(path.to_owned(), value);
    } else if let Some(paths) = assets.get_mut(&guid) {
        paths.remove(path);
        if paths.is_empty() { assets.remove(&guid); }
    }
    true
}

impl TileSamples {
    fn select<'a>(&'a self, layer: &ExtractedTilemap, cell: CellCoord, tile: &TileRef, issues: Option<&mut RuleIssues>) -> (Option<&'a Arc<ReadyTile>>, QuadTransform2D) {
        if let Some(rule) = self.rules.get(&tile.tile_guid).and_then(|paths| paths.get(&tile.tile_path)) {
            let selected = rule.resolve(tile, cell, |cell| layer.tile_at(cell).map(|tile| tile.tile_guid), &self.groups);
            if let Some(issues) = issues && matches!(selected.status, TileCellStatus::InvalidBaseSprite | TileCellStatus::OverrideFallback) {
                issues.report(tile, rule, selected.matched.and_then(|matched| matched.rule_id), selected.status == TileCellStatus::OverrideFallback);
            }
            return match selected.state {
                Some(TileAssetState::Ready(sample)) => (Some(sample), selected.transform()),
                _ => (None, QuadTransform2D::Identity),
            };
        }
        (self.static_tiles.get(&tile.tile_guid).and_then(|paths| paths.get(&tile.tile_path)), QuadTransform2D::Identity)
    }

    fn resolve(&self, layer: &ExtractedTilemap, coord: [i32; 2], index: u8, tile: &TileRef, issues: Option<&mut RuleIssues>) -> CellSample {
        let cell = CellCoord::from_chunk_index(coord, index).expect("validated Tilemap coordinate");
        let (sample, transform) = self.select(layer, cell, tile, issues);
        CellSample { sample: sample.cloned(), transform }
    }
}

/// Build a world quad from the same normalized corners and sampling rules used by cached chunks.
pub fn tile_quad(grid: GridGeometry2D, cell: CellCoord, color: [f32; 4], sample: Option<&ReadyTile>, transform: QuadTransform2D) -> Option<OrderedQuad> {
    tile_quad_from_corners(grid.cell_world_corners(cell)?, color, sample, transform, 1.0)
}

/// Same sampled Quad in caller-provided coordinates, including projected brush corners.
/// Corners are in BL, BR, TR, TL order. Opacity applies to the Sprite and to the solid placeholder.
pub fn tile_quad_from_corners(corners: [Vec3; 4], color: [f32; 4], sample: Option<&ReadyTile>, transform: QuadTransform2D, opacity: f32) -> Option<OrderedQuad> {
    // The permutation is in normalized coordinates. Applying it to the world corners
    // keeps the footprint of rectangular cells as well as rotated or mirrored grids.
    let permutation = if sample.is_some() { transform.quad_corner_indices() } else { [0, 1, 2, 3] };
    let [bl, _, tr, tl] = permutation.map(|index| corners[index]);
    let axes = [tr - tl, bl - tl];
    if !axes.iter().all(|axis| axis.is_finite()) { return None; }
    let axes = axes.map(|axis| axis.to_array());
    let Some(sample) = sample else { return Some(OrderedQuad::world_solid(tl.to_array(), axes, [1.0, 0.0, 1.0, opacity])) };
    let texture = sample.texture;
    let mut tint = tile_tint(color, sample.tint);
    tint[3] *= opacity;
    let quad = OrderedQuad::world_sprite(tl.to_array(), axes, texture.uv_rect(), tint, texture.texture, texture.filter);
    let region = texture.source_rect();
    Some(texture.isolate_sampling(quad, region, region))
}

fn tag_cell_quads(quads: &mut [OrderedQuad], samples: &[CellSample], entity: Entity, slice: Option<u8>) {
    for (quad, cell) in quads.iter_mut().zip(samples) {
        let sprite = cell.sample.as_ref().map(|sample| sample.sprite);
        if let Some(slice) = slice && sprite.is_some() { *quad = quad.with_light_slice(slice); }
        *quad = quad.with_debug_source(OrderedQuadSource { entity_bits: entity.to_bits(), sprite_guid: sprite.map(|key| key.guid),
            sprite_slice_id: sprite.map_or(0, |key| key.slice_id), sprite_sort_key: None });
    }
}

fn chunk_quads(coord: [i32; 2], chunk: &ExtractedChunk, grid: GridGeometry2D, color: [f32; 4], samples: &[CellSample]) -> Option<(Vec<OrderedQuad>, TileSamplingStats)> {
    cell_quads(coord, chunk.cells.iter().map(|(index, _)| *index).zip(samples), grid, color)
}

fn cell_quads<'a>(coord: [i32; 2], cells: impl Iterator<Item = (u8, &'a CellSample)>, grid: GridGeometry2D, color: [f32; 4]) -> Option<(Vec<OrderedQuad>, TileSamplingStats)> {
    let mut stats = TileSamplingStats::default();
    let quads = cells.map(|(index, cell)| {
        let sample = cell.sample.as_deref();
        stats.count(sample);
        tile_quad(grid, CellCoord::from_chunk_index(coord, index)?, color, sample, cell.transform).map(|quad| apply_cell_normal(quad, sample))
    }).collect::<Option<_>>()?;
    Some((quads, stats))
}

fn apply_cell_normal(quad: OrderedQuad, sample: Option<&ReadyTile>) -> OrderedQuad {
    let Some((texture, scale)) = sample.and_then(|sample| sample.normal) else { return quad; };
    let region = texture.source_rect();
    sprite_normals::apply(quad, texture, scale, [false; 2], region, region)
}

fn surface_signature(surface: &TileSurface<'_>, grid: Option<Entity>) -> u64 {
    let mut hash = DefaultHasher::new();
    grid.hash(&mut hash);
    surface.order.hash(&mut hash);
    surface.tile.tile_guid.hash(&mut hash);
    surface.tile.tile_path.hash(&mut hash);
    surface.world_quad.map(|point| point.to_array().map(f32::to_bits)).hash(&mut hash);
    surface.color.map(f32::to_bits).hash(&mut hash);
    surface.transform.quad_corner_indices().hash(&mut hash);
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
