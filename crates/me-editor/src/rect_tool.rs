//! Scene 2D picking, guides and reversible RectTool drags.

use crate::canvas_ops::edit_components;
use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::rect_tool_layout::{self, GuideProjection, guide_label, outline, segment};
use crate::rect_tool_layout::aspect::{RectAccess, draw_aspect_lock};
use crate::rect_tool_projection::{corners, node_point, plane_point, rotation_handle, scene_view, window_point, scene_camera_plane, scene_cursor};
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::viewport_tabs::canvas_image_mask_gizmos::raster::{author_mask_pick, mask_preview_allows};
use me_app::App;
use me_base::{Mat3, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_render::{ExtractedScene, SpriteRenderer};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{CanvasRenderMode, RectTransform, SceneOp, TransactionBatch, UiCanvas};
use me_ui::rect_layout::{CanvasRect, contains_pixel};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasView, overlay_plane};

#[path = "rect_tool_anchors.rs"]
pub(crate) mod anchors;
#[path = "rect_tool_guides.rs"]
pub(crate) mod guides;
#[path = "rect_tool_overlays.rs"]
pub(crate) mod overlays;

#[derive(Clone, Debug)]
pub(crate) enum RectDrag {
    Ui { entity: Entity, initial: RectTransform, preview: RectTransform, area: CanvasRect, parent: CanvasRect, projection: std::sync::Arc<DragProjection>, start: Vec2, pivot: Vec2, handle: RectHandle, access: RectAccess },
    Sprite { entity: Entity, initial: LocalTransform, preview: LocalTransform, size: Vec2, units: f32, start: Vec2, handle: RectHandle },
}

pub(crate) struct DragProjection {
    frame: CanvasFrame,
    camera_plane: Option<CameraCanvasPlane>,
    scale: Vec2,
}

impl std::fmt::Debug for DragProjection {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("DragProjection").field("view", &self.frame.view().map(|view| view.id)).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RectHandle { Move, Pivot, Rotate, Resize(i8, i8), Recover([bool; 2]), Anchor(anchors::AnchorHandle) }

impl RectHandle {
    fn resize_axes(self) -> [bool; 2] {
        match self {
            Self::Resize(x, y) => [x != 0, y != 0],
            Self::Recover(axes) => axes,
            _ => [false; 2],
        }
    }
}

pub(crate) fn cached_viewport_frame<'a>(app: &mut App, viewport: UiRect, state: &'a EditorState) -> std::cell::Ref<'a, CanvasFrame> {
    let target = crate::viewport_dimensions(&app.world, [viewport.width, viewport.height]);
    let scene = ExtractedScene { camera: state.build_scene_camera(viewport.width / viewport.height.max(1.0)), ..Default::default() };
    let view = scene_view(&mut app.world, state, viewport, target, &scene);
    { state.scene_tool_runtime.borrow_mut().layout_frame(&mut app.world, view); }
    std::cell::Ref::map(state.scene_tool_runtime.borrow(), |rt| rt.frame())
}

pub(crate) fn viewport_frame(app: &mut App, viewport: UiRect, state: &EditorState) -> CanvasFrame {
    let target = crate::viewport_dimensions(&app.world, [viewport.width, viewport.height]);
    let scene = ExtractedScene { camera: state.build_scene_camera(viewport.width / viewport.height.max(1.0)), ..Default::default() };
    let view = scene_view(&mut app.world, state, viewport, target, &scene);
    me_ui_bridge::layout_frame(&mut app.world, view)
}

pub(crate) fn world_at(state: &EditorState, cursor: [f32; 2], vp: UiRect) -> Vec3 {
    let offset = Vec2::from_array(cursor) - Vec2::new(vp.x + vp.width * 0.5, vp.y + vp.height * 0.5);
    let units = ortho_height(state) / vp.height.max(1.0);
    Vec3::new(state.cam_target.x + offset.x * units, state.cam_target.y - offset.y * units, 0.0)
}

fn ortho_height(state: &EditorState) -> f32 { (state.cam_distance * 0.45).max(0.5) * 2.0 }

pub(crate) fn focus(state: &mut EditorState, app: &mut App) -> bool {
    let Some(entity) = state.selected else { return false };
    if state.multi_selected() {
        let selection = state.selected_entities();
        let overlay = |e| crate::canvas_ops::canvas_ancestor(&app.world, e)
            .is_some_and(|root| app.world.get::<UiCanvas>(root).is_some_and(|canvas| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay));
        let ui = selection.iter().copied().all(overlay);
        if !ui && !state.scene_is_2d { return false; }
        let viewport = state.canvas_reference(&mut app.world);
        let slot = viewport.window_slot;
        let frame = ui.then(|| me_ui_bridge::layout_frame(&mut app.world, CanvasView::new(2, viewport, None)));
        let mut points = Vec::new();
        for &e in selection {
            if let Some(frame) = &frame {
                let Some(node) = frame.node(e) else { return false; };
                let Some(root) = frame.root(node.canvas) else { return false; };
                let plane = overlay_plane(viewport, root.layout.logical_size.into());
                let from_local = node.local_from_plane.and_then(|inverse| inverse.try_inverse()).unwrap_or(node.plane_from_local);
                for point in corners(node.local_rect) {
                    points.push(plane.transform_point3(from_local.transform_point2(Vec2::from_array(point)).extend(0.0)));
                }
            } else if let Some((rect, _)) = sprite_rect(app, state, e, slot) {
                points.push(world_at(state, [rect.x, rect.y], slot));
                points.push(world_at(state, [rect.x + rect.width, rect.y + rect.height], slot));
            } else { return false; }
        }
        return state.frame_world_points(&points, 2.2, 0.6);
    }
    if crate::sorting_group_gizmos::focus(state, app, entity) { return true; }
    if crate::canvas_ops::canvas_ancestor(&app.world, entity)
        .is_some_and(|root| app.world.get::<UiCanvas>(root).is_some_and(|canvas| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay))
    {
        state.set_scene_2d(true, app);
        state.set_rect_tool(true);
        let viewport = state.canvas_reference(&mut app.world);
        let frame = me_ui_bridge::layout_frame(&mut app.world, CanvasView::new(2, viewport, None));
        let Some(node) = frame.node(entity) else { return false; };
        let Some(root) = frame.root(node.canvas) else { return false; };
        let plane = overlay_plane(viewport, root.layout.logical_size.into());
        let from_local = node.local_from_plane.and_then(|inverse| inverse.try_inverse()).unwrap_or(node.plane_from_local);
        let world = |point| plane.transform_point3(from_local.transform_point2(Vec2::from_array(point)).extend(0.0));
        return state.frame_world_points(&corners(node.local_rect).map(world), 2.2, 0.6);
    }
    if !state.scene_is_2d {
        if crate::canvas_ops::canvas_ancestor(&app.world, entity).is_some() {
            let slot = state.canvas_reference(&mut app.world).window_slot;
            let frame = viewport_frame(app, slot, state);
            if let (Some(node), Some(root)) = (frame.node(entity), frame.node(entity).and_then(|n| frame.root(n.canvas))) {
                let from_local = node.local_from_plane.and_then(|inv| inv.try_inverse()).unwrap_or(node.plane_from_local);
                let world_base = app.world.get::<WorldTransform>(root.entity).map_or(me_base::Mat4::IDENTITY, WorldTransform::to_mat4);
                let points = corners(node.local_rect).map(|p| {
                    let on_plane = from_local.transform_point2(Vec2::from_array(p));
                    if root.mode == CanvasRenderMode::WorldSpace {
                        world_base.transform_point3(on_plane.extend(0.0))
                    } else {
                        let [w, h] = root.layout.logical_size;
                        Vec3::new((on_plane.x - w * 0.5) * 0.01, (on_plane.y - h * 0.5) * 0.01, 0.0)
                    }
                });
                return state.frame_world_points(&points, 2.2, 0.6);
            }
        }
        return false;
    }
    let Some(world) = crate::scene_camera::focus_matrix(&app.world, entity) else { return false; };
    let Some((points, _)) = sprite_local_corners(app, state, entity) else { return false; };
    state.frame_world_points(&points.map(|point| world.transform_point3(point.extend(0.0))), 2.2, 0.6)
}

