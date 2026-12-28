use super::*;

pub(super) struct CachedLayer {
    visible: Vec<ChunkKey>,
    pub(super) buffer: Option<OrderedQuadBuffer>,
}

#[derive(Default)]
pub(super) struct Bands {
    cells: Vec<BandCell>,
    bounds: Option<[Vec3; 4]>,
}

struct BandCell {
    key: (i64, i32),
    index: u8,
    sample_index: usize,
    quad: OrderedQuad,
}

impl Bands {
    fn build(key: ChunkKey, block: &CachedBlock) -> Option<Self> {
        let grid = block.grid;
        let coords = block.source.cells.iter().map(|(index, _)| CellCoord::from_chunk_index(key.coord, *index).expect("valid chunk slot"));
        let mut bounds = grid.chunk_local_aabb(coords.clone())?;
        let mut cells = Vec::with_capacity(block.source.cells.len());
        for (sample_index, (((index, _), cell), coord)) in block.source.cells.iter().zip(&block.samples).zip(coords).enumerate() {
            let sample = cell.sample.as_deref();
            let local = tile_visual_bounds(grid, coord, sample)?;
            bounds[1][1] = bounds[1][1].max(local[1][1]);
            let corners = grid.world_local_aabb_corners(local)?;
            let mut quad = tile_quad_from_corners(corners, block.color, sample, cell.transform, 1.0)?;
            quad = apply_cell_normal(quad, sample);
            tag_cell_quads(std::slice::from_mut(&mut quad), std::slice::from_ref(cell), key.layer, None);
            let cell = BandCell { key: grid.layout().painter_key(coord)?, index: *index, sample_index, quad };
            cells.push(cell);
        }
        me_base::sort::sort_unstable_by_key(&mut cells, |cell| cell.key);
        Some(Self { cells, bounds: Some(grid.world_local_aabb_corners(bounds)?) })
    }

    fn slices(&self) -> impl Iterator<Item = &[BandCell]> {
        self.cells.chunk_by(|a, b| a.key.0 == b.key.0)
    }
}

