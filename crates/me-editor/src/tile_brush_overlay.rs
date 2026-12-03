//! Target-pixel Scene composition for the Grid and its transient brush previews.

use super::{Mode, Target, TileBrush};
use crate::state::EditorState;
use crate::tile_brush_rule_preview::{self as rules, Paint};
use me_app::App;
use me_asset::QuadTransform2D;
use me_base::{Vec2, Vec3};
use me_ecs::tilemap::{CELL_MAX, CELL_MIN, CHUNK_SIZE, CellCoord, GridGeometry2D, GridLayout2D, Tilemap};
use me_gpu::{OrderedPrimitive, OrderedQuad};
use me_render::tile_assets::{ReadyTile, TileAssets, tile_tint};
use std::collections::HashMap;
use me_render::{ExtractedCamera, SpriteTexture, screen_to_world_ray};
use me_ui::UiRect;

const GRID: [f32; 4] = [0.61, 0.63, 0.66, 0.24];
const CHUNK: [f32; 4] = [0.72, 0.73, 0.76, 0.62];
const PAINT: [f32; 4] = [1.0, 0.55, 0.19, 1.0];
const PICK: [f32; 4] = [0.29, 0.87, 0.95, 1.0];
const NEUTRAL: [f32; 4] = [0.72, 0.73, 0.76, 1.0];
const MIN_GRID_PX: f32 = 8.0;
const PREVIEW_ALPHA: f32 = 0.55;

pub(super) struct Projection {
    rect: UiRect,
    target: Vec2,
    camera: ExtractedCamera,
    pixels_per_logical: Vec2,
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
        Some(Self { rect, target, camera, pixels_per_logical: target / (physical / dpi) })
    }

    pub(super) fn cell_at(&self, grid: GridGeometry2D, [x, y]: [f32; 2]) -> Option<CellCoord> {
        if x < self.rect.x || x >= self.rect.x + self.rect.width || y < self.rect.y || y >= self.rect.y + self.rect.height { return None; }
        let pixels = (Vec2::new(x - self.rect.x, y - self.rect.y) / Vec2::new(self.rect.width, self.rect.height)) * self.target;
        let ray = screen_to_world_ray(pixels.x, pixels.y, self.target, self.camera.view, self.camera.proj, self.camera.position);
        let cell = grid.ray_to_cell(ray.origin, ray.direction)?;
        self.project(grid.cell_world_corners(cell)?[0])?;
        Some(cell)
    }

    fn project(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.camera.proj * self.camera.view * point.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return None; }
        let p = clip.truncate() / clip.w;
        Some(self.target * Vec2::new(p.x + 1.0, 1.0 - p.y) * 0.5)
    }

    fn corners(&self, grid: GridGeometry2D, cell: CellCoord) -> Option<[Vec2; 4]> {
        let [a, b, c, d] = grid.cell_world_corners(cell)?;
        Some([self.project(a)?, self.project(b)?, self.project(c)?, self.project(d)?])
    }
}

pub(crate) fn append(app: &App, state: &EditorState, slot: UiRect, size: [u32; 2], scene: &mut me_render::ExtractedScene, assets: &TileAssets, brush_texture: impl Fn(CellCoord) -> Option<SpriteTexture>, out: &mut Vec<OrderedPrimitive>) {
    if !state.scene_is_2d || state.is_playing || state.tools.frame_dbg.frozen(0) { return; }
    let brush = &state.tile_brush;
    let Ok(target) = brush.target_for(app, state) else { return; };
    let Some(view) = Projection::new(app, slot, size, scene.camera) else { return; };
    if state.show_grid { draw_grid(&view, target.grid, out); }
    let Some(mode) = brush.mode() else { return; };
    let tilemap = app.world.get::<Tilemap>(target.layer).expect("validated target");
    let hover = brush.hover;
    let mut edits: HashMap<_, _> = brush.stroke.iter().flat_map(|stroke| stroke.changes()).map(|edit| (edit.coord, edit.after.as_ref())).collect();
    if let Some(hover) = hover {
        match mode {
            Mode::Paint | Mode::BoxFill if brush.can_paint() && (mode == Mode::Paint || brush.stroke.is_none()) => { edits.entry(hover).or_insert_with(|| brush.tile()); }
            Mode::Erase if tilemap.tile_at(hover).is_some() => { edits.entry(hover).or_insert(None); }
            _ => {}
        }
    }
    let mut preview = rules::preview(tilemap, assets, &edits);
    if target.grid.layout() == GridLayout2D::Isometric {
        preview.sort_unstable_by_key(|entry| (-(i64::from(entry.cell.x) + i64::from(entry.cell.y)), entry.cell.x));
    }
    scene.tilemaps.mask_preview_cells(target.layer, preview.iter().filter(|entry| entry.mask).map(|entry| entry.cell));
    for entry in &preview {
        let texture = if entry.direct && mode.paints() { brush_texture(entry.cell) } else { None };
        draw_preview(&view, target, entry.cell, entry.paint, texture, if entry.direct { PREVIEW_ALPHA } else { 1.0 }, out);
    }
    for entry in preview.iter().filter(|entry| entry.direct && Some(entry.cell) != hover) { draw_hover(&view, brush, target.grid, entry.cell, mode, out); }
    if let Some(hover) = hover { draw_hover(&view, brush, target.grid, hover, mode, out); }
}

