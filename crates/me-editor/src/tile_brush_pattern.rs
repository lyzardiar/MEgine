//! Bounded connected fills and sparse stamps anchored at the first picked cell.

use super::*;
use me_ecs::tilemap::CubeCoord;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) const MAX_STAMP_CELLS: usize = 1_024;

#[derive(Clone, Copy)]
pub(crate) enum StampTransform { Rotate, FlipX, FlipY }

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Stamp {
    layout: GridLayout2D,
    samples: Vec<([i32; 2], TileRef)>,
}

// Axial deltas preserve hex adjacency when pasted across an odd row or column.
fn axes(layout: GridLayout2D, cell: CellCoord) -> [i32; 2] {
    CubeCoord::from_cell(layout, cell).map_or([cell.x, cell.y], |cube| [cube.q, cube.r])
}

impl Stamp {
    fn transform(&mut self, action: StampTransform) {
        use GridLayout2D::*;
        use StampTransform::*;
        for (offset, _) in &mut self.samples {
            let [x, y] = *offset;
            *offset = match (self.layout, action) {
                (HexagonalPointyTop | HexagonalFlatTop, Rotate) => [x + y, -x],
                (HexagonalPointyTop, FlipX) => [-x - y, y],
                (HexagonalPointyTop, FlipY) => [x + y, -y],
                (HexagonalFlatTop, FlipX) => [-x, x + y],
                (HexagonalFlatTop, FlipY) => [x, -x - y],
                (_, Rotate) => [y, -x],
                (_, FlipX) => [-x, y],
                (_, FlipY) => [x, -y],
            };
        }
    }

    pub(super) fn placements(&self, mode: Mode, anchor: CellCoord, seed: u64) -> impl Iterator<Item = (Option<CellCoord>, &TileRef)> {
        // Repeated samples carry their original weight. Hover, drag and revisits agree.
        let samples = if mode == Mode::Random {
            let mut hash = DefaultHasher::new();
            (seed, anchor).hash(&mut hash);
            let index = hash.finish() as usize % self.samples.len();
            &self.samples[index..=index]
        } else { self.samples.as_slice() };
        let origin = CubeCoord::from_cell(self.layout, anchor);
        samples.iter().map(move |&(offset, ref tile)| {
            let cell = if mode == Mode::Random { Some(anchor) }
            else if let Some(cube) = origin {
                let [q, r] = [cube.q + offset[0], cube.r + offset[1]];
                CubeCoord { q, r, s: -q - r }.to_cell(self.layout)
            } else { anchor.offset(offset) };
            (cell, tile)
        })
    }
}

impl TileBrush {
    pub(crate) fn stamp_size(&self) -> usize { self.stamp.as_ref().map_or(0, |stamp| stamp.samples.len()) }
    pub(crate) fn has_pattern(&self, mode: Mode, layout: GridLayout2D) -> bool {
        self.stamp.as_ref().is_some_and(|stamp| mode == Mode::Random || stamp.layout == layout)
    }

    pub(crate) fn transform_stamp(&mut self, action: StampTransform) {
        self.cancel("Stamp changed");
        if let Some(stamp) = &mut self.stamp { Arc::make_mut(stamp).transform(action); }
    }

    pub(crate) fn refresh_stamp(&mut self, resolve: impl FnMut(&TileRef) -> Option<TileRef>) {
        let Some(stamp) = &mut self.stamp else { return; };
        if !Arc::make_mut(stamp).resolve(resolve) {
            self.stamp = None;
            if self.mode.is_some_and(Mode::uses_stamp) {
                self.deactivate("Stamp asset unavailable");
                self.feedback = Some("Stamp asset unavailable · copy again".into());
            }
        }
    }
}

impl Stamp {
    fn resolve(&mut self, mut resolve: impl FnMut(&TileRef) -> Option<TileRef>) -> bool {
        let mut seen = HashMap::new();
        for (_, reference) in &mut self.samples {
            let Some(tile) = seen.entry(reference.tile_guid).or_insert_with(|| resolve(reference)) else { return false; };
            reference.clone_from(tile);
        }
        true
    }
}

pub(super) fn copy(state: &mut EditorState, app: &App, layout: GridLayout2D, anchor: CellCoord, edits: Vec<TileCellEdit>) {
    let [x, y] = axes(layout, anchor);
    let samples = edits.into_iter().filter_map(|edit| {
        let [u, v] = axes(layout, edit.coord);
        Some(([u - x, v - y], edit.before?))
    }).collect();
    let mut stamp = Stamp { layout, samples };
    if stamp.samples.is_empty() {
        state.tile_brush.feedback = Some("No tiles to copy".into());
        return;
    }
    if !stamp.resolve(|reference| crate::tile_palette::stamp_tile(state, reference)) {
        state.tile_brush.feedback = Some("Cannot copy unavailable tiles".into());
        return;
    }
    state.tile_brush.stamp = Some(Arc::new(stamp));
    crate::tile_palette::activate_tool(state, app, Mode::Stamp);
    state.tile_brush.feedback = Some(format!("Copied {} tiles · Stamp or Random", state.tile_brush.stamp_size()));
}

