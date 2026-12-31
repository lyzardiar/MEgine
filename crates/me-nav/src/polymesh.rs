use std::collections::BTreeMap;

use crate::{MAX_VERTS_PER_POLY, NavBakeSettings3D, contour::{Edge, Point}};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavPoly3D {
    pub vertex_indices: Vec<u32>,
    pub neighbors: Vec<Option<u32>>,
    pub island_id: u32,
    pub area_m2: f32,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BakedNavMesh3D {
    pub settings: NavBakeSettings3D,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub vertices: Vec<[f32; 3]>,
    pub polygons: Vec<NavPoly3D>,
    pub triangles: Vec<[u32; 3]>,
    pub triangle_poly_ids: Vec<u32>,
    pub island_count: u32,
}

impl BakedNavMesh3D {
    pub fn empty(settings: NavBakeSettings3D) -> Self {
        let (bounds_min, bounds_max) = settings.world_bounds_override.unwrap_or_default();
        Self {
            settings, bounds_min, bounds_max, vertices: Vec::new(), polygons: Vec::new(),
            triangles: Vec::new(), triangle_poly_ids: Vec::new(), island_count: 0,
        }
    }
}

fn triangulate(points: &[Point]) -> Vec<Vec<usize>> {
    let mut remaining: Vec<_> = (0..points.len()).collect();
    let mut faces = Vec::with_capacity(points.len() - 2);
    while remaining.len() > 3 {
        let len = remaining.len();
        let ear = (0..len).find_map(|i| {
            let face = [remaining[(i + len - 1) % len], remaining[i], remaining[(i + 1) % len]];
            let [a, b, c] = face.map(|j| points[j]);
            if a.turn(b, c) <= 0 { return None; }
            let contains_vertex = remaining.iter().copied().filter(|j| !face.contains(j)).any(|j| {
                let p = points[j];
                a.turn(b, p) >= 0 && b.turn(c, p) >= 0 && c.turn(a, p) >= 0
            });
            (!contains_vertex).then_some((i, face))
        });
        let (i, face) = ear.expect("a simple clockwise XZ contour has an ear");
        remaining.remove(i);
        faces.push(face.to_vec());
    }
    faces.push(remaining);
    faces
}

fn coplanar(face: &[usize], points: &[Point]) -> bool {
    let [a, b, c] = [points[face[0]], points[face[1]], points[face[2]]];
    let ab = delta(a, b);
    let ac = delta(a, c);
    let normal = [ab[1] * ac[2] - ab[2] * ac[1], ab[2] * ac[0] - ab[0] * ac[2], ab[0] * ac[1] - ab[1] * ac[0]];
    face[3..].iter().all(|&i| delta(a, points[i]).into_iter().zip(normal).map(|(a, b)| a * b).sum::<i64>() == 0)
}

fn delta(a: Point, b: Point) -> [i64; 3] {
    [i64::from(b.x) - i64::from(a.x), i64::from(b.y) - i64::from(a.y), i64::from(b.z) - i64::from(a.z)]
}

fn edges<T: Copy>(face: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    face.iter().copied().zip(face.iter().copied().cycle().skip(1))
}

fn merged(points: &[Point], a: &[usize], b: &[usize], i: usize, j: usize) -> Option<Vec<usize>> {
    let count = a.len() + b.len() - 2;
    if count > MAX_VERTS_PER_POLY { return None; }
    let face: Vec<_> = (1..a.len()).map(|k| a[(i + k) % a.len()])
        .chain((1..b.len()).map(|k| b[(j + k) % b.len()])).collect();
    let convex = (0..count).all(|k| points[face[k]].turn(points[face[(k + 1) % count]], points[face[(k + 2) % count]]) > 0);
    // Exact lattice coplanarity guarantees the <= 5° normal constraint and
    // keeps the original height across all removed edges.
    (convex && coplanar(&face, points)).then_some(face)
}

fn merge(points: &[Point], mut faces: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    let mut directed = BTreeMap::new();
    for (face, vertices) in faces.iter().enumerate() {
        for (edge, pair) in edges(vertices).enumerate() { directed.insert(pair, (face, edge)); }
    }
    for i in 0..faces.len() {
        loop {
            let candidate = edges(&faces[i]).enumerate().find_map(|(edge, (a, b))| {
                let &(j, other_edge) = directed.get(&(b, a))?;
                merged(points, &faces[i], &faces[j], edge, other_edge).map(|face| (j, face))
            });
            let Some((j, face)) = candidate else { break };
            for pair in edges(&faces[i]).chain(edges(&faces[j])) { directed.remove(&pair); }
            for (edge, pair) in edges(&face).enumerate() { directed.insert(pair, (i, edge)); }
            faces[i] = face;
            faces[j].clear();
        }
    }
    faces.into_iter().filter(|face| !face.is_empty()).collect()
}

fn world(baked: &BakedNavMesh3D, p: Point) -> [f32; 3] {
    let steps = [baked.settings.cell_size, baked.settings.cell_height, baked.settings.cell_size];
    let grid = [p.x, p.y, p.z];
    std::array::from_fn(|a| (f64::from(baked.bounds_min[a]) + f64::from(grid[a]) * f64::from(steps[a])) as f32)
}

pub(crate) fn add_face(baked: &mut BakedNavMesh3D, indices: Vec<u32>) {
    let origin = baked.vertices[indices[0] as usize].map(f64::from);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut twice_area = 0.0;
    let (mut px, mut pz) = (0.0, 0.0);
    for &v in &indices {
        let p = baked.vertices[v as usize];
        for a in 0..3 {
            min[a] = min[a].min(p[a]);
            max[a] = max[a].max(p[a]);
        }
        let (x, z) = (f64::from(p[0]) - origin[0], f64::from(p[2]) - origin[2]);
        twice_area += pz * x - px * z;
        (px, pz) = (x, z);
    }
    let id = baked.polygons.len() as u32;
    for pair in indices[1..].windows(2) {
        baked.triangles.push([indices[0], pair[0], pair[1]]);
        baked.triangle_poly_ids.push(id);
    }
    baked.polygons.push(NavPoly3D {
        neighbors: vec![None; indices.len()], vertex_indices: indices, island_id: u32::MAX,
        area_m2: (0.5 * twice_area) as f32, aabb_min: min, aabb_max: max,
    });
}

pub(crate) fn label_islands(baked: &mut BakedNavMesh3D) {
    let mut queue = Vec::new();
    for first in 0..baked.polygons.len() {
        if baked.polygons[first].island_id != u32::MAX { continue; }
        let label = baked.island_count;
        baked.island_count += 1;
        queue.clear();
        queue.push(first);
        baked.polygons[first].island_id = label;
        let mut cursor = 0;
        while let Some(&id) = queue.get(cursor) {
            for edge in 0..baked.polygons[id].neighbors.len() {
                if let Some(next) = baked.polygons[id].neighbors[edge] {
                    let poly = &mut baked.polygons[next as usize];
                    if poly.island_id == u32::MAX {
                        poly.island_id = label;
                        queue.push(next as usize);
                    }
                }
            }
            cursor += 1;
        }
    }
}

pub(crate) fn build(baked: &mut BakedNavMesh3D, contours: Vec<Vec<Edge>>) {
    let mut vertex_ids = BTreeMap::new();
    let mut open_edges = BTreeMap::<_, (usize, usize)>::new();
    for (region, outline) in contours.into_iter().enumerate() {
        let region = region as u32;
        let points: Vec<_> = outline.iter().map(|edge| edge.start).collect();
        let indices: Vec<_> = points.iter().map(|&p| *vertex_ids.entry(p).or_insert_with(|| {
            let i = baked.vertices.len() as u32;
            baked.vertices.push(world(baked, p));
            i
        })).collect();
        let faces = merge(&points, triangulate(&points));
        for face in faces {
            let id = baked.polygons.len();
            add_face(baked, face.iter().map(|&i| indices[i]).collect());
            for (edge, (a, b)) in edges(&face).enumerate() {
                let other = if (a + 1) % points.len() == b { outline[a].across } else { Some(region) };
                if let Some(other) = other {
                    let (lo, hi) = (region.min(other), region.max(other));
                    let (u, v) = (indices[a], indices[b]);
                    if let Some((poly, index)) = open_edges.remove(&(lo, hi, v, u)) {
                        baked.polygons[id].neighbors[edge] = Some(poly as u32);
                        baked.polygons[poly].neighbors[index] = Some(id as u32);
                    } else {
                        open_edges.insert((lo, hi, u, v), (id, edge));
                    }
                }
            }
        }
    }
    debug_assert!(open_edges.is_empty(), "every internal edge has a twin");
    label_islands(baked);
}
