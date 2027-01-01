use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}};

use me_base::Vec3;

use super::{Bounds, NavAreaFilter3D, NavMesh3D, SurfacePoint, distance_squared, geometry::cross_xz_y};
use crate::NavBakeSettings3D;

const CORNER_CLEARANCE: f32 = 0.001;

/// World-space axis-aligned bounds of a runtime navigation obstacle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavObstacle3D {
    pub min: Vec3,
    pub max: Vec3,
}

impl NavObstacle3D {
    pub fn is_valid(self) -> bool {
        self.min.is_finite() && self.max.is_finite() && self.min.cmplt(self.max).all()
    }

    /// Tests the swept foot segment using the mesh's baked agent radius and height.
    pub fn blocks_segment(self, from: Vec3, to: Vec3, settings: NavBakeSettings3D) -> bool {
        self.expanded(settings).is_some_and(|bounds| segment_interval(bounds, from, to).is_some())
    }

    fn expanded(self, settings: NavBakeSettings3D) -> Option<Bounds> {
        let radius = settings.agent_radius;
        self.is_valid().then_some(Bounds {
            min: self.min - Vec3::new(radius, settings.agent_height, radius),
            max: self.max + Vec3::new(radius, 0.0, radius),
        })
    }
}

pub(super) struct Obstacles(Vec<Bounds>);

pub(super) struct GroundRoute {
    pub points: Vec<SurfacePoint>,
    pub cost: f64,
    pub complete: bool,
}

