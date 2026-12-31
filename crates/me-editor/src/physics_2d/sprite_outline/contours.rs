use me_physics::polygon2d::MAX_POLYGON_VERTICES;

type Point = [u32; 2];
const ALPHA_CUTOFF: u8 = 128;
const INVALID_BOUNDARY: &str = "Sprite alpha does not form a valid polygon boundary";

struct Corner {
    point: Point,
    axis: usize,
    forward: bool,
}

impl Corner {
    fn distance_to(&self, point: Point) -> Option<u32> {
        let axis = self.axis;
        if self.point[1 - axis] != point[1 - axis] { return None; }
        let distance = if self.forward { point[axis].checked_sub(self.point[axis]) } else { self.point[axis].checked_sub(point[axis]) };
        distance.filter(|&d| d > 0)
    }
}

pub(super) fn boundary(rgba: &[u8], [width, height]: [u32; 2], [left, top, w, h]: [u32; 4]) -> Result<Vec<Point>, &'static str> {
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
    let mut corners = Vec::new();
    for y in 0..=h {
        for x in 0..=w {
            let [px, py] = [i64::from(x), i64::from(y)];
            let [nw, ne, sw, se] = [solid(px - 1, py - 1), solid(px, py - 1), solid(px - 1, py), solid(px, py)];
            if nw == se && ne == sw && nw != ne {
                return Err("Sprite outline touches at a diagonal pixel corner. Use one edge-connected outline.");
            }
            let filled = u8::from(nw) + u8::from(ne) + u8::from(sw) + u8::from(se);
            if filled != 1 && filled != 3 { continue; }
            if corners.len() == MAX_POLYGON_VERTICES {
                return Err("Sprite outline exceeds 64 corners. Simplify the source alpha before generating.");
            }
            // Each turn has one outgoing edge with opaque pixels on its right.
            let (axis, forward) = if se && !ne { (0, true) } else if nw && !sw { (0, false) } else { (1, sw && !se) };
            corners.push(Corner { point: [x, y], axis, forward });
        }
    }
    if corners.is_empty() { return Err("Sprite slice is transparent at the alpha cutoff (128 of 255)"); }
    trace(corners)
}

fn trace(corners: Vec<Corner>) -> Result<Vec<Point>, &'static str> {
    let mut visited = vec![false; corners.len()];
    let mut outer = None;
    let (mut islands, mut holes) = (false, false);
    for start in 0..corners.len() {
        if visited[start] { continue; }
        let mut ring = Vec::new();
        let mut current = start;
        while !std::mem::replace(&mut visited[current], true) {
            let corner = &corners[current];
            ring.push(corner.point);
            current = corners.iter().enumerate().filter_map(|(i, next)| corner.distance_to(next.point).map(|distance| (distance, i)))
                .min().ok_or(INVALID_BOUNDARY)?.1;
        }
        if current != start { return Err(INVALID_BOUNDARY); }
        let twice_area: i128 = ring.iter().zip(ring.iter().cycle().skip(1))
            .map(|(&[x0, y0], &[x1, y1])| i128::from(x0) * i128::from(y1) - i128::from(x1) * i128::from(y0)).sum();
        match twice_area.cmp(&0) {
            std::cmp::Ordering::Less => holes = true,
            std::cmp::Ordering::Equal => return Err(INVALID_BOUNDARY),
            std::cmp::Ordering::Greater if outer.is_some() => islands = true,
            std::cmp::Ordering::Greater => outer = Some(ring),
        }
    }
    match (islands, holes) {
        (true, true) => Err("Sprite alpha contains disconnected islands and enclosed holes"),
        (true, false) => Err("Sprite alpha contains disconnected islands. Use one connected outline."),
        (false, true) => Err("Sprite alpha contains enclosed holes. Use a solid outline without holes."),
        (false, false) => outer.ok_or(INVALID_BOUNDARY),
    }
}
