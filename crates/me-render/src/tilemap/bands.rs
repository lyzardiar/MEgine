//! Persistent non-rectangular block instances and a visible-layer band merge.

use super::*;
use crate::tilemap::PreviewMask;
use crate::tilemap::visual::{tile_visual_local_bounds, visual_bounds_world_corners};
use me_ecs::tilemap::{CHUNK_SIZE, GridLayout2D};
use me_gpu::wgpu;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Default)]
pub(super) struct BandedCache {
    blocks: HashMap<BandBlockKey, BandedBlock>,
    layers: HashMap<Entity, VisibleLayer>,
    generation: u64,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct BandBlockKey {
    layer: Entity,
    coord: [i32; 2],
}

struct BandedBlock {
    source: Arc<ExtractedChunk>,
    grid: GridGeometry2D,
    grid_entity: Option<Entity>,
    color: [f32; 4],
    samples: Vec<CellSample>,
    sampling: TileSamplingStats,
    sample_revision: u64,
    generation: u64,
    geometry: Option<BandGeometry>,
}

struct BandGeometry {
    clip_corners: [Vec3; 4],
    offsets: [u16; 33],
    /// Chunk cell slots in painter order, corresponding to the GPU instances.
    order: Vec<usize>,
    buffer: OrderedQuadBuffer,
}

#[derive(Default)]
struct VisibleLayer {
    blocks: Vec<(BandBlockKey, u64)>,
    mask: Option<Arc<PreviewMask>>,
    slices: Vec<(BandBlockKey, Range<usize>)>,
    packed: Option<OrderedQuadBuffer>,
}

impl BandedCache {
    pub(super) fn clear(&mut self) {
        self.blocks.clear();
        self.layers.clear();
    }

    pub(super) fn retain(&mut self, layers: &HashMap<Entity, &ExtractedTilemap>) {
        self.blocks.retain(|key, _| {
            let [x, y] = key.coord;
            layers.get(&key.layer).is_some_and(|layer| layer.grid.is_none_or(|grid| grid.layout() != GridLayout2D::Rectangular)
                && layer.chunks.contains_key(&(y, x)))
        });
        self.layers.retain(|entity, _| layers.get(entity).is_some_and(|layer| {
            layer.grid.is_some_and(|grid| grid.layout() != GridLayout2D::Rectangular) && !layer.chunks.is_empty()
        }));
    }

    pub(super) fn prepare(&mut self, stream: &WorldStream<'_>, layer: &ExtractedTilemap, grid: GridGeometry2D,
        samples: &TileSamples, sample_revision: u64, rule_issues: &mut RuleIssues, stats: &mut TilemapStats, mut precision: impl FnMut([i32; 2], bool),
    ) -> bool {
        let mut visible = Vec::new();
        let mask = stream.layers.preview_mask.as_ref().filter(|(entity, _)| *entity == layer.entity).map(|(_, mask)| mask);
        let view_proj = stream.projection.view_proj();
        for (&(y, x), chunk) in layer.chunks.iter() {
            let coord = [x, y];
            let key = BandBlockKey { layer: layer.entity, coord };
            let block = self.blocks.entry(key).or_insert_with(|| BandedBlock {
                source: Arc::clone(chunk), grid, grid_entity: layer.grid_entity, color: layer.color, samples: Vec::new(),
                sample_revision, generation: 0, geometry: None, sampling: TileSamplingStats::default(),
            });
            let mut rebuild = block.generation == 0 || block.grid != grid || block.grid_entity != layer.grid_entity || block.color != layer.color
                || block.geometry.as_ref().is_some_and(|geometry| !geometry.buffer.is_compatible(stream.textures));
            let cells_changed = !Arc::ptr_eq(&block.source, chunk);
            if cells_changed {
                // A neighbor edit can advance this chunk's revision for RuleTile
                // matching without changing any occupied slot or submitted sample.
                rebuild |= !block.source.cells.iter().map(|(index, _)| index).eq(chunk.cells.iter().map(|(index, _)| index));
                block.source = Arc::clone(chunk);
            }
            if cells_changed || block.sample_revision != sample_revision || block.samples.is_empty() {
                let current: Vec<_> = chunk.cells.iter().map(|(index, tile)| samples.resolve(layer, coord, *index, tile, Some(rule_issues))).collect();
                rebuild |= block.samples.len() != current.len() || block.samples.iter().zip(&current).any(|(old, next)| !old.same_geometry(next));
                block.sampling = TileSamplingStats::default();
                for cell in &current { block.sampling.count(cell.sample.as_deref()); }
                block.samples = current;
                block.sample_revision = sample_revision;
            }
            if rebuild {
                self.generation += 1;
                block.generation = self.generation;
                block.grid = grid;
                block.grid_entity = layer.grid_entity;
                block.color = layer.color;
                // Warm all occupied blocks for this layer, even if the first camera
                // cannot see them. A later camera never uploads block instances.
                block.geometry = BandGeometry::build(stream, key, block);
                precision(coord, block.geometry.is_some());
                stats.uploaded_chunks += usize::from(block.geometry.is_some());
            }
            let Some(geometry) = &block.geometry else { continue; };
            if !intersects_clip(view_proj, geometry.clip_corners) {
                stats.culled_chunks += 1;
                continue;
            }
            let count = if let Some(hidden) = mask.and_then(|mask| mask.get(&coord)) {
                let mut count = 0;
                for ((index, _), cell) in chunk.cells.iter().zip(&block.samples) {
                    if hidden.contains(index) { continue; }
                    count += 1;
                    stats.sampling.count(cell.sample.as_deref());
                }
                count
            } else {
                stats.sampling.add(block.sampling);
                geometry.buffer.len()
            };
            if count != 0 {
                stats.visible_chunks += 1;
                stats.quads += count;
                visible.push((key, block.generation));
            }
        }
        let draw = self.layers.entry(layer.entity).or_default();
        if draw.blocks != visible || draw.mask.as_ref() != mask {
            draw.slices = merge_bands(&self.blocks, &visible, grid.layout(), mask.map(Arc::as_ref));
            draw.blocks = visible;
            draw.mask = mask.cloned();
            draw.packed = None;
        }
        !draw.slices.is_empty()
    }

