use std::{cmp::Reverse, collections::BinaryHeap};

use me_base::Vec3;

use super::{NavMesh3D, SurfacePoint, geometry::{distance_squared, segment_edge_interval}};

#[derive(Clone, Copy)]
pub(super) struct Portal {
    pub right: Vec3,
    pub left: Vec3,
    pub next_poly: u32,
}

#[derive(Clone, Copy)]
struct Node {
    g: f64,
    entry: Vec3,
    parent: u32,
    portal: Option<Portal>,
    open: Option<u64>,
}

fn quant_um(value: f64) -> u64 {
    (value.max(0.0) * 1e6).round() as u64
}

pub(super) fn path_length_key(points: &[SurfacePoint]) -> u64 {
    quant_um(points.windows(2).map(|p| distance_squared(p[0].position, p[1].position).sqrt()).sum())
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| (0.5 * (f64::from(a[i]) + f64::from(b[i]))) as f32))
}

pub(super) fn search(mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint) -> Option<Vec<Portal>> {
    let mut nodes = vec![Node { g: f64::INFINITY, entry: Vec3::ZERO, parent: u32::MAX, portal: None, open: None }; mesh.polygons().len()];
    let first = quant_um(distance_squared(start.position, end.position).sqrt());
    nodes[start.poly as usize] = Node { g: 0.0, entry: start.position, parent: start.poly, portal: None, open: Some(first) };
    let mut pending = BinaryHeap::from([Reverse((first, start.poly))]);
    while let Some(Reverse((key, id))) = pending.pop() {
        let current = nodes[id as usize];
        if current.open != Some(key) { continue; }
        nodes[id as usize].open = None;
        if id == end.poly {
            let mut path = Vec::new();
            let mut cursor = id;
            while cursor != start.poly {
                if path.len() == nodes.len() { return None; }
                let node = &nodes[cursor as usize];
                path.push(node.portal?);
                cursor = node.parent;
            }
            path.reverse();
            return Some(path);
        }
        let poly = &mesh.polygons()[id as usize];
        for (edge, &other) in poly.neighbors.iter().enumerate() {
            let Some(other) = other.filter(|&other| other != start.poly) else { continue };
            let a = poly.vertex_indices[edge];
            let b = poly.vertex_indices[(edge + 1) % poly.vertex_indices.len()];
            let (right, left) = (mesh.vertex(a), mesh.vertex(b));
            let middle = if a < b { midpoint(right, left) } else { midpoint(left, right) };
            let h = distance_squared(middle, end.position).sqrt();
            let mut g = current.g + distance_squared(current.entry, middle).sqrt();
            if other == end.poly { g += h; }
            let next = &mut nodes[other as usize];
            if next.portal.is_some() && (quant_um(g), id) >= (quant_um(next.g), next.parent) { continue; }
            let key = quant_um(if other == end.poly { g } else { g + h });
            *next = Node { g, entry: middle, parent: id, portal: Some(Portal { right, left, next_poly: other }), open: Some(key) };
            pending.push(Reverse((key, other)));
        }
    }
    None
}

/// Checks a straight XZ corridor by walking shared edges in segment order.
/// Convexity keeps the segment between consecutive intersections inside each face.
pub(super) fn straight_corridor(mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint) -> Option<Vec<Portal>> {
    let mut entries = vec![(f64::INFINITY, None); mesh.polygons().len()];
    entries[start.poly as usize].0 = 0.0;
    let mut pending = BinaryHeap::from([Reverse((0, start.poly))]);
    while let Some(Reverse((key, id))) = pending.pop() {
        let t = entries[id as usize].0;
        // For finite nonnegative f64, unsigned bit order equals numeric order.
        if t.abs().to_bits() != key { continue; }
        if id == end.poly {
            let mut portals = Vec::new();
            let mut cursor = id;
            while let Some((parent, portal)) = entries[cursor as usize].1 {
                portals.push(portal);
                cursor = parent;
            }
            portals.reverse();
            return Some(portals);
        }
        let poly = &mesh.polygons()[id as usize];
        for (edge, &next_poly) in poly.neighbors.iter().enumerate() {
            let Some(next_poly) = next_poly else { continue };
            let right = mesh.vertex(poly.vertex_indices[edge]);
            let left = mesh.vertex(poly.vertex_indices[(edge + 1) % poly.vertex_indices.len()]);
            let Some((first, last)) = segment_edge_interval(start.position, end.position, right, left) else { continue };
            let crossing = t.max(first);
            let entry = &mut entries[next_poly as usize];
            if crossing <= last && crossing < entry.0 {
                *entry = (crossing, Some((id, Portal { right, left, next_poly })));
                pending.push(Reverse((crossing.abs().to_bits(), next_poly)));
            }
        }
    }
    None
}
