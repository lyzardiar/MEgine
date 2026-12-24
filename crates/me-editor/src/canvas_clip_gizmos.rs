//! Scene Canvas clip guides and independently undoable 2D padding handles.

mod softness;
pub(crate) use softness::{STROKE_PREFIX, append_bands};

use crate::canvas_ops::{canvas_ancestor, edit_components, rgba};
use crate::inspector_canvas_control_actions::Geometry;
use crate::rect_tool_layout::{stroke_quad, stroke_segment};
use crate::rect_tool_projection::{corners, node_point, rect_point};
use crate::state::EditorState;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, ParentEntity, World};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{RectMask2D, RectTransform, ScrollRect, UiImage};
use me_ui::rect_layout::CanvasRect;
use me_ui::scroll_math::padded_mask_rect;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasLayoutAxisSource, CanvasNode};
use std::sync::Arc;

const SIDES: [(i8, i8); 4] = [(-1, 0), (0, -1), (1, 0), (0, 1)];
const SIDE_NAMES: [&str; 4] = ["Left", "Bottom", "Right", "Top"];

pub(crate) fn rotated_ancestor(world: &World, mut e: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if world.get::<RectTransform>(e).is_some_and(|rect| rect.rotation_degrees.abs() > 0.001) { return true; }
        if world.get::<me_scene::UiCanvas>(e).is_some() { break; }
        let Some(parent) = world.get::<ParentEntity>(e) else { break; };
        e = parent.0;
    }
    false
}

fn bounds(points: [Vec2; 4]) -> Option<CanvasRect> {
    if points.iter().any(|p| !p.is_finite()) { return None; }
    Some(CanvasRect { min: points.into_iter().reduce(Vec2::min)?.to_array(), max: points.into_iter().reduce(Vec2::max)?.to_array() })
}

pub(crate) fn effective_clip(frame: &CanvasFrame, world: &World, e: Entity) -> Option<CanvasRect> {
    let node = frame.node(e)?;
    let mask = world.get::<RectMask2D>(e)?;
    let intersect_image = world.get::<UiImage>(e).is_some_and(|image| image.clip_children);
    let rect = padded_mask_rect(node.local_rect, mask.padding, intersect_image)?;
    let mut area = bounds(corners(rect).map(|p| node.plane_from_local.transform_point2(p.into())))?;
    for clip in frame.clips().chain(node.clip_chain) {
        let matrix = clip.plane_to_local?.try_inverse()?;
        let global = bounds(corners(clip.rect).map(|p| matrix.transform_point2(p.into())))?;
        area.min = Vec2::from_array(area.min).max(global.min.into()).to_array();
        area.max = Vec2::from_array(area.max).min(global.max.into()).to_array();
        if area.size().min_element() <= 0.0 { return None; }
    }
    Some(area)
}

fn raw_padding(rect: CanvasRect, padding: [f32; 4]) -> CanvasRect {
    let [l, b, r, t] = padding.map(|p| if p.is_finite() { p } else { 0.0 });
    CanvasRect { min: [rect.min[0] + l, rect.min[1] + b], max: [rect.max[0] - r, rect.max[1] - t] }
}

fn side_points(frame: &CanvasFrame, entity: Entity, rect: CanvasRect) -> [Option<Vec2>; 4] {
    SIDES.map(|(x, y)| node_point(frame, entity, rect_point(rect, x, y), None))
}

#[derive(Clone)]
pub(crate) struct MaskDrag { entity: Entity, side: usize, initial: RectMask2D, start: Vec2, frame: Arc<CanvasFrame> }

impl std::fmt::Debug for MaskDrag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("MaskDrag").field("entity", &self.entity).field("side", &self.side).finish() }
}

pub(crate) fn begin(app: &mut App, state: &mut EditorState, cursor: [f32; 2], viewport: UiRect) -> Option<MaskDrag> {
    if !state.scene_is_2d || !state.rect_tool || !state.show_gizmos || state.is_playing { return None; }
    let entity = state.selected.filter(|e| !state.hidden_entities.contains(&e.to_bits()) && !state.locked_entities.contains(&e.to_bits()))?;
    let initial = *app.world.get::<RectMask2D>(entity)?;
    let frame = crate::rect_tool::viewport_frame(app, viewport, state);
    let area = raw_padding(frame.node(entity)?.local_rect, initial.padding);
    let side = side_points(&frame, entity, area).iter().position(|p| p.is_some_and(|p| (p - Vec2::from_array(cursor)).abs().max_element() <= 4.0))?;
    let start = frame.window_to_local(entity, cursor)?.local.into();
    state.canvas_controls.mask_drag_side = Some(side);
    Some(MaskDrag { entity, side, initial, start, frame: Arc::new(frame) })
}

