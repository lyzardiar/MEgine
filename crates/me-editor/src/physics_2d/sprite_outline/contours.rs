use std::collections::HashMap;

type Point = [u32; 2];
const ALPHA_CUTOFF: u8 = 128;
const INVALID_BOUNDARY: &str = "Sprite alpha does not form a valid polygon boundary";

/// Direction encoding for directed unit pixel edges with opaque pixels on their right (y down):
/// 0 = East (+x, solid south), 1 = South (+y, solid west),
/// 2 = West (-x, solid north), 3 = North (-y, solid east).
fn step_delta(dir: u8) -> (i64, i64) {
    match dir {
        0 => (1, 0),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (0, -1),
    }
}

/// Extracts all outer alpha island contours (up to `MAX_MULTIPOLYGON_PATHS`).
/// Diagonal touches are deterministically separated by turning right around opaque pixels,
/// enclosed holes are ignored, and no corner-count abort is imposed before RDP simplification.
pub(super) fn boundaries(rgba: &[u8], [width, height]: [u32; 2], [left, top, w, h]: [u32; 4]) -> Result<Vec<Vec<Point>>, &'static str> {
    let image_bytes = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
    if image_bytes != Some(rgba.len()) || w == 0 || h == 0
        || left.checked_add(w).is_none_or(|end| end > width) || top.checked_add(h).is_none_or(|end| end > height)
    {
        return Err("Sprite slice is outside the decoded image");
    }
    let solid = |x: i64, y: i64| {
        if x < 0 || x >= i64::from(w) || y < 0 || y >= i64::from(h) { return false; }
        let pixel = (top as usize + y as usize) * width as usize + left as usize + x as usize;
        rgba[pixel * 4 + 3] >= ALPHA_CUTOFF
    };

    // Map vertex -> bitmask of unused outgoing edge directions (bit `dir` set).
    let mut outgoing: HashMap<(u32, u32), u8> = HashMap::new();
    let mut edge_count = 0usize;
    for y in 0..i64::from(h) {
        for x in 0..i64::from(w) {
            if !solid(x, y) { continue; }
            let [ux, uy] = [x as u32, y as u32];
            if !solid(x, y - 1) {
                *outgoing.entry((ux, uy)).or_default() |= 1 << 0; // East along top edge
                edge_count += 1;
            }
            if !solid(x + 1, y) {
                *outgoing.entry((ux + 1, uy)).or_default() |= 1 << 1; // South along right edge
                edge_count += 1;
            }
            if !solid(x, y + 1) {
                *outgoing.entry((ux + 1, uy + 1)).or_default() |= 1 << 2; // West along bottom edge
                edge_count += 1;
            }
            if !solid(x - 1, y) {
                *outgoing.entry((ux, uy + 1)).or_default() |= 1 << 3; // North along left edge
                edge_count += 1;
            }
        }
    }
    if edge_count == 0 {
        return Err("Sprite slice is transparent at the alpha cutoff (128 of 255)");
    }

    // Collect candidate start vertices sorted deterministically (top-left first).
    let mut starts: Vec<(u32, u32)> = outgoing.keys().copied().collect();
    starts.sort_unstable_by_key(|&(x, y)| (y, x));

    let mut outers: Vec<(i128, Point, Vec<Point>)> = Vec::new();
    for start in starts {
        while let Some(&mask) = outgoing.get(&start) {
            if mask == 0 { break; }
            let start_dir = mask.trailing_zeros() as u8;
            let mut cur = start;
            let mut dir = start_dir;
            let mut raw_dirs: Vec<(Point, u8)> = Vec::new();
            loop {
                let entry = outgoing.get_mut(&cur).ok_or(INVALID_BOUNDARY)?;
                if *entry & (1 << dir) == 0 { return Err(INVALID_BOUNDARY); }
                *entry &= !(1 << dir);
                if *entry == 0 { outgoing.remove(&cur); }
                raw_dirs.push(([cur.0, cur.1], dir));
                let (dx, dy) = step_delta(dir);
                cur = ((i64::from(cur.0) + dx) as u32, (i64::from(cur.1) + dy) as u32);
                if cur == start { break; }
                // Right-hand rule keeps opaque pixels on our right and deterministically
                // separates diagonally touching pixels into disjoint outer contours.
                let next_mask = outgoing.get(&cur).copied().unwrap_or(0);
                let preferred = [(dir + 1) & 3, dir, (dir + 3) & 3, (dir + 2) & 3];
                dir = preferred.into_iter().find(|&cand| next_mask & (1 << cand) != 0).ok_or(INVALID_BOUNDARY)?;
            }
            // Collapse collinear edges to keep only true corners.
            let n = raw_dirs.len();
            if n < 4 { return Err(INVALID_BOUNDARY); }
            let mut ring: Vec<Point> = Vec::new();
            for i in 0..n {
                let prev_dir = raw_dirs[(i + n - 1) % n].1;
                let (pt, cur_dir) = raw_dirs[i];
                if prev_dir != cur_dir {
                    ring.push(pt);
                }
            }
            if ring.len() < 3 { return Err(INVALID_BOUNDARY); }
            let twice_area: i128 = ring.iter().zip(ring.iter().cycle().skip(1))
                .map(|(&[x0, y0], &[x1, y1])| i128::from(x0) * i128::from(y1) - i128::from(x1) * i128::from(y0)).sum();
            if twice_area > 0 {
                // Rotate ring to start at its lexicographic top-left vertex (min y, then min x).
                let top_left_idx = ring.iter().enumerate()
                    .min_by_key(|&(_, &[x, y])| (y, x))
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                ring.rotate_left(top_left_idx);
                let top_left = ring[0];
                outers.push((twice_area, top_left, ring));
            }
        }
    }
    if outers.is_empty() { return Err(INVALID_BOUNDARY); }
    outers.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| (a.1[1], a.1[0]).cmp(&(b.1[1], b.1[0]))));
    outers.truncate(me_physics::polygon2d::MAX_MULTIPOLYGON_PATHS);
    Ok(outers.into_iter().map(|(_, _, ring)| ring).collect())
}

#[cfg(test)]
pub(super) fn boundary(rgba: &[u8], size: [u32; 2], rect: [u32; 4]) -> Result<Vec<Point>, &'static str> {
    boundaries(rgba, size, rect)?.into_iter().next().ok_or(INVALID_BOUNDARY)
}