pub(crate) fn screen_at(state: &EditorState, point: Vec3, viewport: UiRect) -> Vec2 {
    let relative = point - state.cam_target;
    let scale = viewport.height / ortho_height(state);
    Vec2::new(viewport.x + viewport.width * 0.5 + relative.x * scale, viewport.y + viewport.height * 0.5 - relative.y * scale)
}

fn visible(state: &EditorState, entity: Entity) -> bool {
    state.scene_pickable(entity)
}

pub(crate) fn pick(app: &mut App, state: &EditorState, cursor: [f32; 2], vp: UiRect) -> Option<Entity> {
    if state.tools.frame_dbg.frozen(0) || !contains_pixel(vp, cursor) { return None; }
    let frame = cached_viewport_frame(app, vp, state);
    if let Some(entity) = pick_in_frame(&app.world, state, &frame, cursor, |_| true) { return Some(entity); }
    drop(frame);
    if !state.scene_is_2d { return None; }
    crate::sorting_group_gizmos::pick_sprite(app, state, world_at(state, cursor, vp).truncate())
}

pub(crate) fn pick_in_frame(world: &me_ecs::World, state: &EditorState, frame: &CanvasFrame, cursor: [f32; 2], accepts: impl Fn(Entity) -> bool) -> Option<Entity> {
    // Scene authoring picks geometry even when a CanvasGroup disables runtime input or alpha.
    let hit_plane = |node: &me_ui_bridge::CanvasNode| -> Option<[f32; 2]> {
        if !accepts(node.entity) || !visible(state, node.entity) || world.get::<me_scene::TransientSceneEntity>(node.entity).is_some()
            || (node.entity == node.canvas && !world.get::<UiCanvas>(node.entity).is_some_and(|c| c.render_mode == CanvasRenderMode::WorldSpace))
        {
            return None;
        }
        let (canvas_cursor, depth) = scene_cursor(scene_camera_plane(world, frame, node.canvas, state.scene_is_2d), cursor)?;
        if !depth { return None; }
        let point = frame.window_to_local(node.entity, canvas_cursor)?;
        (point.in_view && point.in_frustum && point.in_rect
            && (point.in_clip || mask_preview_allows(state, world, node.entity, node.canvas) || author_mask_pick(state, world, frame, node)))
            .then_some(point.plane)
    };
    if state.scene_is_2d {
        return frame.nodes.iter().rev().find(|node| hit_plane(node).is_some()).map(|node| node.entity);
    }
    let scene_cam = frame.view().and_then(|v| v.world_preview);
    frame.nodes.iter().enumerate().rev().filter_map(|(i, node)| hit_plane(node).map(|plane_pt| (i, node, plane_pt)))
        .min_by(|(ia, a, pa), (ib, b, pb)| {
            let depth = |node: &me_ui_bridge::CanvasNode, plane_pt: [f32; 2]| {
                let Some(root) = frame.root(node.canvas) else { return f32::INFINITY; };
                match root.mode {
                    CanvasRenderMode::ScreenSpaceOverlay => f32::NEG_INFINITY,
                    CanvasRenderMode::ScreenSpaceCamera => {
                        let hit_world = scene_camera_plane(world, frame, node.canvas, false)
                            .map(|cp| cp.world_point(plane_pt))
                            .or_else(|| world.get::<WorldTransform>(node.canvas).map(WorldTransform::translation));
                        match (scene_cam, hit_world) {
                            (Some(cam), Some(pt)) => cam.forward.dot(pt - cam.position),
                            _ => root.depth,
                        }
                    }
                    CanvasRenderMode::WorldSpace => {
                        let world_from_plane = world.get::<WorldTransform>(node.canvas).map_or(me_base::Mat4::IDENTITY, WorldTransform::to_mat4);
                        let hit_world = world_from_plane.transform_point3(Vec2::from_array(plane_pt).extend(0.0));
                        scene_cam.map_or(root.depth, |cam| cam.forward.dot(hit_world - cam.position))
                    }
                }
            };
            depth(a, *pa).total_cmp(&depth(b, *pb)).then_with(|| ib.cmp(ia))
        }).map(|(_, node, _)| node.entity)
}

fn sprite_rect(app: &App, state: &EditorState, entity: Entity, viewport: UiRect) -> Option<(UiRect, Vec2)> {
    let world = app.world.get::<WorldTransform>(entity)?.to_mat4();
    let (points, size) = sprite_local_corners(app, state, entity)?;
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for point in points {
        let screen = screen_at(state, world.transform_point3(point.extend(0.0)), viewport);
        min = min.min(screen);
        max = max.max(screen);
    }
    Some((UiRect { x: min.x, y: min.y, width: max.x - min.x, height: max.y - min.y }, size))
}

pub(crate) fn sprite_local_corners(app: &App, state: &EditorState, entity: Entity) -> Option<([Vec2; 4], Vec2)> {
    let sprite = app.world.get::<SpriteRenderer>(entity)?;
    let region = crate::canvas_preview::sprite_preview_source_slice(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)
        .and_then(|path| {
            let (width, height) = image::image_dimensions(&path).ok()?;
            let settings = crate::canvas_preview::asset_meta(&path).and_then(|m| m.sprite_settings()).unwrap_or_default();
            settings.region([width, height], sprite.sprite_slice_id).ok()
        });
    let (natural, pivot) = region.map_or((Vec2::ONE, [0.5; 2]), |region| {
        let [_, _, width, height] = region.rect_px;
        (Vec2::new(width as f32, height as f32) / region.pixels_per_unit.max(1.0), region.pivot)
    });
    let size = if sprite.draw_mode == me_base::SpriteDrawMode::Simple { natural } else {
        sprite.size.filter(|size| size.iter().all(|n| n.is_finite() && *n >= 0.0)).map_or(natural, Vec2::from_array)
    };
    let low = -size * Vec2::from_array(pivot);
    let high = low + size;
    Some(([low, high, Vec2::new(low.x, high.y), Vec2::new(high.x, low.y)], size))
}

pub(crate) const HANDLES: [(i8, i8); 8] = [(-1, 1), (0, 1), (1, 1), (-1, 0), (1, 0), (-1, -1), (0, -1), (1, -1)];