    pub(super) fn pack(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &BindlessTextureTable, entity: Entity, slice: Option<u8>) -> usize {
        let draw = self.layers.get_mut(&entity).expect("prepared banded Tilemap layer");
        let buffer = draw.packed.get_or_insert_with(|| OrderedQuadBuffer::gather(gpu, encoder, textures, draw.slices.iter().map(|(key, range)| {
            (&self.blocks[key].geometry.as_ref().expect("prepared Tilemap band").buffer, range.clone())
        })));
        buffer.set_sprite_light_slice(slice);
        buffer.batches()
    }

    pub(super) fn draw(&self, entity: Entity) -> &OrderedQuadBuffer {
        self.layers[&entity].packed.as_ref().expect("packed banded Tilemap layer")
    }
}

impl BandGeometry {
    fn build(stream: &WorldStream<'_>, key: BandBlockKey, block: &BandedBlock) -> Option<Self> {
        let mut order: Vec<_> = (0..block.source.cells.len()).collect();
        let layout = block.grid.layout();
        order.sort_unstable_by_key(|&slot| painter_key(layout, key.coord, block.source.cells[slot].0));
        let mut geometry = Vec::with_capacity(order.len());
        let mut offsets = [0; 33];
        let mut aabb = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for &slot in &order {
            let index = block.source.cells[slot].0;
            let cell = CellCoord::from_chunk_index(key.coord, index)?;
            let resolved = &block.samples[slot];
            let sample = resolved.sample.as_deref();
            let bounds = tile_visual_local_bounds(block.grid, cell, sample.map(ReadyTile::source_size))?;
            for axis in 0..2 {
                aabb[0][axis] = aabb[0][axis].min(bounds[0][axis]);
                aabb[1][axis] = aabb[1][axis].max(bounds[1][axis]);
            }
            let mut quad = tile_quad(block.grid, cell, block.color, sample, resolved.transform)?;
            tag_cell_quads(std::slice::from_mut(&mut quad), std::slice::from_ref(resolved), key.layer, None);
            geometry.push(quad);
            offsets[band_index(layout, index) + 1] += 1;
        }
        for i in 1..=band_count(layout) { offsets[i] += offsets[i - 1]; }
        let clip_corners = visual_bounds_world_corners(block.grid, aabb)?;
        let buffer = OrderedQuadBuffer::upload(stream.gpu, stream.textures, &geometry);
        Some(Self { clip_corners, offsets, order, buffer })
    }

