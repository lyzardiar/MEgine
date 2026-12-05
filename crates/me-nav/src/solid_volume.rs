use std::collections::BTreeMap;

use crate::{NavTriangle3D, canon_f32_le};

type Vertex = [[u8; 4]; 3];

fn root(parent: &mut [usize], mut id: usize) -> usize {
    while parent[id] != id {
        parent[id] = parent[parent[id]];
        id = parent[id];
    }
    id
}

/// Only oriented, closed components contribute volume. Open floors, ceilings
/// and freestanding walls keep their individual rasterized surface spans.
pub(crate) fn shell_ids(triangles: &[NavTriangle3D], valid: impl Fn(&NavTriangle3D) -> bool) -> Vec<Option<usize>> {
    let mut edges = BTreeMap::<(Vertex, Vertex), Vec<(usize, bool)>>::new();
    let mut parent: Vec<_> = (0..triangles.len()).collect();
    let mut closed = vec![true; triangles.len()];
    for (id, triangle) in triangles.iter().enumerate() {
        if !valid(triangle) {
            closed[id] = false;
            continue;
        }
        let points = triangle.map(|p| p.map(canon_f32_le));
        for i in 0..3 {
            let (a, b) = (points[i], points[(i + 1) % 3]);
            let forward = a < b;
            edges.entry((a.min(b), a.max(b))).or_default().push((id, forward));
        }
    }
    for uses in edges.values() {
        let first = uses[0].0;
        for &(id, _) in &uses[1..] {
            let a = root(&mut parent, first);
            let b = root(&mut parent, id);
            parent[a.max(b)] = a.min(b);
        }
    }
    for uses in edges.values() {
        if 2 * uses.iter().filter(|(_, forward)| *forward).count() != uses.len() {
            closed[root(&mut parent, uses[0].0)] = false;
        }
    }
    (0..triangles.len()).map(|id| {
        let component = root(&mut parent, id);
        closed[component].then_some(component)
    }).collect()
}

#[derive(Clone, Copy)]
pub(crate) struct Crossing {
    pub column: usize,
    pub shell: usize,
    pub min: u32,
    pub max: u32,
    pub upward: bool,
}

pub(crate) fn solid_intervals(mut crossings: Vec<Crossing>, mut fill: impl FnMut(usize, u32, u32)) {
    crossings.sort_unstable_by_key(|s| (s.column, s.shell, s.min, s.max, s.upward));
    for group in crossings.chunk_by(|a, b| (a.column, a.shell) == (b.column, b.shell)) {
        let mut bottom = None;
        let mut i = 0;
        while let Some(s) = group.get(i) {
            let (mut top, mut enters, mut exits) = (s.max, !s.upward, s.upward);
            i += 1;
            while let Some(next) = group.get(i).filter(|next| next.min <= top) {
                top = top.max(next.max);
                enters |= !next.upward;
                exits |= next.upward;
                i += 1;
            }
            if enters { bottom.get_or_insert(s.min); }
            if exits {
                if let Some(lo) = bottom.take() { fill(s.column, lo, top); }
            }
        }
    }
}
