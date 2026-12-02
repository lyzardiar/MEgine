//! Scene workspace guides and picking for world Sprite Masks.

use crate::{canvas_preview::SpriteMaskSamplingFeedback, kit, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::App;
use me_base::{Mat3, Mat4, Vec2, Vec3, Vec4};
use me_ecs::{Entity, ParentEntity, World, WorldTransform};
use me_render::{ExtractedScene, SceneRenderer, SpriteMask2D, SpriteMaskGeometry, SpriteMaskIssue, SpriteMaskPreviewSample};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const MARKER: f32 = 7.0;
const APERTURE: [f32; 4] = [0.25, 0.72, 0.94, 0.28];
pub(crate) const STROKE: &str = "scene_view::sprite_mask_outline";

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Projection { view: UiRect, view_proj: Mat4 }

impl Projection {
    fn new(world: &World, state: &EditorState, view: UiRect) -> Option<Self> {
        let scene = ExtractedScene { camera: state.build_scene_camera(view.width / view.height.max(1.0)), ..Default::default() };
        let size = crate::game_input::viewport_dimensions(world, [view.width, view.height]);
        let camera = scene.frame_camera(size, size[0].max(size[1]))?;
        Some(Self { view, view_proj: camera.target_view_proj() })
    }

    fn screen(self, clip: Vec4) -> Option<(Vec2, f32)> {
        if !clip.is_finite() || clip.w <= 0.0 || !(0.0..=clip.w).contains(&clip.z) { return None; }
        let ndc = clip.truncate() / clip.w;
        let point = Vec2::new((ndc.x + 1.0) * self.view.width * 0.5, (1.0 - ndc.y) * self.view.height * 0.5);
        point.is_finite().then_some((point, ndc.z))
    }

    fn marker(self, world: &World, entity: Entity, state: &EditorState) -> Option<(Vec2, f32)> {
        let mut candidate = entity;
        for _ in 0..=world.entities().len() {
            if let Some(pose) = world.get::<WorldTransform>(candidate) && pose.translation().is_finite() {
                return self.screen(self.view_proj * pose.translation().extend(1.0));
            }
            let Some(parent) = world.get::<ParentEntity>(candidate) else { break; };
            candidate = parent.0;
        }
        self.screen(self.view_proj * state.cam_target.extend(1.0))
    }
}

struct MaskPlane { projection: Projection, clip: [Vec4; 3], ndc_to_local: Mat3 }

impl MaskPlane {
    fn new(projection: Projection, geometry: SpriteMaskGeometry) -> Option<Self> {
        let (origin, [x, y]) = geometry.basis();
        let clip = [x.extend(0.0), y.extend(0.0), origin.extend(1.0)].map(|p| projection.view_proj * p);
        let xyw = |p: Vec4| Vec3::new(p.x, p.y, p.w);
        let ndc_to_local = Mat3::from_cols(xyw(clip[0]), xyw(clip[1]), xyw(clip[2])).try_inverse()?;
        Some(Self { projection, clip, ndc_to_local })
    }

    fn at(&self, point: Vec2) -> Option<([f32; 2], f32)> {
        let view = self.projection.view;
        let ndc = Vec3::new(2.0 * point.x / view.width - 1.0, 1.0 - 2.0 * point.y / view.height, 1.0);
        let local = self.ndc_to_local * ndc;
        if !local.is_finite() || local.z <= 0.0 { return None; }
        let uv = (local.truncate() / local.z).to_array();
        let depth = Vec3::new(self.clip[0].z, self.clip[1].z, self.clip[2].z).dot(local);
        (uv.iter().all(|v| (0.0..1.0).contains(v)) && (0.0..=1.0).contains(&depth)).then_some((uv, depth))
    }

    fn corners(&self) -> [Option<Vec2>; 4] {
        self.clip_corners().map(|p| self.projection.screen(p).map(|(point, _)| point))
    }

    fn clip_corners(&self) -> [Vec4; 4] {
        let [x, y, origin] = self.clip;
        [origin, origin + x, origin + x + y, origin + y]
    }

    fn edge(&self, [mut a, mut b]: [Vec4; 2]) -> Option<[Vec2; 2]> {
        for distance in [|p: Vec4| p.z, |p: Vec4| p.w - p.z] {
            let (da, db) = (distance(a), distance(b));
            if da < 0.0 && db < 0.0 { return None; }
            if da < 0.0 || db < 0.0 {
                let mut intersection = a.lerp(b, da / (da - db));
                intersection.z = intersection.z.clamp(0.0, intersection.w.max(0.0));
                if da < 0.0 { a = intersection; } else { b = intersection; }
            }
        }
        Some([self.projection.screen(a)?.0, self.projection.screen(b)?.0])
    }
}

pub(crate) struct Pick { pub entity: Entity, pub marker: bool }

pub(crate) fn pick(app: &mut App, state: &EditorState, cursor: [f32; 2], view: UiRect, renderer: Option<&SceneRenderer>) -> Option<Pick> {
    if state.tools.frame_dbg.frozen(0) || !view.contains(cursor[0], cursor[1]) { return None; }
    let point = Vec2::from_array(cursor) - Vec2::new(view.x, view.y);
    let view = UiRect { x: 0.0, y: 0.0, ..view };
    let projection = Projection::new(&app.world, state, view)?;
    app.world.query::<(Entity, &SpriteMask2D, &WorldTransform)>().iter(&app.world).filter_map(|(entity, mask, transform)| {
        if state.locked_entities.contains(&entity.to_bits()) { return None; }
        if state.show_gizmos && let Some((anchor, depth)) = projection.marker(&app.world, entity, state)
            && (anchor - point).abs().max_element() <= MARKER {
            return Some((Pick { entity, marker: true }, depth));
        }
        if state.hidden_entities.contains(&entity.to_bits()) { return None; }
        let reference = mask.reference();
        let sample = renderer.and_then(|r| r.sprite_mask_preview_sample(&reference));
        let geometry = sample.as_ref().or_else(|| state.sprite_mask_samples.sample(&reference))?.geometry(transform.to_mat4()).ok()?;
        let (_, depth) = MaskPlane::new(projection, geometry)?.at(point)?;
        Some((Pick { entity, marker: false }, depth))
    }).min_by(|(a, ad), (b, bd)| b.marker.cmp(&a.marker).then(ad.total_cmp(bd)).then(b.entity.to_bits().cmp(&a.entity.to_bits()))).map(|(pick, _)| pick)
}

pub(crate) fn attach(tree: &mut UiTree, app: &mut App, state: &EditorState) -> bool {
    if !state.show_gizmos || state.tools.frame_dbg.frozen(0) { return false; }
    let Some((parent, bounds)) = tree.iter().find_map(|(id, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 0, .. }).then_some((id, n.computed_rect))) else { return false; };
    let view = UiRect { x: 0.0, y: 0.0, ..bounds };
    if view.width < 1.0 || view.height < 1.0 { return false; }
    let mut masks = app.world.query::<(Entity, &SpriteMask2D, &WorldTransform)>();
    let mut masks = masks.iter(&app.world).peekable();
    if masks.peek().is_none() { return false; }
    let Some(projection) = Projection::new(&app.world, state, view) else { return false; };
    let layer = tree.spawn("scene_view::sprite_mask_overlay", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0; 2]), width: Some(view.width), height: Some(view.height), overlay: true, hit_test_transparent: true,
        clip_children: true, ..Default::default()
    });
    tree.add_child(parent, layer);
    for (entity, mask, transform) in masks {
        let marker = projection.marker(&app.world, entity, state).map(|(point, _)| point);
        if state.selected == Some(entity) {
            draw_selected(tree, layer, projection, app, state, entity, mask, transform.to_mat4(), marker);
        } else if let Some(point) = marker.filter(|p| view.contains(p.x, p.y)) {
            draw_marker(tree, layer, point, pk::MUTED);
        }
    }
    true
}

