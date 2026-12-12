//! Shared lattice projection for the Scene grid and tile brush.

use super::{CHUNK, GRID, MIN_GRID_PX, Projection, line};
use me_base::Vec2;
use me_ecs::tilemap::{CELL_MAX, CELL_MIN, CHUNK_SIZE, CellCoord, GridGeometry2D, GridLayout2D, LatticeVertex};
use me_gpu::OrderedPrimitive;
use std::collections::BTreeSet;

struct VisibleGrid {
    min: [i32; 2],
    max: [i32; 2],
    spacing: [f64; 2],
}

impl VisibleGrid {
    fn new(view: &Projection, grid: GridGeometry2D) -> Option<Self> {
        let [w, h] = grid.cell_size().map(f64::from);
        let steps = match grid.layout() {
            GridLayout2D::Rectangular => [[w, 0.0], [0.0, h]],
            GridLayout2D::Isometric => [[w * 0.5, h * 0.5], [-w * 0.5, h * 0.5]],
            GridLayout2D::HexagonalPointyTop => [[w, 0.0], [0.0, h * 0.75]],
            GridLayout2D::HexagonalFlatTop => [[w * 0.75, 0.0], [0.0, h]],
        };
        let vp = (view.camera.proj * view.camera.view).as_dmat4();
        let project = |local: [f64; 2]| {
            let clip = vp * grid.local_to_world_f64(local.into())?.extend(1.0);
            if !clip.is_finite() || clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return None; }
            let ndc = clip.truncate().truncate() / clip.w;
            Some((Vec2::ONE.as_dvec2() + ndc * Vec2::new(1.0, -1.0).as_dvec2()) * view.target.as_dvec2() * 0.5)
        };
        let origin = project([0.0, 0.0])?;
        let basis = [project(steps[0])? - origin, project(steps[1])? - origin];
        let determinant = basis[0].perp_dot(basis[1]);
        if !determinant.is_finite() || determinant == 0.0 { return None; }
        let size = view.target;
        let clips = [Vec2::ZERO, Vec2::new(size.x, 0.0), size, Vec2::new(0.0, size.y)].map(|corner| {
            let delta = corner.as_dvec2() - origin;
            [delta.perp_dot(basis[1]) / determinant, basis[0].perp_dot(delta) / determinant]
        });
        // The offset cell centers and their half-cell extents can protrude beyond the unshifted axes.
        let pad = if grid.layout().is_hexagonal() { 2.0 } else { 0.0 };
        let limit = CELL_MAX + i32::from(!grid.layout().is_hexagonal());
        let min = std::array::from_fn(|axis| (clips.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min) - pad).floor().max(f64::from(CELL_MIN)) as i32);
        let max = std::array::from_fn(|axis| (clips.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max) + pad).ceil().min(f64::from(limit)) as i32);
        if (0..2).any(|axis| min[axis] > max[axis]) { return None; }
        let logical = basis.map(|axis| axis / view.pixels_per_logical.as_dvec2());
        let area = logical[0].perp_dot(logical[1]).abs();
        Some(Self { min, max, spacing: [area / logical[1].length(), area / logical[0].length()] })
    }

    fn show_cells(&self) -> bool {
        self.spacing.into_iter().all(|spacing| spacing >= f64::from(MIN_GRID_PX))
    }
}

pub(super) fn draw_grid(view: &Projection, grid: GridGeometry2D, out: &mut Vec<OrderedPrimitive>) {
    let Some(visible) = VisibleGrid::new(view, grid) else { return; };
    if grid.layout().is_hexagonal() { draw_hex_grid(view, grid, &visible, out); }
    else { draw_straight_grid(view, grid, &visible, out); }
}

fn draw_straight_grid(view: &Projection, grid: GridGeometry2D, visible: &VisibleGrid, out: &mut Vec<OrderedPrimitive>) {
    for axis in 0..2 {
        let draw = |index, chunk, out: &mut Vec<_>| {
            let mut start = visible.min;
            let mut end = visible.max;
            start[axis] = index;
            end[axis] = index;
            stroke_edge(view, grid, [LatticeVertex(start[0].into(), start[1].into()), LatticeVertex(end[0].into(), end[1].into())], chunk, out);
        };
        if visible.show_cells() {
            for index in visible.min[axis]..=visible.max[axis] {
                if index.rem_euclid(CHUNK_SIZE) != 0 { draw(index, false, out); }
            }
        }
        // Coalesce chunk lines when they are less than one logical pixel apart.
        let stride = CHUNK_SIZE * ((1.0 / (visible.spacing[axis] * f64::from(CHUNK_SIZE))).ceil() as u32).clamp(1, 1 << 17).next_power_of_two() as i32;
        let start = (visible.min[axis] + stride - 1).div_euclid(stride) * stride;
        for index in (start..=visible.max[axis]).step_by(stride as usize) { draw(index, true, out); }
    }
}

type Edge = [LatticeVertex; 2];