fn handle_position(area: UiRect, x: i8, y: i8) -> Vec2 {
    Vec2::new(area.x + area.width * (f32::from(x) + 1.0) * 0.5, area.y + area.height * (1.0 - f32::from(y)) * 0.5)
}

fn pivot_position(area: UiRect, pivot: [f32; 2]) -> Vec2 {
    Vec2::new(area.x + pivot[0] * area.width, area.y + (1.0 - pivot[1]) * area.height)
}

fn collapsed_axes(rect: CanvasRect) -> [bool; 2] { std::array::from_fn(|axis| rect.max[axis] <= rect.min[axis]) }

fn rect_scale(world: &me_ecs::World, entity: Entity, world_root: bool) -> Vec2 {
    if world_root { return Vec2::ONE; }
    world.get::<LocalTransform>(entity).map_or(Vec2::ONE, |local| local.scale_vec().truncate())
}

fn handles(collapsed: [bool; 2]) -> impl Iterator<Item = (i8, i8)> {
    HANDLES.into_iter().filter(move |&(x, y)| (!collapsed[0] || x == 0) && (!collapsed[1] || y == 0))
}

fn handle_at(area: UiRect, pivot: Option<[f32; 2]>, cursor: Vec2, collapsed: [bool; 2]) -> Option<RectHandle> {
    if let Some(p) = pivot {
        let distance = cursor.distance(pivot_position(area, p));
        if collapsed.contains(&true) {
            if distance <= 8.0 { return Some(RectHandle::Recover(collapsed)); }
        } else if distance <= 5.0 {
            return Some(RectHandle::Pivot);
        }
    }
    for (x, y) in handles(collapsed) {
        if cursor.distance(handle_position(area, x, y)) <= 8.0 { return Some(RectHandle::Resize(x, y)); }
    }
    contains_pixel(area, cursor.to_array()).then_some(RectHandle::Move)
}

pub(crate) fn begin(app: &mut App, state: &EditorState, cursor: [f32; 2], vp: UiRect) -> Option<RectDrag> {
    if !state.rect_tool || !state.show_gizmos || state.is_playing || state.tools.frame_dbg.frozen(0) || !contains_pixel(vp, cursor) { return None; }
    let entity = state.selected.filter(|&entity| visible(state, entity) && app.world.get::<me_scene::TransientSceneEntity>(entity).is_none())?;
    let start = Vec2::from_array(cursor);
    if let Some(initial) = app.world.get::<RectTransform>(entity).copied() {
        let canvas = app.world.get::<UiCanvas>(entity);
        if canvas.is_some_and(|c| c.render_mode != CanvasRenderMode::WorldSpace) { return None; }
        let frame = viewport_frame(app, vp, state);
        let node = frame.node(entity)?;
        let camera_plane = scene_camera_plane(&app.world, &frame, node.canvas, state.scene_is_2d);
        let projected = GuideProjection { frame: &frame, node, viewport: vp, camera_plane };
        let access = projected.access();
        let handle = projected_handle_at(projected, start, access, state, &app.world)?;
        if crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "rect_transform.anchored_position")
            && matches!(handle, RectHandle::Move | RectHandle::Resize(..) | RectHandle::Recover(_) | RectHandle::Pivot | RectHandle::Anchor(_)) { return None; }
        if let RectHandle::Anchor(anchor) = handle { state.rect_guides.borrow_mut().active_anchor = Some(anchor); }
        let (cursor, _) = scene_cursor(camera_plane, cursor)?;
        let start = frame.window_to_parent(entity, cursor)?.into();
        let pivot = node.plane_from_parent.try_inverse()?.transform_point2(node.plane_from_local.transform_point2(Vec2::ZERO));
        let parent = node.parent_local_rect;
        let area = frame.aspect_fit_status(entity).map(|status| status.unscrolled_rect)
            .or_else(|| frame.layout_slot(entity)).or_else(|| access.fitted().then(|| frame.unscrolled_layout_rect(entity)).flatten())
            .unwrap_or_else(|| if access.world_root { node.logical_rect } else { me_ui_bridge::rect_spec(&initial).solve(parent) });
        let scale = rect_scale(&app.world, entity, access.world_root);
        let projection = std::sync::Arc::new(DragProjection { frame, camera_plane, scale });
        Some(RectDrag::Ui { entity, initial, preview: initial, area, parent, projection, start, pivot, handle, access })
    } else {
        if !state.scene_is_2d || !EditorState::is_entity_active(app, entity)
            || !app.world.get::<SpriteRenderer>(entity)?.enabled { return None; }
        let initial = *app.world.get::<LocalTransform>(entity)?;
        let (area, size) = sprite_rect(app, state, entity, vp)?;
        let handle = handle_at(area, None, start, [false; 2])?;
        if handle == RectHandle::Move
            && (!crate::sorting_group_gizmos::selected_sprite_contains(app, state, entity, world_at(state, cursor, vp).truncate())
                || crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation")) { return None; }
        Some(RectDrag::Sprite { entity, initial, preview: initial, size, units: ortho_height(state) / vp.height.max(1.0), start, handle })
    }
}

fn current_access(drag: &RectDrag, state: &EditorState, app: &mut App, viewport: Option<UiRect>) -> Option<RectAccess> {
    let RectDrag::Ui { entity, initial, preview, handle, access, ref projection, .. } = *drag else { return None };
    if !state.rect_tool || !state.show_gizmos || state.is_playing || state.tools.frame_dbg.frozen(0) || state.selected != Some(entity) || !visible(state, entity)
        || app.world.get::<UiCanvas>(entity).is_some_and(|canvas| canvas.render_mode != CanvasRenderMode::WorldSpace) { return None; }
    let viewport = viewport.or_else(|| projection.frame.view().map(|view| view.viewport.window_slot))?;
    let frame = cached_viewport_frame(app, viewport, state);
    let node = frame.node(entity)?;
    let current = GuideProjection { frame: &frame, node, viewport, camera_plane: None }.access();
    if node.local_from_plane.is_none() || rect_scale(&app.world, entity, current.world_root) != projection.scale { return None; }
    if matches!(handle, RectHandle::Pivot | RectHandle::Rotate | RectHandle::Anchor(_)) && current.recovery_axes(collapsed_axes(node.local_rect)).contains(&true) { return None; }
    let writes_position = !access.world_root && handle != RectHandle::Rotate;
    let resize_axes = handle.resize_axes();
    (access.world_root == current.world_root && (0..2).all(|axis| {
        let writes_size = resize_axes[axis] || matches!(handle, RectHandle::Anchor(_)) || initial.size_delta[axis].to_bits() != preview.size_delta[axis].to_bits();
        (!writes_size || current.size[axis]) && (!writes_position || !access.position[axis] || current.position[axis])
    })).then_some(current)
}