fn draw_selected(tree: &mut UiTree, layer: UiNodeId, projection: Projection, app: &App, state: &EditorState, entity: Entity, mask: &SpriteMask2D, model: Mat4, marker: Option<Vec2>) {
    let reference = mask.reference();
    let status = state.sprite_mask_samples.feedback(&reference);
    let sample = state.sprite_mask_samples.sample(&reference);
    let geometry = sample.map(|sample| sample.geometry(model));
    let plane = geometry.and_then(Result::ok).and_then(|geometry| MaskPlane::new(projection, geometry));
    let range = mask.effective_range();
    let (cutoff, cutoff_issue) = mask.effective_cutoff();
    let inactive = !mask.enabled || !EditorState::is_entity_active(app, entity);
    let issue = if !mask.enabled { Some("Disabled") }
        else if inactive { Some("Inactive in hierarchy") }
        else if range == Err(SpriteMaskIssue::SpriteMaskInvalidRange) { Some("Invalid sorting range") }
        else if !model.is_finite() || geometry.is_some_and(|value| value.is_err()) { Some("Invalid transform") }
        else if reference.is_empty() { Some("Unbound Sprite") }
        else if matches!(status, SpriteMaskSamplingFeedback::Missing(_)) { Some("Missing Sprite slice") }
        else if sample.is_none() { Some("Sampling unresolved") }
        else { None };
    let color = if inactive { pk::MUTED } else if issue.is_some() { pk::WARN } else { pk::RECT_OUTLINE };
    let view = projection.view;
    let mut anchor = marker;
    if let Some(plane) = &plane {
        let quad = plane.corners();
        if issue.is_none() && let Some(sample) = sample { draw_aperture(tree, layer, plane, sample, [mask.flip_x, mask.flip_y], cutoff, quad); }
        let clip = plane.clip_corners();
        for i in 0..4 {
            if let Some(edge) = plane.edge([clip[i], clip[(i + 1) % 4]]) {
                named_stroke_segment(tree, layer, view, edge, color, 1.5, issue.is_some(), STROKE);
            }
        }
        anchor = quad.into_iter().flatten().reduce(Vec2::min).or(marker);
    }
    if let Some(point) = marker.filter(|p| view.contains(p.x, p.y)) { draw_marker(tree, layer, point, color); }
    if let Some(anchor) = anchor {
        let range = match range {
            Ok(Some(_)) => format!("{}:{} … {}:{} (inclusive)", mask.lower.sorting_layer, mask.lower.order_in_layer, mask.upper.sorting_layer, mask.upper.order_in_layer),
            Ok(None) => "All sorting layers and orders".into(),
            Err(_) => "No valid sorting range".into(),
        };
        let title = if let Some(issue) = issue { format!("Sprite Mask · {issue} · No coverage") }
            else if cutoff_issue.is_some() { format!("Sprite Mask · Effective Alpha {cutoff:.2}") }
            else { "Sprite Mask".into() };
        let width = view.width.min(318.0);
        let pos = (anchor - Vec2::new(0.0, 38.0)).clamp(Vec2::ZERO, Vec2::new(view.width - width, (view.height - 36.0).max(0.0)));
        let card = tree.spawn("scene_view::sprite_mask_range", WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos.to_array()), width: Some(width), height: Some(36.0), direction: me_ui::FlexDir::Column,
            padding: 3.0, gap: 0.0, fill_color: pk::CANVAS, clip_children: true, ..Default::default()
        });
        tree.add_child(layer, card);
        for (id, text, color) in [("SpriteMaskSceneTitle", &title, color), ("SpriteMaskSceneRange", &range, pk::TEXT)] {
            let label = kit::text(tree, id, text, 11.0, color, FontKind::Sans, Some((width - 6.0).max(1.0)));
            tree.add_child(card, label);
        }
    }
}

