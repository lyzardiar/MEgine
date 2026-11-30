use super::{CellCoord, CubeCoord, GridLayout2D, deterministic_cube_round};

/// Visit both endpoints and all intermediate cells. Invalid endpoints produce no samples.
pub fn interpolate_stroke(layout: GridLayout2D, from: CellCoord, to: CellCoord, mut visit: impl FnMut(CellCoord)) {
    if !from.is_valid() || !to.is_valid() {
        return;
    }
    if layout.is_hexagonal() {
        interpolate_hex_stroke(layout, from, to, visit);
        return;
    }
    let (mut x, mut y) = (from.x, from.y);
    let dx = (to.x - x).abs();
    let dy = -(to.y - y).abs();
    let sx = (to.x - x).signum();
    let sy = (to.y - y).signum();
    let mut error = dx + dy;
    loop {
        visit(CellCoord::new(x, y));
        if (x, y) == (to.x, to.y) {
            break;
        }
        let twice = 2 * error;
        if twice >= dy { error += dy; x += sx; }
        if twice <= dx { error += dx; y += sy; }
    }
}

fn interpolate_hex_stroke(layout: GridLayout2D, from: CellCoord, to: CellCoord, mut visit: impl FnMut(CellCoord)) {
    let start = CubeCoord::from_cell(layout, from).expect("valid hexagonal start");
    let end = CubeCoord::from_cell(layout, to).expect("valid hexagonal end");
    let distance = start.distance(end);
    let mut previous = start;
    let mut previous_cell = from;
    visit(from);
    for step in 1..distance {
        let t = f64::from(step) / f64::from(distance);
        let q = f64::from(start.q) + t * f64::from(end.q - start.q);
        let r = f64::from(start.r) + t * f64::from(end.r - start.r);
        let remaining = distance - step;
        let next = deterministic_cube_round(q, r).and_then(|cube| {
            (previous.distance(cube) == 1 && cube.distance(end) == remaining).then_some((cube, cube.to_cell(layout)?))
        });
        // Odd offsets can put the preferred sample beyond the supported strip at the
        // coordinate limit. Continue through a legal face neighbor on a shortest path.
        let next = next.or_else(|| {
            layout.face_neighbors(previous_cell).find_map(|cell| {
                let cube = CubeCoord::from_cell(layout, cell)?;
                (cube.distance(end) == remaining).then_some((cube, cell))
            })
        });
        let Some((cube, cell)) = next else { return; };
        previous = cube;
        previous_cell = cell;
        visit(cell);
    }
    if distance != 0 {
        visit(to);
    }
}
