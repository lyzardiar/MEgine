//! Conforming patch rebuild, strict-convex splitting and local adjacency wiring.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BakedNavMesh3D,
    polymesh::{add_face, label_islands},
};
use super::clip::{Footprint, Point3, is_valid_piece, subtract_convex};

#[path = "carve_conform.rs"]
mod conform;

use conform::{conform_and_split, edge_split_vertices};

const WELD_EPS: f64 = 1e-4;
const GRID_INV: f64 = 1.0 / WELD_EPS;

pub(super) struct VertexTable {
    verts: Vec<[f32; 3]>,
    buckets: BTreeMap<[i64; 3], Vec<u32>>,
}

impl VertexTable {
    fn from_base(base: &[[f32; 3]]) -> Self {
        let mut table = Self { verts: base.to_vec(), buckets: BTreeMap::new() };
        for (id, &v) in base.iter().enumerate() {
            table.buckets.entry(bucket_key(v)).or_default().push(id as u32);
        }
        table
    }

    fn intern(&mut self, point: Point3) -> u32 {
        let clean = point.map(|c| {
            let f = c as f32;
            if f == 0.0 { 0.0 } else { f }
        });
        let p = clean.map(f64::from);
        let key = bucket_key(clean);
        let eps_sq = WELD_EPS * WELD_EPS;
        let mut best: Option<(f64, u32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let neighbor = [key[0] + dx, key[1] + dy, key[2] + dz];
                    let Some(ids) = self.buckets.get(&neighbor) else { continue };
                    for &id in ids {
                        let q = self.verts[id as usize].map(f64::from);
                        let d_sq = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                        if d_sq <= eps_sq && best.is_none_or(|(bd, bid)| d_sq < bd || (d_sq == bd && id < bid)) {
                            best = Some((d_sq, id));
                        }
                    }
                }
            }
        }
        if let Some((_, id)) = best {
            return id;
        }
        let id = self.verts.len() as u32;
        self.verts.push(clean);
        self.buckets.entry(key).or_default().push(id);
        id
    }

    pub(super) fn point(&self, id: u32) -> Point3 {
        self.verts[id as usize].map(f64::from)
    }
}

fn bucket_key(v: [f32; 3]) -> [i64; 3] {
    v.map(|c| (f64::from(c) * GRID_INV).floor() as i64)
}

