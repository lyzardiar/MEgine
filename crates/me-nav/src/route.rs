use std::{cell::RefCell, cmp::Reverse, collections::BinaryHeap};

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

impl Node {
    const EMPTY: Self = Self {
        g: 0.0,
        entry: Vec3::ZERO,
        parent: 0,
        portal: None,
        open: None,
    };
}

struct RouteScratch {
    stamps: Vec<u32>,
    nodes: Vec<Node>,
    pending: BinaryHeap<Reverse<(u64, u32)>>,
    epoch: u32,
}

impl RouteScratch {
    fn new() -> Self {
        Self {
            stamps: Vec::new(),
            nodes: Vec::new(),
            pending: BinaryHeap::new(),
            epoch: 0,
        }
    }

    fn begin(&mut self, poly_count: usize) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.stamps.fill(0);
            self.epoch = 1;
        }
        if self.stamps.len() < poly_count {
            self.stamps.resize(poly_count, 0);
            self.nodes.resize(poly_count, Node::EMPTY);
        }
        self.pending.clear();
        self.epoch
    }
}

thread_local! {
    static ROUTE_SCRATCH: RefCell<RouteScratch> = RefCell::new(RouteScratch::new());
}

fn quant_um(value: f64) -> u64 {
    (value.max(0.0) * 1e6).round() as u64
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| (0.5 * (f64::from(a[i]) + f64::from(b[i]))) as f32))
}

pub(super) fn search(mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint) -> Option<Vec<Portal>> {
    if start.poly == end.poly {
        return Some(Vec::new());
    }
    let poly_count = mesh.polygons().len();
    ROUTE_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let epoch = scratch.begin(poly_count);
        let first = quant_um(distance_squared(start.position, end.position).sqrt());
        let start_idx = start.poly as usize;
        scratch.stamps[start_idx] = epoch;
        scratch.nodes[start_idx] = Node {
            g: 0.0,
            entry: start.position,
            parent: start.poly,
            portal: None,
            open: Some(first),
        };
        let mut visited_count = 1usize;
        scratch.pending.push(Reverse((first, start.poly)));
        while let Some(Reverse((key, id))) = scratch.pending.pop() {
            let current = {
                let idx = id as usize;
                if scratch.stamps[idx] != epoch {
                    continue;
                }
                let node = &mut scratch.nodes[idx];
                if node.open != Some(key) {
                    continue;
                }
                node.open = None;
                *node
            };
            if id == end.poly {
                let mut path = Vec::new();
                let mut cursor = id;
                while cursor != start.poly {
                    if path.len() == visited_count {
                        return None;
                    }
                    let idx = cursor as usize;
                    if scratch.stamps[idx] != epoch {
                        return None;
                    }
                    let node = scratch.nodes[idx];
                    path.push(node.portal?);
                    cursor = node.parent;
                }
                path.reverse();
                return Some(path);
            }
            let poly = &mesh.polygons()[id as usize];
            for (edge, &other) in poly.neighbors.iter().enumerate() {
                let Some(other) = other.filter(|&other| other != start.poly) else {
                    continue;
                };
                let a = poly.vertex_indices[edge];
                let b = poly.vertex_indices[(edge + 1) % poly.vertex_indices.len()];
                let (right, left) = (mesh.vertex(a), mesh.vertex(b));
                let middle = if a < b { midpoint(right, left) } else { midpoint(left, right) };
                let h = distance_squared(middle, end.position).sqrt();
                let mut g = current.g + distance_squared(current.entry, middle).sqrt();
                if other == end.poly {
                    g += h;
                }
                let next_key = quant_um(if other == end.poly { g } else { g + h });
                let other_idx = other as usize;
                if scratch.stamps[other_idx] == epoch {
                    let next = &scratch.nodes[other_idx];
                    if next.portal.is_some() && (quant_um(g), id) >= (quant_um(next.g), next.parent) {
                        continue;
                    }
                } else {
                    visited_count += 1;
                    scratch.stamps[other_idx] = epoch;
                }
                scratch.nodes[other_idx] = Node {
                    g,
                    entry: middle,
                    parent: id,
                    portal: Some(Portal { right, left, next_poly: other }),
                    open: Some(next_key),
                };
                scratch.pending.push(Reverse((next_key, other)));
            }
        }
        None
    })
}
