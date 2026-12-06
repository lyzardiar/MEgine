//! Scene 2D guides for the selected Virtual List and its exposed row template.

use crate::canvas_ops::rgba;
use crate::inspector_virtual_list::{diagnose, effective_count, metrics, viewport};
use crate::inspector_virtual_list_actions::{scroll_owner, template_owner};
use crate::rect_tool_projection::{corners, node_point};
use crate::state::EditorState;
use me_base::Vec2;
use me_ecs::World;
use me_scene::{SceneActive, ScrollRect, UiVirtualList};
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::CanvasFrame;

const CYAN: [f32; 4] = rgba(0x38BDF8C0);
const VIOLET: [f32; 4] = rgba(0xA371F7FF);

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, frame: &CanvasFrame, world: &World, state: &EditorState, area: UiRect) {
    if !state.scene_is_2d || !state.show_gizmos || !matches!(tree.get(parent).map(|node| &node.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let Some(selected) = state.selected else { return };
    let owner = if world.get::<UiVirtualList>(selected).is_some() { Some(selected) } else { template_owner(world, selected, true).map(|(owner, _)| owner) };
    let Some(owner) = owner else { return };
    let Some(list) = world.get::<UiVirtualList>(owner) else { return };
    if !state.is_playing && let Some(template) = list.row_template.resolve(world)
        && world.get::<SceneActive>(template).is_none_or(|visible| visible.0)
        && let Some(node) = frame.node(template) {
        let quad = corners(node.local_rect).map(|p| node_point(frame, template, p, None));
        for i in 0..4 {
            if let (Some(a), Some(b)) = (quad[i], quad[(i + 1) % 4]) { line(tree, parent, area, &format!("vl_tpl_edit_box::{i}"), a, b, VIOLET, true); }
        }
        if let Some(position) = quad[2] && area.width >= 156.0 && area.height >= 18.0 {
            let label = crate::kit::text(tree, "scene_view::vl_tpl_edit_box::lbl", "ROW TEMPLATE AUTHORING", 10.0, VIOLET, FontKind::Mono, Some(156.0));
            tree.set_style(label, UiStyle { absolute_pos: Some([position.x.clamp(0.0, area.width - 156.0), (position.y - 18.0).clamp(0.0, area.height - 18.0)]),
                height: Some(18.0), hit_test_transparent: true, ..tree.get(label).unwrap().style });
            tree.add_child(parent, label);
        }
    }
    if !list.enabled || diagnose(world, owner, list).is_some() { return; }
    let Some(viewport) = viewport(world, owner, list) else { return };
    let Some(node) = frame.node(viewport) else { return };
    let rect = node.local_rect;
    let count = effective_count(world, owner, list);
    if count == 0 {
        let center = [(rect.min[0] + rect.max[0]) * 0.5, (rect.min[1] + rect.max[1]) * 0.5];
        if let Some(position) = node_point(frame, viewport, center, None).filter(|position| position.is_finite()) {
            let width = area.width.min(166.0);
            if width < 24.0 || area.height < 18.0 { return; }
            let label = crate::kit::text(tree, "scene_view::vl_empty_tag", "Virtual List · Empty (0 items)", 11.0, rgba(0x95AFC0FF), FontKind::Sans, Some(width));
            let style = tree.get(label).unwrap().style;
            tree.set_style(label, UiStyle { absolute_pos: Some([(position.x - width / 2.0).clamp(0.0, area.width - width), (position.y - 9.0).clamp(0.0, area.height - 18.0)]),
                height: Some(18.0), overlay: true, fill_color: rgba(0x1B2430D9), border_width: 1.0, border_color: rgba(0x4B6584FF), corner_radius: 9.0,
                text_align: TextAlign::Center, hit_test_transparent: true, ..style });
            tree.add_child(parent, label);
        }
        return;
    }
    let m = metrics(list, count);
    let height = rect.size().y;
    let normalized = scroll_owner(world, owner, list).and_then(|e| world.get::<ScrollRect>(e)).map_or(1.0, |scroll| scroll.normalized_position[1]);
    let offset = world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|runtime| runtime.virtual_list_state(owner))
        .map_or_else(|| m.max_scroll(height) * (1.0 - normalized.clamp(0.0, 1.0)), |live| live.scroll_offset_y);
    let visible = m.visible_range(height, offset);
    let buffered = m.overscan_range(height, offset);
    let project = |x, offset_y| node_point(frame, viewport, [x, rect.max[1] + offset - offset_y], None);
    let stride: f32 = list.row_height.clamp(1.0, 16384.0) + list.row_spacing.clamp(0.0, 16384.0);
    let tick_step = (3.0 / stride).ceil().max(1.0) as usize;
    for index in visible.clone().step_by(tick_step).take(512) {
        let Some(top) = m.row_top_offset(index) else { continue };
        if let (Some(a), Some(b)) = (project(rect.min[0], top), project(rect.min[0] + 9.0, top)) {
            line(tree, parent, area, &format!("vl_stride_tick::{index}"), a, b, CYAN, false);
        }
    }
    for (index, extrapolate) in [(buffered.start, false), (buffered.end, true)] {
        if buffered == visible { break; }
        let top = m.row_top_offset(index).or_else(|| extrapolate.then(|| m.content_height() - list.padding.bottom));
        if let Some(top) = top && let (Some(a), Some(b)) = (project(rect.min[0], top), project(rect.max[0], top)) {
            line(tree, parent, area, &format!("vl_overscan_dash::{extrapolate}"), a, b, CYAN, true);
        }
    }
}

fn line(tree: &mut UiTree, parent: UiNodeId, area: UiRect, id: &str, a: Vec2, b: Vec2, color: [f32; 4], dashed: bool) {
    if !a.is_finite() || !b.is_finite() { return; }
    let delta = b - a;
    let length = delta.length();
    if length <= 0.0 { return; }
    let axis_aligned = delta.x.abs() < 0.01 || delta.y.abs() < 0.01;
    let stride = if dashed { 8.0 } else if axis_aligned { length } else { 1.0 };
    for i in 0..((length / stride).ceil() as usize).min(2048) {
        let start = i as f32 * stride;
        let end = (start + if dashed { 4.0 } else { stride }).min(length);
        let a = a + delta * (start / length);
        let b = a + delta * ((end - start) / length);
        let min = a.min(b).max(Vec2::ZERO);
        let max = a.max(b).min(Vec2::new(area.width - 1.0, area.height - 1.0));
        if min.x > max.x || min.y > max.y { continue; }
        let size = (max - min).max(Vec2::ONE);
        let node = tree.spawn(format!("scene_view::{id}::{i}"), WidgetKind::Panel,
            UiStyle { absolute_pos: Some(min.to_array()), width: Some(size.x), height: Some(size.y), corner_radius: 0.0, fill_color: color, hit_test_transparent: true, ..Default::default() });
        tree.add_child(parent, node);
    }
}