pub(crate) fn update(drag: &MaskDrag, cursor: [f32; 2], app: &mut App) {
    let Some(point) = drag.frame.window_to_local(drag.entity, cursor) else { return };
    let delta = Vec2::from_array(point.local) - drag.start;
    let value = drag.initial.padding[drag.side];
    let signed = [delta.x, delta.y, -delta.x, -delta.y][drag.side];
    if !signed.is_finite() { return; }
    let value = if value.is_finite() { value } else { 0.0 };
    if let Some(mut mask) = app.world.get_mut::<RectMask2D>(drag.entity) {
        mask.padding[drag.side] = ((value + signed).clamp(-10000.0, 10000.0) * 10.0).round() / 10.0;
    }
}

pub(crate) fn finish(drag: MaskDrag, state: &mut EditorState, app: &mut App, commit: bool) {
    state.canvas_controls.mask_drag_side = None;
    let Some(mut live) = app.world.get_mut::<RectMask2D>(drag.entity) else { return };
    let after = *live;
    if after.padding.map(f32::to_bits) == drag.initial.padding.map(f32::to_bits) { return; }
    *live = drag.initial;
    if commit { edit_components(state, app, drag.entity, "Adjust Mask Padding", [Edit::RectMask2D(Some(after))]); }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, frame: &CanvasFrame, world: &World, state: &EditorState, viewport: UiRect) {
    let Some(selected) = state.selected.filter(|e| !state.hidden_entities.contains(&e.to_bits())) else { return; };
    let green = rgba(0x3FB950FF);
    let quad = |e, rect| corners(rect).map(|p| node_point(frame, e, p, None));
    let mut legend_y = viewport.height - 6.0;
    for (node, mask) in selected_masks(frame, world, state) {
        let e = node.entity;
        let camera_plane = crate::rect_tool_projection::scene_camera_plane(world, frame, node.canvas, state.scene_is_2d);
        softness::draw_guides(tree, parent, viewport, frame, node, mask, world, camera_plane, &mut legend_y);
        if state.scene_is_2d && e == selected && state.rect_tool && !state.is_playing && !state.locked_entities.contains(&e.to_bits()) {
            let padded = raw_padding(node.local_rect, mask.padding);
            for (i, point) in side_points(frame, e, padded).into_iter().enumerate() {
                let Some(p) = point else { continue; };
                if p.x < 0.0 || p.y < 0.0 || p.x > viewport.width || p.y > viewport.height { continue; }
                let handle = tree.spawn(format!("scene_view::MaskPad{}", SIDE_NAMES[i]), WidgetKind::Panel, UiStyle {
                    absolute_pos: Some((p - Vec2::splat(3.0)).to_array()), width: Some(6.0), height: Some(6.0), overlay: true,
                    corner_radius: 0.0, fill_color: green, ..Default::default()
                });
                tree.add_child(parent, handle);
                if state.canvas_controls.mask_drag_side == Some(i) {
                    guide_text(tree, parent, viewport, p, &format!("Pad {}: {:.1}", SIDE_NAMES[i], mask.padding[i]), green);
                }
            }
        }
    }
    if !state.scene_is_2d { return; }
    for node in &frame.nodes {
        let e = node.entity;
        if world.get::<ScrollRect>(e).is_some() && let Some(g) = Geometry::measure(frame, world, e)
            && [e, g.viewport, g.content].contains(&selected) {
            let content = frame.node(g.content).unwrap();
            let viewport_quad = quad(g.viewport, g.view);
            stroke_quad(tree, parent, viewport, viewport_quad, rgba(0x61AFEFFF), 1.5, false);
            let color = rgba(0xE5C07B99);
            let points = quad(g.content, content.local_rect);
            for i in 0..4 {
                if let [Some(a), Some(b)] = [points[i], points[(i + 1) % 4]] { dot_dash(tree, parent, viewport, a, b, color); }
            }
            let overflow = [g.view.min[0] - g.bounds.min[0], g.view.min[1] - g.bounds.min[1], g.bounds.max[0] - g.view.max[0], g.bounds.max[1] - g.view.max[1]];
            if let Some(axis) = frame.layout_axis(g.content, 1).filter(|axis| axis.source == CanvasLayoutAxisSource::SelfFitter) {
                let overflow_y = (g.bounds.size().y - g.view.size().y).max(0.0);
                let text = if overflow_y == 0.0 { "✓ Fits in Viewport (Δy: 0)".into() }
                    else { format!("▼ Fit H: {:.0} px (Δy: +{overflow_y:.0} px)", axis.final_size) };
                if let [_, _, Some(right), Some(left)] = viewport_quad { guide_text(tree, parent, viewport, (left + right) * 0.5, &text, color); }
            } else if g.bounds.size().cmple(g.view.size()).all() {
                if let Some(p) = viewport_quad[0] { guide_text(tree, parent, viewport, p, "No Overflow", color); }
            } else {
                for (i, (amount, point)) in overflow.into_iter().zip(side_points(frame, g.viewport, g.view)).enumerate() {
                    if amount > 0.5 && let Some(p) = point { guide_text(tree, parent, viewport, p, &format!("{} +{amount:.0} px", ["◀", "▼", "▶", "▲"][i]), color); }
                }
            }
        }
    }
}

