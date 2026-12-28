use super::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

impl TilemapCache {
    pub(crate) fn visit_surfaces(&self, tilemaps: &ExtractedTilemaps, mut visit: impl FnMut(TileSurface<'_>)) {
        let Some(scene) = tilemaps.scene_instance() else { return };
        for layer in tilemaps.layers.iter().filter(|layer| layer.visible) {
            let Some(grid) = layer.grid else { continue };
            let order = World2dOrder::new(layer.sort_key, layer.entity, World2dDrawKind::Tilemap);
            let cells = layer.chunks.iter().flat_map(|(&(y, x), chunk)| {
                chunk.cells.iter().filter_map(move |&(index, ref tile)| {
                    Some((CellCoord::from_chunk_index([x, y], index)?, [x, y], index, tile, chunk.revision))
                })
            });
            let mut visit_cell = |(cell, chunk, index, tile, revision)| {
                let (sample, transform) = self.samples.select(layer, cell, tile, None);
                let sample = sample.map(Arc::as_ref);
                let Some(world_quad) = tile_visual_corners(grid, cell, sample) else { return };
                let color = sample.map_or([1.0, 0.0, 1.0, 1.0], |sample| std::array::from_fn(|channel| layer.color[channel] * sample.tint[channel]));
                let mut surface = TileSurface { scene, entity: layer.entity, cell, chunk, index, world_quad, order, tile,
                    sample, transform, color, revision: TileSurfaceRevision { chunk: revision, signature: 0 } };
                surface.revision.signature = surface_signature(&surface, layer.grid_entity);
                visit(surface);
            };
            if grid.layout() != GridLayout2D::Rectangular {
                let mut ordered: Vec<_> = cells.collect();
                me_base::sort::sort_unstable_by_key(&mut ordered, |(cell, ..)| grid.layout().painter_key(*cell));
                ordered.into_iter().for_each(visit_cell);
            } else {
                cells.for_each(&mut visit_cell);
            }
        }
    }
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
