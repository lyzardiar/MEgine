use super::CompositeBuildError2D as Error;
use num_rational::{BigRational, Ratio};
use std::{cmp::Ordering, collections::BTreeMap};

pub(super) const GRID_SCALE: f64 = 100_000.0;
pub(super) type GridPoint = [i64; 2];
pub(super) type ExactPoint = [BigRational; 2];
type Fraction = Ratio<i128>;

pub(super) fn quantize(point: [f64; 2]) -> Option<GridPoint> {
    let units = point.map(|value| (value * GRID_SCALE).round_ties_even());
    // Reserve an exact integer grid in f64 and enough headroom for i128 determinants.
    units.iter().all(|value| value.abs() <= (1u64 << 52) as f64).then(|| units.map(|value| value as i64))
}

pub(super) fn pairs<T: Copy>(ring: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

fn sub(a: GridPoint, b: GridPoint) -> GridPoint { [a[0] - b[0], a[1] - b[1]] }
fn cross(a: GridPoint, b: GridPoint) -> i128 { i128::from(a[0]) * i128::from(b[1]) - i128::from(a[1]) * i128::from(b[0]) }
fn dot(a: GridPoint, b: GridPoint) -> i128 { i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1]) }

#[derive(Clone, Copy)]
struct Bounds {
    min: GridPoint,
    max: GridPoint,
}

impl Bounds {
    fn of(points: &[GridPoint]) -> Self {
        let mut bounds = Self { min: points[0], max: points[0] };
        for p in &points[1..] {
            bounds.min = [bounds.min[0].min(p[0]), bounds.min[1].min(p[1])];
            bounds.max = [bounds.max[0].max(p[0]), bounds.max[1].max(p[1])];
        }
        bounds
    }

    fn intersects(self, other: Self) -> bool {
        (0..2).all(|axis| self.min[axis] <= other.max[axis] && other.min[axis] <= self.max[axis])
    }

    fn contains_sample(self, edge: Edge, t: Fraction) -> bool {
        (0..2).all(|axis| !edge.axis_cmp(axis, self.min[axis], t).is_lt() && !edge.axis_cmp(axis, self.max[axis], t).is_gt())
    }
}

#[derive(Clone, Copy)]
struct Edge {
    a: GridPoint,
    b: GridPoint,
    delta: GridPoint,
    bounds: Bounds,
}

#[derive(Clone, Copy)]
enum Intersection {
    None,
    Point(Fraction),
    Collinear,
}

impl Edge {
    fn new(a: GridPoint, b: GridPoint) -> Self { Self { a, b, delta: sub(b, a), bounds: Bounds::of(&[a, b]) } }

    fn intersection(self, other: Self) -> Intersection {
        if !self.bounds.intersects(other.bounds) { return Intersection::None; }
        let delta = sub(other.a, self.a);
        let den = cross(self.delta, other.delta);
        if den == 0 {
            return if cross(delta, self.delta) == 0 { Intersection::Collinear } else { Intersection::None };
        }
        let a = cross(delta, other.delta) * den.signum();
        let b = cross(delta, self.delta) * den.signum();
        let den = den.abs();
        if (0..=den).contains(&a) && (0..=den).contains(&b) {
            Intersection::Point(Fraction::new(a, den))
        } else {
            Intersection::None
        }
    }

    fn parameter(self, point: GridPoint) -> Option<Fraction> {
        let axis = usize::from(self.delta[0].abs() < self.delta[1].abs());
        (self.bounds.min[axis]..=self.bounds.max[axis]).contains(&point[axis])
            .then(|| Fraction::new(i128::from(point[axis] - self.a[axis]), i128::from(self.delta[axis])))
    }

    fn exact_point(self, t: Fraction) -> ExactPoint {
        std::array::from_fn(|axis| {
            let den = (*t.denom()).into();
            let n = BigRational::from_integer(self.a[axis].into());
            n + BigRational::new((i128::from(self.delta[axis])).into(), den) * BigRational::from_integer((*t.numer()).into())
        })
    }

    fn axis_cmp(self, axis: usize, value: i64, t: Fraction) -> Ordering {
        cmp_at(i128::from(self.a[axis] - value), i128::from(self.b[axis] - value), t)
    }
}

