//! Resolve each Scroll Rect against its own viewport, using one layout for the entire edit.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ScrollMove { Axis(usize), Jump, Clamp }

pub(crate) fn position(world: &World, e: Entity) -> Option<[f32; 2]> {
    let authored = world.get::<ScrollRect>(e)?.normalized_position;
    let status = world.get_resource::<me_ui_bridge::CanvasRuntime>().and_then(|runtime| runtime.scroll_status(world, e));
    Some(status.filter(|s| s.fitted).map_or(authored, |s| s.normalized_position))
}

pub(crate) fn blocked(state: &EditorState, world: &World) -> [Option<&'static str>; 2] {
    let frame = state.canvas_controls.frame.borrow();
    let mut reasons = [None; 2];
    let mut contents = std::collections::HashSet::new();
    for &e in state.inspected_entities() {
        let Some(scroll) = world.get::<ScrollRect>(e) else { return [Some("Missing Scroll Rect"); 2]; };
        let Some(g) = frame.as_ref().and_then(|f| Geometry::measure(f, world, e)) else { return [Some("Invalid binding"); 2]; };
        if state.locked_entities.contains(&e.to_bits()) || state.locked_entities.contains(&g.content.to_bits()) { return [Some("Locked"); 2]; }
        if !contents.insert(g.content) { return [Some("Shared Content"); 2]; }
        let axes = [scroll.horizontal, scroll.vertical];
        let overflow = g.math(axes, scroll.movement_type).overflow();
        for i in 0..2 {
            if overflow[i] <= 0.0 {
                reasons[i] = Some(if state.inspected_entities().len() > 1 { "No overflow" }
                    else if i == 0 { "0.00 (No Overflow)" }
                    else if crate::canvas_layout_actions::content_fit::scroll_uses_layout(world, g.content) { "1.00 (Top Pinned · Δy = 0)" }
                    else { "1.00 (Top Pinned)" });
            }
            else if !axes[i] { reasons[i] = Some("Axis disabled"); }
        }
    }
    reasons
}

pub(super) fn move_content(edits: &mut ControlEdits, state: &EditorState, app: &mut App, e: Entity, scroll: &mut ScrollRect, movement: ScrollMove) -> Option<()> {
    let layout = edits.layout.get_or_insert_with(|| frame(app));
    let Some(g) = Geometry::measure(layout, &app.world, e) else {
        return (!matches!(movement, ScrollMove::Axis(_))).then_some(());
    };
    let mut axes = [scroll.horizontal, scroll.vertical];
    if let ScrollMove::Axis(i) = movement {
        if !axes[i] { return None; }
        axes[1 - i] = false;
    }
    let math = g.math(axes, scroll.movement_type);
    let delta = if movement == ScrollMove::Clamp {
        let current = math.normalized_position();
        for i in 0..2 {
            if axes[i] { scroll.normalized_position[i] = current[i]; }
        }
        math.clamp_delta(Vec2::ZERO)
    } else {
        let (delta, position, writable) = math.checked_normalized_delta(scroll.normalized_position.map(f64::from))?;
        if let ScrollMove::Axis(i) = movement && !writable[i] { return None; }
        for i in 0..2 {
            if axes[i] { scroll.normalized_position[i] = position[i] as f32; }
        }
        Vec2::from_array(delta.map(|d| d as f32))
    };
    if !(Vec2::from_array(g.bounds.min) + delta).is_finite() || !(Vec2::from_array(g.bounds.max) + delta).is_finite()
        || state.locked_entities.contains(&g.content.to_bits()) || !edits.linked.insert(g.content) { return None; }
    if crate::canvas_layout_actions::content_fit::scroll_uses_layout(&app.world, g.content) { return Some(()); }
    // Reprojecting a fractional offset through the viewport can leave a sub-ULP displacement.
    if let ScrollMove::Axis(i) = movement && app.world.get::<ScrollRect>(e) == Some(scroll)
        && delta[i].abs() <= g.bounds.size()[i] * f32::EPSILON { return Some(()); }
    let mut rect = *app.world.get::<RectTransform>(g.content)?;
    let pos = Vec2::from_array(rect.anchored_position);
    let next = pos + g.parent_from_view.transform_vector2(delta);
    if !next.is_finite() { return None; }
    if next != pos {
        rect.anchored_position = next.to_array();
        edits.ops.push(edit_op(g.content, Edit::Rect(Some(rect))));
    }
    Some(())
}
