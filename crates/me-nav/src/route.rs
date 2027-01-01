use std::{cmp::Reverse, collections::BinaryHeap};

use me_base::Vec3;

use super::{NavMesh3D, SurfacePoint, geometry::distance_squared};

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

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| (0.5 * (f64::from(a[i]) + f64::from(b[i]))) as f32))
}

pub(super) fn search(mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint) -> Option<Vec<Portal>> {
    if start.poly == end.poly { return Some(Vec::new()); }
    let mut nodes: Vec<Option<Node>> = vec![None; mesh.polygons().len()];
    let first = quant_um(distance_squared(start.position, end.position).sqrt());
    nodes[start.poly as usize] = Some(Node { g: 0.0, entry: start.position, parent: start.poly, portal: None, open: Some(first) });
    let mut visited_count = 1usize;
    let mut pending = BinaryHeap::from([Reverse((first, start.poly))]);
    while let Some(Reverse((key, id))) = pending.pop() {
        let current = {
            let node = nodes[id as usize].as_mut()?;
            if node.open != Some(key) { continue; }
            node.open = None;
            *node
        };
        if id == end.poly {
            let mut path = Vec::new();
            let mut cursor = id;
            while cursor != start.poly {
                if path.len() == visited_count { return None; }
                let node = nodes[cursor as usize]?;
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
            let key = quant_um(if other == end.poly { g } else { g + h });
            match &mut nodes[other as usize] {
                Some(next) => {
                    if next.portal.is_some() && (quant_um(g), id) >= (quant_um(next.g), next.parent) { continue; }
                    *next = Node { g, entry: middle, parent: id, portal: Some(Portal { right, left, next_poly: other }), open: Some(key) };
                }
                slot @ None => {
                    visited_count += 1;
                    *slot = Some(Node { g, entry: middle, parent: id, portal: Some(Portal { right, left, next_poly: other }), open: Some(key) });
                }
            }
            pending.push(Reverse((key, other)));
        }
    }
    None
}
