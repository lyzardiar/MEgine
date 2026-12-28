use super::{Error, union::{ExactPoint, GRID_SCALE, pairs}};
use me_base::Vec2;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};
use rapier2d::glamx::glam::DVec2;
use robust::{Coord, orient2d};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet}};

pub(super) struct Ring {
    pub indices: Vec<usize>,
    pub is_hole: bool,
    pub island: usize,
}

pub(super) fn orientation(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let coord = |p: DVec2| Coord { x: p.x, y: p.y };
    orient2d(coord(a), coord(b), coord(c))
}

fn exact_orientation([a, b, c]: [&ExactPoint; 3]) -> BigRational {
    (&b[0] - &a[0]) * (&c[1] - &a[1]) - (&b[1] - &a[1]) * (&c[0] - &a[0])
}

fn exact_contains(points: &[ExactPoint], ring: &[usize], point: &ExactPoint) -> Option<bool> {
    let mut inside = false;
    for (a, b) in pairs(ring) {
        let (a, b) = (&points[a], &points[b]);
        let between = |axis: usize| &point[axis] >= (&a[axis]).min(&b[axis]) && &point[axis] <= (&a[axis]).max(&b[axis]);
        if !between(1) { continue; }
        let side = exact_orientation([a, b, point]);
        if side.is_zero() && between(0) { return None; }
        if (a[1] > point[1]) != (b[1] > point[1]) && (side > BigRational::zero()) == (b[1] > a[1]) { inside = !inside; }
    }
    Some(inside)
}

fn runtime_contains(points: &[Vec2], ring: &[usize], point: DVec2) -> Option<bool> {
    let mut inside = false;
    for (a, b) in pairs(ring) {
        let (a, b) = (points[a].as_dvec2(), points[b].as_dvec2());
        let side = orientation(a, b, point);
        if side == 0.0 && point.cmpge(a.min(b)).all() && point.cmple(a.max(b)).all() { return None; }
        if (a.y > point.y) != (b.y > point.y) && (side > 0.0) == (b.y > a.y) { inside = !inside; }
    }
    Some(inside)
}

fn compare_points(a: Vec2, b: Vec2) -> Ordering { a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)) }

pub(super) fn runtime_rings(exact: &[ExactPoint], mut rings: Vec<Vec<usize>>, origin: DVec2) -> Result<(Vec<Vec2>, Vec<Ring>), Error> {
    let used: BTreeSet<_> = rings.iter().flatten().copied().collect();
    let mut points = vec![Vec2::ZERO; exact.len()];
    let mut unique = BTreeSet::new();
    for &id in &used {
        let convert = |value: &BigRational, origin| value.to_f64().map(|value| (value / GRID_SCALE + origin) as f32).filter(|v| v.is_finite())
            .map(|value| if value == 0.0 { 0.0 } else { value }).ok_or(Error::RuntimeTopology);
        let [x, y] = [convert(&exact[id][0], origin.x)?, convert(&exact[id][1], origin.y)?];
        if !unique.insert((x.to_bits(), y.to_bits())) { return Err(Error::RuntimeTopology); }
        points[id] = Vec2::new(x, y);
    }

    let two = BigRational::from_integer(2.into());
    let mut holes = Vec::with_capacity(rings.len());
    let mut containers = Vec::with_capacity(rings.len());
    for (i, ring) in rings.iter().enumerate() {
        let [a, b] = [ring[0], ring[1]];
        let edge_sample = std::array::from_fn(|axis| (&exact[a][axis] + &exact[b][axis]) / &two);
        let runtime_sample = (points[a].as_dvec2() + points[b].as_dvec2()) * 0.5;
        let mut nesting = Vec::new();
        for (j, candidate) in rings.iter().enumerate() {
            if i == j { continue; }
            let inside = exact_contains(exact, candidate, &edge_sample).ok_or(Error::BoundaryTopology)?;
            if runtime_contains(&points, candidate, runtime_sample) != Some(inside) { return Err(Error::RuntimeTopology); }
            if inside { nesting.push(j); }
        }
        let turn = exact_orientation([&exact[*ring.last().unwrap()], &exact[a], &exact[b]]);
        let is_hole = turn < BigRational::zero();
        if turn.is_zero() || is_hole != (nesting.len() % 2 != 0) { return Err(Error::BoundaryTopology); }
        holes.push(is_hole);
        containers.push(nesting);
    }
    validate_contact_fans(exact, &points, &rings)?;

    for (ring, &is_hole) in rings.iter_mut().zip(&holes) {
        let first = (0..ring.len()).min_by(|&a, &b| compare_points(points[ring[a]], points[ring[b]])).unwrap();
        ring.rotate_left(first);
        let turn = orientation(points[*ring.last().unwrap()].as_dvec2(), points[ring[0]].as_dvec2(), points[ring[1]].as_dvec2());
        if turn == 0.0 || (turn < 0.0) != is_hole { return Err(Error::RuntimeTopology); }
    }
    let compare_rings = |a: usize, b: usize| rings[a].iter().map(|&id| points[id]).zip(rings[b].iter().map(|&id| points[id]))
        .map(|(a, b)| compare_points(a, b)).find(|order| !order.is_eq()).unwrap_or_else(|| rings[a].len().cmp(&rings[b].len()));
    let mut outer: Vec<_> = (0..rings.len()).filter(|&i| !holes[i]).collect();
    me_base::sort::sort_unstable_by(&mut outer, |&a, &b| compare_rings(a, b));
    let mut islands = vec![0; rings.len()];
    for (island, i) in outer.into_iter().enumerate() { islands[i] = island; }
    for (i, &is_hole) in holes.iter().enumerate() {
        if !is_hole { continue; }
        let owner = containers[i].iter().copied().filter(|&j| !holes[j]).max_by_key(|&j| containers[j].len()).ok_or(Error::BoundaryTopology)?;
        islands[i] = islands[owner];
    }
    let mut order: Vec<_> = (0..rings.len()).collect();
    me_base::sort::sort_unstable_by(&mut order, |&a, &b| (islands[a], holes[a]).cmp(&(islands[b], holes[b])).then_with(|| compare_rings(a, b)));
    let mut compact = Vec::with_capacity(used.len());
    let mut remap = vec![0; points.len()];
    for id in used { remap[id] = compact.len(); compact.push(points[id]); }
    let result = order.into_iter().map(|i| Ring { indices: rings[i].iter().map(|&id| remap[id]).collect(), is_hole: holes[i], island: islands[i] }).collect();
    Ok((compact, result))
}