/// Removes only the values still belonging to the preview, preserving intervening author edits.
fn restore_preview(live: &mut RectTransform, initial: RectTransform, preview: RectTransform) {
    let restore = |live: &mut f32, initial: f32, preview: f32| {
        if initial.to_bits() != preview.to_bits() && live.to_bits() == preview.to_bits() { *live = initial; }
    };
    for axis in 0..2 {
        restore(&mut live.size_delta[axis], initial.size_delta[axis], preview.size_delta[axis]);
        restore(&mut live.anchored_position[axis], initial.anchored_position[axis], preview.anchored_position[axis]);
        restore(&mut live.pivot[axis], initial.pivot[axis], preview.pivot[axis]);
    }
    anchors::restore_anchors(live, initial, preview);
    restore(&mut live.rotation_degrees, initial.rotation_degrees, preview.rotation_degrees);
}

pub(crate) fn cancel(drag: &RectDrag, state: &EditorState, app: &mut App) {
    state.rect_guides.borrow_mut().clear();
    if let RectDrag::Ui { entity, initial, preview, .. } = *drag && let Some(mut live) = app.world.get_mut::<RectTransform>(entity) {
        restore_preview(&mut live, initial, preview);
    } else if let RectDrag::Sprite { entity, initial, preview, handle, .. } = *drag
        && let Some(mut live) = app.world.get_mut::<LocalTransform>(entity)
    {
        // Restore only axes still carrying our preview. Another edit may have
        // changed rotation, Z or even one of the dragged axes in the meantime.
        let (values, before, shown) = if handle == RectHandle::Move {
            (&mut live.translation, initial.translation, preview.translation)
        } else {
            (&mut live.scale, initial.scale, preview.scale)
        };
        let mut changed = false;
        for axis in 0..2 {
            if before[axis] != shown[axis] && values[axis] == shown[axis] {
                values[axis] = before[axis];
                changed = true;
            }
        }
        drop(live);
        if changed { app.tick_edit_only(); }
    }
}

