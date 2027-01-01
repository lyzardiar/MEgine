//! Scene-only rendering of the spline guides and inspection markers.

use me_base::spline_shape_2d::{SplineParamField, sample_spline_segments_2d, spline_crossing_point_2d};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

use super::*;
use crate::{kit, rect_tool_layout::{named_stroke_segment, phased_stroke_segment}, theme_ext::pk};

const CYAN: [f32; 4] = [34.0 / 255.0, 188.0 / 255.0, 232.0 / 255.0, 1.0];
const CENTER_LINE: [f32; 4] = [0.13, 0.74, 0.91, 0.85];
const CONTINUOUS: [f32; 4] = [90.0 / 255.0, 169.0 / 255.0, 1.0, 1.0];
const BROKEN: [f32; 4] = [245.0 / 255.0, 166.0 / 255.0, 35.0 / 255.0, 1.0];
const DIM_CONFLICT: [f32; 4] = [0.25, 0.37, 0.40, 0.75];
pub(crate) const STROKE_PREFIX: &str = "scene_view::sprite_shape_stroke";

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if !tree.get(parent).is_some_and(|node| matches!(node.kind, WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let Some((entity, shape, model)) = chosen(state, app) else { return };
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let mut guide = Guide { tree, parent, viewport };
    let project = |p: Vec2| screen_at(state, model.transform_point3(p.extend(0.0)), viewport);
    let error = diagnose(state, app, entity);
    if validate_sprite_shape_transform(model, None).is_err() {
        guide.tag(screen_at(state, model.w_axis.truncate(), viewport), "⚠ 3D Tilt / Zero XY Scale", pk::WARN, 164.0);
        return;
    }
    let points = &shape.control_points[..shape.control_points.len().min(MAX_POINTS)];
    let invalid_points = match error {
        Some(SplineShapeError::NonFiniteValue(field) | SplineShapeError::OutOfRangeParameter(field)) => match field {
            SplineParamField::Position(i) | SplineParamField::LeftTangent(i) | SplineParamField::RightTangent(i) | SplineParamField::EdgeScale(i) => Some(i),
            _ => None,
        },
        _ => None,
    };
    let contour_ok = matches!(error, None | Some(SplineShapeError::SelfIntersecting { .. }));
    if !shape.is_closed && contour_ok && points.len() >= 2 {
        let crossing = match error {
            Some(SplineShapeError::SelfIntersecting { first_segment, second_segment }) => Some((first_segment, second_segment)),
            _ => None,
        };
        for seg_idx in 0..points.len() - 1 {
            let (color, thickness, name) = match crossing {
                Some((a, b)) if seg_idx == a || seg_idx == b => (pk::ERR, 2.5, "scene_view::sprite_shape_stroke::crossing"),
                Some(_) => (DIM_CONFLICT, 1.5, "scene_view::sprite_shape_stroke::dim"),
                None => (CENTER_LINE, 1.5, STROKE_PREFIX),
            };
            let curve = spline_segment_2d(&points[seg_idx], &points[seg_idx + 1]);
            let [c0, c1, c2, c3] = curve.control_points;
            let eval = |t: f64| {
                let u = 1.0 - t;
                c0 * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + c3 * (t * t * t)
            };
            let steps = if curve.is_linear { 1usize } else { 12usize };
            let mut phase = 0.0;
            for step in 0..steps {
                let t0 = step as f64 / steps as f64;
                let t1 = (step + 1) as f64 / steps as f64;
                let line = [eval(t0), eval(t1)].map(|p| project(p.as_vec2()));
                let pattern = crossing.map(|_| [6.0, 6.0]);
                phased_stroke_segment(guide.tree, guide.parent, viewport, line, color, thickness, pattern, phase, name);
                let length = line[0].distance(line[1]);
                if length.is_finite() { phase = (phase + length) % 12.0; }
            }
        }
    } else if contour_ok && let Ok(samples) = sample_spline_segments_2d(points, shape.spline_detail_tolerance) {
        let crossing = match error {
            Some(SplineShapeError::SelfIntersecting { first_segment, second_segment }) => Some((first_segment, second_segment)),
            _ => None,
        };
        let mut segment = None;
        let mut phase = 0.0;
        for span in &samples {
            let (color, thickness, name) = match crossing {
                Some((a, b)) if span.segment_index == a || span.segment_index == b => (pk::ERR, 2.5, "scene_view::sprite_shape_stroke::crossing"),
                Some(_) => (DIM_CONFLICT, 1.5, "scene_view::sprite_shape_stroke::dim"),
                None => (CENTER_LINE, 1.5, STROKE_PREFIX),
            };
            let line = [span.start, span.end].map(|point| project(point.as_vec2()));
            if segment != Some(span.segment_index) { phase = 0.0; segment = Some(span.segment_index); }
            let pattern = crossing.map(|_| [6.0, 6.0]);
            phased_stroke_segment(guide.tree, guide.parent, viewport, line, color, thickness, pattern, phase, name);
            let length = line[0].distance(line[1]);
            if length.is_finite() { phase = (phase + length) % 12.0; }
        }
        if let Some((a, b)) = crossing && let Some(point) = spline_crossing_point_2d(&samples) {
            let at = project(point.as_vec2());
            guide.icon("scene_view::sprite_shape_crossing", ic::CIRCLE_X, at, 14.0, pk::ERR);
            if viewport.contains(at.x, at.y) {
                let tag = (at + Vec2::new(10.0, -10.0)).clamp(Vec2::ZERO, Vec2::new(width, height));
                guide.tag(tag, &format!("✕ Seg #{a} × #{b}"), pk::ERR, 110.0);
            }
        }
    } else {
        let seg_count = if shape.is_closed { points.len() } else { points.len().saturating_sub(1) };
        for i in 0..seg_count {
            let line = [points[i].position, points[(i + 1) % points.len()].position].map(|point| project(Vec2::from_array(point)));
            guide.line(line, pk::ERR, 2.0, true, "scene_view::sprite_shape_stroke::invalid");
        }
        if error == Some(SplineShapeError::DegenerateContour) {
            guide.tag(project(Vec2::ZERO), "✕ Zero Area", pk::ERR, 90.0);
        }
    }
    let handles = handles(state, app, entity, shape, model, viewport);
    let cursor = Vec2::from_array(state.tools.sprite_shape.cursor.get()) - Vec2::from_array(state.lighting_view_origin.get());
    let hover = handles.hit(cursor);
    for (handle, center) in handles.midpoints {
        if hover == Some(handle) {
            guide.panel("scene_view::sprite_shape_midpoint_hover", center, 12.0, CONTINUOUS, pk::CLEAR, 4.0);
            guide.icon("scene_view::sprite_shape_midpoint_hover::plus", ic::PLUS, center, 11.0, pk::WHITE);
        } else { guide.panel("scene_view::sprite_shape_midpoint", center, 5.0, [CYAN[0], CYAN[1], CYAN[2], 0.5], pk::CLEAR, 2.5); }
    }
    let selected = selected_point(state, app, entity);
    for (handle, center) in handles.points {
        let Handle::Point(i) = handle else { continue };
        if i == 0 {
            guide.panel("scene_view::sprite_shape_seam_outer", center, 12.0, pk::CLEAR, CYAN, 6.0);
            guide.panel("scene_view::sprite_shape_seam_inner", center, 10.0, pk::CLEAR, pk::PINK, 5.0);
        }
        let color = if invalid_points == Some(i) { pk::ERR } else if selected == Some(i) { pk::PINK } else { CYAN };
        guide.panel("scene_view::sprite_shape_point", center, 8.0, color, pk::WHITE, 0.0);
    }
    for (handle, center) in handles.tangents {
        let (Handle::Left(i) | Handle::Right(i)) = handle else { continue };
        let point = &points[i];
        let color = if point.mode == SplineTangentMode::Continuous { CONTINUOUS } else { BROKEN };
        guide.line([project(point.position.into()), center], [color[0], color[1], color[2], 0.5], 1.0, false, "scene_view::sprite_shape_stroke::tangent");
        guide.panel("scene_view::sprite_shape_tangent", center, 7.0, color, pk::CLEAR, 0.0);
    }
}

struct Guide<'a> { tree: &'a mut UiTree, parent: UiNodeId, viewport: UiRect }

