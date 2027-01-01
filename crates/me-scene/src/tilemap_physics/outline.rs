use super::ChunkCoord;
use me_ecs::tilemap::{CellCoord, Grid2D, GridLayout2D, LatticeVertex};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Point = [i32; 2];
type Ring = Vec<Point>;
type Edge = (Point, Point);

#[derive(Default)]
pub(super) struct Outlines {
    membership: HashMap<CellCoord, Point>,
    components: HashMap<Point, Component>,
    by_owner: HashMap<ChunkCoord, BTreeMap<Point, Vec<Ring>>>,
}

struct Component {
    owners: Vec<ChunkCoord>,
    cells: Vec<CellCoord>,
}

impl Outlines {
    pub(super) fn update(&mut self, changed: &[CellCoord], layout: GridLayout2D, is_solid: impl Fn(CellCoord) -> bool) -> BTreeSet<ChunkCoord> {
        let mut dirty_owners = BTreeSet::new();
        let mut seeds = BTreeSet::new();
        let mut old_components = BTreeSet::new();
        for &cell in changed {
            seeds.insert([cell.x, cell.y]);
            // A new cell can join any of its old neighbors. A removed cell can
            // split its old component anywhere along the former connection.
            for next in std::iter::once(cell).chain(layout.face_neighbors(cell)) {
                if let Some(&component) = self.membership.get(&next) {
                    old_components.insert(component);
                }
            }
        }
        for component in old_components {
            let Some(previous) = self.components.remove(&component) else { continue; };
            for owner in previous.owners {
                if let Some(rings) = self.by_owner.get_mut(&owner) {
                    rings.remove(&component);
                    if rings.is_empty() { self.by_owner.remove(&owner); }
                }
                dirty_owners.insert(owner);
            }
            for cell in previous.cells {
                self.membership.remove(&cell);
                seeds.insert([cell.x, cell.y]);
            }
        }
        for seed in seeds {
            let cell = CellCoord::new(seed[0], seed[1]);
            if self.membership.contains_key(&cell) || !is_solid(cell) { continue; }
            let mut cells = vec![cell];
            self.membership.insert(cell, seed);
            let mut edges = BTreeMap::new();
            let mut index = 0;
            while let Some(&cell) = cells.get(index) {
                index += 1;
                let Some((chunk, _)) = cell.split() else { continue; };
                for neighbor in layout.face_neighbors(cell).filter(|&next| is_solid(next)) {
                    if let std::collections::hash_map::Entry::Vacant(entry) = self.membership.entry(neighbor) {
                        entry.insert(seed);
                        cells.push(neighbor);
                    }
                }
                // Cancel opposite half-edges, including those shared across chunks.
                let point = |LatticeVertex(x, y)| [x as i32, y as i32];
                let Some(polygon) = layout.cell_lattice_polygon(cell) else { continue; };
                for edge in polygon.edges() {
                    let (a, b) = (point(edge.from), point(edge.to));
                    if edges.remove(&(b, a)).is_none() { edges.insert((a, b), chunk); }
                }
            }
            let mut owners = BTreeSet::new();
            for (owner, ring) in closed_rings(edges, layout) {
                self.by_owner.entry(owner).or_default().entry(seed).or_default().push(ring);
                owners.insert(owner);
            }
            dirty_owners.extend(&owners);
            self.components.insert(seed, Component { owners: owners.into_iter().collect(), cells });
        }
        dirty_owners
    }

    pub(super) fn lattice_rings(&self, owner: ChunkCoord) -> Option<impl Iterator<Item = &Ring>> {
        Some(self.by_owner.get(&owner)?.values().flatten())
    }

    pub(super) fn rings(&self, owner: ChunkCoord, grid: Grid2D) -> Option<Vec<Vec<[f32; 2]>>> {
        self.lattice_rings(owner)?.map(|ring| {
            ring.iter().map(|&[x, y]| grid.lattice_vertex_local(LatticeVertex(x.into(), y.into()))).collect()
        }).collect()
    }