impl Obstacles {
    pub(super) fn new(obstacles: &[NavObstacle3D], settings: NavBakeSettings3D) -> Self {
        Self(obstacles.iter().filter_map(|obstacle| obstacle.expanded(settings)).collect())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn clear(&self, from: Vec3, to: Vec3) -> bool {
        self.0.iter().all(|&bounds| segment_interval(bounds, from, to).is_none())
    }

    pub(super) fn route(&self, mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint, allow_partial: bool) -> Option<Vec<SurfacePoint>> {
        self.route_filtered(mesh, start, end, allow_partial, &NavAreaFilter3D::DEFAULT).map(|route| route.points)
    }

    pub(super) fn route_filtered(&self, mesh: &NavMesh3D, start: SurfacePoint, end: SurfacePoint, allow_partial: bool, filter: &NavAreaFilter3D) -> Option<GroundRoute> {
        let island = mesh.polygons()[start.poly as usize].island_id;
        let same_island = mesh.polygons()[end.poly as usize].island_id == island;
        if !allow_partial && !same_island { return None; }
        let weighted = *filter != NavAreaFilter3D::DEFAULT;
        let padded: Vec<_> = self.0.iter().map(|bounds| {
            let margin = (bounds.min.abs().max(bounds.max.abs()) * (4.0 * f32::EPSILON)).max(Vec3::splat(CORNER_CLEARANCE));
            Bounds { min: bounds.min - margin, max: bounds.max + margin }
        }).collect();
        let mut poly_obs: HashMap<u32, Vec<usize>> = HashMap::new();
        for (obs_idx, &obstacle) in padded.iter().enumerate() {
            mesh.bvh.visit_overlapping(obstacle, |poly_id| {
                poly_obs.entry(poly_id).or_default().push(obs_idx);
            });
        }
        let mut graph = Corridor { nodes: Vec::new(), polygons: vec![Vec::new(); mesh.polygons().len()] };
        let start_id = graph.add(start.position, start.poly, None);
        let end_id = (same_island && mesh.allows_poly(end.poly, filter) && self.clear(end.position, end.position)).then(|| graph.add(end.position, end.poly, None));
        let (mut vertices, mut clip_a, mut clip_b, mut cuts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (id, poly) in mesh.polygons().iter().enumerate().filter(|(id, poly)| poly.island_id == island && mesh.allows_poly(*id as u32, filter)) {
            let id = id as u32;
            vertices.clear();
            vertices.extend(poly.vertex_indices.iter().map(|&index| mesh.vertex(index)));
            let nearby = poly_obs.get(&id).map(Vec::as_slice).unwrap_or(&[]);
            for &obs_idx in nearby {
                clip_polygon_into(&vertices, padded[obs_idx], &mut clip_a, &mut clip_b);
                for &point in &clip_a {
                    if self.clear(point, point) { graph.add(point, id, None); }
                }
            }
            for (edge, other) in poly.neighbors.iter().enumerate() {
                let Some(other) = other.filter(|&other| id < other && mesh.allows_poly(other, filter)) else { continue; };
                let (a, b) = (vertices[edge], vertices[(edge + 1) % vertices.len()]);
                cuts.clear();
                cuts.extend([0.0, 1.0]);
                if weighted {
                    let p = cross_xz_y(start.position, end.position, a);
                    let q = cross_xz_y(start.position, end.position, b);
                    let t = p / (p - q);
                    if (0.0..=1.0).contains(&t) { cuts.push(t); }
                }
                for &obs_idx in nearby {
                    if let Some((lo, hi)) = segment_interval(padded[obs_idx], a, b) { cuts.extend([lo, hi]); }
                }
                cuts.sort_unstable_by(f64::total_cmp);
                cuts.dedup();
                // A cut splits each portal into independently reachable openings on either side.
                for t in cuts.iter().copied().chain(cuts.windows(2).map(|pair| (pair[0] + pair[1]) * 0.5)) {
                    let point = lerp(a, b, t);
                    if self.clear(point, point) { graph.add(point, id, Some(other)); }
                }
            }
        }
        let minimum = filter.minimum_cost();
        let heuristic = |point| distance_cost(point, end.position, minimum, weighted);
        let mut cost = vec![f64::INFINITY; graph.nodes.len()];
        let mut parents = vec![start_id; graph.nodes.len()];
        let mut open = BinaryHeap::from([Reverse((heuristic(start.position).to_bits(), 0u64, start_id))]);
        cost[start_id] = 0.0;
        let mut partial = (distance_squared(start.position, end.position), 0.0, start_id, start);
        while let Some(Reverse((_, travelled, id))) = open.pop() {
            let travelled = f64::from_bits(travelled);
            if travelled != cost[id] { continue; }
            let node = &graph.nodes[id];
            if Some(id) == end_id {
                let mut points = graph.path(&parents, id);
                if weighted && points.len() == 1 { points.push(end); }
                return Some(GroundRoute { points, cost: travelled, complete: true });
            }
            for poly in [Some(node.point.poly), node.other].into_iter().flatten() {
                let multiplier = mesh.area_cost(poly, filter);
                if allow_partial {
                    let (_, closest) = mesh.closest(end.position, poly)?;
                    let fraction = padded.iter().filter_map(|&obstacle| segment_interval(obstacle, node.point.position, closest.position))
                        .map(|(entry, _)| entry).fold(1.0, f64::min);
                    let position = lerp(node.point.position, closest.position, fraction);
                    let distance = distance_squared(position, end.position);
                    let cost = travelled + distance_cost(node.point.position, position, multiplier, weighted);
                    if (distance < partial.0 || weighted && distance == partial.0 && cost < partial.1) && self.clear(node.point.position, position) {
                        partial = (distance, cost, id, SurfacePoint { poly, position });
                    }
                }
                for &next in &graph.polygons[poly as usize] {
                    let position = graph.nodes[next].point.position;
                    let next_cost = travelled + distance_cost(node.point.position, position, multiplier, weighted);
                    if next_cost >= cost[next] || !self.clear(node.point.position, position) { continue; }
                    cost[next] = next_cost;
                    parents[next] = id;
                    open.push(Reverse(((next_cost + heuristic(position)).to_bits(), next_cost.to_bits(), next)));
                }
            }
        }
        allow_partial.then(|| {
            let mut points = graph.path(&parents, partial.2);
            points.push(partial.3);
            GroundRoute { points, cost: partial.1, complete: false }
        })
    }
}

struct CorridorNode {
    point: SurfacePoint,
    other: Option<u32>,
}

struct Corridor {
    nodes: Vec<CorridorNode>,
    polygons: Vec<Vec<usize>>,
}

impl Corridor {
    fn add(&mut self, position: Vec3, poly: u32, other: Option<u32>) -> usize {
        let id = self.nodes.len();
        self.nodes.push(CorridorNode { point: SurfacePoint { poly, position }, other });
        self.polygons[poly as usize].push(id);
        if let Some(other) = other { self.polygons[other as usize].push(id); }
        id
    }

    fn path(&self, parents: &[usize], mut id: usize) -> Vec<SurfacePoint> {
        let mut path = vec![self.nodes[id].point];
        while parents[id] != id {
            id = parents[id];
            path.push(self.nodes[id].point);
        }
        path.dedup_by(|a, b| a.position == b.position);
        path.reverse();
        path[0] = self.nodes[0].point;
        path
    }
}

fn distance_cost(a: Vec3, b: Vec3, multiplier: f64, weighted: bool) -> f64 {
    let distance = distance_squared(a, b).sqrt();
    if weighted { distance * multiplier } else { (distance * 1e6).round() }
}

fn lerp(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a.as_dvec3().lerp(b.as_dvec3(), t).as_vec3()
}

fn segment_interval(bounds: Bounds, from: Vec3, to: Vec3) -> Option<(f64, f64)> {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for axis in 0..3 {
        let start = f64::from(from[axis]);
        let delta = f64::from(to[axis]) - start;
        let min = f64::from(bounds.min[axis]);
        let max = f64::from(bounds.max[axis]);
        if delta == 0.0 {
            if start < min || start > max { return None; }
        } else {
            let a = (min - start) / delta;
            let b = (max - start) / delta;
            low = low.max(a.min(b));
            high = high.min(a.max(b));
            if low > high { return None; }
        }
    }
    Some((low, high))
}

fn clip_polygon_into(source: &[Vec3], bounds: Bounds, out: &mut Vec<Vec3>, scratch: &mut Vec<Vec3>) {
    out.clear();
    out.extend_from_slice(source);
    for axis in 0..3 {
        for (limit, sign) in [(bounds.min[axis], 1.0), (bounds.max[axis], -1.0)] {
            let Some(&last) = out.last() else { return; };
            let distance = |point: Vec3| f64::from(sign) * (f64::from(point[axis]) - f64::from(limit));
            let mut previous = last;
            let mut previous_distance = distance(previous);
            scratch.clear();
            for &point in out.iter() {
                let current_distance = distance(point);
                if (previous_distance >= 0.0) != (current_distance >= 0.0) {
                    scratch.push(lerp(previous, point, previous_distance / (previous_distance - current_distance)));
                }
                if current_distance >= 0.0 { scratch.push(point); }
                previous = point;
                previous_distance = current_distance;
            }
            std::mem::swap(out, scratch);
        }
    }
}
