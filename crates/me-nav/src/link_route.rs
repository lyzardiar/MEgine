use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}};

use me_base::Vec3;

use super::{MAX_PATH_WAYPOINTS, NavAreaFilter3D, NavMesh3D, NavPathResult3D, NavPathStatus3D, Obstacles, SurfacePoint, flat_path, geometry::distance_squared};

pub use me_base::nav_types::NavLinkDirection3D;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavProjection3D {
    pub poly_id: u32,
    pub island_id: u32,
    pub position: Vec3,
}

impl From<NavProjection3D> for SurfacePoint {
    fn from(hit: NavProjection3D) -> Self { Self { poly: hit.poly_id, position: hit.position } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavLinkEdge3D {
    pub link_id: u64,
    pub direction: NavLinkDirection3D,
    pub entry: NavProjection3D,
    pub exit: NavProjection3D,
    pub cost_multiplier: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NavLinkSpan3D {
    pub link_id: u64,
    pub direction: NavLinkDirection3D,
    pub entry_index: usize,
    pub exit_index: usize,
}

impl NavMesh3D {
    pub fn project_point(&self, point: Vec3, extents: [f32; 3]) -> Option<NavProjection3D> {
        self.project_point_filtered(point, extents, &NavAreaFilter3D::DEFAULT)
    }

    pub fn project_point_filtered(&self, point: Vec3, extents: [f32; 3], filter: &NavAreaFilter3D) -> Option<NavProjection3D> {
        let hit = self.project_filtered(point, Self::query_extent(extents), filter)?;
        Some(NavProjection3D { poly_id: hit.poly, island_id: self.polygons()[hit.poly as usize].island_id, position: hit.position })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum EdgeKind { Ground, Link }

// Vertex indices encode the full ordered keys: source, sorted entries, sorted exits, target.
type EdgeKey = (EdgeKind, usize, usize);

#[derive(Clone, Default, Eq, Ord, PartialEq, PartialOrd)]
struct Label {
    distance_units: u128,
    weighted_cost_bits: u64,
    hops: usize,
    edges: Vec<EdgeKey>,
}

impl Label {
    fn add_cost(&mut self, cost: f64, filtered: bool) {
        if filtered { self.weighted_cost_bits = (f64::from_bits(self.weighted_cost_bits) + cost).to_bits(); }
        else { self.distance_units += u128::from(cost as u64); }
    }
}

fn quantize(cost: f64) -> f64 { (cost * 1_000_000.0).round() }

fn path_cost(path: &[SurfacePoint]) -> f64 {
    quantize(path.windows(2).map(|p| distance_squared(p[0].position, p[1].position).sqrt()).sum())
}

pub(super) fn find(mesh: &NavMesh3D, start: SurfacePoint, mut end: SurfacePoint, allow_partial: bool, links: &[NavLinkEdge3D], obstacles: &Obstacles, filter: &NavAreaFilter3D) -> NavPathResult3D {
    use NavPathStatus3D::*;
    let start_poly = Some(start.poly);
    let island = |poly: u32| mesh.polygons()[poly as usize].island_id;
    let filtered = *filter != NavAreaFilter3D::DEFAULT;
    let mut links: Vec<_> = links.iter().copied().filter(|link| {
        link.cost_multiplier.is_finite() && link.cost_multiplier > 0.0 && mesh.valid_projection(link.entry, filter)
            && mesh.valid_projection(link.exit, filter) && obstacles.clear(link.entry.position, link.exit.position)
    }).collect();
    links.sort_unstable_by_key(|link| (link.link_id, link.direction));
    let count = links.len();
    let target = count * 2 + 1;
    let mut additions = HashMap::<u32, Vec<usize>>::new();
    for (index, link) in links.iter().enumerate() { additions.entry(link.entry.island_id).or_default().push(index + 1); }

    let mut reachable = std::collections::HashSet::from([island(start.poly)]);
    let mut pending = vec![island(start.poly)];
    while let Some(source) = pending.pop() {
        for &entry in additions.get(&source).into_iter().flatten() {
            let exit = links[entry - 1].exit.island_id;
            if reachable.insert(exit) { pending.push(exit); }
        }
    }
    let projected_goal = end.position;
    let mut status = Complete;
    if !filtered && !reachable.contains(&island(end.poly)) {
        if !allow_partial { return NavPathResult3D::failure(Unreachable, start_poly); }
        let Some(hit) = mesh.nearest_on_islands(projected_goal, |id| reachable.contains(&id)) else { return NavPathResult3D::failure(Unreachable, start_poly); };
        end = hit;
        status = Partial;
    }
    additions.entry(island(end.poly)).or_default().push(target);

    let mut labels = vec![None; target + 1];
    let mut incoming = vec![Vec::<SurfacePoint>::new(); target + 1];
    let mut queue = BinaryHeap::new();
    labels[0] = Some(Label::default());
    queue.push(Reverse((Label::default(), 0)));
    while let Some(Reverse((label, source))) = queue.pop() {
        if labels[source].as_ref() != Some(&label) { continue; }
        if source == target { break; }
        let mut relax = |dest: usize, kind: EdgeKind, cost: f64, path: Vec<SurfacePoint>| {
            let mut next = label.clone();
            next.add_cost(cost, filtered);
            next.hops += 1;
            next.edges.push((kind, source, dest));
            if labels[dest].as_ref().is_none_or(|best| &next < best) {
                labels[dest] = Some(next.clone());
                incoming[dest] = path;
                queue.push(Reverse((next, dest)));
            }
        };
        if (1..=count).contains(&source) {
            let link = links[source - 1];
            let length = distance_squared(link.entry.position, link.exit.position).sqrt();
            let cost = length * f64::from(link.cost_multiplier);
            relax(source + count, EdgeKind::Link, if filtered { cost } else { quantize(cost).max(1.0) }, Vec::new());
            continue;
        }
        let from = if source == 0 { start } else { links[source - count - 1].exit.into() };
        for &dest in additions.get(&island(from.poly)).into_iter().flatten() {
            let to = if dest == target { end } else { links[dest - 1].entry.into() };
            if filtered {
                if let Some(route) = obstacles.route_filtered(mesh, from, to, false, filter) { relax(dest, EdgeKind::Ground, route.cost, route.points); }
            } else if let Some(path) = mesh.ground_path(from, to, obstacles) {
                relax(dest, EdgeKind::Ground, path_cost(&path), path);
            }
        }
    }

    if labels[target].is_none() && allow_partial && (filtered || !obstacles.is_empty()) {
        let mut best_distance = f64::INFINITY;
        for source in std::iter::once(0).chain(count + 1..target) {
            let Some(mut label) = labels[source].clone() else { continue; };
            let from = if source == 0 { start } else { links[source - count - 1].exit.into() };
            let goal = SurfacePoint { position: projected_goal, ..end };
            let (path, cost) = if filtered {
                let Some(route) = obstacles.route_filtered(mesh, from, goal, true, filter) else { continue; };
                (route.points, route.cost)
            } else {
                let Some(path) = obstacles.route(mesh, from, goal, true) else { continue; };
                let cost = path_cost(&path);
                (path, cost)
            };
            let distance = distance_squared(path.last().unwrap().position, projected_goal);
            label.add_cost(cost, filtered);
            label.hops += 1;
            label.edges.push((EdgeKind::Ground, source, target));
            if distance < best_distance || distance == best_distance && labels[target].as_ref().is_none_or(|best| &label < best) {
                best_distance = distance;
                labels[target] = Some(label);
                incoming[target] = path;
                status = Partial;
            }
        }
    }

    let Some(best) = &labels[target] else { return NavPathResult3D::failure(Unreachable, start_poly); };
    let mut points = vec![start];
    let mut link_spans = Vec::new();
    for &(kind, source, dest) in &best.edges {
        match kind {
            EdgeKind::Ground => {
                let mut path = std::mem::take(&mut incoming[dest]);
                if !filtered && dest == target && status == Partial && points.len() + path.len() - 1 < MAX_PATH_WAYPOINTS
                    && path.first().is_some_and(|from| from.poly != end.poly) {
                    flat_path::align_boundary_approach(mesh, &mut path, projected_goal, |a, b| obstacles.clear(a, b));
                }
                if path.len() == 2 && path[0].position == path[1].position {
                    // Both projections denote the same join. Keep its final polygon for end_poly.
                    points.last_mut().unwrap().poly = path[1].poly;
                } else {
                    points.extend(path.into_iter().skip(1));
                }
            }
            EdgeKind::Link => {
                let edge = links[source - 1];
                let entry_index = points.len() - 1;
                points.push(edge.exit.into());
                link_spans.push(NavLinkSpan3D { link_id: edge.link_id, direction: edge.direction, entry_index, exit_index: entry_index + 1 });
            }
        }
    }
    if points.len() > MAX_PATH_WAYPOINTS {
        points.truncate(MAX_PATH_WAYPOINTS);
        link_spans.retain(|span| span.exit_index < MAX_PATH_WAYPOINTS);
        status = Partial;
    }
    NavPathResult3D { status, start_poly, end_poly: points.last().map(|point| point.poly),
        waypoints: points.into_iter().map(|point| point.position).collect(), link_spans }
}