// Exact sign of linear interpolation, without a product of two determinants.
// The sampled parameter is strictly inside an atomic segment.
fn cmp_at(a: i128, b: i128, t: Fraction) -> Ordering {
    if a == 0 { return b.cmp(&0); }
    if b == 0 || a.signum() == b.signum() { return a.cmp(&0); }
    let split = Fraction::new(a.abs(), a.abs() + b.abs());
    if a < 0 { t.cmp(&split) } else { split.cmp(&t) }
}

struct Source {
    bounds: Bounds,
    edges: Vec<Edge>,
}

impl Source {
    fn new(index: usize, mut points: Vec<GridPoint>) -> Result<Self, Error> {
        let invalid = Error::QuantizedSourceTopology { source: index };
        if points.len() < 3 || pairs(&points).any(|(a, b)| a == b) { return Err(invalid); }
        let area = pairs(&points).map(|(a, b)| cross(sub(a, points[0]), sub(b, points[0]))).sum::<i128>();
        if area == 0 { return Err(invalid); }
        if area < 0 { points.reverse(); }
        let mut edges: Vec<_> = pairs(&points).map(|(a, b)| Edge::new(a, b)).collect();
        for (i, &a) in edges.iter().enumerate() {
            for (j, &b) in edges.iter().enumerate().skip(i + 1) {
                let adjacent = j == i + 1 || (i == 0 && j + 1 == edges.len());
                match a.intersection(b) {
                    Intersection::None => {}
                    Intersection::Point(_) if adjacent => {}
                    Intersection::Collinear if adjacent && dot(a.delta, b.delta) > 0 => {}
                    _ => return Err(invalid),
                }
            }
        }
        me_base::sort::sort_unstable_by_key(&mut edges, |edge| edge.bounds.min[0]);
        Ok(Self { bounds: Bounds::of(&points), edges })
    }

    fn covers_right(&self, edge: Edge, t: Fraction) -> bool {
        if !self.bounds.contains_sample(edge, t) { return false; }
        let mut inside = false;
        for &side in &self.edges {
            let relation = cmp_at(cross(side.delta, sub(edge.a, side.a)), cross(side.delta, sub(edge.b, side.a)), t);
            if relation.is_eq() && side.bounds.contains_sample(edge, t) { return dot(side.delta, edge.delta) < 0; }
            let above = |p: GridPoint| edge.axis_cmp(1, p[1], t).is_lt();
            if above(side.a) != above(side.b) && relation.is_gt() == (side.delta[1] > 0) { inside = !inside; }
        }
        inside
    }
}

pub(super) fn outlines(input: Vec<Vec<GridPoint>>) -> Result<(Vec<ExactPoint>, Vec<Vec<usize>>), Error> {
    let sources = input.into_iter().enumerate().map(|(i, points)| Source::new(i, points)).collect::<Result<Vec<_>, _>>()?;
    let mut points = BTreeMap::new();
    let mut boundary = BTreeMap::new();
    let mut intern = |point| { let next = points.len(); *points.entry(point).or_insert(next) };
    let mut cut = Vec::new();
    let mut candidates = Vec::new();
    for (owner, source) in sources.iter().enumerate() {
        for &edge in &source.edges {
            candidates.clear();
            candidates.extend(sources.iter().enumerate().filter_map(|(i, source)| (i != owner && source.bounds.intersects(edge.bounds)).then_some(source)));
            // Scratch cuts belong to one edge, even when the input has many intersections.
            cut.clear();
            cut.extend([Fraction::from_integer(0), Fraction::from_integer(1)]);
            for source in &candidates {
                let end = source.edges.partition_point(|other| other.bounds.min[0] <= edge.bounds.max[0]);
                for &other in &source.edges[..end] {
                    match edge.intersection(other) {
                        Intersection::None => {}
                        Intersection::Point(t) => cut.push(t),
                        Intersection::Collinear => cut.extend([other.a, other.b].into_iter().filter_map(|p| edge.parameter(p))),
                    }
                }
            }
            cut.sort_unstable();
            cut.dedup();
            for interval in cut.windows(2) {
                let [a, b] = [interval[0], interval[1]];
                // The mediant is strictly between the endpoints and fits the determinant budget.
                let sample = Fraction::new_raw(a.numer() + b.numer(), a.denom() + b.denom());
                if candidates.iter().any(|source| source.covers_right(edge, sample)) { continue; }
                let from = intern(edge.exact_point(a));
                let to = intern(edge.exact_point(b));
                boundary.insert((from, to), edge.delta);
            }
        }
    }
    if boundary.is_empty() { return Err(Error::EmptyUnion); }
    let mut indices = vec![0; points.len()];
    let points = points.into_iter().enumerate().map(|(i, (point, old))| { indices[old] = i; point }).collect::<Vec<_>>();
    let boundary = boundary.into_iter().map(|((a, b), d)| ((indices[a], indices[b]), d)).collect::<BTreeMap<_, _>>();
    let rings = trace_rings(points.len(), &boundary)?;
    Ok((points, rings))
}