fn draw_marker(tree: &mut UiTree, layer: UiNodeId, point: Vec2, color: [f32; 4]) {
    for (offset, size) in [(Vec2::new(MARKER, 1.0), Vec2::new(2.0 * MARKER, 2.0)), (Vec2::new(1.0, MARKER), Vec2::new(2.0, 2.0 * MARKER))] {
        let id = tree.spawn("scene_view::sprite_mask_marker", WidgetKind::Panel, UiStyle {
            absolute_pos: Some((point - offset).to_array()), width: Some(size.x), height: Some(size.y), fill_color: color, ..Default::default()
        });
        tree.add_child(layer, id);
    }
}

fn draw_aperture(tree: &mut UiTree, layer: UiNodeId, plane: &MaskPlane, sample: &SpriteMaskPreviewSample, flip: [bool; 2], cutoff: f32, quad: [Option<Vec2>; 4]) {
    let view = plane.projection.view;
    let size = Vec2::new(view.width, view.height);
    let (min, max) = if let [Some(a), Some(b), Some(c), Some(d)] = quad {
        (a.min(b).min(c).min(d).floor().clamp(Vec2::ZERO, size), a.max(b).max(c).max(d).ceil().clamp(Vec2::ZERO, size))
    } else { (Vec2::ZERO, size) };
    let extent = max - min;
    if extent.min_element() <= 0.0 { return; }
    // Full screen-pixel sampling for typical selections. Bound both sampling and UI nodes when zoomed far in.
    let mut step = (extent.x * extent.y / 65_536.0).sqrt().ceil().max(1.0);
    let runs = loop {
        let [w, h] = (extent / step).ceil().as_uvec2().to_array();
        let runs = crate::viewport_tabs::canvas_image_mask_gizmos::raster::runs([0, 0, w, h], |x, y| {
            let p = (min + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * step).min(max - Vec2::splat(0.5));
            u8::from(plane.at(p).is_some_and(|(uv, _)| sample.covers_uv(uv, flip, cutoff)))
        });
        if runs.len() <= 2048 { break runs; }
        step *= 2.0;
    };
    for (_, rect) in runs {
        let pos = min + Vec2::new(rect.x, rect.y) * step;
        let size = (Vec2::new(rect.width, rect.height) * step).min(max - pos);
        let id = tree.spawn("scene_view::sprite_mask_aperture", WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos.to_array()), width: Some(size.x), height: Some(size.y), fill_color: APERTURE, ..Default::default()
        });
        tree.add_child(layer, id);
    }
}
