//! Publish the same cross-chunk boundary for hard shadows and Scene handles.

use super::{SolidCellOutlines2D, refresh_tilemap_geometry};
use super::outline::Outlines;
use me_base::{Vec2, Vec3, shadow_2d::ShadowContours2D};
use me_ecs::{Entity, With, World, tilemap::{Grid2D, GridLayout2D, Tilemap, iso_lattice_corner_local}};
use me_render::{ShadowCaster2D, ShadowShape2D, TilemapShadowOutlines2D};
use std::collections::BTreeSet;

pub(super) fn casts_solid_cells(caster: &ShadowCaster2D) -> bool {
    caster.enabled && matches!(caster.shape, ShadowShape2D::TilemapSolidCells)
}

// Fixed physics and Editor tools can already refresh the cache. This also covers
// zero fixed steps and changes made by scripts after physics, before extraction.
pub(super) fn refresh_before_extract(world: &mut World) {
    if world.query_filtered::<&ShadowCaster2D, With<Tilemap>>().iter(world).any(casts_solid_cells) {
        refresh_tilemap_geometry(world);
    }
}

pub(super) fn publish(world: &mut World, entity: Entity, grid: Grid2D, lattice: Option<&Outlines>) {
    let has_contours = world.get::<ShadowCaster2D>(entity).is_some_and(casts_solid_cells)
        && world.get::<SolidCellOutlines2D>(entity).is_some();
    let mut entity = world.entity_mut(entity);
    if !has_contours {
        entity.remove::<TilemapShadowOutlines2D>();
        return;
    }
    {
        let outlines = entity.get::<SolidCellOutlines2D>().expect("validated SolidCell outlines");
        let revisions = outlines.chunks().iter().map(|(&coord, chunk)| (coord, chunk.revision));
        if entity.get::<TilemapShadowOutlines2D>().is_some_and(|ready| ready.matches_revisions(revisions)) { return; }
    }
    let mut ready = entity.take::<TilemapShadowOutlines2D>().unwrap_or_default();
    let outlines = entity.get::<SolidCellOutlines2D>().expect("validated SolidCell outlines");
    ready.update(outlines.chunks().iter().map(|(&coord, chunk)| (coord, chunk.revision)), || {
        build_contours(outlines, grid, lattice.expect("published contours have lattice rings"))
    });
    entity.insert(ready);
}

fn build_contours(outlines: &SolidCellOutlines2D, grid: Grid2D, lattice: &Outlines) -> ShadowContours2D {
    let rings: Vec<_> = outlines.chunks().values().flat_map(|chunk| chunk.rings.iter().map(Vec::as_slice)).collect();
    let contours = rings.iter().map(|ring| outlines.world_ring(ring).into_iter().map(Vec2::from_array).collect()).collect();
    let lattice_rings;
    let sweep_rectangles = match grid.layout {
        GridLayout2D::Rectangular => solid_rectangles(&rings),
        layout if layout.is_hexagonal() => {
            let mut interior = Vec::new();
            for cell in lattice.cells() {
                let Some(polygon) = grid.cell_local_polygon(cell) else { continue };
                let points = polygon.as_slice();
                let world = |[x, y]: [f32; 2]| outlines.world_from_grid.transform_point3(Vec3::new(x, y, 0.0)).truncate();
                for pair in points[1..].windows(2) {
                    interior.push([points[0], pair[0], pair[1]].map(world));
                }
            }
            return ShadowContours2D::new(contours, interior);
        }
        _ => {
            // Sweep in the original integer lattice so diagonal edges and holes remain exact.
            lattice_rings = outlines.chunks().keys().filter_map(|&chunk| lattice.lattice_rings(chunk)).flatten()
                .map(|ring| ring.iter().map(|point| point.map(|axis| axis as f32)).collect::<Vec<_>>()).collect::<Vec<_>>();
            solid_rectangles(&lattice_rings.iter().map(Vec::as_slice).collect::<Vec<_>>())
        }
    };
    let point = |point: [f32; 2]| {
        let [x, y] = match grid.layout {
            GridLayout2D::Rectangular => point,
            _ => iso_lattice_corner_local(point[0] as i64, point[1] as i64, grid.cell_size),
        };
        outlines.world_from_grid.transform_point3(Vec3::new(x, y, 0.0)).truncate()
    };
    let interior = sweep_rectangles.into_iter().flat_map(|[[left, bottom], [right, top]]| {
        let [a, b, c, d] = [[left, bottom], [right, bottom], [right, top], [left, top]].map(point);
        [[a, b, c], [a, c, d]]
    }).collect();
    ShadowContours2D::new(contours, interior)
}

/// Sweep the vertical edges in Grid space. Alternating interior spans preserve holes
/// and keep the solid tessellation separate from the original shadow-casting edges.
fn solid_rectangles(rings: &[&[[f32; 2]]]) -> Vec<[[f32; 2]; 2]> {
    let mut events = Vec::new();
    for ring in rings {
        for (&[x, y], &[next_x, next_y]) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if x == next_x && y != next_y {
                events.extend([[x, y], [x, next_y]]);
            }
        }
    }
    let mut columns: Vec<_> = events.iter().map(|&[x, _]| x).collect();
    me_base::sort::sort_by(&mut columns, f32::total_cmp);
    columns.dedup();
    me_base::sort::sort_by(&mut events, |[_, a], [_, b]| a.total_cmp(b));
    let mut active = BTreeSet::new();
    let mut rectangles = Vec::new();
    let mut bottom = events.first().map_or(0.0, |event| event[1]);
    for band in events.chunk_by(|a, b| a[1] == b[1]) {
        let top = band[0][1];
        let mut bounds = active.iter().copied().map(|index: usize| columns[index]);
        while let Some(left) = bounds.next() {
            let right = bounds.next().expect("closed SolidCell boundary has paired crossings");
            rectangles.push([[left, bottom], [right, top]]);
        }
        for &[x, _] in band {
            let x = columns.binary_search_by(|column| column.total_cmp(&x)).expect("event column is indexed");
            if !active.insert(x) { active.remove(&x); }
        }
        bottom = top;
    }
    rectangles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tessellation_preserves_holes_and_touching_islands() {
        let outer = [[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]];
        let hole = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let island = [[2.0, 2.0], [3.0, 2.0], [3.0, 3.0], [2.0, 3.0]];
        assert_eq!(solid_rectangles(&[&outer, &hole, &island]), [
            [[-2.0, -2.0], [2.0, -1.0]], [[-2.0, -1.0], [-1.0, 1.0]],
            [[1.0, -1.0], [2.0, 1.0]], [[-2.0, 1.0], [2.0, 2.0]], [[2.0, 2.0], [3.0, 3.0]],
        ]);
    }
}
