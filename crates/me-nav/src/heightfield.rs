use crate::{NavBakeSettings3D, settings::{ceil_ratio, floor_ratio}, voxel::SolidHeightfield};

// West, south, east, north, with the opposite direction at (d + 2) % 4.
pub(crate) const DIRS: [(i32, i32); 4] = [(-1, 0), (0, 1), (1, 0), (0, -1)];

#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkSpan {
    pub x: u32,
    pub z: u32,
    pub y: u32,
    pub neighbors: [Option<u32>; 4],
    pub distance: u16,
    pub active: bool,
}

pub(crate) fn build(field: SolidHeightfield, settings: NavBakeSettings3D) -> Vec<WalkSpan> {
    let [nx, _, nz] = field.dims;
    let min_height = ceil_ratio(settings.agent_height, settings.cell_height);
    let max_step = floor_ratio(settings.max_step_height, settings.cell_height);
    let mut spans = Vec::new();
    let mut ceilings = Vec::new();
    let mut offsets = Vec::with_capacity(field.columns.len() + 1);
    for (column_id, column) in field.columns.into_iter().enumerate() {
        offsets.push(spans.len());
        let x = column_id as u32 % nx;
        let z = column_id as u32 / nx;
        for (i, solid) in column.iter().enumerate() {
            let ceiling = column.get(i + 1).map_or(u32::MAX, |next| next.min);
            if solid.walkable && ceiling - solid.max >= min_height {
                spans.push(WalkSpan { x, z, y: solid.max, neighbors: [None; 4], distance: 0, active: true });
                ceilings.push(ceiling);
            }
        }
    }
    offsets.push(spans.len());

    for id in 0..spans.len() {
        let WalkSpan { x, z, y, .. } = spans[id];
        for (direction, (dx, dz)) in DIRS.into_iter().enumerate() {
            let x = x.wrapping_add_signed(dx);
            let z = z.wrapping_add_signed(dz);
            if x >= nx || z >= nz {
                continue;
            }
            let column_id = (z * nx + x) as usize;
            let start = offsets[column_id];
            let column = &spans[start..offsets[column_id + 1]];
            let first = column.partition_point(|s| s.y < y.saturating_sub(max_step));
            let best = column.iter().enumerate().skip(first).take_while(|(_, s)| s.y <= y + max_step)
                .filter(|&(i, s)| ceilings[id].min(ceilings[start + i]).saturating_sub(y.max(s.y)) >= min_height)
                .min_by_key(|(_, s)| (s.y.abs_diff(y), s.y));
            spans[id].neighbors[direction] = best.map(|(i, _)| (start + i) as u32);
        }
    }
    for id in 0..spans.len() {
        for direction in 0..DIRS.len() {
            if let Some(other) = spans[id].neighbors[direction] {
                if spans[other as usize].neighbors[(direction + 2) % 4] != Some(id as u32) {
                    spans[id].neighbors[direction] = None;
                }
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NavTriangle3D, voxel::rasterize};

    fn floor(x0: f32, x1: f32, y: f32) -> [NavTriangle3D; 2] {
        let a = [x0, y, 0.0];
        let b = [x0, y, 1.0];
        let c = [x1, y, 1.0];
        let d = [x1, y, 0.0];
        [[a, b, c], [a, c, d]]
    }

    #[test]
    fn minimum_open_height_includes_equality() {
        let settings = NavBakeSettings3D::default();
        for (height, passes) in [(1.95, false), (2.00, true)] {
            let mut geometry = floor(0.0, 1.0, 0.0).to_vec();
            geometry.extend(floor(0.0, 1.0, height).map(|[a, b, c]| [a, c, b]));
            let spans = build(rasterize(&geometry, settings).unwrap().unwrap(), settings);
            assert_eq!(!spans.is_empty(), passes);
            assert!(spans.iter().all(|s| s.y == 0));
        }
    }

    #[test]
    fn step_height_and_cross_cell_headroom_both_gate_mutual_links() {
        let settings = NavBakeSettings3D::default();
        for (step, ceiling, connects) in [(0.40, 2.4, true), (0.45, 2.5, false), (0.40, 2.3, false)] {
            let mut geometry = floor(0.0, 1.0, 0.0).to_vec();
            geometry.extend(floor(1.0, 2.0, step));
            geometry.extend(floor(0.0, 1.0, ceiling).map(|[a, b, c]| [a, c, b]));
            let spans = build(rasterize(&geometry, settings).unwrap().unwrap(), settings);
            let (id, lower) = spans.iter().enumerate().find(|(_, s)| s.x == 4 && s.z == 1).unwrap();
            let upper = spans.iter().find(|s| s.x == 5 && s.z == 1).unwrap();
            assert_eq!(lower.neighbors[2].is_some(), connects);
            assert_eq!(upper.neighbors[0], connects.then_some(id as u32));
        }
    }
}