pub(crate) fn invalidated(drag: &RectDrag, state: &EditorState, app: &mut App, viewport: Option<UiRect>) -> bool {
    match *drag {
        RectDrag::Ui { .. } => current_access(drag, state, app, viewport).is_none(),
        RectDrag::Sprite { entity, preview, handle, .. } => {
            !state.rect_tool || !state.show_gizmos || !state.scene_is_2d || state.is_playing
                || state.tools.frame_dbg.frozen(0) || state.selected != Some(entity) || !state.scene_pickable(entity)
                || !EditorState::is_entity_active(app, entity) || app.world.get::<me_scene::TransientSceneEntity>(entity).is_some()
                || !app.world.get::<SpriteRenderer>(entity).is_some_and(|sprite| sprite.enabled)
                || app.world.get::<LocalTransform>(entity) != Some(&preview)
                || handle == RectHandle::Move && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, entity, "transform.translation")
        }
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn update(drag: &mut RectDrag, cursor: [f32; 2], shift: bool, snap: bool, state: &EditorState, app: &mut App, viewport: Option<UiRect>) -> bool {
    update_with_alt(drag, cursor, shift, snap, false, state, app, viewport)
}

pub(crate) fn update_with_alt(drag: &mut RectDrag, cursor: [f32; 2], shift: bool, snap: bool, alt: bool, state: &EditorState, app: &mut App, viewport: Option<UiRect>) -> bool {
    let current = current_access(drag, state, app, viewport);
    if match drag {
        RectDrag::Ui { .. } => current.is_none(),
        RectDrag::Sprite { .. } => invalidated(drag, state, app, viewport),
    } {
        state.rect_guides.borrow_mut().clear();
        cancel(drag, state, app);
        return false;
    }
    update_preview(drag, cursor, shift, snap, alt, state, current, app);
    true
}

fn update_preview(drag: &mut RectDrag, cursor: [f32; 2], shift: bool, snap: bool, alt: bool, state: &EditorState, current: Option<RectAccess>, app: &mut App) {
    let cursor = Vec2::from_array(cursor);
    match *drag {
        RectDrag::Ui { entity, initial, ref mut preview, area, parent, ref projection, start, pivot, handle, access } => {
            let current = current.unwrap();
            let mut next = initial;
            let Some((cursor, _)) = scene_cursor(projection.camera_plane, cursor.to_array()) else { return };
            let Some(position) = projection.frame.window_to_parent(entity, cursor).map(Vec2::from_array) else { return };
            let delta = position - start;
            let aspect = access.aspect_active() || current.aspect_active();
            let keep_ratio = shift && !aspect && !access.fitted() && !current.fitted();
            let mut guide_lines = Vec::new();
            if let RectHandle::Anchor(anchor) = handle {
                let uv = anchors::parent_point_to_uv(parent, position);
                next = anchors::rebase_anchor(initial, area, parent, anchor, uv, shift);
            } else if handle == RectHandle::Rotate {
                let a = start - pivot;
                let b = position - pivot;
                if b.length_squared() <= 1e-6 { return; }
                let degrees = initial.rotation_degrees + a.perp_dot(b).atan2(a.dot(b)).to_degrees();
                let degrees = if shift { (degrees / 15.0).round() * 15.0 } else { degrees };
                next.rotation_degrees = (degrees + 180.0).rem_euclid(360.0) - 180.0;
            } else if access.world_root {
                let axes = match handle {
                    RectHandle::Resize(x, y) => [x, y],
                    RectHandle::Recover(axes) => [0, 1].map(|i| if axes[i] { delta[i].signum() as i8 } else { 0 }),
                    _ => return,
                };
                let ratios: [f32; 2] = std::array::from_fn(|i| match axes[i] {
                    -1 => -delta[i] / initial.pivot[i].max(0.001),
                    1 => delta[i] / (1.0 - initial.pivot[i]).max(0.001),
                    _ => 0.0,
                });
                let size = Vec2::from_array(initial.size_delta);
                let change = Vec2::from_array(ratios);
                let ratio = change / size.max(Vec2::splat(0.001));
                let change = if keep_ratio { size * if ratio.x.abs() >= ratio.y.abs() { ratio.x } else { ratio.y } } else { change };
                for axis in 0..2 {
                    if change[axis] != 0.0 && (axes[axis] != 0 || keep_ratio) {
                        next.size_delta[axis] = if aspect { (size[axis].max(0.0) + change[axis]).max(0.0) } else { (size[axis] + change[axis]).max(0.01) };
                    }
                }
            } else {
                let basis = me_ui::rect_layout::rect_local_transform(Vec2::ZERO, initial.rotation_degrees, projection.scale);
                let Some(inverse) = basis.try_inverse() else { return };
                let axis_aligned_unit = initial.rotation_degrees.rem_euclid(360.0).abs() < 1e-4
                    && (projection.scale - Vec2::ONE).abs().max_element() < 1e-4;
                let delta = if snap && !alt && axis_aligned_unit && matches!(handle, RectHandle::Move | RectHandle::Resize(..)) {
                    let targets = guides::collect_targets(&app.world, &projection.frame, state, entity, parent);
                    let (snapped, lines) = guides::snap_rect(&targets, area, delta, handle, true);
                    guide_lines = lines;
                    guides::transform_snapped_delta(snapped, handle, inverse)
                } else if snap {
                    let local_rect = projection.frame.node(entity).unwrap().local_rect;
                    snap_drag(pivot, local_rect, parent, basis, inverse, delta, handle)
                } else if handle == RectHandle::Move { delta } else { inverse.transform_vector2(delta) };
                if !delta.is_finite() { return; }
                if access.position == [false; 2] {
                    rect_tool_layout::edit_driven_rect(&mut next, area, parent, delta, handle, keep_ratio);
                } else {
                    edit_rect(&mut next, area, parent, delta, handle, keep_ratio, basis);
                }
                if !next.anchored_position.into_iter().chain(next.size_delta).all(f32::is_finite) { return; }
            }
            if let Some(mut live) = app.world.get_mut::<RectTransform>(entity) {
                restore_preview(&mut live, initial, *preview);
                for axis in 0..2 {
                    if !access.size[axis] || !current.size[axis] { next.size_delta[axis] = initial.size_delta[axis]; }
                    if !access.position[axis] || !current.position[axis] { next.anchored_position[axis] = initial.anchored_position[axis]; }
                    if next.size_delta[axis].to_bits() != initial.size_delta[axis].to_bits() { live.size_delta[axis] = next.size_delta[axis]; }
                    if next.anchored_position[axis].to_bits() != initial.anchored_position[axis].to_bits() { live.anchored_position[axis] = next.anchored_position[axis]; }
                }
                if next.anchor_min != initial.anchor_min { live.anchor_min = next.anchor_min; }
                if next.anchor_max != initial.anchor_max { live.anchor_max = next.anchor_max; }
                if next.pivot != initial.pivot { live.pivot = next.pivot; }
                if next.rotation_degrees != initial.rotation_degrees { live.rotation_degrees = next.rotation_degrees; }
                *preview = next;
                if let Some(node) = projection.frame.node(entity) {
                    guides::update_drag_guides(state, &projection.frame, node, projection.camera_plane, &next, area, parent, handle, &guide_lines);
                }
            }
        }
        RectDrag::Sprite { entity, mut initial, ref mut preview, size, units, start, handle } => {
            let delta = (cursor - start) * Vec2::new(units, -units);
            let transform = app.world.get::<ParentEntity>(entity).and_then(|p| app.world.get::<WorldTransform>(p.0)).map(|t| t.to_mat4().inverse());
            let local_delta = transform.map_or(delta.extend(0.0), |matrix| matrix.transform_vector3(delta.extend(0.0)));
            if !local_delta.is_finite() { return; }
            match handle {
                RectHandle::Move => {
                    initial.translation[0] += local_delta.x;
                    initial.translation[1] += local_delta.y;
                    if snap { for v in &mut initial.translation[..2] { *v = (*v * 10.0).round() * 0.1; } }
                }
                RectHandle::Resize(x, y) => {
                    let adjust = local_delta.truncate() * Vec2::new(f32::from(x), f32::from(y)) * 2.0 / size.max(Vec2::splat(0.001));
                    let factor = Vec2::ONE + adjust / Vec2::new(initial.scale[0].abs(), initial.scale[1].abs()).max(Vec2::splat(0.001));
                    let factor = if shift { Vec2::splat(if x != 0 { factor.x } else { factor.y }) } else { factor };
                    for (scale, factor) in initial.scale[..2].iter_mut().zip(factor.to_array()) { *scale *= factor.max(0.01); }
                }
                RectHandle::Pivot | RectHandle::Recover(_) | RectHandle::Rotate | RectHandle::Anchor(_) => {}
            }
            if !initial.translation_vec().is_finite() || !initial.scale_vec().is_finite() { return; }
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(entity) {
                *live = initial;
                *preview = initial;
            }
            app.tick_edit_only();
        }
    }
}

fn edit_rect(rect: &mut RectTransform, area: CanvasRect, parent: CanvasRect, delta: Vec2, handle: RectHandle, shift: bool, basis: Mat3) {
    let min = Vec2::from_array(area.min);
    let max = Vec2::from_array(area.max);
    let size = max - min;
    let pivot = Vec2::from_array(rect.pivot);
    let handle_axes = match handle {
        RectHandle::Resize(x, y) => Vec2::new(f32::from(x), f32::from(y)),
        RectHandle::Recover(axes) => Vec2::from_array(std::array::from_fn(|axis| if axes[axis] { delta[axis].signum() } else { 0.0 })),
        _ => Vec2::ZERO,
    };
    let (position, resize) = match handle {
        RectHandle::Move => (delta, Vec2::ZERO),
        RectHandle::Rotate | RectHandle::Anchor(_) => return,
        RectHandle::Pivot => {
            let next = (pivot + delta / size.max(Vec2::splat(0.001))).clamp(Vec2::ZERO, Vec2::ONE);
            rect.pivot = next.to_array();
            let anchor_span = (Vec2::from_array(rect.anchor_max) - Vec2::from_array(rect.anchor_min)).max(Vec2::ZERO) * parent.size();
            let fraction = next - pivot;
            // The pointer moves the pivot through the painted rect. Split anchors also
            // move its reference point in parent coordinates as the pivot changes.
            (basis.transform_vector2(fraction * size) - fraction * anchor_span, Vec2::ZERO)
        }
        RectHandle::Resize(_, _) | RectHandle::Recover(_) => {
            let mut change = delta * handle_axes;
            if shift && size.x > 0.0 && size.y > 0.0 {
                let ratio = change / size;
                change = size * if ratio.x.abs() >= ratio.y.abs() { ratio.x } else { ratio.y };
            }
            let change = change.max(-size);
            let origin_fraction = Vec2::new(if handle_axes.x < 0.0 { pivot.x - 1.0 } else { pivot.x }, if handle_axes.y < 0.0 { pivot.y - 1.0 } else { pivot.y });
            let mut resize = change;
            if let RectHandle::Recover(axes) = handle {
                let raw = me_ui_bridge::rect_spec(rect).unclamped_size(parent);
                for axis in 0..2 {
                    if axes[axis] && change[axis] > 0.0 { resize[axis] -= raw[axis].min(0.0); }
                }
            }
            (basis.transform_vector2(change * origin_fraction), resize)
        }
    };
    rect.anchored_position = (Vec2::from_array(rect.anchored_position) + position).to_array();
    rect.size_delta = (Vec2::from_array(rect.size_delta) + resize).to_array();
}

fn snap_drag(pivot: Vec2, rect: CanvasRect, parent: CanvasRect, basis: Mat3, inverse: Mat3, delta: Vec2, handle: RectHandle) -> Vec2 {
    let local_delta = inverse.transform_vector2(delta);
    let (x, y) = match handle {
        RectHandle::Resize(x, y) => (x, y),
        RectHandle::Recover(axes) => {
            let [x, y] = [0, 1].map(|i| if axes[i] { local_delta[i].signum() as i8 } else { 0 });
            (x, y)
        }
        _ => (0, 0),
    };
    let grip = if handle == RectHandle::Pivot { Vec2::ZERO } else {
        Vec2::from_array(crate::rect_tool_projection::rect_point(rect, x, y))
    };
    let start = pivot + basis.transform_vector2(grip);
    // An edge handle can move only along one transformed local axis. Solve its
    // intersection with each parent guide on that line, including mirrored axes.
    let direction = match (x, y) {
        (0, -1 | 1) => basis.transform_vector2(Vec2::Y).try_normalize(),
        (-1 | 1, 0) => basis.transform_vector2(Vec2::X).try_normalize(),
        _ => None,
    };
    let mut displacement = direction.map_or(delta, |dir| dir * dir.dot(delta));
    let next = start + displacement;
    let mut along: Option<f32> = None;
    for axis in 0..2 {
        let (min, max) = (parent.min[axis], parent.max[axis]);
        let gap = [min, (min + max) * 0.5, max].map(|guide| guide - next[axis])
            .into_iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
        if let Some(dir) = direction {
            if dir[axis].abs() <= 1e-6 { continue; }
            let distance = gap / dir[axis];
            if distance.abs() <= 8.0 && along.is_none_or(|old| distance.abs() < old.abs()) { along = Some(distance); }
        } else if gap.abs() <= 8.0 { displacement[axis] += gap; }
    }
    if let (Some(dir), Some(distance)) = (direction, along) { displacement += dir * distance; }
    if handle == RectHandle::Move { displacement } else { inverse.transform_vector2(displacement) }
}

pub(crate) fn finish(drag: RectDrag, state: &mut EditorState, app: &mut App, viewport: Option<UiRect>) {
    state.rect_guides.borrow_mut().clear();
    if invalidated(&drag, state, app, viewport) {
        cancel(&drag, state, app);
        return;
    }
    match drag {
        RectDrag::Ui { entity, initial, preview, .. } => {
            if let Some(mut live) = app.world.get_mut::<RectTransform>(entity) {
                let next = *live;
                restore_preview(&mut live, initial, preview);
                if *live != next { edit_components(state, app, entity, "Rect Tool", [Edit::Rect(Some(next))]); }
            }
        }
        RectDrag::Sprite { entity, initial, start, .. } => {
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(entity) {
                let next = *live;
                if next.translation == initial.translation && next.scale == initial.scale {
                    crate::sorting_group_gizmos::finish_sprite_click(state, app, entity, start);
                    return;
                }
                *live = initial;
                state.commit_tx(app, TransactionBatch { label: "Rect Tool".into(), ops: vec![SceneOp::SetTransform {
                    entity_bits: entity.to_bits(), translation: next.translation, rotation: next.rotation, scale: next.scale,
                }] });
            }
        }
    }
}

/// The world grid belongs below Canvas content. Selection outlines and handles stay above it.
pub(crate) fn append_scene_grid(app: &App, state: &EditorState, viewport: UiRect, target: [u32; 2], out: &mut Vec<me_gpu::OrderedPrimitive>) {
    if !state.scene_is_2d || !state.show_grid || viewport.width <= 0.0 || viewport.height <= 0.0
        || crate::controls::tile_brush::overlay::uses_isometric_grid(app, state) { return; }
    let center = screen_at(state, Vec3::ZERO, viewport);
    let step = viewport.height / ortho_height(state);
    let spacing = step * 10.0_f32.powf((30.0 / step.max(0.001)).log10().ceil());
    let [w, h] = target.map(|size| size as f32);
    for (extent, limit, axis, vertical, tint) in [
        (viewport.width, w, center.x - viewport.x, true, [0.32, 0.75, 0.42, 0.52]),
        (viewport.height, h, center.y - viewport.y, false, [0.76, 0.27, 0.29, 0.52]),
    ] {
        if !axis.is_finite() || !extent.is_finite() || limit == 0.0 { continue; }
        let mut line = |offset: f32, color| {
            let px = (offset * limit / extent).round();
            let rect = if vertical { [px, 0.0, 1.0, h] } else { [0.0, px, w, 1.0] };
            out.push(me_gpu::OrderedPrimitive::Quad(me_gpu::OrderedQuad::solid(rect, color, 0.0, None)));
        };
        if spacing.is_finite() && spacing >= 16.0 {
            let mut px = axis.rem_euclid(spacing);
            while px < extent {
                if (px - axis).abs() > 0.5 { line(px, [0.65, 0.72, 0.81, 0.13]); }
                px += spacing;
            }
        }
        if (0.0..extent).contains(&axis) { line(axis, tint); }
    }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, size: [f32; 2]) {
    let [w, h] = size;
    let viewport = UiRect { x: 0.0, y: 0.0, width: w, height: h };
    if !state.show_gizmos { return; }
    let has_canvas = app.world.try_query::<&UiCanvas>().is_some_and(|mut query| query.iter(&app.world).next().is_some());
    let cached = has_canvas.then(|| cached_viewport_frame(app, viewport, state));
    let empty_frame = CanvasFrame::default();
    let frame: &CanvasFrame = cached.as_deref().unwrap_or(&empty_frame);
    if has_canvas {
        overlays::draw_raycasts(tree, parent, &app.world, &frame, state, viewport);
        overlays::draw_reference_resolutions(tree, parent, &app.world, &frame, state, viewport);
    }
    let selected_root = if has_canvas {
        crate::canvas_virtual_list_gizmos::draw(tree, parent, &frame, &app.world, state, viewport);
        state.selected.and_then(|entity| crate::canvas_ops::canvas_ancestor(&app.world, entity))
    } else { None };
    let mut occupied = Vec::new();
    let selected = state.selected.filter(|&entity| visible(state, entity));
    let driver = selected.and_then(|entity| frame.layout_driver(entity));
    let aspect_status = selected.and_then(|entity| frame.aspect_fit_status(entity));
    let aspect_active = aspect_status.is_some_and(|status| status.size_sources.contains(&me_ui_bridge::CanvasLayoutAxisSource::AspectRatioFitter));
    if state.rect_tool && !state.is_playing && !aspect_active && let Some(driver) = driver {
        rect_tool_layout::draw_position_hint(tree, parent, viewport, &app.world, driver.parent, state, &mut occupied);
    }
    for root in &frame.roots {
        let Some(node) = frame.node(root.entity) else { continue; };
        let camera_plane = scene_camera_plane(&app.world, &frame, root.entity, state.scene_is_2d);
        let quad = corners(node.local_rect).map(|p| node_point(&frame, node.entity, p, camera_plane));
        let selected = selected_root == Some(root.entity);
        let color = if selected { pk::RECT_OUTLINE } else { pk::IC_CANVAS };
        outline(tree, parent, viewport, quad, color, true);
        if let Some(origin) = camera_plane.and_then(CameraCanvasPlane::source_position) {
            for corner in quad.into_iter().flatten() {
                segment(tree, parent, viewport, origin, corner, pk::WARN, true);
            }
        }
        if let Some(p) = quad.into_iter().flatten().next() {
            let name = app.world.get::<me_scene::SceneName>(root.entity).map_or("Canvas", |name| &name.0);
            guide_label(tree, parent, viewport, &mut occupied, p, (root.entity, name), (color, selected));
        }
    }
    if let Some(root) = selected_root
        && let Some(reason) = crate::canvas_binding_ui::issue(&app.world, root) && frame.root(root).is_none()
    {
        let camera = frame.view().and_then(|view| view.world_preview);
        let world = app.world.get::<WorldTransform>(root).map_or(Vec3::ZERO, |pose| pose.translation());
        let origin = camera.and_then(|camera| {
            let clip = camera.target_view_proj() * world.extend(1.0);
            if clip.w <= 0.0 { return None; }
            let ndc = clip.truncate().truncate() / clip.w;
            let [_, _, w, h] = camera.visible_rect;
            window_point(&frame, [(ndc.x + 1.0) * 0.5 * w as f32, (1.0 - ndc.y) * 0.5 * h as f32])
        });
        let p = origin.unwrap_or(Vec2::new(viewport.width * 0.5, viewport.height * 0.5));
        let quad = [[-24.0, -16.0], [24.0, -16.0], [24.0, 16.0], [-24.0, 16.0]].map(|offset| Some(p + Vec2::from_array(offset)));
        let color = crate::canvas_binding_ui::issue_color(reason);
        outline(tree, parent, viewport, quad, color, true);
        let name = app.world.get::<me_scene::SceneName>(root).map_or("Canvas", |name| &name.0);
        guide_label(tree, parent, viewport, &mut occupied, p - Vec2::new(24.0, 16.0), (root, &format!("{name} · {reason:?}")), (color, true));
    }
    let Some(entity) = selected else { return };
    let projected = frame.node(entity).map(|node| GuideProjection {
        frame: &frame, node, viewport, camera_plane: scene_camera_plane(&app.world, &frame, node.canvas, state.scene_is_2d),
    });
    if let Some(projected) = projected {
        if state.scene_is_2d && !state.is_playing && app.world.get::<me_scene::UiSafeArea>(entity).is_some_and(|safe| safe.enabled)
            && EditorState::is_entity_active(app, entity) && frame.root(projected.node.canvas).is_some_and(|root| root.mode != CanvasRenderMode::WorldSpace)
        {
            let layer = tree.spawn("scene_view::safe_area_guide", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([0.0; 2]), width: Some(w), height: Some(h), overlay: true, hit_test_transparent: true, ..Default::default()
            });
            let quad = corners(projected.node.effective_parent_rect).map(|point| {
                let point = projected.node.plane_from_parent.transform_point2(point.into());
                plane_point(&frame, projected.node.canvas, point.to_array(), projected.camera_plane)
            });
            rect_tool_layout::stroke_quad(tree, layer, viewport, quad, [0.22, 0.74, 0.97, 0.75], 1.0, false);
            tree.add_child(parent, layer);
        }
        crate::inspector_graphic_effects::guide::draw(tree, parent, &app.world, state, projected);
    }
    let group = frame.layout_group_info(entity);
    if let (Some(node), Some(image)) = (frame.node(entity), app.world.get::<me_scene::UiImage>(entity)) {
        crate::inspector_image_fill::guide::draw(tree, parent, state, GuideProjection { frame: &frame, node, viewport, camera_plane: None }, image);
    }
    let editing = state.rect_tool && !state.is_playing && app.world.get::<UiCanvas>(entity).is_none_or(|c| c.render_mode == CanvasRenderMode::WorldSpace);
    let group_feedback = state.scene_is_2d.then(|| crate::inspector_canvas_group::feedback(&app.world, entity));
    let group_feedback = group_feedback.filter(|group| group.effective != crate::inspector_canvas_group::IDENTITY || group.local.is_some_and(|local| local.ignore_parent_groups));
    if state.rect_tool && !state.is_playing && aspect_status.is_some() && let Some(projected) = projected {
        let reserved_bottom = if state.sprite_drop_hint { 24.0 } else { 0.0 };
        let safe_viewport = UiRect { height: viewport.height - reserved_bottom, ..viewport };
        let top = if state.anim2d.preview.is_some() { 38.0 } else { 0.0 };
        projected.draw_aspect_feedback(tree, parent, &app.world, &mut occupied, top, safe_viewport);
    }
    if !editing && group.is_none() && group_feedback.is_none() {
        crate::canvas_clip_gizmos::draw(tree, parent, &frame, &app.world, state, viewport);
        return;
    }
    if let Some(projected) = projected {
        let node = projected.node;
        if let Some(group) = group { projected.draw_group(tree, parent, &app.world, group, &mut occupied); }
        let color = if group.is_some() || driver.is_some() || !missing_sprite(app, state, entity) { pk::RECT_OUTLINE } else { pk::ERR };
        let quad = projected.quad(node.local_rect);
        if editing && app.world.get::<UiCanvas>(entity).is_none() {
            state.scene_gizmo_types.reserve_editing_rect(quad);
        }
        if app.world.get::<me_scene::RectMask2D>(entity).is_none() { outline(tree, parent, viewport, quad, color, false); }
        if let Some(group) = group_feedback {
            let top_left = quad.into_iter().flatten().reduce(Vec2::min);
            if let Some(p) = top_left { crate::inspector_canvas_group::scene_tag(tree, parent, &group, p.to_array(), viewport); }
        }
        projected.draw_clips(tree, parent, &app.world, state);
        if editing && node.local_from_plane.is_some() {
            draw_projected(tree, parent, app, state, projected, projected.access(), color);
        }
        guides::draw(tree, parent, viewport, &state.rect_guides.borrow());
        crate::canvas_clip_gizmos::draw(tree, parent, &frame, &app.world, state, viewport);
        return;
    }
    crate::canvas_clip_gizmos::draw(tree, parent, &frame, &app.world, state, viewport);
    if !state.scene_is_2d { return; }
    let Some((area, _)) = sprite_rect(app, state, entity, viewport) else { return };
    decorate(tree, parent, [area.x, area.y, area.width.max(1.0), area.height.max(1.0)], if missing_sprite(app, state, entity) { pk::ERR } else { pk::RECT_OUTLINE }, true);
    for (x, y) in HANDLES {
        let p = handle_position(area, x, y);
        draw_handle(tree, parent, p);
    }
}