impl TilemapCache {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_iso_layer(
        &mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, mut lighting: Option<&mut Vec<LitQuadRange>>,
        layer: &ExtractedTilemap, grid: GridGeometry2D, order: World2dOrder, instance: TilemapSceneInstance, stats: &mut TilemapStats,
    ) {
        let view_proj = stream.projection.view_proj();
        let rank = stream.sorting_groups.root_layer_rank(order);
        let light = layer.light_mode.is_lit() && layer.color[3] > 0.0;
        let preview = stream.layers.preview_mask.as_ref().filter(|(entity, _)| *entity == layer.entity).map(|(_, mask)| mask);
        let mut visible = Vec::new();
        let mut cacheable = (!light || lighting.is_none()) && preview.is_none() && stream.layers.isometric_preview(layer.entity).is_empty();
        let mut rebuilt = false;
        let first_stat = self.chunk_stats.len();
        for (&(y, x), chunk) in layer.chunks.iter() {
            let key = ChunkKey { scene: instance, layer: layer.entity, coord: [x, y], revision: chunk.revision };
            let mut chunk_stats = TilemapChunkStats::inactive(layer.entity, key.coord);
            let block = self.blocks.entry(key).or_insert_with(|| CachedBlock::new(chunk, grid, layer));
            let mut samples = ChunkSamples { assets: &self.samples, clock: stream.layers.animation_clock,
                rules: &mut self.rule_issues, animations: &mut self.animation_issues, stats: &mut chunk_stats };
            block.refresh_samples(key, layer, &mut samples);
            if block.bands.is_none() || block.grid != grid || block.grid_entity != layer.grid_entity || block.color != layer.color {
                block.grid = grid;
                block.grid_entity = layer.grid_entity;
                block.color = layer.color;
                block.buffer = None;
                block.lit_buffer = None;
                block.bands = Some(Bands::build(key, block).unwrap_or_default());
                chunk_stats.geometry_builds += 1;
                rebuilt = true;
            }
            let bounds = block.bands.as_ref().and_then(|bands| bands.bounds);
            if let Some(bounds) = bounds {
                self.issues.retain(|(entity, coord, _)| (*entity, *coord) != (layer.entity, Some([x, y])));
                chunk_stats.visible = intersects_clip(view_proj, bounds);
                if chunk_stats.visible {
                    let hidden = preview.and_then(|mask| mask.get(&key.coord));
                    if hidden.is_none_or(|hidden| chunk.cells.iter().any(|(index, _)| !hidden.contains(index))) {
                        cacheable &= !block.has_multi_frame;
                        visible.push(key);
                        stats.visible_chunks += 1;
                    }
                } else { stats.culled_chunks += 1; }
            } else { self.report(layer.entity, Some([x, y]), "tile bounds collapsed at draw precision"); }
            self.chunk_stats.push(chunk_stats);
        }

        // Keep one ordered GPU buffer per static layer while its visible set is unchanged.
        // Dynamic samples, light slices and transient brush edits use the stream below.
        if rebuilt || !cacheable || visible.is_empty() { self.static_layers.remove(&layer.entity); }
        if let Some(cached) = self.static_layers.get(&layer.entity)
            && cached.visible == visible && let Some(buffer) = &cached.buffer && buffer.is_compatible(stream.textures)
        {
            stats.batches += buffer.batches();
            stats.quads += buffer.len();
            for key in &visible { stats.sampling.add(self.blocks[key].sampling); }
            self.batches.push(WorldBatch::StaticLayer(layer.entity));
            return;
        }

        // At the same depth, disjoint chunks occupy disjoint x intervals. The sorted
        // band slices give the global painter order without re-sorting any cell quads.
        let mut bands: Vec<_> = visible.iter().flat_map(|key| {
            let hidden = preview.and_then(|mask| mask.get(&key.coord));
            let block = &self.blocks[key];
            block.bands.as_ref().expect("visible block has bands").slices().map(move |slice| (slice, &block.samples, hidden))
        }).collect();
        me_base::sort::sort_unstable_by_key(&mut bands, |(slice, ..)| slice[0].key);
        let start = quads.len();
        let mut page = None;
        let mut sampling = TileSamplingStats::default();
        let previous_batches = stats.batches;
        let mut ghosts = stream.layers.isometric_preview(layer.entity).iter().peekable();
        for (slice, samples, hidden) in bands {
            for cell in slice.iter().filter(|cell| hidden.is_none_or(|hidden| !hidden.contains(&cell.index))) {
                while ghosts.peek().is_some_and(|(coord, _)| grid.layout().painter_key(*coord).unwrap() < cell.key) {
                    quads.push(ghosts.next().unwrap().1);
                    stats.batches += 1;
                    page = None;
                }
                let sample = samples[cell.sample_index].sample.as_deref();
                let sample_page = sample.map(|sample| sample.gpu.binding_page);
                if quads.len() == start || page.zip(sample_page).is_some_and(|(a, b)| a != b) { stats.batches += 1; }
                page = sample_page.or(page);
                sampling.count(sample);
                if light && sample.is_some() && let Some(ranges) = lighting.as_deref_mut() {
                    let index = quads.len();
                    if let Some(last) = ranges.last_mut().filter(|last| last.rank == rank && last.quads.end == index) {
                        last.quads.end += 1;
                    } else { ranges.push(LitQuadRange { rank, quads: index..index + 1 }); }
                }
                quads.push(cell.quad);
            }
        }
        for (_, quad) in ghosts {
            quads.push(*quad);
            stats.batches += 1;
        }
        stats.sampling.add(sampling);
        // Avoid allocating a new persistent buffer on each camera movement.
        if cacheable && start < quads.len() && self.static_layers.get(&layer.entity).is_some_and(|cached| cached.visible == visible) {
            let buffer = OrderedQuadBuffer::upload(stream.gpu, stream.textures, &quads[start..]);
            stats.batches = previous_batches + buffer.batches();
            stats.quads += buffer.len();
            for (chunk, key) in self.chunk_stats[first_stat..].iter_mut().filter(|chunk| chunk.visible).zip(&visible) {
                stats.uploaded_chunks += usize::from(chunk.uploaded(self.blocks[key].source.cells.len()));
            }
            quads.truncate(start);
            self.static_layers.insert(layer.entity, CachedLayer { visible, buffer: Some(buffer) });
            self.batches.push(WorldBatch::StaticLayer(layer.entity));
        } else if start < quads.len() {
            if cacheable { self.static_layers.insert(layer.entity, CachedLayer { visible, buffer: None }); }
            stats.quads += quads.len() - start;
            self.batches.push(WorldBatch::Stream(start..quads.len(), QuadBlend::Alpha, None));
        }
    }
}