pub(crate) fn selected_masks<'a>(frame: &'a CanvasFrame, world: &'a World, state: &'a EditorState) -> impl Iterator<Item = (&'a CanvasNode, &'a RectMask2D)> {
    let selected = state.selected.filter(|e| state.show_gizmos && !state.hidden_entities.contains(&e.to_bits()) && !state.locked_entities.contains(&e.to_bits()));
    let canvas = selected.and_then(|entity| canvas_ancestor(world, entity));
    std::iter::successors(selected, move |entity| {
        if Some(*entity) == canvas { return None; }
        world.get::<ParentEntity>(*entity).map(|parent| parent.0)
    }).take(world.entities().len() as usize).filter_map(move |entity| {
        if state.hidden_entities.contains(&entity.to_bits()) { return None; }
        Some((frame.node(entity)?, world.get::<RectMask2D>(entity)?))
    })
}

fn dot_dash(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, a: Vec2, b: Vec2, color: [f32; 4]) {
    let len = a.distance(b);
    if !len.is_finite() || len <= 0.0 { return; }
    let direction = (b - a) / len;
    let center = Vec2::new(viewport.width, viewport.height) * 0.5;
    let middle = (center - a).dot(direction);
    let span = viewport.width.hypot(viewport.height);
    let start = ((middle - span).clamp(0.0, len) / 13.0).floor() as usize;
    let end = ((middle + span).clamp(0.0, len) / 13.0).ceil() as usize;
    for i in start..end {
        for (from, to) in [(0.0, 6.0), (9.0, 10.5)] {
            let start = i as f32 * 13.0;
            stroke_segment(tree, parent, viewport, [a + direction * (start + from).min(len), a + direction * (start + to).min(len)], color, 1.0, false);
        }
    }
}

fn guide_text(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, p: Vec2, text: &str, color: [f32; 4]) {
    let width = crate::kit::measure(text, 11.0, FontKind::Mono) + 8.0;
    let label = crate::kit::text(tree, "scene_view::MaskGuideLabel", text, 11.0, color, FontKind::Mono, Some(width));
    tree.set_style(label, UiStyle {
        absolute_pos: Some([(p.x + 7.0).clamp(0.0, (viewport.width - width).max(0.0)), (p.y + 7.0).clamp(0.0, (viewport.height - 18.0).max(0.0))]),
        overlay: true, hit_test_transparent: true, fill_color: rgba(0x14171CF2), height: Some(17.0), text_align: me_ui::TextAlign::Center,
        ..tree.get(label).unwrap().style
    });
    tree.add_child(parent, label);
}

impl crate::controls::EditorInputController {
    pub(crate) fn cancel_canvas_drag(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        match self.active_drag.take() {
            Some(crate::controls::ActiveDrag::Mask(drag)) => finish(drag, state, app, false),
            Some(crate::controls::ActiveDrag::CanvasField(drag, _)) => drag.finish(self.cursor_px[0], false, state, app, false),
            other => { self.active_drag = other; return false; }
        }
        true
    }
}
