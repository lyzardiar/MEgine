//! Target-pixel Scene composition for the Grid and its transient brush previews.

use super::{Mode, Target, TileBrush, topologies};
use crate::state::EditorState;
use crate::tile_brush_rule_preview::{self as rules, Paint};
use me_app::App;
use me_base::{Mat4, Vec2, Vec3, Vec4};
use me_ecs::tilemap::{CellCoord, GridGeometry2D, GridLayout2D, Tilemap};
use me_gpu::{OrderedPrimitive, OrderedQuad};
use me_render::tile_assets::TileAssets;
use me_render::tilemap::tile_quad_from_corners;
use std::collections::HashMap;
use me_render::{ExtractedCamera, screen_to_world_ray};
use me_ui::UiRect;

pub(super) const GRID: [f32; 4] = [0.61, 0.63, 0.66, 0.24];
pub(super) const CHUNK: [f32; 4] = [0.72, 0.73, 0.76, 0.62];
const PAINT: [f32; 4] = [1.0, 0.55, 0.19, 1.0];
const PICK: [f32; 4] = [0.29, 0.87, 0.95, 1.0];
const NEUTRAL: [f32; 4] = [0.72, 0.73, 0.76, 1.0];
pub(super) const MIN_GRID_PX: f32 = 8.0;
const PREVIEW_ALPHA: f32 = 0.55;

pub(super) struct Projection {
    rect: UiRect,
    pub(super) target: Vec2,
    camera: ExtractedCamera,
    view_proj: Mat4,
    pub(super) pixels_per_logical: Vec2,
}

impl Projection {
    pub(super) fn from_scene_rect(state: &EditorState, app: &App, rect: UiRect) -> Option<Self> {
        let target = crate::viewport_dimensions(&app.world, [rect.width, rect.height]);
        let aspect = rect.width.round().max(64.0) / rect.height.round().max(64.0);
        Self::new(app, rect, target, state.build_scene_camera(aspect))
    }

    fn new(app: &App, rect: UiRect, [w, h]: [u32; 2], camera: ExtractedCamera) -> Option<Self> {
        let physical = Vec2::new(rect.width, rect.height);
        if !physical.is_finite() || physical.min_element() <= 0.0 || w == 0 || h == 0 { return None; }
        // UiTree, Winit events and the viewport blit slot use physical pixels.
        let dpi = crate::game_input::game_viewport_metrics(&app.world).dpi_scale;
        if !dpi.is_finite() || dpi <= 0.0 { return None; }
        let target = Vec2::new(w as f32, h as f32);
        Some(Self { rect, target, camera, view_proj: camera.proj * camera.view, pixels_per_logical: target / (physical / dpi) })
    }

    pub(super) fn cell_at(&self, grid: GridGeometry2D, cursor: [f32; 2]) -> Option<CellCoord> {
        self.ray_cell(grid, cursor.map(f64::from))
    }

    pub(super) fn ray_cell(&self, grid: GridGeometry2D, [x, y]: [f64; 2]) -> Option<CellCoord> {
        let [x, y] = [x - f64::from(self.rect.x), y - f64::from(self.rect.y)];
        let [w, h] = [f64::from(self.rect.width), f64::from(self.rect.height)];
        if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) { return None; }
        let cell = if grid.layout() == GridLayout2D::Rectangular {
            let pixels = Vec2::new((x / w) as f32, (y / h) as f32) * self.target;
            let ray = screen_to_world_ray(pixels.x, pixels.y, self.target, self.camera.view, self.camera.proj, self.camera.position);
            grid.ray_to_cell(ray.origin, ray.direction)?
        } else {
            // Unproject the Scene camera's near/far points without rounding the ray to f32 at shared edges.
            let inv = self.view_proj().as_dmat4().inverse();
            let mut clip = Vec4::W.as_dvec4();
            clip.x = 2.0 * x / w - 1.0;
            clip.y = 1.0 - 2.0 * y / h;
            let near = inv * clip;
            clip.z = 1.0;
            let far = inv * clip;
            let origin = near.truncate() / near.w;
            grid.ray_to_cell_f64(origin, far.truncate() / far.w - origin)?
        };
        self.project(grid.cell_world_center(cell)?)?;
        Some(cell)
    }

    pub(super) fn view_proj(&self) -> Mat4 { self.view_proj }

    pub(super) fn project(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.view_proj() * point.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return None; }
        let p = clip.truncate() / clip.w;
        let pixel = self.target * Vec2::new(p.x + 1.0, 1.0 - p.y) * 0.5;
        pixel.is_finite().then_some(pixel)
    }

    fn quad(&self, corners: [Vec3; 4]) -> Option<[Vec2; 4]> {
        let [a, b, c, d] = corners;
        Some([self.project(a)?, self.project(b)?, self.project(c)?, self.project(d)?])
    }
}

