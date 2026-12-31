use super::*;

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

    fn spans(&self) -> impl Iterator<Item = ((i64, i32), Range<usize>)> {
        self.cells.chunk_by(|a, b| a.key.0 == b.key.0).scan(0, |offset, cells| {
            let start = *offset;
            *offset += cells.len();
            Some((cells[0].key, start..*offset))
        })
    }

    pub(super) fn quads<'a>(&'a self, samples: &'a [CellSample], slice: Option<u8>) -> impl Iterator<Item = OrderedQuad> + 'a {
        self.cells.iter().map(move |cell| match slice {
            Some(slice) if samples[cell.sample_index].sample.is_some() => cell.quad.with_light_slice(slice),
            _ => cell.quad,
        })
    }
}

struct BandSpan {
    order: (i64, i32),
    chunk: ChunkKey,
    rank: Option<i32>,
    stats_index: usize,
    range: Range<usize>,
}

fn sort_spans(spans: &mut [BandSpan]) {
    // Chunks at the same depth occupy disjoint x intervals for all three layouts.
    me_base::sort::sort_unstable_by_key(spans, |span| span.order);
}

impl TilemapCache {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_iso_layer(
        &mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, lighting: Option<&mut Vec<LitQuadRange>>,
        layer: &ExtractedTilemap, grid: GridGeometry2D, order: World2dOrder, instance: TilemapSceneInstance, stats: &mut TilemapStats,
    ) {
        let view_proj = stream.projection.view_proj();
        let rank = (lighting.is_some() && layer.light_mode.is_lit() && layer.color[3] > 0.0).then(|| stream.sorting_groups.root_layer_rank(order));
        let preview = stream.layers.preview_mask.as_ref().filter(|(entity, _)| *entity == layer.entity).map(|(_, mask)| mask);
        let mut spans = Vec::new();
        for (&(y, x), chunk) in layer.chunks.iter() {
            let key = ChunkKey { scene: instance, layer: layer.entity, coord: [x, y], revision: chunk.revision };
            let stats_index = self.chunk_stats.len();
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
            }
            let bands = block.bands.as_ref().expect("prepared Tilemap bands");
            if let Some(bounds) = bands.bounds {
                self.issues.retain(|(entity, coord, _)| (*entity, *coord) != (layer.entity, Some([x, y])));
                chunk_stats.visible = intersects_clip(view_proj, bounds);
                if chunk_stats.visible {
                    let hidden = preview.and_then(|mask| mask.get(&key.coord));
                    let visible_cell = |cell: &BandCell| hidden.is_none_or(|hidden| !hidden.contains(&cell.index));
                    let visible_count = hidden.map_or(bands.cells.len(), |_| bands.cells.iter().filter(|cell| visible_cell(cell)).count());
                    if visible_count != 0 {
                        if block.buffer.as_ref().is_none_or(|buffer| !buffer.is_compatible(stream.textures)) {
                            let geometry: Vec<_> = bands.quads(&block.samples, None).collect();
                            block.buffer = Some(OrderedQuadBuffer::upload(stream.gpu, stream.textures, &geometry));
                            stats.uploaded_chunks += usize::from(chunk_stats.uploaded(geometry.len()));
                        }
                        let rank = rank.filter(|_| {
                            if hidden.is_none() { block.sampling.missing < visible_count }
                            else { bands.cells.iter().any(|cell| visible_cell(cell) && block.samples[cell.sample_index].sample.is_some()) }
                        });
                        if let Some(rank) = rank && block.has_normal && self.lit_normal_layers & rank_bit(rank) == 0
                            && bands.cells.iter().any(|cell| visible_cell(cell) && sprite_normals::visible(&cell.quad, stream.textures, view_proj))
                        {
                            self.lit_normal_layers |= rank_bit(rank);
                        }
                        spans.extend(bands.spans().map(|(order, range)| BandSpan { order, chunk: key, rank, stats_index, range }));
                        stats.visible_chunks += 1;
                        stats.quads += visible_count;
                        if hidden.is_none() { stats.sampling.add(block.sampling); }
                        else {
                            for cell in bands.cells.iter().filter(|cell| visible_cell(cell)) {
                                stats.sampling.count(block.samples[cell.sample_index].sample.as_deref());
                            }
                        }
                    }
                } else { stats.culled_chunks += 1; }
            } else { self.report(layer.entity, Some([x, y]), "tile bounds collapsed at draw precision"); }
            self.chunk_stats.push(chunk_stats);
        }