    fn next_band(&self, layout: GridLayout2D, first: usize) -> Option<(usize, Range<usize>)> {
        (first..band_count(layout)).find_map(|band| {
            let range = usize::from(self.offsets[band])..usize::from(self.offsets[band + 1]);
            (!range.is_empty()).then_some((band, range))
        })
    }
}

fn band_count(layout: GridLayout2D) -> usize {
    match layout {
        GridLayout2D::Isometric => 31,
        GridLayout2D::HexagonalPointyTop => 16,
        GridLayout2D::HexagonalFlatTop => 32,
        GridLayout2D::Rectangular => unreachable!("rectangle uses a whole block"),
    }
}

fn band_index(layout: GridLayout2D, index: u8) -> usize {
    let [x, y] = [usize::from(index) % CHUNK_SIZE as usize, usize::from(index) / CHUNK_SIZE as usize];
    let depth = match layout {
        GridLayout2D::Isometric => x + y,
        GridLayout2D::HexagonalPointyTop => y,
        GridLayout2D::HexagonalFlatTop => 2 * y + (x & 1),
        GridLayout2D::Rectangular => unreachable!("rectangle uses a whole block"),
    };
    band_count(layout) - 1 - depth
}

fn painter_key(layout: GridLayout2D, coord: [i32; 2], index: u8) -> (i64, i32) {
    let cell = CellCoord::from_chunk_index(coord, index).expect("validated Tilemap coordinate");
    layout.painter_key(cell).expect("non-rectangular painter key")
}

fn merge_bands(blocks: &HashMap<BandBlockKey, BandedBlock>, visible: &[(BandBlockKey, u64)], layout: GridLayout2D, mask: Option<&PreviewMask>) -> Vec<(BandBlockKey, Range<usize>)> {
    let mut heap = BinaryHeap::new();
    let cursor = |i: usize, first| {
        let key = visible[i].0;
        let block = &blocks[&key];
        let geometry = block.geometry.as_ref().expect("visible block geometry");
        let (band, range) = geometry.next_band(layout, first)?;
        let index = block.source.cells[geometry.order[range.start]].0;
        Some(Reverse((painter_key(layout, key.coord, index), i, band, range.start, range.end)))
    };
    heap.extend((0..visible.len()).filter_map(|i| cursor(i, 0)));
    let mut slices = Vec::new();
    while let Some(Reverse((_, i, band, start, end))) = heap.pop() {
        let key = visible[i].0;
        let block = &blocks[&key];
        let geometry = block.geometry.as_ref().expect("visible block geometry");
        if let Some(hidden) = mask.and_then(|mask| mask.get(&key.coord)) {
            let mut first = start;
            for index in start..end {
                if hidden.contains(&block.source.cells[geometry.order[index]].0) {
                    append_range(&mut slices, key, first..index);
                    first = index + 1;
                }
            }
            append_range(&mut slices, key, first..end);
        } else { append_range(&mut slices, key, start..end); }
        if let Some(next) = cursor(i, band + 1) { heap.push(next); }
    }
    slices
}

fn append_range(slices: &mut Vec<(BandBlockKey, Range<usize>)>, key: BandBlockKey, range: Range<usize>) {
    if range.is_empty() { return; }
    if let Some((previous, tail)) = slices.last_mut() && *previous == key && tail.end == range.start {
        tail.end = range.end;
    } else { slices.push((key, range)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilemap_band_indices_follow_shared_painter_keys_across_negative_seams() {
        for (layout, count) in [(GridLayout2D::Isometric, 31), (GridLayout2D::HexagonalPointyTop, 16), (GridLayout2D::HexagonalFlatTop, 32)] {
            for coord in [[-2, -1], [-1, 0], [0, -1], [0, 0], [1, 1]] {
                let mut cells: Vec<_> = (0..=u8::MAX).collect();
                cells.sort_unstable_by_key(|&index| painter_key(layout, coord, index));
                let stripes: Vec<_> = cells.chunk_by(|a, b| band_index(layout, *a) == band_index(layout, *b)).collect();
                assert_eq!(stripes.len(), count);
                for (band, stripe) in stripes.into_iter().enumerate() {
                    let first = painter_key(layout, coord, stripe[0]);
                    assert!(stripe.iter().all(|&index| band_index(layout, index) == band && painter_key(layout, coord, index).0 == first.0));
                    assert!(stripe.windows(2).all(|pair| painter_key(layout, coord, pair[0]).1 < painter_key(layout, coord, pair[1]).1));
                }
            }
        }
    }
}