pub(super) fn rebuild_mesh(base: &BakedNavMesh3D, footprints: &[Footprint]) -> (BakedNavMesh3D, Vec<usize>) {
    let mut dirty = vec![false; base.polygons.len()];
    let mut carved_faces: BTreeMap<usize, Vec<Vec<Point3>>> = BTreeMap::new();
    for (id, poly) in base.polygons.iter().enumerate() {
        let overlapping: Vec<&Footprint> = footprints.iter().filter(|fp| fp.overlaps_aabb(poly.aabb_min, poly.aabb_max)).collect();
        if overlapping.is_empty() {
            continue;
        }
        let original: Vec<Point3> = poly.vertex_indices.iter().map(|&vi| base.vertices[vi as usize].map(f64::from)).collect();
        let mut pieces = vec![original];
        let mut changed = false;
        for fp in overlapping {
            let mut next = Vec::with_capacity(pieces.len());
            for piece in pieces {
                match subtract_convex(&piece, fp) {
                    Some(sub) => {
                        changed = true;
                        next.extend(sub);
                    }
                    None => next.push(piece),
                }
            }
            pieces = next;
            if pieces.is_empty() {
                break;
            }
        }
        if changed {
            dirty[id] = true;
            carved_faces.insert(id, pieces);
        }
    }
    if carved_faces.is_empty() {
        return (base.clone(), (0..base.polygons.len()).collect());
    }

    let mut vtable = VertexTable::from_base(&base.vertices);
    let mut patch_polys = Vec::new();
    let mut patch_verts: BTreeSet<u32> = BTreeSet::new();
    for (source, pieces) in carved_faces {
        for piece in pieces {
            let mut ids: Vec<u32> = Vec::with_capacity(piece.len());
            for pt in piece {
                let id = vtable.intern(pt);
                if ids.last() != Some(&id) {
                    ids.push(id);
                }
            }
            while ids.len() >= 2 && ids[0] == *ids.last().unwrap() {
                ids.pop();
            }
            let pts: Vec<Point3> = ids.iter().map(|&id| vtable.point(id)).collect();
            if is_valid_piece(&pts) {
                patch_verts.extend(&ids);
                patch_polys.push((source, ids));
            }
        }
    }

    // Pull in immediate untouched neighbors whose shared edge receives a split vertex.
    let mut absorbed = dirty.clone();
    loop {
        let mut added = Vec::new();
        for (id, poly) in base.polygons.iter().enumerate() {
            if absorbed[id] {
                continue;
            }
            let touches_dirty = poly.neighbors.iter().flatten().any(|&n| absorbed[n as usize]);
            if !touches_dirty {
                continue;
            }
            let verts = &poly.vertex_indices;
            let needs_split = (0..verts.len()).any(|e| {
                let a = verts[e];
                let b = verts[(e + 1) % verts.len()];
                !edge_split_vertices(a, b, &patch_verts, &vtable).is_empty()
            });
            if needs_split {
                added.push(id);
            }
        }
        if added.is_empty() {
            break;
        }
        for id in added {
            absorbed[id] = true;
            let verts = base.polygons[id].vertex_indices.clone();
            patch_verts.extend(&verts);
            patch_polys.push((id, verts));
        }
    }

    let final_patch = conform_and_split(&patch_polys, &patch_verts, &vtable);

    let mut out = BakedNavMesh3D::empty(base.settings);
    out.bounds_min = base.bounds_min;
    out.bounds_max = base.bounds_max;
    out.vertices = vtable.verts;

    let mut sources = Vec::new();
    let mut remap = vec![u32::MAX; base.polygons.len()];
    for (old_id, poly) in base.polygons.iter().enumerate() {
        if absorbed[old_id] {
            continue;
        }
        remap[old_id] = out.polygons.len() as u32;
        add_face(&mut out, poly.vertex_indices.clone());
        sources.push(old_id);
    }
    let patch_start = out.polygons.len();
    for (source, face) in final_patch {
        add_face(&mut out, face);
        sources.push(source);
    }

    // Copy untouched internal adjacency directly; match boundary and patch edges via twin map.
    let mut open_edges = BTreeMap::<(u32, u32), (usize, usize)>::new();
    for (old_id, poly) in base.polygons.iter().enumerate() {
        let new_id = remap[old_id];
        if new_id == u32::MAX {
            continue;
        }
        let ni = new_id as usize;
        for (edge, &neighbor) in poly.neighbors.iter().enumerate() {
            if let Some(other_old) = neighbor {
                let other_new = remap[other_old as usize];
                if other_new != u32::MAX {
                    out.polygons[ni].neighbors[edge] = Some(other_new);
                    continue;
                }
            }
            let verts = &out.polygons[ni].vertex_indices;
            let (u, v) = (verts[edge], verts[(edge + 1) % verts.len()]);
            if neighbor.is_some() {
                insert_or_pair(&mut out, &mut open_edges, ni, edge, u, v);
            }
        }
    }
    for ni in patch_start..out.polygons.len() {
        let len = out.polygons[ni].vertex_indices.len();
        for edge in 0..len {
            let verts = &out.polygons[ni].vertex_indices;
            let (u, v) = (verts[edge], verts[(edge + 1) % len]);
            insert_or_pair(&mut out, &mut open_edges, ni, edge, u, v);
        }
    }
    label_islands(&mut out);
    (out, sources)
}

fn insert_or_pair(out: &mut BakedNavMesh3D, open: &mut BTreeMap<(u32, u32), (usize, usize)>, id: usize, edge: usize, u: u32, v: u32) {
    if let Some((other, other_edge)) = open.remove(&(v, u)) {
        out.polygons[id].neighbors[edge] = Some(other as u32);
        out.polygons[other].neighbors[other_edge] = Some(id as u32);
    } else {
        open.insert((u, v), (id, edge));
    }
}