        sort_spans(&mut spans);
        let first_batch = self.batches.len();
        let mut ghosts = stream.layers.isometric_preview(layer.entity).iter().map(|(coord, quad)| (grid.layout().painter_key(*coord).unwrap(), *quad)).peekable();
        for span in spans {
            let hidden = preview.and_then(|mask| mask.get(&span.chunk.coord));
            if hidden.is_none() && ghosts.peek().is_none() {
                append_span(&mut self.batches, &span, span.range.clone());
                continue;
            }
            let bands = self.blocks[&span.chunk].bands.as_ref().expect("visible block has bands");
            for index in span.range.clone() {
                let cell = &bands.cells[index];
                while let Some((_, quad)) = ghosts.next_if(|(key, _)| *key < cell.key) {
                    append_ghost(&mut self.batches, quads, quad, stats);
                }
                if hidden.is_none_or(|hidden| !hidden.contains(&cell.index)) {
                    append_span(&mut self.batches, &span, index..index + 1);
                }
            }
        }
        for (_, quad) in ghosts { append_ghost(&mut self.batches, quads, quad, stats); }
        for batch in &self.batches[first_batch..] {
            if let WorldBatch::TileBlock(key, _, _, Some(range)) = batch {
                stats.batches += self.blocks[key].buffer.as_ref().expect("visible chunk buffer").range_batches(range.clone());
            }
        }
    }
}

fn append_span(batches: &mut Vec<WorldBatch>, span: &BandSpan, range: Range<usize>) {
    if let Some(WorldBatch::TileBlock(key, _, _, Some(previous))) = batches.last_mut() && *key == span.chunk && previous.end == range.start {
        previous.end = range.end;
    } else {
        batches.push(WorldBatch::TileBlock(span.chunk, span.rank, span.stats_index, Some(range)));
    }
}

fn append_ghost(batches: &mut Vec<WorldBatch>, quads: &mut Vec<OrderedQuad>, quad: OrderedQuad, stats: &mut TilemapStats) {
    let start = quads.len();
    quads.push(quad);
    stats.quads += 1;
    if let Some(WorldBatch::Stream(previous, QuadBlend::Alpha, None)) = batches.last_mut() && previous.end == start {
        previous.end += 1;
    } else {
        batches.push(WorldBatch::Stream(start..start + 1, QuadBlend::Alpha, None));
        stats.batches += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_painter_spans_match_global_order_across_signed_chunk_seams() {
        for layout in [GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
            let mut expected = Vec::new();
            let mut spans = Vec::new();
            let mut blocks = HashMap::new();
            let scene = TilemapSceneInstance::new();
            for y in -2..2 {
                for x in -2..2 {
                    let chunk = ChunkKey { scene, layer: Entity::from_raw_u32(1).unwrap(), coord: [x, y], revision: 0 };
                    let mut bands = Bands::default();
                    for index in [0, 1, 8, 15, 16, 17, 45, 123, 244, 255] {
                        let coord = CellCoord::from_chunk_index(chunk.coord, index).unwrap();
                        let key = layout.painter_key(coord).unwrap();
                        expected.push(key);
                        bands.cells.push(BandCell { key, index, sample_index: 0, quad: OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], [1.0; 4]) });
                    }
                    bands.cells.sort_unstable_by_key(|cell| cell.key);
                    spans.extend(bands.spans().map(|(order, range)| BandSpan { order, chunk, rank: None, stats_index: 0, range }));
                    blocks.insert(chunk, bands);
                }
            }
            expected.sort_unstable();
            sort_spans(&mut spans);
            let mut draws = Vec::new();
            for span in spans { append_span(&mut draws, &span, span.range.clone()); }
            let actual: Vec<_> = draws.into_iter().flat_map(|draw| {
                let WorldBatch::TileBlock(chunk, _, _, Some(range)) = draw else { unreachable!() };
                blocks[&chunk].cells[range].iter().map(|cell| cell.key)
            }).collect();
            assert_eq!(actual, expected, "{layout:?}");
        }
    }
}
