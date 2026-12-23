use super::parent_of;
use crate::{canvas_layout_actions, canvas_ops, state::EditorState};
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_scene::{RectTransform, SceneOp, UiCanvas, UiLayoutElement, UiLayoutGroup, transaction::CanvasComponentEdit as Edit};
use me_ui::rect_layout::CanvasRect;
use me_ui_bridge::{CanvasFrame, CanvasView};

pub(super) fn is_control(world: &World, e: Entity) -> bool {
    world.get::<RectTransform>(e).is_some() && world.get::<UiCanvas>(e).is_none()
}

// Unsnapped plane matrices retain the authored pivot even with rotated ancestors.
fn relative_rect(world: &World, frame: &CanvasFrame, e: Entity, mut target: Entity) -> Option<RectTransform> {
    let node = frame.node(e)?;
    for _ in 0..world.entities().len() {
        if let Some(dest) = frame.node(target) {
            if dest.canvas != node.canvas { return None; }
            let transform = dest.plane_from_local.try_inverse()? * node.plane_from_local;
            let origin = transform.transform_point2(Vec2::ZERO);
            let rect = *world.get::<RectTransform>(e)?;
            let size = node.local_rect.size();
            let min = origin - Vec2::from_array(rect.pivot) * size;
            let slot = CanvasRect { min: min.to_array(), max: (min + size).to_array() };
            let mut next = canvas_layout_actions::rect_for_slot(rect, slot, dest.local_rect);
            let x = transform.x_axis;
            next.rotation_degrees = x.y.atan2(x.x).to_degrees();
            return (next.rotation_degrees.is_finite() && next.anchored_position.into_iter().chain(next.size_delta).all(f32::is_finite)).then_some(next);
        }
        target = parent_of(world, target)?;
    }
    None
}

pub(super) fn preserve(state: &mut EditorState, app: &mut App, roots: &[Entity], parent: Option<Entity>, wrapping: bool, ops: &mut Vec<SceneOp>) -> bool {
    let mut frame = None;
    let target_canvas = parent.and_then(|p| canvas_ops::canvas_ancestor(&app.world, p));
    for &e in roots {
        if !is_control(&app.world, e) { continue; }
        let same = parent_of(&app.world, e) == parent;
        if same && (!wrapping || canvas_layout_actions::driven_parent(app, e).is_none()) { continue; }
        let source_canvas = canvas_ops::canvas_ancestor(&app.world, e);
        if source_canvas != target_canvas && wrapping {
            state.log("WARN", "Group UI controls within a single Canvas");
            return false;
        }
        let Some(target) = parent.filter(|_| target_canvas.is_some() && target_canvas == source_canvas) else { continue; };
        if !wrapping && app.world.get::<UiLayoutGroup>(target).is_some_and(|g| g.enabled)
            && !app.world.get::<UiLayoutElement>(e).is_some_and(|v| v.ignore_layout) { continue; }
        let frame = frame.get_or_insert_with(|| {
            let viewport = state.canvas_reference(&mut app.world);
            me_ui_bridge::layout_frame(&mut app.world, CanvasView::new(2, viewport, None))
        });
        let Some(next) = relative_rect(&app.world, frame, e, target) else {
            state.log("WARN", "Cannot resolve Rect Transform in the destination Canvas");
            return false;
        };
        if app.world.get::<RectTransform>(e) != Some(&next) { ops.push(canvas_ops::edit_op(e, Edit::Rect(Some(next)))); }
    }
    true
}
