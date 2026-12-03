use super::*;
use crate::tilemap::TileAnimationClock;

/// Measurements from the last viewport draw, by logical layer and chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TilemapChunkStats {
    pub layer: Entity,
    pub coord: [i32; 2],
    pub visible: bool,
    pub phase_evaluations: usize,
    pub geometry_builds: usize,
    /// Bytes sent to persistent Quad instance buffers, including any lit variant.
    pub uploaded_bytes: usize,
}

impl TilemapChunkStats {
    pub(super) fn inactive(layer: Entity, coord: [i32; 2]) -> Self {
        Self { layer, coord, visible: false, phase_evaluations: 0, geometry_builds: 0, uploaded_bytes: 0 }
    }

    pub(super) fn uploaded(&mut self, quads: usize) -> bool {
        // me-gpu's OrderedQuad upload writes one 128-byte QuadInstance per Tile quad.
        let first = quads > 0 && self.uploaded_bytes == 0;
        self.uploaded_bytes += quads * 128;
        first
    }
}

#[derive(Default)]
pub(super) struct AnimationIssues {
    reported: HashSet<(AssetGuid, usize)>,
    pub(super) pending: Vec<String>,
}

impl AnimationIssues {
    fn prune(&mut self, animations: &AssetsByGuid<ReadyTileAnimation>) {
        self.reported.retain(|(guid, index)| animations.get(guid).is_some_and(|paths| paths.values().any(|animation| {
            animation.frames.get(*index).is_some_and(|frame| matches!(frame.state, TileAssetState::Missing { .. }))
        })));
    }
}

pub(super) struct AnimatedCell {
    offset: usize,
    coord: CellCoord,
    guid: AssetGuid,
    base: Arc<ReadyTile>,
    animation: Arc<ReadyTileAnimation>,
}

impl AnimatedCell {
    fn new(samples: &TileSamples, tile: &TileRef, base: &CellSample, offset: usize, coord: CellCoord) -> Option<Self> {
        let animation = samples.animations.get(&tile.tile_guid)?.get(&tile.tile_path)?;
        Some(Self { offset, coord, guid: tile.tile_guid, base: base.sample.clone()?, animation: Arc::clone(animation) })
    }

    fn sample(&self, clock: Option<TileAnimationClock>, issues: &mut AnimationIssues, stats: &mut TilemapChunkStats) -> Arc<ReadyTile> {
        if let Some((index, evaluated)) = clock.and_then(|clock| self.animation.frame_index(clock, self.coord)) {
            stats.phase_evaluations += usize::from(evaluated);
            if let TileAssetState::Ready(frame) = &self.animation.frames[index].state { return Arc::clone(frame); }
            let key = (self.guid, index);
            if !issues.reported.contains(&key) && let Some(warning) = self.animation.warning(self.guid, &self.base, index) {
                issues.reported.insert(key);
                tracing::warn!("{warning}");
                issues.pending.push(warning.to_string());
            }
        }
        Arc::clone(&self.base)
    }
}

impl TilemapCache {
    pub(crate) fn set_animation(&mut self, (guid, path): &TileAssetRef, animation: Option<Arc<ReadyTileAnimation>>) {
        if set_asset(&mut self.samples.animations, *guid, path, animation) {
            self.invalidate_samples(*guid, false);
            self.animation_issues.prune(&self.samples.animations);
        }
    }

    pub(crate) fn begin_chunk_stats(&mut self, scene: &ExtractedTilemaps) {
        self.chunk_stats.clear();
        for layer in scene.layers.iter().filter(|layer| !layer.visible || layer.grid.is_none()) {
            self.chunk_stats.extend(layer.chunks.keys().map(|&(y, x)| TilemapChunkStats::inactive(layer.entity, [x, y])));
        }
    }
}

pub(super) struct ChunkSamples<'a> {
    pub(super) assets: &'a TileSamples,
    pub(super) clock: Option<TileAnimationClock>,
    pub(super) rules: &'a mut RuleIssues,
    pub(super) animations: &'a mut AnimationIssues,
    pub(super) stats: &'a mut TilemapChunkStats,
}

impl ChunkSamples<'_> {
    pub(super) fn visible_cell(&mut self, layer: &ExtractedTilemap, key: ChunkKey, index: u8, tile: &TileRef) -> CellSample {
        let mut sample = self.assets.resolve(layer, key.coord, index, tile, Some(self.rules));
        if self.clock.is_some() {
            let coord = CellCoord::from_chunk_index(key.coord, index).expect("validated Tilemap coordinate");
            if let Some(animated) = AnimatedCell::new(self.assets, tile, &sample, 0, coord) {
                sample.sample = Some(animated.sample(self.clock, self.animations, self.stats));
            }
        }
        sample
    }
}

impl CachedBlock {
    pub(super) fn refresh_samples(&mut self, key: ChunkKey, layer: &ExtractedTilemap, input: &mut ChunkSamples<'_>) {
        let rebuild_samples = self.samples_dirty;
        let mode_changed = self.clock.is_some() != input.clock.is_some();
        let geometry_changed = if rebuild_samples {
            self.animated.clear();
            self.own_assets.clear();
            self.neighbor_assets.clear();
            self.has_multi_frame = false;
            let mut current = Vec::with_capacity(self.source.cells.len());
            for (offset, (index, tile)) in self.source.cells.iter().enumerate() {
                let mut sample = input.assets.resolve(layer, key.coord, *index, tile, Some(input.rules));
                let coord = CellCoord::from_chunk_index(key.coord, *index).expect("validated Tilemap coordinate");
                self.own_assets.insert(tile.tile_guid);
                if input.assets.rules.contains_key(&tile.tile_guid) {
                    self.neighbor_assets.extend(rule_neighbors_with(coord, |neighbor| layer.tile_at(neighbor).map(|tile| tile.tile_guid)).into_iter().flatten());
                }
                if let Some(animated) = AnimatedCell::new(input.assets, tile, &sample, offset, coord) {
                    sample.sample = Some(animated.sample(input.clock, input.animations, input.stats));
                    self.has_multi_frame |= animated.animation.frames.len() > 1;
                    self.animated.push(animated);
                }
                current.push(sample);
            }
            let changed = self.samples.len() != current.len() || self.samples.iter().zip(&current).any(|(old, next)| !old.same_geometry(next));
            self.samples = current;
            changed
        } else if !self.animated.is_empty() && (mode_changed || self.has_multi_frame && self.clock != input.clock) {
            let mut changed = false;
            for animated in &self.animated {
                if !mode_changed && animated.animation.frames.len() == 1 { continue; }
                let previous = &mut self.samples[animated.offset];
                let next = CellSample { sample: Some(animated.sample(input.clock, input.animations, input.stats)), transform: previous.transform };
                changed |= !previous.same_geometry(&next);
                *previous = next;
            }
            changed
        } else {
            return;
        };
        self.clock = input.clock;
        self.samples_dirty = false;
        self.sampling = TileSamplingStats::default();
        self.has_normal = false;
        for cell in &self.samples {
            self.sampling.count(cell.sample.as_deref());
            self.has_normal |= cell.sample.as_ref().is_some_and(|sample| sample.normal.is_some());
        }
        if geometry_changed {
            self.buffer = None;
            self.lit_buffer = None;
            self.bands = None;
        }
    }
}
