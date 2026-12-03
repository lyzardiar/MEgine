use super::ChunkCoord;
use me_ecs::tilemap::{CellCoord, Grid2D, GridLayout2D, iso_lattice_corner_local};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Point = [i32; 2];
type Ring = Vec<Point>;
type Edge = (Point, Point);

const SIDES: [Point; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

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
            for next in std::iter::once(cell).chain(SIDES.into_iter().filter_map(|side| cell.offset(side))) {
                if let Some(&component) = self.membership.get(&next) {
                    old_components.insert(component);
                }
            }
        }
        for component in old_components {
            let previous = self.components.remove(&component).unwrap();
            for owner in previous.owners {
                let rings = self.by_owner.get_mut(&owner).unwrap();
                rings.remove(&component);
                if rings.is_empty() { self.by_owner.remove(&owner); }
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
                let chunk = cell.split().unwrap().0;
                let CellCoord { x, y } = cell;
                let corners = [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]];
                for (side_index, side) in SIDES.into_iter().enumerate() {
                    if let Some(neighbor) = cell.offset(side).filter(|&neighbor| is_solid(neighbor)) {
                        if let std::collections::hash_map::Entry::Vacant(entry) = self.membership.entry(neighbor) {
                            entry.insert(seed);
                            cells.push(neighbor);
                        }
                    } else {
                        edges.insert((corners[side_index], corners[(side_index + 1) % 4]), chunk);
                    }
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
        Some(self.lattice_rings(owner)?.map(|ring| {
            ring.iter().map(|&point| match grid.layout {
                GridLayout2D::Rectangular => std::array::from_fn(|axis| (f64::from(point[axis]) * f64::from(grid.cell_size[axis])) as f32),
                GridLayout2D::Isometric => iso_lattice_corner_local(i64::from(point[0]), i64::from(point[1]), grid.cell_size),
            }).collect()
        }).collect())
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
                rings.push(simplify_ring(&ring[from..]));
                ring.truncate(from);
            }
            let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
            // Directed edges keep solid cells on the left. At a diagonal
            // junction take the left turn, so touching corners don't cross.
            let next = [[-dy, dx], [dx, dy], [dy, -dx]].into_iter()
                .map(|[x, y]| [end[0] + x, end[1] + y])
                .find(|&next| edges.contains_key(&(end, next)))
                .expect("closed boundary of unit cells");
            edge = (end, next);
        }
        debug_assert_eq!(edge, first);
        if !ring.is_empty() { rings.push(simplify_ring(&ring)); }
    }
    rings
}

fn simplify_ring(ring: &[(Point, ChunkCoord)]) -> (ChunkCoord, Ring) {
    let owner = ring.iter().map(|&(_, chunk)| chunk).min_by_key(|&[x, y]| (y, x)).expect("nonempty boundary");
    let corners = (0..ring.len()).filter_map(|index| {
        let previous = ring[(index + ring.len() - 1) % ring.len()].0;
        let point = ring[index].0;
        let next = ring[(index + 1) % ring.len()].0;
        let [ax, ay] = std::array::from_fn(|axis| i64::from(point[axis]) - i64::from(previous[axis]));
        let [bx, by] = std::array::from_fn(|axis| i64::from(next[axis]) - i64::from(point[axis]));
        (ax * by != ay * bx).then_some(point)
    }).collect();
    (owner, corners)
}