fn angle_cmp(a: GridPoint, b: GridPoint) -> Ordering {
    let half = |p: GridPoint| p[1] < 0 || (p[1] == 0 && p[0] < 0);
    half(a).cmp(&half(b)).then_with(|| cross(b, a).cmp(&0))
}

fn trace_rings(point_count: usize, boundary: &BTreeMap<(usize, usize), GridPoint>) -> Result<Vec<Vec<usize>>, Error> {
    let edges: Vec<_> = boundary.iter().map(|(&ends, &direction)| (ends, direction)).collect();
    let mut outgoing = vec![Vec::new(); point_count];
    for (index, &((from, _), _)) in edges.iter().enumerate() { outgoing[from].push(index); }
    for fan in &mut outgoing {
        me_base::sort::sort_unstable_by(fan, |&a, &b| angle_cmp(edges[a].1, edges[b].1));
        if fan.windows(2).any(|ids| angle_cmp(edges[ids[0]].1, edges[ids[1]].1).is_eq()) { return Err(Error::BoundaryTopology); }
    }
    let mut previous_count = vec![0; edges.len()];
    let mut next = Vec::with_capacity(edges.len());
    for &((_, to), [dx, dy]) in &edges {
        let fan = &outgoing[to];
        if fan.is_empty() { return Err(Error::BoundaryTopology); }
        let i = fan.partition_point(|&edge| angle_cmp(edges[edge].1, [-dx, -dy]).is_lt());
        let successor = fan[(i + fan.len() - 1) % fan.len()];
        previous_count[successor] += 1;
        next.push(successor);
    }
    if previous_count.iter().any(|&degree| degree != 1) { return Err(Error::BoundaryTopology); }

    let mut visited = vec![false; edges.len()];
    let mut rings = Vec::new();
    for first in 0..edges.len() {
        if visited[first] { continue; }
        let start = edges[first].0.0;
        let mut path = vec![start];
        let mut positions = BTreeMap::from([(start, 0)]);
        let mut edge = first;
        while !std::mem::replace(&mut visited[edge], true) {
            let end = edges[edge].0.1;
            if let Some(&begin) = positions.get(&end) {
                // Split a boundary walk at repeated vertices. A point contact never bridges two rings.
                let cycle = &path[begin..];
                let mut ring: Vec<_> = cycle.iter().copied().enumerate().filter_map(|(i, b)| {
                    let a = cycle[(i + cycle.len() - 1) % cycle.len()];
                    let c = cycle[(i + 1) % cycle.len()];
                    let [incoming, leaving] = [boundary[&(a, b)], boundary[&(b, c)]];
                    (outgoing[b].len() > 1 || cross(incoming, leaving) != 0 || dot(incoming, leaving) <= 0).then_some(b)
                }).collect();
                if ring.len() < 3 { return Err(Error::BoundaryTopology); }
                let first = ring.iter().enumerate().min_by_key(|&(_, id)| id).ok_or(Error::BoundaryTopology)?.0;
                ring.rotate_left(first);
                rings.push(ring);
                for point in path.drain(begin + 1..) { positions.remove(&point); }
            } else {
                positions.insert(end, path.len());
                path.push(end);
            }
            edge = next[edge];
        }
        if edge != first || path.len() != 1 { return Err(Error::BoundaryTopology); }
    }
    rings.sort_unstable();
    Ok(rings)
}
