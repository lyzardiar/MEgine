use crate::{NavBakeSettings3D, heightfield::WalkSpan, settings::ceil_ratio};

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Plane {
    dx: i32,
    dz: i32,
    offset: i32,
}

pub(crate) struct Regions {
    pub ids: Vec<u32>,
    pub heights: Vec<[u32; 4]>,
    pub count: usize,
}

fn remove_small_components(spans: &mut [WalkSpan], minimum: u32) {
    if minimum <= 1 { return; }
    let mut seen = vec![false; spans.len()];
    let mut queue = Vec::new();
    for id in 0..spans.len() {
        if seen[id] || !spans[id].active { continue; }
        queue.clear();
        queue.push(id);
        seen[id] = true;
        let mut cursor = 0;
        while let Some(&current) = queue.get(cursor) {
            for next in spans[current].neighbors.into_iter().flatten().map(|v| v as usize) {
                if spans[next].active && !seen[next] {
                    seen[next] = true;
                    queue.push(next);
                }
            }
            cursor += 1;
        }
        if queue.len() < minimum as usize {
            for &i in &queue { spans[i].active = false; }
        }
    }
}

// Descending plateaus form watershed basins. A plateau touching several basins
// joins the earliest one; entirely new plateaus seed the next basin.
fn watershed(spans: &[WalkSpan]) -> Vec<u32> {
    let mut buckets = Vec::<Vec<usize>>::new();
    for (i, span) in spans.iter().enumerate().filter(|(_, span)| span.active) {
        let distance = span.distance as usize;
        if distance >= buckets.len() { buckets.resize_with(distance + 1, Vec::new); }
        buckets[distance].push(i);
    }
    let mut labels = vec![NONE; spans.len()];
    let mut next_label = 0;
    let mut plateau = Vec::new();
    let mut visited = vec![false; spans.len()];
    for bucket in buckets.into_iter().rev() {
        for seed in bucket {
            if visited[seed] { continue; }
            plateau.clear();
            plateau.push(seed);
            visited[seed] = true;
            let mut cursor = 0;
            let mut label = NONE;
            while let Some(&current) = plateau.get(cursor) {
                for id in spans[current].neighbors.into_iter().flatten().map(|v| v as usize) {
                    if !spans[id].active { continue; }
                    if spans[id].distance > spans[seed].distance {
                        label = label.min(labels[id]);
                    } else if spans[id].distance == spans[seed].distance && !visited[id] {
                        visited[id] = true;
                        plateau.push(id);
                    }
                }
                cursor += 1;
            }
            if label == NONE {
                label = next_label;
                next_label += 1;
            }
            for &id in &plateau { labels[id] = label; }
        }
    }
    labels
}

fn neighbor(spans: &[WalkSpan], id: usize, dir: usize) -> Option<usize> {
    let next = spans[id].neighbors[dir]? as usize;
    spans[next].active.then_some(next)
}

fn root(parent: &mut [u32], mut i: usize) -> usize {
    while parent[i] as usize != i {
        parent[i] = parent[parent[i] as usize];
        i = parent[i] as usize;
    }
    i
}

// Unify the endpoints of every surviving edge before tracing. Only edge-
// connected spans contribute, including at stacked or diagonal junctions.
fn shared_heights(spans: &[WalkSpan]) -> Vec<[u32; 4]> {
    let mut parent: Vec<_> = (0..4 * spans.len() as u32).collect();
    let mut height: Vec<_> = spans.iter().flat_map(|s| [s.y; 4]).collect();
    for i in (0..spans.len()).filter(|&i| spans[i].active) {
        for dir in [1, 2] {
            if let Some(j) = neighbor(spans, i, dir) {
                for (a, b) in [(dir, (dir + 3) % 4), ((dir + 1) % 4, (dir + 2) % 4)] {
                    let a = root(&mut parent, 4 * i + a);
                    let b = root(&mut parent, 4 * j + b);
                    let (lo, hi) = (a.min(b), a.max(b));
                    parent[hi] = lo as u32;
                    height[lo] = height[lo].max(height[hi]);
                }
            }
        }
    }
    (0..spans.len()).map(|i| std::array::from_fn(|j| height[root(&mut parent, 4 * i + j)])).collect()
}

fn surface(span: &WalkSpan, heights: [u32; 4]) -> Option<Plane> {
    let [a, b, c, d] = heights.map(|h| h as i32);
    let dx = d - a;
    let dz = b - a;
    (a + c == b + d).then_some(Plane { dx, dz, offset: a - dx * span.x as i32 - dz * span.z as i32 })
}

#[derive(Default)]
struct RunLink {
    other: Option<usize>,
    overlap: u32,
    split: bool,
}

impl RunLink {
    fn include(&mut self, run: usize) {
        self.split |= *self.other.get_or_insert(run) != run;
        self.overlap += 1;
    }
}

struct Run {
    x0: u32,
    x1: u32,
    previous: RunLink,
    next: RunLink,
}

pub(crate) fn partition(spans: &mut [WalkSpan], settings: NavBakeSettings3D) -> Regions {
    remove_small_components(spans, ceil_ratio(settings.min_region_area, settings.cell_size * settings.cell_size));
    let basins = watershed(spans);
    let heights = shared_heights(spans);
    let planes: Vec<_> = spans.iter().zip(&heights).map(|(span, &corners)| surface(span, corners)).collect();
    // Bound planar regions so broad floor-to-ramp portals cannot pull the midpoint search far sideways.
    // Both sides still share their original grid edges and corner heights.
    const REGION_TILE_CELLS: u32 = 13;
    let tile = |span: &WalkSpan| (span.x / REGION_TILE_CELLS, span.z / REGION_TILE_CELLS);
    let compatible = |a: usize, b: usize| planes[a].is_some() && planes[a] == planes[b] && basins[a] == basins[b] && tile(&spans[a]) == tile(&spans[b]);

    // Within each basin, split each row into planar runs. Continue a region
    // only through a full, one-to-one overlap; this excludes holes and layers
    // above the same column while preserving folds in the underlying surface.
    let mut runs: Vec<Run> = Vec::new();
    let mut run_of = vec![usize::MAX; spans.len()];
    for (i, span) in spans.iter().enumerate().filter(|(_, span)| span.active) {
        if let Some(left) = neighbor(spans, i, 0).filter(|&j| compatible(i, j)) {
            run_of[i] = run_of[left];
            runs[run_of[i]].x1 = span.x + 1;
        } else {
            run_of[i] = runs.len();
            runs.push(Run { x0: span.x, x1: span.x + 1, previous: RunLink::default(), next: RunLink::default() });
        }
        if let Some(up) = neighbor(spans, i, 3).filter(|&j| compatible(i, j)) {
            runs[run_of[i]].previous.include(run_of[up]);
            runs[run_of[up]].next.include(run_of[i]);
        }
    }
    let mut labels = Vec::with_capacity(runs.len());
    let mut count = 0;
    for run in &runs {
        let inherited = run.previous.other.filter(|&i| {
            let prev = &runs[i];
            let overlap = run.x1.min(prev.x1) - run.x0.max(prev.x0);
            !run.previous.split && !prev.next.split && run.previous.overlap == overlap
        });
        labels.push(inherited.map_or_else(|| { count += 1; count - 1 }, |i| labels[i]));
    }
    let ids = run_of.into_iter().map(|i| labels.get(i).copied().unwrap_or(NONE)).collect();
    Regions { ids, heights, count: count as usize }
}