fn missing_sprite(app: &App, state: &EditorState, entity: Entity) -> bool {
    let reference = app.world.get::<SpriteRenderer>(entity).map(|sprite| (sprite.sprite_guid, sprite.sprite_path.as_str(), sprite.sprite_slice_id))
        .or_else(|| app.world.get::<me_scene::UiImage>(entity).map(|image| (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id)));
    reference.is_some_and(|(guid, path, id)| (guid.is_some() || !path.is_empty() || id != 0) && crate::canvas_preview::sprite_preview_source_slice(state, guid, path, id).is_none())
}

fn projected_handle_at(projected: GuideProjection<'_>, cursor: Vec2, access: RectAccess, state: &EditorState, world: &me_ecs::World) -> Option<RectHandle> {
    let GuideProjection { frame, node, camera_plane, viewport } = projected;
    let collapsed = collapsed_axes(node.local_rect);
    let recovery = access.recovery_axes(collapsed);
    let recover = recovery.contains(&true);
    let pivot_handle = if recover { RectHandle::Recover(recovery) } else { RectHandle::Pivot };
    let pivot = (!access.world_root || recover).then(|| projected.point([0.0; 2])).flatten().map(|p| (pivot_handle, p, if recover { 8.0 } else { 5.0 }));
    let rotate = (!access.world_root && !recover).then(|| rotation_handle(frame, node.entity, node.local_rect, camera_plane)).flatten()
        .map(|(_, tip)| (RectHandle::Rotate, tip, 8.0));
    let resize = projected.resize_points(access, collapsed).map(|(x, y, p)| (RectHandle::Resize(x, y), p, 8.0));
    if projected.aspect_locks(access, collapsed).any(|point| point.distance(cursor) <= 5.0) { return None; }
    let corner_distance = if access.aspect_active() && !collapsed.contains(&true) {
        projected.quad(node.local_rect).into_iter().flatten().map(|corner| corner.distance(cursor)).fold(f32::INFINITY, f32::min)
    } else { f32::INFINITY };
    if let Some((handle, _)) = pivot.into_iter().chain(rotate).chain(resize).filter_map(|(handle, point, radius)| {
        let distance = point.distance(cursor);
        (contains_pixel(viewport, point.to_array()) && distance <= radius
            && (!matches!(handle, RectHandle::Resize(..)) || distance <= corner_distance)).then_some((handle, distance))
    }).min_by(|a, b| a.1.total_cmp(&b.1)) {
        return Some(handle);
    }
    if let Some(rect) = world.get::<RectTransform>(node.entity)
        && let Some(anchor) = anchors::hit_test(projected, rect, cursor, access)
    {
        return Some(RectHandle::Anchor(anchor));
    }
    if access.world_root || !access.position.contains(&true) || projected.fitted_edges().any(|(_, _, point, _)| point.distance(cursor) <= 5.0) { return None; }
    let (cursor, depth) = scene_cursor(camera_plane, cursor.to_array())?;
    (depth && frame.window_to_local(node.entity, cursor).is_some_and(|point| point.in_view && point.in_frustum && point.in_rect
        && (point.in_clip || mask_preview_allows(state, world, node.entity, node.canvas) || author_mask_pick(state, world, frame, node)))).then_some(RectHandle::Move)
}