    pub(super) fn cells(&self) -> impl Iterator<Item = CellCoord> + '_ {
        self.membership.keys().copied()
    }

    pub(super) fn owners(&self) -> impl Iterator<Item = ChunkCoord> + '_ {
        self.by_owner.keys().copied()
    }
}

fn closed_rings(edges: BTreeMap<Edge, ChunkCoord>, layout: GridLayout2D) -> Vec<(ChunkCoord, Ring)> {
    let mut rings = Vec::new();
    let mut visited = HashSet::new();
    for &first in edges.keys() {
        if visited.contains(&first) { continue; }
        let mut ring = Vec::new();
        let mut positions = HashMap::new();
        let mut edge = first;
        while visited.insert(edge) {
            let (start, end) = edge;
            if layout == GridLayout2D::Isometric { positions.insert(start, ring.len()); }
            ring.push((start, edges[&edge]));
            // A saddle can also occur within one connected solid component. Cut
            // out the closed path at the repeated vertex and resume the outer walk.
            if let Some(&from) = positions.get(&end) {
                for (point, _) in &ring[from..] { positions.remove(point); }
                if let Some(simplified) = simplify_ring(&ring[from..]) { rings.push(simplified); }
                ring.truncate(from);
            }
            if layout.is_hexagonal() {
                // Only three cells meet at each vertex, so there is one outgoing boundary edge.
                let Some((&next_edge, _)) = edges.range((end, [i32::MIN; 2])..=(end, [i32::MAX; 2])).next() else {
                    break;
                };
                edge = next_edge;
                continue;
            }
            let [dx, dy] = [
                i64::from(end[0]) - i64::from(start[0]),
                i64::from(end[1]) - i64::from(start[1]),
            ];
            // Directed edges keep solid cells on the left. At a diagonal
            // junction take the left turn, so touching corners don't cross.
            let Some(next) = [[-dy, dx], [dx, dy], [dy, -dx]].into_iter()
                .filter_map(|[ox, oy]| {
                    let nx = i32::try_from(i64::from(end[0]) + ox).ok()?;
                    let ny = i32::try_from(i64::from(end[1]) + oy).ok()?;
                    Some([nx, ny])
                })
                .find(|&next| edges.contains_key(&(end, next)))
            else {
                break;
            };
            edge = (end, next);
        }
        debug_assert_eq!(edge, first);
        if !ring.is_empty() {
            if let Some(simplified) = simplify_ring(&ring) {
                rings.push(simplified);
            }
        }
    }
    rings
}

fn simplify_ring(ring: &[(Point, ChunkCoord)]) -> Option<(ChunkCoord, Ring)> {
    let owner = ring.iter().map(|&(_, chunk)| chunk).min_by_key(|&[x, y]| (y, x))?;
    let corners = (0..ring.len()).filter_map(|index| {
        let previous = ring[(index + ring.len() - 1) % ring.len()].0;
        let point = ring[index].0;
        let next = ring[(index + 1) % ring.len()].0;
        let [ax, ay] = std::array::from_fn(|axis| i64::from(point[axis]) - i64::from(previous[axis]));
        let [bx, by] = std::array::from_fn(|axis| i64::from(next[axis]) - i64::from(point[axis]));
        (ax * by != ay * bx).then_some(point)
    }).collect();
    Some((owner, corners))
}

#[test]
fn hex_outlines_merge_across_negative_chunk_seams_and_split_after_removal() {
    for layout in [GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
        let grid = Grid2D::preset(layout);
        let center = CellCoord::new(0, 0);
        let neighbors: Vec<_> = layout.face_neighbors(center).collect();
        let cells = [neighbors[0], center, neighbors[3]];
        let mut outlines = Outlines::default();
        outlines.update(&cells, layout, |cell| cells.contains(&cell));
        let sizes = |outlines: &Outlines| outlines.owners().flat_map(|owner| outlines.rings(owner, grid).unwrap()).map(|ring| ring.len()).collect::<Vec<_>>();
        assert_eq!(sizes(&outlines), [14]);
        outlines.update(&[center], layout, |cell| cell != center && cells.contains(&cell));
        assert_eq!(sizes(&outlines), [6, 6]);
    }
}
