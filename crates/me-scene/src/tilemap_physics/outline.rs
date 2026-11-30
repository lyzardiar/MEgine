use super::ChunkCoord;
use me_ecs::tilemap::CellCoord;
use me_physics::TileChunkCollisionShape2D;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Point = [i32; 2];
type Ring = Vec<Point>;
type Edge = (Point, Point);

const SIDES: [Point; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Default)]
pub(super) struct Outlines {
    membership: HashMap<CellCoord, Point>,
    components: HashMap<Point, (ChunkCoord, Vec<CellCoord>)>,
    by_owner: HashMap<ChunkCoord, BTreeMap<Point, Vec<Ring>>>,
}

impl Outlines {
    pub(super) fn update(&mut self, changed: &[CellCoord], is_solid: impl Fn(CellCoord) -> bool) -> BTreeSet<ChunkCoord> {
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
            let (owner, cells) = self.components.remove(&component).unwrap();
            let rings = self.by_owner.get_mut(&owner).unwrap();
            rings.remove(&component);
            if rings.is_empty() { self.by_owner.remove(&owner); }
            dirty_owners.insert(owner);
            for cell in cells {
                self.membership.remove(&cell);
                seeds.insert([cell.x, cell.y]);
            }
        }
        for seed in seeds {
            let cell = CellCoord::new(seed[0], seed[1]);
            if self.membership.contains_key(&cell) || !is_solid(cell) { continue; }
            let mut cells = vec![cell];
            self.membership.insert(cell, seed);
            let mut edges = BTreeSet::new();
            let mut owner = cell.split().unwrap().0;
            let mut index = 0;
            while let Some(&cell) = cells.get(index) {
                index += 1;
                let chunk = cell.split().unwrap().0;
                if (chunk[1], chunk[0]) < (owner[1], owner[0]) { owner = chunk; }
                let CellCoord { x, y } = cell;
                let corners = [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]];
                for (side_index, side) in SIDES.into_iter().enumerate() {
                    if let Some(neighbor) = cell.offset(side).filter(|&neighbor| is_solid(neighbor)) {
                        if let std::collections::hash_map::Entry::Vacant(entry) = self.membership.entry(neighbor) {
                            entry.insert(seed);
                            cells.push(neighbor);
                        }
                    } else {
                        edges.insert((corners[side_index], corners[(side_index + 1) % 4]));
                    }
                }
            }
            self.components.insert(seed, (owner, cells));
            self.by_owner.entry(owner).or_default().insert(seed, closed_rings(edges));
            dirty_owners.insert(owner);
        }
        dirty_owners
    }

    pub(super) fn shape(&self, owner: ChunkCoord, size: [f32; 2]) -> Option<TileChunkCollisionShape2D> {
        let rings = self.by_owner.get(&owner)?.values().flatten().map(|ring| {
            ring.iter().map(|&point| std::array::from_fn(|axis| (f64::from(point[axis]) * f64::from(size[axis])) as f32)).collect()
        }).collect();
        Some(TileChunkCollisionShape2D::Polylines(rings))
    }

    pub(super) fn owners(&self) -> impl Iterator<Item = ChunkCoord> + '_ {
        self.by_owner.keys().copied()
    }
}

fn closed_rings(edges: BTreeSet<Edge>) -> Vec<Ring> {
    let mut rings = Vec::new();
    let mut visited = HashSet::new();
    for &first in &edges {
        if visited.contains(&first) { continue; }
        let mut ring = Vec::new();
        let mut edge = first;
        while visited.insert(edge) {
            let (start, end) = edge;
            ring.push(start);
            let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
            // Directed edges keep solid cells on the left. At a diagonal
            // junction take the left turn, so touching corners don't cross.
            let next = [[-dy, dx], [dx, dy], [dy, -dx]].into_iter()
                .map(|[x, y]| [end[0] + x, end[1] + y])
                .find(|&next| edges.contains(&(end, next)))
                .expect("closed boundary of unit cells");
            edge = (end, next);
        }
        debug_assert_eq!(edge, first);
        let corners = (0..ring.len()).filter_map(|index| {
            let previous = ring[(index + ring.len() - 1) % ring.len()];
            let point = ring[index];
            let next = ring[(index + 1) % ring.len()];
            (previous[0] != next[0] && previous[1] != next[1]).then_some(point)
        }).collect();
        rings.push(corners);
    }
    rings
}