pub(crate) fn append(app: &App, state: &EditorState, slot: UiRect, size: [u32; 2], scene: &mut me_render::ExtractedScene, assets: &TileAssets, out: &mut Vec<OrderedPrimitive>) {
    if !state.scene_is_2d || state.is_playing || state.tools.frame_dbg.frozen(0) { return; }
    let brush = &state.tile_brush;
    let Ok(target) = brush.target_for(app, state) else { return; };
    let Some(view) = Projection::new(app, slot, size, scene.camera) else { return; };
    if state.show_grid { topologies::draw_grid(&view, target.grid, out); }
    let Some(mode) = brush.mode() else { return; };
    let tilemap = app.world.get::<Tilemap>(target.layer).expect("validated target");
    let mut edits: HashMap<_, _> = brush.stroke.iter().flat_map(|stroke| stroke.changes()).map(|edit| (edit.coord, edit.after.as_ref())).collect();
    if let Some(hover) = brush.hover {
        match mode {
            Mode::Paint if brush.can_paint() => { edits.entry(hover).or_insert_with(|| brush.tile()); }
            Mode::Erase if tilemap.tile_at(hover).is_some() => { edits.entry(hover).or_insert(None); }
            _ => {}
        }
    }
    let mut preview = rules::preview(tilemap, assets, &edits);
    preview.sort_unstable_by_key(|entry| topologies::painter_order(target.grid.layout(), entry.cell));
    scene.tilemaps.mask_preview_cells(target.layer, preview.iter().filter(|entry| entry.mask).map(|entry| entry.cell));
    for entry in &preview { draw_preview(&view, target, entry.cell, entry.paint, if entry.direct { PREVIEW_ALPHA } else { 1.0 }, out); }
    for &cell in edits.keys() {
        if Some(cell) != brush.hover { draw_hover(&view, brush, target.grid, cell, mode, out); }
    }
    if let Some(hover) = brush.hover { draw_hover(&view, brush, target.grid, hover, mode, out); }
}

fn draw_preview(view: &Projection, target: Target, cell: CellCoord, paint: Paint<'_>, alpha: f32, out: &mut Vec<OrderedPrimitive>) {
    let sample = match paint { Paint::Cell { sample, .. } | Paint::Erase { sample } => sample };
    let Some((world, tall)) = topologies::quad_corners(target.grid, cell, sample.map(|tile| tile.texture.size())) else { return; };
    let Some(corners) = view.quad(world) else { return; };
    if !on_screen(&corners, view.target) { return; }
    let quad = match paint {
        Paint::Cell { sample, transform } => tile_quad_from_corners(corners.map(|point| point.extend(0.0)), target.color, sample, transform, alpha),
        Paint::Erase { .. } => {
            let [bl, _, tr, tl] = corners;
            let axes = [(tr - tl).extend(0.0).to_array(), (bl - tl).extend(0.0).to_array()];
            Some(OrderedQuad::world_solid(tl.extend(0.0).to_array(), axes, [PAINT[0], PAINT[1], PAINT[2], 0.16]))
        }
    };
    if let Some(quad) = quad { out.push(OrderedPrimitive::Quad(quad)); }
    if tall && alpha == PREVIEW_ALPHA && matches!(paint, Paint::Cell { .. }) {
        let [bl, br, tr, tl] = corners;
        let color = [PAINT[0], PAINT[1], PAINT[2], 0.45];
        for (a, b) in [(bl, tl), (tl, tr), (tr, br)] { line(view, a, b, 1.0, color, true, out); }
    }
}

fn draw_hover(view: &Projection, brush: &TileBrush, grid: GridGeometry2D, cell: CellCoord, mode: Mode, out: &mut Vec<OrderedPrimitive>) {
    let Some(polygon) = grid.cell_world_polygon(cell) else { return; };
    let mut corners = [Vec2::ZERO; 6];
    let corners = &mut corners[..polygon.as_slice().len()];
    for (corner, &world) in corners.iter_mut().zip(polygon.as_slice()) {
        let Some(pixel) = view.project(world) else { return; };
        *corner = pixel;
    }
    if !on_screen(corners, view.target) { return; }
    let color = match mode { Mode::Pick => PICK, Mode::Paint if !brush.can_paint() => NEUTRAL, _ => PAINT };
    for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        line(view, a, b, 2.0, color, false, out);
    }
    if mode == Mode::Erase {
        let start = usize::from(corners.len() == 6);
        for i in start..start + 2 {
            let a = corners[i];
            let b = corners[i + corners.len() / 2];
            line(view, a.lerp(b, 0.12), a.lerp(b, 0.88), 2.0, color, false, out);
        }
    }
}

fn on_screen(corners: &[Vec2], size: Vec2) -> bool {
    (0..2).all(|axis| corners.iter().any(|p| p[axis] >= 0.0) && corners.iter().any(|p| p[axis] <= size[axis]))
}

pub(super) fn line(view: &Projection, start: Vec2, end: Vec2, width: f32, color: [f32; 4], dashed: bool, out: &mut Vec<OrderedPrimitive>) {
    let start = start.as_dvec2();
    let delta = end.as_dvec2() - start;
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let max = f64::from(view.target[axis]);
        if delta[axis] == 0.0 {
            if !(0.0..=max).contains(&start[axis]) { return; }
        } else {
            let a = -start[axis] / delta[axis];
            let b = (max - start[axis]) / delta[axis];
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    if first >= last { return; }
    let pixels = view.pixels_per_logical.as_dvec2();
    let logical = delta / pixels;
    let length = logical.length();
    if length == 0.0 || !length.is_finite() { return; }
    let perpendicular = (logical / length).perp() * pixels * f64::from(width);
    let mut draw = |a: f64, b: f64| {
        let origin = (start + delta * a - perpendicular * 0.5).as_vec2();
        let edges = [(delta * (b - a)).as_vec2().extend(0.0).to_array(), perpendicular.as_vec2().extend(0.0).to_array()];
        out.push(OrderedPrimitive::Quad(OrderedQuad::world_solid(origin.extend(0.0).to_array(), edges, color)));
    };
    if !dashed { draw(first, last); return; }
    let period = length.clamp(1.0, 9.0);
    let phase = (first * length).rem_euclid(period);
    let extent = (last - first) * length;
    let mut offset = -phase;
    while offset < extent {
        let end = (offset + period * (5.0 / 9.0)).min(extent);
        if end > 0.0 { draw(first + offset.max(0.0) / length, first + end / length); }
        offset += period;
    }
}