fn draw_handle(tree: &mut UiTree, parent: UiNodeId, p: Vec2) {
    let id = tree.spawn("scene_view::rect_resize", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([p.x - 3.0, p.y - 3.0]), width: Some(6.0), height: Some(6.0), overlay: true,
        fill_color: pk::WHITE, border_color: pk::IC_CANVAS, border_width: 1.2, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, id);
}

fn draw_projected(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, projected: GuideProjection<'_>, access: RectAccess, color: [f32; 4]) {
    let GuideProjection { frame, node, viewport, camera_plane } = projected;
    let entity = node.entity;
    let rect = node.local_rect;
    let collapsed = collapsed_axes(rect);
    let recover = access.recovery_axes(collapsed).contains(&true);
    for (_, _, point) in projected.resize_points(access, collapsed) { draw_handle(tree, parent, point); }
    for point in projected.aspect_locks(access, collapsed) { draw_aspect_lock(tree, parent, point); }
    if let Some(rect) = app.world.get::<RectTransform>(entity) { projected.draw_fit(tree, parent, rect.pivot); }
    if frame.layout_driver(entity).is_some_and(|driver| driver.control_axes == [true; 2]) && !access.aspect_active() {
        for point in projected.quad(rect).into_iter().flatten() { rect_tool_layout::draw_locked_corner(tree, parent, point); }
    }
    if (!access.world_root || recover) && let Some(p) = projected.point([0.0; 2]) {
        if recover {
            let marker = tree.spawn("scene_view::rect_recover", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([p.x - 4.0, p.y - 4.0]), width: Some(8.0), height: Some(8.0), overlay: true, ..Default::default()
            });
            decorate(tree, marker, [0.0, 3.0, 8.0, 2.0], color, false);
            decorate(tree, marker, [3.0, 0.0, 2.0, 8.0], color, false);
            tree.add_child(parent, marker);
        } else {
            rect_tool_layout::draw_pivot(tree, parent, p);
        }
    }
    if !access.world_root && !recover && let Some((edge, tip)) = rotation_handle(frame, entity, rect, camera_plane) {
        segment(tree, parent, viewport, edge, tip, pk::PINK, false);
        let marker = tree.spawn("scene_view::rect_rotate", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([tip.x - 4.0, tip.y - 4.0]), width: Some(8.0), height: Some(8.0), overlay: true,
            fill_color: pk::PINK, corner_radius: 4.0, ..Default::default()
        });
        tree.add_child(parent, marker);
    }
    if !access.world_root && access.position.contains(&true) && let Some(rect) = app.world.get::<RectTransform>(entity) {
        let guides = state.rect_guides.borrow();
        anchors::draw(tree, parent, projected, rect, guides.active_anchor, guides.hovered_anchor);
    }
}

