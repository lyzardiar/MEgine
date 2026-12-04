use crate::{NavBakeSettings3D, heightfield::WalkSpan, settings::ceil_ratio};

pub(crate) fn erode(spans: &mut [WalkSpan], settings: NavBakeSettings3D) {
    for span in spans.iter_mut() {
        span.distance = if span.neighbors.contains(&None) { 0 } else { u16::MAX - 4 };
    }

    // Within a row the west span precedes this span. In the preceding row
    // the north, northwest and northeast spans have already been visited.
    for id in 0..spans.len() {
        relax(spans, id, [0, 3], [(0, 3), (3, 2)]);
    }
    for id in (0..spans.len()).rev() {
        relax(spans, id, [2, 1], [(2, 1), (1, 0)]);
    }

    let min_distance = 2 * ceil_ratio(settings.agent_radius, settings.cell_size);
    for span in spans.iter_mut() {
        span.active = u32::from(span.distance) >= min_distance;
    }
    for id in 0..spans.len() {
        for dir in 0..4 {
            let neighbor = spans[id].neighbors[dir];
            if !spans[id].active || neighbor.is_some_and(|other| !spans[other as usize].active) {
                spans[id].neighbors[dir] = None;
            }
        }
    }
}

fn relax(spans: &mut [WalkSpan], id: usize, orthogonal: [usize; 2], diagonal: [(usize, usize); 2]) {
    let mut distance = spans[id].distance;
    if distance == 0 { return; }
    for dir in orthogonal {
        if let Some(other) = spans[id].neighbors[dir] {
            distance = distance.min(spans[other as usize].distance + 2);
        }
    }
    for (a, b) in diagonal {
        // Check both ordered routes through the corner so an open route on
        // either side counts without connecting unrelated stacked spans.
        for (first, second) in [(a, b), (b, a)] {
            if let Some(other) = spans[id].neighbors[first].and_then(|next| spans[next as usize].neighbors[second]) {
                distance = distance.min(spans[other as usize].distance + 3);
            }
        }
    }
    spans[id].distance = distance;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NavTriangle3D, heightfield::{DIRS, build}, voxel::rasterize};

    fn quad(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [NavTriangle3D; 2] {
        [[a, b, c], [a, c, d]]
    }

    #[test]
    fn default_clearance_disconnects_119cm_and_preserves_160cm_across_grid_phases() {
        let settings = NavBakeSettings3D::default();
        for (width, is_open) in [(1.19, false), (1.60, true)] {
            for phase in [0.0, 0.019, 0.051, 0.1, 0.149, 0.199] {
                let left = 2.0 + phase;
                let right = left + width;
                let mut geometry = quad([0.0, 0.0, 0.0], [0.0, 0.0, 8.0], [6.0, 0.0, 8.0], [6.0, 0.0, 0.0]).to_vec();
                geometry.extend(quad([left, 0.0, 0.0], [left, 2.5, 0.0], [left, 2.5, 8.0], [left, 0.0, 8.0]));
                geometry.extend(quad([right, 0.0, 8.0], [right, 2.5, 8.0], [right, 2.5, 0.0], [right, 0.0, 0.0]));
                let mut spans = build(rasterize(&geometry, settings).unwrap().unwrap(), settings);
                erode(&mut spans, settings);
                let channel_open = spans.iter().any(|span| {
                    let x = (span.x as f32 + 0.5) * settings.cell_size;
                    span.active && span.z == 20 && left < x && x < right && span.neighbors[1].is_some()
                });
                assert_eq!(channel_open, is_open, "width {width}, grid phase {phase}");
            }
        }
    }

    #[test]
    fn two_pass_chamfer_is_symmetric_and_removes_incident_edges() {
        let size = 15_i32;
        let center = (7, 7);
        let mut ids = vec![None; (size * size) as usize];
        let mut spans = Vec::new();
        for z in 0..size {
            for x in 0..size {
                if (x, z) == center { continue; }
                ids[(z * size + x) as usize] = Some(spans.len() as u32);
                spans.push(WalkSpan { x: x as u32, z: z as u32, y: 0, neighbors: [None; 4], distance: 0, active: true });
            }
        }
        let index = |x, z| ((0..size).contains(&x) && (0..size).contains(&z)).then(|| ids[(z * size + x) as usize]).flatten();
        for span in &mut spans {
            span.neighbors = DIRS.map(|(dx, dz)| index(span.x as i32 + dx, span.z as i32 + dz));
        }
        erode(&mut spans, NavBakeSettings3D::default());
        for (x, z) in [(5, 5), (9, 5), (5, 9), (9, 9)] {
            let span = spans[index(x, z).unwrap() as usize];
            assert_eq!(span.distance, 5);
            assert!(!span.active);
            assert_eq!(span.neighbors, [None; 4]);
        }
        assert!(spans.iter().flat_map(|span| span.neighbors).flatten().all(|i| spans[i as usize].active));
    }
}