fn visit_chunk_edges(layout: GridLayout2D, chunk: [i32; 2], mut visit: impl FnMut(Edge)) {
    for index in 0..=u8::MAX {
        let x = i32::from(index) % CHUNK_SIZE;
        let y = i32::from(index) / CHUNK_SIZE;
        if x > 0 && x < CHUNK_SIZE - 1 && y > 0 && y < CHUNK_SIZE - 1 { continue; }
        let cell = CellCoord::from_chunk_index(chunk, index).expect("valid visible chunk");
        let polygon = layout.cell_lattice_polygon(cell).expect("valid visible cell");
        let mut inner = [false; 6];
        for neighbor in layout.face_neighbors(cell).filter(|neighbor| neighbor.split().unwrap().0 == chunk) {
            let other = layout.cell_lattice_polygon(neighbor).expect("valid neighbor");
            for (slot, edge) in polygon.edges().enumerate() {
                inner[slot] |= other.edges().any(|candidate| candidate.from == edge.to && candidate.to == edge.from);
            }
        }
        for (edge, inside) in polygon.edges().zip(inner) {
            if !inside { visit(edge.key()); }
        }
    }
}

fn draw_hex_grid(view: &Projection, grid: GridGeometry2D, visible: &VisibleGrid, out: &mut Vec<OrderedPrimitive>) {
    let min = visible.min.map(|coord| coord.div_euclid(CHUNK_SIZE));
    let max = visible.max.map(|coord| coord.div_euclid(CHUNK_SIZE));
    let show_cells = visible.show_cells();
    // At extreme overview scales sample whole outlines on a stable, world-aligned stride.
    let stride: [i32; 2] = std::array::from_fn(|axis| {
        if show_cells { return 1; }
        ((max[axis] - min[axis] + 1) as u32).div_ceil(48).next_power_of_two() as i32
    });
    let first = std::array::from_fn::<_, 2, _>(|axis| min[axis].div_euclid(stride[axis]) * stride[axis]);
    let mut chunks = BTreeSet::new();
    for cy in (first[1]..=max[1]).step_by(stride[1] as usize) {
        for cx in (first[0]..=max[0]).step_by(stride[0] as usize) {
            visit_chunk_edges(grid.layout(), [cx, cy], |edge| { chunks.insert(edge); });
        }
    }
    if show_cells {
        let mut cells = BTreeSet::new();
        for y in visible.min[1]..=visible.max[1] {
            for x in visible.min[0]..=visible.max[0] {
                let polygon = grid.layout().cell_lattice_polygon(CellCoord::new(x, y)).expect("valid visible cell");
                cells.extend(polygon.edges().map(|edge| edge.key()));
            }
        }
        for edge in cells.difference(&chunks) { stroke_edge(view, grid, *edge, false, out); }
    }
    for edge in chunks { stroke_edge(view, grid, edge, true, out); }
}

fn stroke_edge(view: &Projection, grid: GridGeometry2D, [a, b]: Edge, chunk: bool, out: &mut Vec<OrderedPrimitive>) {
    let Some(start) = grid.lattice_vertex_world(a).and_then(|point| view.project(point)) else { return; };
    let Some(end) = grid.lattice_vertex_world(b).and_then(|point| view.project(point)) else { return; };
    line(view, start, end, 1.0, if chunk { CHUNK } else { GRID }, chunk, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Mat4;
    use me_ecs::tilemap::Grid2D;

    #[test]
    fn hex_chunk_outlines_deduplicate_shared_edges_and_close_at_negative_seams() {
        use std::collections::BTreeMap;
        for layout in [GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
            let mut outline = BTreeSet::new();
            let mut degree = BTreeMap::new();
            visit_chunk_edges(layout, [-1, -1], |edge| {
                assert!(outline.insert(edge));
                for vertex in edge { *degree.entry(vertex).or_insert(0) += 1; }
            });
            assert_eq!(outline.len(), 126);
            assert!(degree.values().all(|count| *count == 2));
            let mut neighbor = BTreeSet::new();
            visit_chunk_edges(layout, [0, -1], |edge| { neighbor.insert(edge); });
            let shared = outline.intersection(&neighbor).count();
            assert!(shared >= 16 && shared <= 31);
        }
    }

    #[test]
    fn four_grid_topologies_drop_cell_lines_below_eight_logical_pixels() {
        let app = crate::build_editor_app(true);
        let mut state = crate::state::EditorState::default();
        state.scene_is_2d = true;
        state.cam_distance = 20.0;
        let rect = me_ui::UiRect { x: 0.0, y: 0.0, width: 640.0, height: 480.0 };
        let view = Projection::from_scene_rect(&state, &app, rect).unwrap();
        for layout in [GridLayout2D::Rectangular, GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop] {
            let preset = Grid2D::preset(layout);
            let visible = VisibleGrid::new(&view, preset.geometry(Mat4::IDENTITY).unwrap()).unwrap();
            let short_axis = visible.spacing[0].min(visible.spacing[1]);
            for pixels in [7.99, 8.01] {
                let grid = Grid2D { layout, cell_size: preset.cell_size.map(|size| (f64::from(size) * pixels / short_axis) as f32) }.geometry(Mat4::IDENTITY).unwrap();
                assert_eq!(VisibleGrid::new(&view, grid).unwrap().show_cells(), pixels >= 8.0);
                let mut out = Vec::new();
                draw_grid(&view, grid, &mut out);
                assert!(!out.is_empty(), "{layout:?} must retain chunk edges");
            }
        }
    }

}