fn decorate(tree: &mut UiTree, parent: UiNodeId, [x, y, w, h]: [f32; 4], color: [f32; 4], border: bool) {
    if ![x, y, w, h].into_iter().all(f32::is_finite) || w <= 0.0 || h <= 0.0 { return; }
    let id = tree.spawn("scene_view::rect_guide", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), overlay: true,
        fill_color: if border { pk::CLEAR } else { color }, border_width: if border { 1.2 } else { 0.0 }, border_color: color,
        corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, id);
}

#[cfg(test)]
#[path = "rect_tool_layout/tests.rs"]
mod layout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_sprite_handles_without_a_canvas() {
        let mut app = App::new();
        let entity = app.world.spawn((WorldTransform::IDENTITY, SpriteRenderer::default())).id();
        let mut state = EditorState::default();
        state.selected = Some(entity);
        state.scene_is_2d = true;
        state.show_gizmos = true;
        state.rect_tool = true;
        let mut tree = UiTree::new();
        let parent = tree.spawn("Scene", WidgetKind::Panel, UiStyle::default());
        draw(&mut tree, parent, &mut app, &state, [320.0, 180.0]);
        assert!(tree.iter().any(|(_, node)| node.name == "scene_view::rect_guide"));
        assert_eq!(tree.iter().filter(|(_, node)| node.name == "scene_view::rect_resize").count(), HANDLES.len());
    }

    #[test]
    fn recovers_stretched_negative_width_in_either_direction() {
        let parent = CanvasRect { min: [10.0, 20.0], max: [110.0, 120.0] };
        let initial = RectTransform { anchor_min: [0.0, 0.5], anchor_max: [1.0, 0.5], size_delta: [-150.0, 30.0], ..Default::default() };
        let initial_box = me_ui_bridge::rect_spec(&initial).solve(parent);
        assert_eq!(collapsed_axes(initial_box), [true, false]);
        let handle = RectHandle::Recover([true, false]);
        for direction in [-1.0, 0.0, 1.0] {
            let mut rect = initial;
            edit_rect(&mut rect, initial_box, parent, Vec2::new(direction * 12.0, 100.0), handle, false, Mat3::IDENTITY);
            let expected = if direction < 0.0 { [48.0, 60.0] } else { [60.0, 60.0 + 12.0 * direction] };
            let recovered = me_ui_bridge::rect_spec(&rect).solve(parent);
            assert_eq!([recovered.min[0], recovered.max[0]], expected);
            assert_eq!([recovered.min[1], recovered.max[1]], [initial_box.min[1], initial_box.max[1]]);
            if direction == 0.0 { assert_eq!(rect, initial); }
        }
    }
}