fn draw_preview(view: &Projection, target: Target, cell: CellCoord, paint: Paint<'_>, texture: Option<SpriteTexture>, alpha: f32, out: &mut Vec<OrderedPrimitive>) {
    let sample = match paint { Paint::Cell { sample, .. } => sample, Paint::Erase => None };
    let world = if matches!(paint, Paint::Erase) { target.grid.cell_world_corners(cell) } else { me_render::tilemap::tile_visual_corners(target.grid, cell, sample) };
    let Some([a, b, c, d]) = world else { return; };
    let (Some(a), Some(b), Some(c), Some(d)) = (view.project(a), view.project(b), view.project(c), view.project(d)) else { return; };
    let corners = [a, b, c, d];
    if !on_screen(corners, view.target) { return; }
    let transform = match &paint { Paint::Cell { sample: Some(_), transform } => *transform, _ => QuadTransform2D::Identity };
    let [bl, _, tr, tl] = transform.quad_corner_indices().map(|index| corners[index]);
    let axes = [(tr - tl).extend(0.0).to_array(), (bl - tl).extend(0.0).to_array()];
    let origin = tl.extend(0.0).to_array();
    let quad = match paint {
        Paint::Cell { sample: Some(ReadyTile { texture: base, tint, .. }), .. } => {
            let texture = texture.as_ref().unwrap_or(base);
            let mut tint = tile_tint(target.color, *tint);
            tint[3] *= alpha;
            let quad = OrderedQuad::world_sprite(origin, axes, texture.uv_rect(), tint, texture.texture, texture.filter);
            let region = texture.source_rect();
            texture.isolate_sampling(quad, region, region)
        }
        Paint::Cell { sample: None, .. } => OrderedQuad::world_solid(origin, axes, [1.0, 0.0, 1.0, alpha]),
        Paint::Erase => OrderedQuad::world_solid(origin, axes, [PAINT[0], PAINT[1], PAINT[2], 0.16]),
    };
    out.push(OrderedPrimitive::Quad(quad));
    if target.grid.layout() == GridLayout2D::Isometric && alpha == PREVIEW_ALPHA && let Some(sample) = sample {
        let [sw, sh] = sample.source_size_px.map(f64::from);
        let [w, h] = target.grid.cell_size().map(f64::from);
        if w * sh > h * sw { line(view, d, c, 1.0, [PAINT[0], PAINT[1], PAINT[2], 0.45], true, out); }
    }
}