fn validate_contact_fans(exact: &[ExactPoint], points: &[Vec2], rings: &[Vec<usize>]) -> Result<(), Error> {
    let mut fans = BTreeMap::<usize, Vec<usize>>::new();
    for ring in rings {
        for (a, b) in pairs(ring) { fans.entry(a).or_default().push(b); fans.entry(b).or_default().push(a); }
    }
    for (id, mut exact_order) in fans.into_iter().filter(|(_, fan)| fan.len() > 2) {
        let mut runtime_order = exact_order.clone();
        let center = &exact[id];
        let runtime = points[id].as_dvec2();
        let zero = BigRational::zero();
        let exact_cmp = |a: usize, b: usize| {
            let half = |i: usize| exact[i][1] < center[1] || (exact[i][1] == center[1] && exact[i][0] < center[0]);
            half(a).cmp(&half(b)).then_with(|| exact_orientation([center, &exact[b], &exact[a]]).cmp(&zero))
        };
        let runtime_cmp = |a: usize, b: usize| {
            let half = |p: DVec2| p.y < runtime.y || (p.y == runtime.y && p.x < runtime.x);
            let (a, b) = (points[a].as_dvec2(), points[b].as_dvec2());
            half(a).cmp(&half(b)).then_with(|| orientation(runtime, b, a).partial_cmp(&0.0).unwrap())
        };
        me_base::sort::sort_unstable_by(&mut exact_order, |&a, &b| exact_cmp(a, b));
        me_base::sort::sort_unstable_by(&mut runtime_order, |&a, &b| runtime_cmp(a, b));
        if runtime_order.windows(2).any(|p| runtime_cmp(p[0], p[1]).is_eq()) { return Err(Error::RuntimeTopology); }
        let start = runtime_order.iter().position(|&p| p == exact_order[0]).unwrap();
        runtime_order.rotate_left(start);
        if exact_order != runtime_order { return Err(Error::RuntimeTopology); }
    }
    Ok(())
}

fn polygon_area(points: &[Vec2], indices: &[usize]) -> f64 {
    let first = points[indices[0]].as_dvec2();
    indices[1..].windows(2).map(|edge| orientation(first, points[edge[0]].as_dvec2(), points[edge[1]].as_dvec2())).sum::<f64>() * 0.5
}

