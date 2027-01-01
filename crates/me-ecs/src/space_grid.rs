//! Zero-heap-allocation 2D intrusive uniform spatial grid + precomputed concentric ring
//! diffusion lookup table (SoA hot/cold split: 16-byte hot nodes, 4 nodes per cache line).
//!
//! Designed specifically for high-density 2D/2.5D gameplay (100k+ dynamic units/bullets/RTS)
//! with fixed arena bounds and similar entity radii. For open-world 3D scenes, use `Bvh3D`.

use me_base::{IVec2, Vec2};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct GridHandle {
    pub index: u32,
    pub version: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct RingStep {
    pub count: usize,
    pub radius: f32,
}

/// Precomputed spiral cell-offset table sorted by increasing Euclidean radius.
pub struct RingDiffuseTable {
    pub cell_size: f32,
    pub rings: Vec<RingStep>,
    pub offsets: Vec<IVec2>,
}

impl RingDiffuseTable {
    pub fn build(max_ring_cells: i32, cell_size: f32) -> Self {
        assert!(max_ring_cells > 0 && cell_size > 0.0);
        let mut rings = Vec::new();
        let mut offsets = Vec::new();
        let mut visited: HashSet<(i32, i32)> = HashSet::new();

        offsets.push(IVec2::ZERO);
        visited.insert((0, 0));
        rings.push(RingStep {
            count: 1,
            radius: 0.0,
        });

        let max_r = max_ring_cells as f32 * cell_size;
        let mut r = cell_size;
        while r <= max_r {
            let prev_len = offsets.len();
            let step_angle = (0.5 / r).min(0.5).asin() * 2.0;
            let steps = ((std::f32::consts::TAU / step_angle).ceil() as i32).max(8);
            let inc = std::f32::consts::TAU / steps as f32;
            for i in 0..steps {
                let a = inc * i as f32;
                let ix = ((a.cos() * r) / cell_size).round() as i32;
                let iy = ((a.sin() * r) / cell_size).round() as i32;
                if visited.insert((ix, iy)) {
                    offsets.push(IVec2::new(ix, iy));
                }
            }
            if offsets.len() > prev_len {
                rings.push(RingStep {
                    count: offsets.len(),
                    radius: r,
                });
            }
            r += cell_size;
        }

        Self {
            cell_size,
            rings,
            offsets,
        }
    }
}

/// Strictly 16-byte hot search node (4 nodes per 64-byte cache line!).
#[repr(C)]
#[derive(Clone, Copy)]
struct HotNode {
    x: f32,
    y: f32,
    radius: f32,
    next: i32,
}

/// Cold structural/metadata fields touched only on cell-crossing moves, inserts, or final hit.
struct ColdNode<T> {
    version: u32,
    alive: bool,
    prev: i32,
    cell_idx: i32,
    payload: Option<T>,
}

/// SoA intrusive flat-array spatial grid: cell migration is 3 integer assignments, 0 allocations.
pub struct SpaceGrid2D<T> {
    cols: i32,
    rows: i32,
    cell_size: f32,
    inv_cell_size: f32,
    origin: Vec2,
    cells: Box<[i32]>,
    hot: Vec<HotNode>,
    cold: Vec<ColdNode<T>>,
    free_head: i32,
    alive_count: usize,
}

impl<T> SpaceGrid2D<T> {
    pub fn new(cols: i32, rows: i32, cell_size: f32, origin: Vec2) -> Self {
        assert!(cols > 0 && rows > 0 && cell_size > 0.0);
        let cell_count = (cols as usize)
            .checked_mul(rows as usize)
            .expect("SpaceGrid2D dimensions overflow");
        Self {
            cols,
            rows,
            cell_size,
            inv_cell_size: 1.0 / cell_size,
            origin,
            cells: vec![-1; cell_count].into_boxed_slice(),
            hot: Vec::new(),
            cold: Vec::new(),
            free_head: -1,
            alive_count: 0,
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        self.hot.reserve(additional);
        self.cold.reserve(additional);
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.alive_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.alive_count == 0
    }

    #[inline]
    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    #[inline]
    fn pos_to_cell_xy(&self, pos: Vec2) -> (i32, i32) {
        let local = pos - self.origin;
        let cx = ((local.x * self.inv_cell_size) as i32).clamp(0, self.cols - 1);
        let cy = ((local.y * self.inv_cell_size) as i32).clamp(0, self.rows - 1);
        (cx, cy)
    }

    #[inline]
    fn cell_index(&self, cx: i32, cy: i32) -> usize {
        (cy * self.cols + cx) as usize
    }

    pub fn insert(&mut self, pos: Vec2, radius: f32, payload: T) -> GridHandle {
        let (cx, cy) = self.pos_to_cell_xy(pos);
        let cidx = self.cell_index(cx, cy) as i32;

        let idx = if self.free_head >= 0 {
            let slot = self.free_head as usize;
            self.free_head = self.hot[slot].next;
            self.hot[slot] = HotNode {
                x: pos.x,
                y: pos.y,
                radius,
                next: -1,
            };
            let c = &mut self.cold[slot];
            c.version = c.version.wrapping_add(1).max(1);
            c.alive = true;
            c.prev = -1;
            c.cell_idx = cidx;
            c.payload = Some(payload);
            slot as i32
        } else {
            let slot = self.hot.len() as i32;
            self.hot.push(HotNode {
                x: pos.x,
                y: pos.y,
                radius,
                next: -1,
            });
            self.cold.push(ColdNode {
                version: 1,
                alive: true,
                prev: -1,
                cell_idx: cidx,
                payload: Some(payload),
            });
            slot
        };

        self.link_to_cell(idx, cidx);
        self.alive_count += 1;
        GridHandle {
            index: idx as u32,
            version: self.cold[idx as usize].version,
        }
    }

    #[inline]
    pub fn update_pos(&mut self, handle: GridHandle, new_pos: Vec2) -> bool {
        let slot = handle.index as usize;
        let Some(c) = self.cold.get(slot) else {
            return false;
        };
        if !c.alive || c.version != handle.version {
            return false;
        }
        let h = &mut self.hot[slot];
        h.x = new_pos.x;
        h.y = new_pos.y;

        let old_cidx = c.cell_idx;
        let (cx, cy) = self.pos_to_cell_xy(new_pos);
        let new_cidx = self.cell_index(cx, cy) as i32;
        if old_cidx != new_cidx {
            self.unlink_from_cell(slot as i32, old_cidx);
            self.cold[slot].cell_idx = new_cidx;
            self.link_to_cell(slot as i32, new_cidx);
        }
        true
    }

    pub fn remove(&mut self, handle: GridHandle) -> Option<T> {
        let slot = handle.index as usize;
        let c = self.cold.get(slot)?;
        if !c.alive || c.version != handle.version {
            return None;
        }
        let cidx = c.cell_idx;
        self.unlink_from_cell(slot as i32, cidx);
        self.hot[slot].next = self.free_head;
        let c = &mut self.cold[slot];
        c.alive = false;
        c.cell_idx = -1;
        c.prev = -1;
        self.free_head = slot as i32;
        self.alive_count -= 1;
        c.payload.take()
    }

    #[inline]
    fn link_to_cell(&mut self, idx: i32, cidx: i32) {
        let head = self.cells[cidx as usize];
        if head >= 0 {
            self.cold[head as usize].prev = idx;
        }
        self.cold[idx as usize].prev = -1;
        self.hot[idx as usize].next = head;
        self.cells[cidx as usize] = idx;
    }

    #[inline]
    fn unlink_from_cell(&mut self, idx: i32, cidx: i32) {
        let prev = self.cold[idx as usize].prev;
        let next = self.hot[idx as usize].next;
        if prev >= 0 {
            self.hot[prev as usize].next = next;
        } else {
            self.cells[cidx as usize] = next;
        }
        if next >= 0 {
            self.cold[next as usize].prev = prev;
        }
    }

    /// Spiral outward using `RingDiffuseTable`; return `false` from callback to early-out!
    pub fn query_ring_early_out(
        &self,
        table: &RingDiffuseTable,
        center: Vec2,
        max_radius: f32,
        mut visitor: impl FnMut(GridHandle, Vec2, f32, &T) -> bool,
    ) {
        let (base_x, base_y) = self.pos_to_cell_xy(center);
        let search_limit = max_radius + self.cell_size;
        let max_cells = table
            .rings
            .iter()
            .find(|step| step.radius >= search_limit)
            .map(|step| step.count)
            .unwrap_or(table.offsets.len());

        for offset in &table.offsets[..max_cells] {
            let cx = base_x + offset.x;
            let cy = base_y + offset.y;
            if cx < 0 || cx >= self.cols || cy < 0 || cy >= self.rows {
                continue;
            }
            let mut idx = self.cells[self.cell_index(cx, cy)];
            while idx >= 0 {
                let h = &self.hot[idx as usize];
                let dx = h.x - center.x;
                let dy = h.y - center.y;
                let d2 = dx * dx + dy * dy;
                let r_sum = max_radius + h.radius;
                if d2 <= r_sum * r_sum {
                    let c = &self.cold[idx as usize];
                    let handle = GridHandle {
                        index: idx as u32,
                        version: c.version,
                    };
                    if let Some(payload) = c.payload.as_ref()
                        && !visitor(handle, Vec2::new(h.x, h.y), d2, payload)
                    {
                        return;
                    }
                }
                idx = h.next;
            }
        }
    }

    /// Find the closest entity within `max_radius` with exact cell-border early-out.
    pub fn find_nearest(
        &self,
        table: &RingDiffuseTable,
        center: Vec2,
        max_radius: f32,
    ) -> Option<(GridHandle, Vec2, f32, &T)> {
        let (base_x, base_y) = self.pos_to_cell_xy(center);
        let local = center - self.origin;
        let cell_min_x = base_x as f32 * self.cell_size;
        let cell_min_y = base_y as f32 * self.cell_size;
        let dist_to_border = (local.x - cell_min_x)
            .min(cell_min_x + self.cell_size - local.x)
            .min(local.y - cell_min_y)
            .min(cell_min_y + self.cell_size - local.y)
            .max(0.0);

        let mut best_slot: i32 = -1;
        let mut best_d2 = max_radius * max_radius;
        let mut cursor = 0usize;

        for (ring_idx, ring) in table.rings.iter().enumerate() {
            if best_slot >= 0 {
                let min_possible = if ring_idx == 1 {
                    dist_to_border
                } else {
                    (ring.radius - self.cell_size).max(dist_to_border)
                };
                if min_possible * min_possible >= best_d2 {
                    break;
                }
            }
            if ring.radius > max_radius + self.cell_size * 1.42 {
                break;
            }
            for offset in &table.offsets[cursor..ring.count] {
                let cx = base_x + offset.x;
                let cy = base_y + offset.y;
                if cx < 0 || cx >= self.cols || cy < 0 || cy >= self.rows {
                    continue;
                }
                let mut idx = self.cells[self.cell_index(cx, cy)];
                while idx >= 0 {
                    let h = &self.hot[idx as usize];
                    let dx = h.x - center.x;
                    let dy = h.y - center.y;
                    let d2 = dx * dx + dy * dy;
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_slot = idx;
                    }
                    idx = h.next;
                }
            }
            cursor = ring.count;
        }

        if best_slot >= 0 {
            let s = best_slot as usize;
            let h = &self.hot[s];
            let c = &self.cold[s];
            let payload = c.payload.as_ref()?;
            Some((
                GridHandle {
                    index: s as u32,
                    version: c.version,
                },
                Vec2::new(h.x, h.y),
                best_d2,
                payload,
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_grid_move_remove_and_nearest() {
        let table = RingDiffuseTable::build(16, 4.0);
        let mut grid = SpaceGrid2D::new(64, 64, 4.0, Vec2::ZERO);
        let h1 = grid.insert(Vec2::new(20.0, 20.0), 0.5, 101u32);
        let h2 = grid.insert(Vec2::new(50.0, 50.0), 0.5, 202u32);
        assert_eq!(grid.len(), 2);

        let nearest = grid.find_nearest(&table, Vec2::new(21.0, 20.0), 20.0).unwrap();
        assert_eq!(*nearest.3, 101);

        assert!(grid.update_pos(h1, Vec2::new(80.0, 80.0)));
        let nearest2 = grid.find_nearest(&table, Vec2::new(49.0, 50.0), 20.0).unwrap();
        assert_eq!(*nearest2.3, 202);

        assert_eq!(grid.remove(h2), Some(202));
        assert_eq!(grid.len(), 1);
    }
}