impl Guide<'_> {
    fn line(&mut self, points: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool, name: &str) {
        named_stroke_segment(self.tree, self.parent, self.viewport, points, color, thickness, dashed, name);
    }

    fn panel(&mut self, name: &str, at: Vec2, size: f32, fill_color: [f32; 4], border_color: [f32; 4], corner_radius: f32) {
        if !self.viewport.contains(at.x, at.y) { return; }
        let id = self.tree.spawn(name, WidgetKind::Panel, UiStyle { absolute_pos: Some((at - size * 0.5).to_array()),
            width: Some(size), height: Some(size), overlay: true, hit_test_transparent: true, corner_radius, fill_color, border_color,
            border_width: if border_color[3] > 0.0 { 1.0 } else { 0.0 }, ..Default::default() });
        self.tree.add_child(self.parent, id);
    }

    fn icon(&mut self, name: &str, glyph: char, at: Vec2, size: f32, color: [f32; 4]) {
        if !self.viewport.contains(at.x, at.y) { return; }
        let id = kit::icon(self.tree, name, glyph, size, color);
        self.tree.set_style(id, UiStyle { absolute_pos: Some((at - size * 0.5).to_array()), width: Some(size), height: Some(size),
            overlay: true, hit_test_transparent: true, ..self.tree.get(id).unwrap().style });
        self.tree.add_child(self.parent, id);
    }

    fn tag(&mut self, at: Vec2, text: &str, color: [f32; 4], width: f32) {
        if !self.viewport.contains(at.x, at.y) { return; }
        let pos = at.min(Vec2::new((self.viewport.width - width).max(0.0), (self.viewport.height - 18.0).max(0.0)));
        let id = kit::text(self.tree, "scene_view::sprite_shape_diagnosis", text, 10.0, color, FontKind::Mono, Some(width));
        self.tree.set_style(id, UiStyle { absolute_pos: Some(pos.to_array()), overlay: true, height: Some(18.0), hit_test_transparent: true,
            fill_color: pk::POPOVER, corner_radius: 5.0, ..self.tree.get(id).unwrap().style });
        self.tree.add_child(self.parent, id);
    }
}