pub(super) fn decompose(points: &[Vec2], rings: &[Ring]) -> Result<(f64, Vec<Vec<usize>>), Error> {
    let mut boundary = BTreeSet::new();
    let mut area = 0.0;
    let mut area_scale = 0.0;
    for ring in rings {
        let ring_area = polygon_area(points, &ring.indices);
        if !ring_area.is_finite() || ring_area == 0.0 || (ring_area < 0.0) != ring.is_hole { return Err(Error::RuntimeTopology); }
        area += ring_area;
        area_scale += ring_area.abs();
        for edge in pairs(&ring.indices) {
            if boundary.contains(&(edge.1, edge.0)) || !boundary.insert(edge) { return Err(Error::BoundaryTopology); }
        }
    }
    if !area.is_finite() || area <= 0.0 { return Err(Error::AreaMismatch); }
    let mut pieces = triangulate(points, &boundary)?;
    let outline = &rings[0].indices;
    if rings.len() == 1 && (0..outline.len()).all(|i| {
        let [a, b, c] = [outline[i], outline[(i + 1) % outline.len()], outline[(i + 2) % outline.len()]].map(|id| points[id].as_dvec2());
        orientation(a, b, c) > 0.0
    }) {
        pieces = vec![outline.clone()];
    }

    let mut exterior = BTreeSet::new();
    let mut interior = BTreeMap::<(usize, usize), [u32; 2]>::new();
    let mut piece_area = 0.0;
    for piece in &pieces {
        let current = polygon_area(points, piece);
        if !current.is_finite() || current <= 0.0 { return Err(Error::Decomposition); }
        piece_area += current;
        for (a, b) in pairs(piece) {
            if boundary.contains(&(a, b)) {
                if !exterior.insert((a, b)) { return Err(Error::Decomposition); }
            } else {
                interior.entry((a.min(b), a.max(b))).or_default()[usize::from(a > b)] += 1;
            }
        }
    }
    if exterior != boundary || interior.values().any(|&count| count != [1, 1]) { return Err(Error::Decomposition); }
    if (piece_area - area).abs() > 1e-10 * area_scale { return Err(Error::AreaMismatch); }
    Ok((area, pieces))
}

fn triangulate(points: &[Vec2], boundary: &BTreeSet<(usize, usize)>) -> Result<Vec<Vec<usize>>, Error> {
    let points: Vec<_> = points.iter().map(|p| Point2::new(f64::from(p.x), f64::from(p.y))).collect();
    let mut conflict = false;
    let cdt = ConstrainedDelaunayTriangulation::<_>::try_bulk_load_cdt(
        points.clone(), boundary.iter().map(|&(a, b)| [a, b]).collect(), |_| conflict = true,
    ).map_err(|_| Error::RuntimeTopology)?;
    if conflict || cdt.num_vertices() != points.len() || cdt.num_constraints() != boundary.len() { return Err(Error::RuntimeTopology); }
    let mut neighbors = vec![Vec::new(); cdt.num_all_faces()];
    for edge in cdt.undirected_edges() {
        let [a, b] = edge.vertices().map(|v| v.index());
        let constraint = edge.is_constraint_edge();
        if constraint != (boundary.contains(&(a, b)) || boundary.contains(&(b, a))) { return Err(Error::RuntimeTopology); }
        let directed = edge.as_directed();
        let [left, right] = [directed.face().index(), directed.rev().face().index()];
        neighbors[left].push((right, constraint));
        neighbors[right].push((left, constraint));
    }
    // The unbounded face is empty. Every boundary constraint switches solid parity.
    let outer = cdt.outer_face().index();
    let mut solid = vec![None; cdt.num_all_faces()];
    solid[outer] = Some(false);
    let mut pending = vec![outer];
    while let Some(face) = pending.pop() {
        for &(other, boundary) in &neighbors[face] {
            let inside = solid[face].unwrap() ^ boundary;
            match solid[other] {
                Some(previous) if previous != inside => return Err(Error::Decomposition),
                Some(_) => {}
                None => { solid[other] = Some(inside); pending.push(other); }
            }
        }
    }
    if solid.iter().any(Option::is_none) { return Err(Error::Decomposition); }
    let mut triangles = Vec::new();
    for face in cdt.inner_faces().filter(|face| solid[face.index()] == Some(true)) {
        let mut triangle = face.vertices().map(|v| v.index());
        let first = (0..3).min_by_key(|&i| triangle[i]).unwrap();
        triangle.rotate_left(first);
        triangles.push(triangle.to_vec());
    }
    if triangles.is_empty() { return Err(Error::Decomposition); }
    triangles.sort_unstable();
    Ok(triangles)
}
