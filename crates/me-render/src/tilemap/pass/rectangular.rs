use super::*;

impl TilemapCache {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_rect_layer(
        &mut self, stream: &WorldStream<'_>, quads: &mut Vec<OrderedQuad>, mut lighting: Option<&mut Vec<LitQuadRange>>,
        layer: &ExtractedTilemap, grid: GridGeometry2D, order: World2dOrder, instance: TilemapSceneInstance, stats: &mut TilemapStats,
    ) {
        let view_proj = stream.projection.view_proj();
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
            let block = self.blocks.entry(key).or_insert_with(|| CachedBlock::new(chunk, grid, layer));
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
                block.bands = None;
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
            self.batches.push(WorldBatch::TileBlock(key, rank, stats_index, None));
        }
    }
}