fn draw_hover(view: &Projection, brush: &TileBrush, grid: GridGeometry2D, cell: CellCoord, mode: Mode, out: &mut Vec<OrderedPrimitive>) {
    let Some(corners) = view.corners(grid, cell) else { return; };
    let color = match mode { Mode::Pick => PICK, Mode::Paint | Mode::BoxFill if !brush.can_paint() => NEUTRAL, _ => PAINT };
    for i in 0..4 {
        let corner = corners[i];
        let next = corners[(i + 1) % 4];
        if mode == Mode::Pick && grid.layout() == GridLayout2D::Rectangular {
            let prev = corners[(i + 3) % 4];
            let part = |other| corner.lerp(other, 0.28);
            line(view, corner, part(next), 1.7, color, false, out);
            line(view, corner, part(prev), 1.7, color, false, out);
        } else {
            line(view, corner, next, 1.6, color, false, out);
        }
    }
    if mode == Mode::Erase {
        line(view, corners[0].lerp(corners[2], 0.12), corners[0].lerp(corners[2], 0.88), 1.6, color, false, out);
        if grid.layout() == GridLayout2D::Isometric { line(view, corners[1].lerp(corners[3], 0.12), corners[1].lerp(corners[3], 0.88), 1.6, color, false, out); }
    } else if mode == Mode::Pick && grid.layout() == GridLayout2D::Rectangular {
        let point = |u, v| corners[3] + (corners[2] - corners[3]) * u + (corners[0] - corners[3]) * v;
        let tip = point(0.25, 0.75);
        let neck = point(0.58, 0.42);
        let cap = point(0.72, 0.28);
        line(view, tip, neck, 1.6, color, false, out);
        line(view, neck, cap, 3.0, color, false, out);
        line(view, point(0.51, 0.35), point(0.65, 0.49), 1.6, color, false, out);
    }
}

fn on_screen(corners: [Vec2; 4], size: Vec2) -> bool {
    (0..2).all(|axis| corners.iter().any(|p| p[axis] >= 0.0) && corners.iter().any(|p| p[axis] <= size[axis]))
}

fn draw_grid(view: &Projection, grid: GridGeometry2D, out: &mut Vec<OrderedPrimitive>) {
    let Some([a, b, _, d]) = grid.world_rect_corners(CellCoord::new(CELL_MIN, CELL_MIN), CellCoord::new(CELL_MAX, CELL_MAX)) else { return; };
    let Some(origin) = view.project(a) else { return; };
    let Some(right) = view.project(b) else { return; };
    let Some(up) = view.project(d) else { return; };
    let span = f64::from(CELL_MAX - CELL_MIN + 1);
    let origin = origin.as_dvec2();
    let basis = [(right.as_dvec2() - origin) / span, (up.as_dvec2() - origin) / span];
    let determinant = basis[0].perp_dot(basis[1]);
    if !determinant.is_finite() || determinant == 0.0 { return; }
    let size = view.target;
    let clips = [Vec2::ZERO, Vec2::new(size.x, 0.0), size, Vec2::new(0.0, size.y)].map(|corner| {
        let delta = corner.as_dvec2() - origin;
        [delta.perp_dot(basis[1]) / determinant, basis[0].perp_dot(delta) / determinant]
    });
    let logical_basis = basis.map(|axis| axis / view.pixels_per_logical.as_dvec2());
    let area = logical_basis[0].perp_dot(logical_basis[1]).abs();
    let spacing = [area / logical_basis[1].length(), area / logical_basis[0].length()];
    let show_cells = spacing.into_iter().all(|pixels| pixels >= f64::from(MIN_GRID_PX));
    for axis in 0..2 {
        let min = clips.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min).floor().max(0.0);
        let max = clips.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max).ceil().min(span);
        if min > max { continue; }
        let draw = |index: i32, chunk, out: &mut Vec<_>| {
            let start = origin + basis[axis] * f64::from(index);
            let end = start + basis[1 - axis] * span;
            line(view, start.as_vec2(), end.as_vec2(), 1.0, if chunk { CHUNK } else { GRID }, chunk, out);
        };
        if show_cells {
            for index in min as i32..=max as i32 {
                if index % CHUNK_SIZE != 0 { draw(index, false, out); }
            }
        }
        // Coalesce indistinguishable boundaries when even an entire chunk projects below one pixel.
        let stride = CHUNK_SIZE * ((1.0 / (spacing[axis] * f64::from(CHUNK_SIZE))).ceil() as u32).clamp(1, 1 << 17).next_power_of_two() as i32;
        let start = (min as i32 + stride - 1).div_euclid(stride) * stride;
        for index in (start..=max as i32).step_by(stride as usize) { draw(index, true, out); }
    }
}

fn line(view: &Projection, start: Vec2, end: Vec2, width: f32, color: [f32; 4], dashed: bool, out: &mut Vec<OrderedPrimitive>) {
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
    let phase = (first * length).rem_euclid(9.0);
    let extent = (last - first) * length;
    let mut offset = -phase;
    while offset < extent {
        let end = (offset + 5.0).min(extent);
        if end > 0.0 { draw(first + offset.max(0.0) / length, first + end / length); }
        offset += 9.0;
    }
}
