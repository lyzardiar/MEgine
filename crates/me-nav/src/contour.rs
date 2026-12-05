use crate::{heightfield::WalkSpan, regions::Regions};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Point {
    pub x: u32,
    pub z: u32,
    pub y: u32,
}

impl Point {
    pub fn turn(self, b: Self, c: Self) -> i64 {
        let (x, z) = (i64::from(self.x), i64::from(self.z));
        (i64::from(b.z) - z) * (i64::from(c.x) - x) - (i64::from(b.x) - x) * (i64::from(c.z) - z)
    }

    fn distance_xz(self, other: Self) -> f64 {
        (f64::from(other.x) - f64::from(self.x)).hypot(f64::from(other.z) - f64::from(self.z))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub start: Point,
    end: Point,
    pub across: Option<u32>,
}

pub(crate) fn trace(spans: &[WalkSpan], regions: &Regions, cell_size: f32) -> Vec<Vec<Edge>> {
    let mut boundaries = vec![Vec::new(); regions.count];
    for (id, span) in spans.iter().enumerate().filter(|(_, span)| span.active) {
        let region = regions.ids[id];
        let corners = [(0, 0), (0, 1), (1, 1), (1, 0)];
        let points: [Point; 4] = std::array::from_fn(|i| Point {
            x: span.x + corners[i].0, z: span.z + corners[i].1, y: regions.heights[id][i],
        });
        for dir in 0..4 {
            let across = span.neighbors[dir].map(|i| regions.ids[i as usize]).filter(|&r| r != u32::MAX);
            if across != Some(region) {
                boundaries[region as usize].push(Edge { start: points[dir], end: points[(dir + 1) % 4], across });
            }
        }
    }
    let max_edge = 12.0 / f64::from(cell_size);
    boundaries.into_iter().map(|mut edges| {
        edges.sort_unstable_by_key(|e| e.start);
        let mut ordered = Vec::with_capacity(edges.len());
        let mut i = 0;
        for _ in 0..edges.len() {
            let edge = edges[i];
            ordered.push(edge);
            i = edges.binary_search_by_key(&edge.end, |e| e.start).expect("closed monotone region");
        }
        simplify(&mut ordered, max_edge)
    }).collect()
}

fn coalesces(a: Edge, b: Edge) -> bool {
    a.across == b.across && (a.across.is_none() || a.start.turn(a.end, b.end) == 0)
}

fn simplify(edges: &mut [Edge], max_edge: f64) -> Vec<Edge> {
    let start = (0..edges.len()).find(|&i| !coalesces(edges[(i + edges.len() - 1) % edges.len()], edges[i]));
    let mut output = Vec::new();
    if let Some(start) = start {
        edges.rotate_left(start);
        let mut first = 0;
        while first < edges.len() {
            let mut end = first + 1;
            while end < edges.len() && coalesces(edges[end - 1], edges[end]) { end += 1; }
            let run = &edges[first..end];
            if run[0].across.is_some() {
                portal(run, max_edge.floor() as usize, &mut output);
            } else {
                exterior(run, max_edge, &mut output);
            }
            first = end;
        }
    } else {
        // An enclosed outline needs two anchors for the open-chain simplifier.
        let start = edges[0].start;
        let opposite = (1..edges.len()).max_by(|&a, &b| start.distance_xz(edges[a].start).total_cmp(&start.distance_xz(edges[b].start))).unwrap();
        exterior(&edges[..opposite], max_edge, &mut output);
        exterior(&edges[opposite..], max_edge, &mut output);
    }
    output
}

fn portal(run: &[Edge], max_cells: usize, out: &mut Vec<Edge>) {
    // Both sides choose cuts from the same end of the shared run.
    let reverse = run[0].start > run.last().unwrap().end;
    let mut first = 0;
    while first < run.len() {
        let count = if first == 0 && reverse { 1 + (run.len() - 1) % max_cells } else { max_cells };
        let end = (first + count).min(run.len());
        out.push(Edge { start: run[first].start, end: run[end - 1].end, across: run[first].across });
        first = end;
    }
}

fn exterior(run: &[Edge], max_edge: f64, out: &mut Vec<Edge>) {
    let mut pending = vec![(0, run.len())];
    while let Some((lo, hi)) = pending.pop() {
        let a = run[lo].start;
        let b = run[hi - 1].end;
        if hi == lo + 1 {
            out.push(run[lo]);
            continue;
        }
        let length = a.distance_xz(b);
        let mut split = (lo + hi) / 2;
        let mut error = 0.5;
        for i in lo + 1..hi {
            let p = run[i].start;
            // Preserve chords on the walkable side of the original outline.
            let turn = a.turn(b, p) as f64;
            let offset = if turn > 0.0 { f64::INFINITY } else { -turn / length };
            if offset > error {
                error = offset;
                split = i;
            }
        }
        if error > 0.5 || length > max_edge {
            pending.push((split, hi));
            pending.push((lo, split));
        } else {
            out.push(Edge { start: a, end: b, across: None });
        }
    }
}
