//! Scene-only graphic-effect authoring guides.

use super::{Effect, Kind, effective, host_reason};
use crate::{rect_tool_layout::{GuideProjection, named_stroke_segment}, state::EditorState, theme_ext::pk};
use me_ecs::World;
use me_ui::{UiNodeId, UiTree, rect_layout::CanvasRect};

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, world: &World, state: &EditorState, projected: GuideProjection<'_>) {
    let entity = projected.node.entity;
    if state.is_playing || !state.show_gizmos || state.selected != Some(entity) || host_reason(world, Some(entity)).is_some()
        || projected.frame.view().is_none_or(|view| view.id != 0) { return; }
    let shadow = effective(state, world, entity, Kind::Shadow).filter(|value| value.valid() && value.enabled() && value.color()[3] > 0.0);
    let outline = effective(state, world, entity, Kind::Outline).filter(|value| value.valid() && value.enabled() && value.color()[3] > 0.0 && value.geometry()[0] > 0.0);
    if shadow.is_none() && outline.is_none() { return; }
    let rect = projected.node.local_rect;
    let stroke = |tree: &mut UiTree, rect: CanvasRect, color, dashed, name| {
        let quad = projected.quad(rect);
        for i in 0..4 {
            if let [Some(a), Some(b)] = [quad[i], quad[(i + 1) % 4]] {
                named_stroke_segment(tree, parent, projected.viewport, [a, b], color, 1.0, dashed, name);
            }
        }
    };
    stroke(tree, rect, pk::RECT_OUTLINE, false, "scene_view::cge::Original");
    if let Some(Effect::Shadow(value)) = shadow {
        let [x, y] = value.offset;
        let d = [x, -y];
        let shifted = CanvasRect { min: std::array::from_fn(|a| rect.min[a] + d[a]), max: std::array::from_fn(|a| rect.max[a] + d[a]) };
        let center = std::array::from_fn(|a| (rect.min[a] + rect.max[a]) * 0.5);
        let cyan = crate::canvas_ops::rgba(0x38BDF8FF);
        stroke(tree, shifted, cyan, true, "scene_view::cge::ShadowRange");
        if let [Some(a), Some(b)] = [projected.point(center), projected.point([center[0] + d[0], center[1] + d[1]])] {
            named_stroke_segment(tree, parent, projected.viewport, [a, b], cyan, 1.0, false, "scene_view::cge::ShadowOffset");
        }
    }
    if let Some(Effect::Outline(value)) = outline {
        let outer = CanvasRect { min: rect.min.map(|point| point - value.width), max: rect.max.map(|point| point + value.width) };
        stroke(tree, outer, crate::canvas_ops::rgba(0x67E8F9BF), true, "scene_view::cge::OutlineRange");
    }
}
