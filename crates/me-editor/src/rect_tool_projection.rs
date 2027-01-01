//! Scene viewport Canvas projection and oriented authoring geometry.

use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::game_input::game_viewport_metrics;
use crate::state::EditorState;
use me_base::{Mat4, Vec2, Vec3};
use me_ecs::{Entity, World};
use me_render::{AuthoritativeScene, ExtractedScene};
use me_ui::rect_layout::CanvasRect;
use me_ui::UiRect;
use me_ui_bridge::{CanvasFrame, CanvasView, CanvasViewport};

pub(crate) fn scene_view(world: &mut World, state: &EditorState, slot: UiRect, target: [u32; 2], scene: &ExtractedScene) -> CanvasView {
    let reference = state.canvas_reference(world);
    let metrics = game_viewport_metrics(world);
    let limit = metrics.texture_limit;
    let dpi_scale = if metrics.dpi_scale.is_finite() && metrics.dpi_scale >= 1.0 { metrics.dpi_scale } else { 1.0 };
    let viewport = CanvasViewport { window_slot: slot, target_size: target, dpi_scale };
    let game = AuthoritativeScene::get(world);
    let mut view = CanvasView::from_extracted(0, viewport, game, limit);
    let mut game_slot = reference;
    if let Some((size, ..)) = state.last_valid_game_slot.filter(|(_, target, _)| *target == reference.target_size) {
        [game_slot.window_slot.width, game_slot.window_slot.height] = size;
    }
    let reference_view = crate::game_input::safe_area::apply(world, CanvasView::from(game_slot));
    let insets = reference_view.safe_insets;
    let sx = reference.window_slot.width / game_slot.window_slot.width;
    let sy = reference.window_slot.height / game_slot.window_slot.height;
    view.safe_insets = me_ui_bridge::SafeAreaInsets { left: insets.left * sx, top: insets.top * sy, right: insets.right * sx, bottom: insets.bottom * sy };
    view.orientation = reference_view.orientation;
    view.world_preview = scene.frame_camera(target, limit);
    let overlay_camera = view.world_preview.map(|mut camera| {
        if state.scene_is_2d {
            // The texture is rounded or clamped independently of the Scene UI slot.
            let render_aspect = (target[0] as f32 / target[1] as f32).max(0.05);
            let scale_x = render_aspect / (slot.width / slot.height);
            camera.view_proj = Mat4::from_scale(Vec3::new(scale_x, 1.0, 1.0)) * camera.view_proj;
            camera.inv_view_proj *= Mat4::from_scale(Vec3::new(scale_x.recip(), 1.0, 1.0));
        }
        camera
    });
    view.overlay_preview = Some((reference, overlay_camera));
    view
}

pub(crate) fn window_point(frame: &CanvasFrame, target: [f32; 2]) -> Option<Vec2> {
    let viewport = frame.view()?.viewport;
    let slot = viewport.window_slot;
    let size = Vec2::new(slot.width, slot.height);
    let target_size = Vec2::from_array(viewport.target_size.map(|value| value as f32));
    Some(Vec2::new(slot.x, slot.y) + Vec2::from_array(target) * (size / target_size))
}

pub(crate) fn scene_camera_plane(world: &World, frame: &CanvasFrame, root: Entity, scene_is_2d: bool) -> Option<CameraCanvasPlane> {
    if scene_is_2d { return None; }
    CameraCanvasPlane::new(world, frame, frame.root(root)?)
}

pub(crate) fn scene_cursor(camera_plane: Option<CameraCanvasPlane>, cursor: [f32; 2]) -> Option<([f32; 2], bool)> {
    match camera_plane {
        Some(plane) => plane.cursor_to_canvas(cursor),
        None => Some((cursor, true)),
    }
}

pub(crate) fn node_point(frame: &CanvasFrame, entity: Entity, local: [f32; 2], camera_plane: Option<CameraCanvasPlane>) -> Option<Vec2> {
    if let Some(plane) = camera_plane {
        let matrix = frame.node(entity)?.local_from_plane?.try_inverse()?;
        plane.project(matrix.transform_point2(local.into()).to_array())
    } else {
        window_point(frame, frame.project_local(entity, local)?)
    }
}

pub(crate) fn plane_point(frame: &CanvasFrame, root: Entity, point: [f32; 2], camera_plane: Option<CameraCanvasPlane>) -> Option<Vec2> {
    if let Some(plane) = camera_plane { plane.project(point) }
    else { window_point(frame, frame.project_plane(root, point)?) }
}

pub(crate) fn rect_point(rect: CanvasRect, x: i8, y: i8) -> [f32; 2] {
    std::array::from_fn(|axis| {
        let t = (f32::from([x, y][axis]) + 1.0) * 0.5;
        rect.min[axis] + t * (rect.max[axis] - rect.min[axis])
    })
}

pub(crate) fn rotation_handle(frame: &CanvasFrame, entity: Entity, rect: CanvasRect, camera_plane: Option<CameraCanvasPlane>) -> Option<(Vec2, Vec2)> {
    let edge = node_point(frame, entity, rect_point(rect, 0, 1), camera_plane)?;
    let left = node_point(frame, entity, rect_point(rect, -1, 1), camera_plane)?;
    let right = node_point(frame, entity, rect_point(rect, 1, 1), camera_plane)?;
    let center = node_point(frame, entity, rect_point(rect, 0, 0), camera_plane)?;
    let along = (right - left).try_normalize().or_else(|| {
        let [x, y] = rect_point(rect, 0, 1);
        (node_point(frame, entity, [x + 1.0, y], camera_plane)? - edge).try_normalize()
    })?;
    let mut normal = Vec2::new(along.y, -along.x);
    if normal.dot(edge - center) < 0.0 { normal = -normal; }
    Some((edge, edge + normal * 18.0))
}

pub(crate) fn corners(rect: CanvasRect) -> [[f32; 2]; 4] {
    [rect_point(rect, -1, 1), rect_point(rect, 1, 1), rect_point(rect, 1, -1), rect_point(rect, -1, -1)]
}

#[cfg(test)]
mod tests;