impl Stroke {
    pub(super) fn paint_pattern(&mut self, previous: Option<CellCoord>, cell: CellCoord, map: &Tilemap) {
        if previous == Some(cell) || self.error.is_some() { return; }
        let Some(stamp) = self.lock.stamp.clone() else { return; };
        let layout = self.lock.target.grid.layout();
        let from = previous.unwrap_or(cell);
        if from.x.abs_diff(cell.x).max(from.y.abs_diff(cell.y)) >= MAX_FILL_CELLS as u32 {
            self.error = Some(format!("Stroke exceeds {MAX_FILL_CELLS} cells"));
            return;
        }
        layout.interpolate_stroke(from, cell, |anchor| {
            if self.error.is_some() || Some(anchor) == previous { return; }
            for (coord, tile) in stamp.placements(self.lock.mode, anchor, self.lock.seed) {
                let Some(coord) = coord else {
                    self.error = Some("Stamp exceeds grid limits".into());
                    return;
                };
                let existing = self.cells.get(&coord);
                if existing.is_none() && self.cells.len() == MAX_FILL_CELLS {
                    self.error = Some(format!("Stroke exceeds {MAX_FILL_CELLS} cells"));
                    return;
                }
                if existing.is_some_and(|edit| edit.after.as_ref() == Some(tile)) { continue; }
                let before = existing.map_or_else(|| map.tile_at(coord).cloned(), |edit| edit.before.clone());
                self.record(TileCellEdit { coord, before, after: Some(tile.clone()) });
            }
        });
    }

    pub(super) fn flood(&mut self, start: CellCoord, map: &Tilemap) {
        let source = map.tile_at(start).map(|tile| tile.tile_guid);
        if source == self.lock.tile.as_ref().map(|tile| tile.tile_guid) { return; }
        let mut pending = vec![start];
        let layout = self.lock.target.grid.layout();
        while let Some(coord) = pending.pop() {
            if self.cells.contains_key(&coord) { continue; }
            let before = map.tile_at(coord);
            if before.map(|tile| tile.tile_guid) != source { continue; }
            if self.cells.len() == MAX_FILL_CELLS || map.occupied_count() == 0 {
                self.error = Some(format!("Bucket exceeds {MAX_FILL_CELLS} cells · enclose the area or use Box Fill"));
                return;
            }
            self.record(TileCellEdit { coord, before: before.cloned(), after: self.lock.tile.clone() });
            pending.extend(layout.face_neighbors(coord).filter(|neighbor| !self.cells.contains_key(neighbor)));
        }
    }

    // validate_patch checks interiors. Reject a boundary opened during the preview too.
    pub(super) fn boundary_changed(&self, map: &Tilemap) -> bool {
        let Some(first) = self.cells.values().next() else { return false; };
        let source = first.before.as_ref().map(|tile| tile.tile_guid);
        let layout = self.lock.target.grid.layout();
        self.cells.keys().any(|&cell| layout.face_neighbors(cell).any(|next| {
            !self.cells.contains_key(&next) && map.tile_at(next).map(|tile| tile.tile_guid) == source
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::AssetGuid;

    fn sample(id: u8) -> TileRef {
        TileRef { tile_guid: AssetGuid([id; 16]), tile_path: format!("assets/{id}.tile.ron") }
    }

    #[test]
    fn stamp_rotation_and_mirrors_preserve_adjacency_across_negative_seams() {
        for layout in [GridLayout2D::Rectangular, GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
            let origin = CellCoord::new(-1, -1);
            let [x, y] = axes(layout, origin);
            let samples = layout.face_neighbors(origin).enumerate().map(|(i, cell)| {
                let [u, v] = axes(layout, cell);
                ([u - x, v - y], sample(i as u8 + 1))
            }).collect();
            let mut stamp = Stamp { layout, samples };
            let original = stamp.clone();
            let dest = CellCoord::new(16, -16);
            let neighbors = layout.face_neighbors(dest).collect::<std::collections::HashSet<_>>();
            for (action, count) in [(StampTransform::Rotate, if layout.is_hexagonal() { 6 } else { 4 }), (StampTransform::FlipX, 2), (StampTransform::FlipY, 2)] {
                for _ in 0..count {
                    stamp.transform(action);
                    let cells: std::collections::HashSet<_> = stamp.placements(Mode::Stamp, dest, 0).map(|(cell, _)| cell.unwrap()).collect();
                    assert_eq!(cells, neighbors);
                }
                assert_eq!(stamp, original);
            }
        }
    }

    #[test]
    fn stamp_limits_reject_out_of_range_and_random_is_stable_within_a_stroke() {
        let stamp = Stamp { layout: GridLayout2D::Rectangular, samples: vec![([0, 0], sample(1)), ([1, 0], sample(2))] };
        let edge = CellCoord::new(me_ecs::tilemap::CELL_MAX, 0);
        assert_eq!(stamp.placements(Mode::Stamp, edge, 0).last().unwrap().0, None);
        let row = |seed| (-20..20).map(|x| {
            let cell = CellCoord::new(x, -1);
            let mut placed = stamp.placements(Mode::Random, cell, seed);
            let (target, tile) = placed.next().unwrap();
            assert_eq!(target, Some(cell));
            assert!(placed.next().is_none());
            tile.tile_guid
        }).collect::<Vec<_>>();
        assert_eq!(row(123), row(123));
        assert_ne!(row(123), row(124));
    }
}
