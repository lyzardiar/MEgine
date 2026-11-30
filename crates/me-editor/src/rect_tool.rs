//! Scene 2D picking, guides and reversible RectTool drags.

use crate::canvas_ops::edit_components;
use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::game_input::canvas_viewport;
use crate::kit;
use crate::rect_tool_projection::{corners, node_point, rect_point, rotation_handle, scene_view, window_point, plane_point, scene_camera_plane, scene_cursor};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, WorldTransform};
use me_render::{Camera3D, CameraProjection, ExtractedScene, SpriteRenderer};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_scene::{CanvasRenderMode, RectTransform, SceneOp, TransactionBatch, UiCanvas};
use me_ui::rect_layout::{CanvasRect, contains_pixel};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasRuntime};

#[derive(Clone, Debug)]
pub(crate) enum RectDrag {
    Ui { entity: Entity, initial: RectTransform, area: CanvasRect, parent: CanvasRect, projection: std::sync::Arc<DragProjection>, start: Vec2, pivot: Vec2, handle: RectHandle, world_root: bool },
    Sprite { entity: Entity, initial: LocalTransform, size: Vec2, units: f32, start: Vec2, handle: RectHandle },
}

pub(crate) struct DragProjection {
    frame: CanvasFrame,
    camera_plane: Option<CameraCanvasPlane>,
}

impl std::fmt::Debug for DragProjection {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("DragProjection").field("view", &self.frame.view().map(|view| view.id)).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RectHandle { Move, Pivot, Rotate, Resize(i8, i8), Recover([bool; 2]) }

fn viewport_frame(app: &mut App, viewport: UiRect, state: &EditorState) -> CanvasFrame {
    let target = crate::viewport_dimensions(&app.world, [viewport.width, viewport.height]);
    let scene = crate::build_viewport_scene(app, state, true, viewport.width / viewport.height.max(1.0));
    let view = scene_view(&app.world, state, viewport, target, &scene);
    me_ui_bridge::layout_frame(&mut app.world, view)
}

pub(crate) fn scene_canvas_viewport(state: &EditorState, viewport: UiRect, target: [u32; 2]) -> (UiRect, me_ui_bridge::CanvasViewport) {
    let center = screen_at(state, Vec3::ZERO, viewport);
    let h = 10.8 * viewport.height / ortho_height(state);
    let w = h * 16.0 / 9.0;
    let area = UiRect { x: center.x - w * 0.5, y: center.y - h * 0.5, width: w, height: h };
    let scale = [target[0] as f32 / viewport.width.max(1.0), target[1] as f32 / viewport.height.max(1.0)];
    let dimensions = [(w * scale[0]).round().max(1.0) as u32, (h * scale[1]).round().max(1.0) as u32];
    (area, canvas_viewport([w, h], dimensions))
}

pub(crate) fn world_at(state: &EditorState, cursor: [f32; 2], vp: UiRect) -> Vec3 {
    let offset = Vec2::from_array(cursor) - Vec2::new(vp.x + vp.width * 0.5, vp.y + vp.height * 0.5);
    let units = ortho_height(state) / vp.height.max(1.0);
    Vec3::new(state.cam_target.x + offset.x * units, state.cam_target.y - offset.y * units, 0.0)
}

fn ortho_height(state: &EditorState) -> f32 { (state.cam_distance * 0.45).max(0.5) * 2.0 }

pub(crate) fn focus(state: &mut EditorState, app: &mut App) -> bool {
    let Some(entity) = state.selected else { return false };
    let size = [1920.0, 1080.0];
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut app.world, canvas_viewport(size, [1920, 1080]));
    let bounds = if let Some(node) = frame.node(entity) {
        node.target_rect
    } else {
        let viewport = UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] };
        let Some((rect, _)) = sprite_rect(app, state, entity, viewport) else { return false };
        let center = world_at(state, [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5], viewport);
        state.cam_target = center;
        state.cam_distance = (rect.height.max(rect.width * 0.56) * ortho_height(state) / size[1] * 2.2 / 0.9).clamp(0.6, 250.0);
        return true;
    };
    state.cam_target = Vec3::new((bounds.x + bounds.width * 0.5 - size[0] * 0.5) * 0.01, (size[1] * 0.5 - bounds.y - bounds.height * 0.5) * 0.01, 0.0);
    state.cam_distance = (bounds.height.max(bounds.width * 0.56) * 0.01 * 2.2 / 0.9).clamp(0.6, 250.0);
    true
}

fn screen_at(state: &EditorState, point: Vec3, viewport: UiRect) -> Vec2 {
    let relative = point - state.cam_target;
    let scale = viewport.height / ortho_height(state);
    Vec2::new(viewport.x + viewport.width * 0.5 + relative.x * scale, viewport.y + viewport.height * 0.5 - relative.y * scale)
}

fn visible(state: &EditorState, entity: Entity) -> bool {
    !state.hidden_entities.contains(&entity.to_bits()) && !state.locked_entities.contains(&entity.to_bits())
}

pub(crate) fn pick(app: &mut App, state: &EditorState, cursor: [f32; 2], vp: UiRect) -> Option<Entity> {
    let frame = viewport_frame(app, vp, state);
    if let Some(node) = frame.nodes.iter().rev().find(|node| {
        visible(state, node.entity) && (node.entity != node.canvas || app.world.get::<UiCanvas>(node.entity).is_some_and(|c| c.render_mode == CanvasRenderMode::WorldSpace))
            && scene_cursor(scene_camera_plane(&app.world, &frame, node.canvas, state.scene_is_2d), cursor).is_some_and(|(cursor, depth)| {
                depth && frame.window_to_local(node.entity, cursor).is_some_and(|point| point.in_view && point.in_frustum && point.in_rect && point.in_clip)
            })
    })
    {
        return Some(node.entity);
    }
    if !state.scene_is_2d { return None; }
    let scene = app.world.resource::<ExtractedScene>();
    scene.sprites.iter().rev().find(|sprite| {
        visible(state, sprite.entity) && sprite_rect(app, state, sprite.entity, vp).is_some_and(|(rect, _)| contains_pixel(rect, cursor))
    }).map(|sprite| sprite.entity)
}

fn sprite_rect(app: &App, state: &EditorState, entity: Entity, viewport: UiRect) -> Option<(UiRect, Vec2)> {
    let sprite = app.world.get::<SpriteRenderer>(entity)?;
    let world = app.world.get::<WorldTransform>(entity)?.to_mat4();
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
    let points = [low, high, Vec2::new(low.x, high.y), Vec2::new(high.x, low.y)];
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for point in points {
        let screen = screen_at(state, world.transform_point3(point.extend(0.0)), viewport);
        min = min.min(screen);
        max = max.max(screen);
    }
    Some((UiRect { x: min.x, y: min.y, width: max.x - min.x, height: max.y - min.y }, size))
}

const HANDLES: [(i8, i8); 8] = [(-1, 1), (0, 1), (1, 1), (-1, 0), (1, 0), (-1, -1), (0, -1), (1, -1)];

fn handle_position(area: UiRect, x: i8, y: i8) -> Vec2 {
    Vec2::new(area.x + area.width * (f32::from(x) + 1.0) * 0.5, area.y + area.height * (1.0 - f32::from(y)) * 0.5)
}

fn pivot_position(area: UiRect, pivot: [f32; 2]) -> Vec2 {
    Vec2::new(area.x + pivot[0] * area.width, area.y + (1.0 - pivot[1]) * area.height)
}

fn collapsed_axes(rect: CanvasRect) -> [bool; 2] { std::array::from_fn(|axis| rect.max[axis] <= rect.min[axis]) }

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
    if !state.rect_tool || !state.show_gizmos || state.is_playing { return None; }
    let entity = state.selected.filter(|&entity| visible(state, entity))?;
    let start = Vec2::from_array(cursor);
    if let Some(initial) = app.world.get::<RectTransform>(entity).copied() {
        let canvas = app.world.get::<UiCanvas>(entity);
        if canvas.is_some_and(|c| c.render_mode != CanvasRenderMode::WorldSpace) { return None; }
        let world_root = canvas.is_some();
        let frame = viewport_frame(app, vp, state);
        let node = frame.node(entity)?;
        let camera_plane = scene_camera_plane(&app.world, &frame, node.canvas, state.scene_is_2d);
        let handle = projected_handle_at(&frame, entity, node.local_rect, start, world_root, camera_plane)?;
        let (cursor, _) = scene_cursor(camera_plane, cursor)?;
        let start = frame.window_to_parent(entity, cursor)?.into();
        let pivot = node.plane_from_parent.try_inverse()?.transform_point2(node.plane_from_local.transform_point2(Vec2::ZERO));
        let (area, parent) = (node.logical_rect, node.parent_local_rect);
        let projection = std::sync::Arc::new(DragProjection { frame, camera_plane });
        Some(RectDrag::Ui { entity, initial, area, parent, projection, start, pivot, handle, world_root })
    } else {
        if !state.scene_is_2d { return None; }
        let initial = *app.world.get::<LocalTransform>(entity)?;
        let (area, size) = sprite_rect(app, state, entity, vp)?;
        let handle = handle_at(area, None, start, [false; 2])?;
        Some(RectDrag::Sprite { entity, initial, size, units: ortho_height(state) / vp.height.max(1.0), start, handle })
    }
}

pub(crate) fn update(drag: &RectDrag, cursor: [f32; 2], shift: bool, snap: bool, app: &mut App) {
    let cursor = Vec2::from_array(cursor);
    match *drag {
        RectDrag::Ui { entity, mut initial, area, parent, ref projection, start, pivot, handle, world_root } => {
            let Some((cursor, _)) = scene_cursor(projection.camera_plane, cursor.to_array()) else { return };
            let Some(position) = projection.frame.window_to_parent(entity, cursor).map(Vec2::from_array) else { return };
            let delta = position - start;
            let angle = initial.rotation_degrees.to_radians();
            if handle == RectHandle::Rotate {
                let a = start - pivot;
                let b = position - pivot;
                if b.length_squared() <= 1e-6 { return; }
                let degrees = initial.rotation_degrees + a.perp_dot(b).atan2(a.dot(b)).to_degrees();
                let degrees = if shift { (degrees / 15.0).round() * 15.0 } else { degrees };
                initial.rotation_degrees = (degrees + 180.0).rem_euclid(360.0) - 180.0;
            } else if world_root {
                let RectHandle::Resize(x, y) = handle else { return };
                let axes = [x, y];
                let ratios: [f32; 2] = std::array::from_fn(|i| match axes[i] {
                    -1 => -delta[i] / initial.pivot[i].max(0.001),
                    1 => delta[i] / (1.0 - initial.pivot[i]).max(0.001),
                    _ => 0.0,
                });
                let size = Vec2::from_array(initial.size_delta);
                let change = Vec2::from_array(ratios);
                let ratio = change / size;
                let change = if shift { size * if ratio.x.abs() >= ratio.y.abs() { ratio.x } else { ratio.y } } else { change };
                initial.size_delta = (size + change).max(Vec2::splat(0.01)).to_array();
            } else {
                let delta = if handle == RectHandle::Move { delta } else { Vec2::from_angle(-angle).rotate(delta) };
                let original = Vec2::from_array(initial.anchored_position);
                edit_rect(&mut initial, area, parent, delta, handle, shift, (snap && angle == 0.0).then_some(Vec2::splat(8.0)));
                if handle != RectHandle::Move && angle != 0.0 {
                    initial.anchored_position = (original + Vec2::from_angle(angle).rotate(Vec2::from_array(initial.anchored_position) - original)).to_array();
                }
            }
            if let Some(mut live) = app.world.get_mut::<RectTransform>(entity) { *live = initial; }
        }
        RectDrag::Sprite { entity, mut initial, size, units, start, handle } => {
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
                RectHandle::Pivot | RectHandle::Recover(_) | RectHandle::Rotate => {}
            }
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(entity) { *live = initial; }
            app.tick_edit_only();
        }
    }
}

fn edit_rect(rect: &mut RectTransform, area: CanvasRect, parent: CanvasRect, mut delta: Vec2, handle: RectHandle, shift: bool, snap: Option<Vec2>) {
    let min = Vec2::from_array(area.min);
    let max = Vec2::from_array(area.max);
    let size = max - min;
    let pivot = Vec2::from_array(rect.pivot);
    let handle_axes = match handle {
        RectHandle::Resize(x, y) => Vec2::new(f32::from(x), f32::from(y)),
        RectHandle::Recover(axes) => Vec2::from_array(std::array::from_fn(|axis| if axes[axis] { delta[axis].signum() } else { 0.0 })),
        _ => Vec2::ZERO,
    };
    if let Some(radius) = snap {
        let edge = (min + max) * 0.5 + size * handle_axes * 0.5;
        for axis in 0..2 {
            let next = edge[axis] + delta[axis];
            let [start, end] = [parent.min[axis], parent.max[axis]];
            let closest = [start, (start + end) * 0.5, end].into_iter().min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs())).unwrap();
            if (closest - next).abs() <= radius[axis] { delta[axis] = closest - edge[axis]; }
        }
    }
    let (position, resize) = match handle {
        RectHandle::Move => (delta, Vec2::ZERO),
        RectHandle::Rotate => return,
        RectHandle::Pivot => {
            let next = (pivot + delta / size.max(Vec2::splat(0.001))).clamp(Vec2::ZERO, Vec2::ONE);
            rect.pivot = next.to_array();
            ((next - pivot) * Vec2::from_array(rect.size_delta), Vec2::ZERO)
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
            (change * origin_fraction, resize)
        }
    };
    rect.anchored_position = (Vec2::from_array(rect.anchored_position) + position).to_array();
    rect.size_delta = (Vec2::from_array(rect.size_delta) + resize).to_array();
}

pub(crate) fn finish(drag: RectDrag, state: &mut EditorState, app: &mut App) {
    match drag {
        RectDrag::Ui { entity, initial, .. } => {
            if let Some(mut live) = app.world.get_mut::<RectTransform>(entity) && *live != initial {
                let next = *live;
                *live = initial;
                edit_components(state, app, entity, "Rect Tool", [Edit::Rect(Some(next))]);
            }
        }
        RectDrag::Sprite { entity, initial, .. } => {
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(entity) {
                let next = *live;
                if next.translation == initial.translation && next.scale == initial.scale { return; }
                *live = initial;
                state.commit_tx(app, TransactionBatch { label: "Rect Tool".into(), ops: vec![SceneOp::SetTransform {
                    entity_bits: entity.to_bits(), translation: next.translation, rotation: next.rotation, scale: next.scale,
                }] });
            }
        }
    }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, size: [f32; 2]) {
    let [w, h] = size;
    let viewport = UiRect { x: 0.0, y: 0.0, width: w, height: h };
    if state.scene_is_2d && state.show_grid {
        let center = screen_at(state, Vec3::ZERO, viewport);
        let step = h / ortho_height(state);
        let spacing = step * 10.0_f32.powf((30.0 / step.max(0.001)).log10().ceil());
        if spacing.is_finite() && spacing >= 16.0 {
            let grid = [0.65, 0.72, 0.81, 0.13];
            for (limit, offset, vertical) in [(w, center.x, true), (h, center.y, false)] {
                let mut px = offset.rem_euclid(spacing);
                while px <= limit {
                    let rect = if vertical { [px, 0.0, 1.0, h] } else { [0.0, px, w, 1.0] };
                    decorate(tree, parent, rect, grid, false);
                    px += spacing;
                }
            }
        }
        decorate(tree, parent, [0.0, center.y, w, 1.0], [0.76, 0.27, 0.29, 0.52], false);
        decorate(tree, parent, [center.x, 0.0, 1.0, h], [0.32, 0.75, 0.42, 0.52], false);
    }
    if !state.show_gizmos { return; }
    if state.scene_is_2d && let Some((cam, transform)) = app.world.query::<(&Camera3D, &WorldTransform)>().iter(&app.world)
        .find(|(cam, _)| cam.active && cam.projection == CameraProjection::Orthographic)
    {
        let half_h = cam.orthographic_size.max(0.01);
        let half_w = half_h * state.game_aspect.ratio().unwrap_or(16.0 / 9.0);
        let center = transform.translation();
        let top_left = screen_at(state, center + Vec3::new(-half_w, half_h, 0.0), viewport);
        let bottom_right = screen_at(state, center + Vec3::new(half_w, -half_h, 0.0), viewport);
        decorate(tree, parent, [top_left.x, top_left.y, bottom_right.x - top_left.x, bottom_right.y - top_left.y], [0.91, 0.64, 0.24, 0.8], true);
    }
    let frame = viewport_frame(app, viewport, state);
    let selected_root = state.selected.and_then(|entity| crate::canvas_ops::canvas_ancestor(&app.world, entity));
    let mut occupied = Vec::new();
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
    if !state.rect_tool { return; }
    let Some(entity) = state.selected.filter(|&e| visible(state, e)) else { return };
    if app.world.get::<UiCanvas>(entity).is_some_and(|c| c.render_mode != CanvasRenderMode::WorldSpace) { return; }
    let reference = app.world.get::<SpriteRenderer>(entity).map(|sprite| (sprite.sprite_guid, sprite.sprite_path.as_str(), sprite.sprite_slice_id))
        .or_else(|| app.world.get::<me_scene::UiImage>(entity).map(|image| (image.sprite_guid, image.sprite_path.as_str(), image.sprite_slice_id)));
    let missing = reference.is_some_and(|(guid, path, id)| (guid.is_some() || !path.is_empty() || id != 0) && crate::canvas_preview::sprite_preview_source_slice(state, guid, path, id).is_none());
    if let Some(node) = frame.node(entity) {
        let camera_plane = scene_camera_plane(&app.world, &frame, node.canvas, state.scene_is_2d);
        draw_projected(tree, parent, app, &frame, node, (viewport, camera_plane), if missing { pk::ERR } else { pk::RECT_OUTLINE });
        return;
    }
    if !state.scene_is_2d { return; }
    let Some((area, _)) = sprite_rect(app, state, entity, viewport) else { return };
    decorate(tree, parent, [area.x, area.y, area.width.max(1.0), area.height.max(1.0)], if missing { pk::ERR } else { pk::RECT_OUTLINE }, true);
    for (x, y) in HANDLES {
        let p = handle_position(area, x, y);
        draw_handle(tree, parent, p);
    }
}

fn projected_handle_at(frame: &CanvasFrame, entity: Entity, rect: CanvasRect, cursor: Vec2, world_root: bool, camera_plane: Option<CameraCanvasPlane>) -> Option<RectHandle> {
    let collapsed = collapsed_axes(rect);
    if !world_root {
        let pivot = node_point(frame, entity, [0.0; 2], camera_plane)?;
        if collapsed.contains(&true) && cursor.distance(pivot) <= 8.0 { return Some(RectHandle::Recover(collapsed)); }
        if !collapsed.contains(&true) && cursor.distance(pivot) <= 5.0 { return Some(RectHandle::Pivot); }
        if !collapsed.contains(&true) && rotation_handle(frame, entity, rect, camera_plane).is_some_and(|(_, tip)| cursor.distance(tip) <= 8.0) { return Some(RectHandle::Rotate); }
    }
    for (x, y) in handles(collapsed) {
        if node_point(frame, entity, rect_point(rect, x, y), camera_plane).is_some_and(|point| point.distance(cursor) <= 8.0) {
            return Some(RectHandle::Resize(x, y));
        }
    }
    let (cursor, depth) = scene_cursor(camera_plane, cursor.to_array())?;
    (!world_root && depth && frame.window_to_local(entity, cursor).is_some_and(|point| point.in_frustum && point.in_rect)).then_some(RectHandle::Move)
}

fn draw_handle(tree: &mut UiTree, parent: UiNodeId, p: Vec2) {
    decorate(tree, parent, [p.x - 3.0, p.y - 3.0, 6.0, 6.0], pk::WHITE, false);
    decorate(tree, parent, [p.x - 3.0, p.y - 3.0, 6.0, 6.0], pk::IC_CANVAS, true);
}

fn draw_projected(tree: &mut UiTree, parent: UiNodeId, app: &App, frame: &CanvasFrame, node: &me_ui_bridge::CanvasNode, (viewport, camera_plane): (UiRect, Option<CameraCanvasPlane>), color: [f32; 4]) {
    let entity = node.entity;
    let rect = node.local_rect;
    let quad = corners(rect).map(|p| node_point(frame, entity, p, camera_plane));
    outline(tree, parent, viewport, quad, color, false);
    let collapsed = collapsed_axes(rect);
    let world_root = entity == node.canvas;
    for (x, y) in handles(collapsed) {
        if let Some(p) = node_point(frame, entity, rect_point(rect, x, y), camera_plane) { draw_handle(tree, parent, p); }
    }
    if let Some(p) = node_point(frame, entity, [0.0; 2], camera_plane) {
        if collapsed.contains(&true) {
            let marker = tree.spawn("scene_view::rect_recover", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([p.x - 4.0, p.y - 4.0]), width: Some(8.0), height: Some(8.0), overlay: true, ..Default::default()
            });
            decorate(tree, marker, [0.0, 3.0, 8.0, 2.0], color, false);
            decorate(tree, marker, [3.0, 0.0, 2.0, 8.0], color, false);
            tree.add_child(parent, marker);
        } else {
            decorate(tree, parent, [p.x - 4.0, p.y - 4.0, 8.0, 8.0], pk::IC_CANVAS, true);
        }
    }
    if !world_root && !collapsed.contains(&true) && let Some((edge, tip)) = rotation_handle(frame, entity, rect, camera_plane) {
        segment(tree, parent, viewport, edge, tip, pk::PINK, false);
        let marker = tree.spawn("scene_view::rect_rotate", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([tip.x - 4.0, tip.y - 4.0]), width: Some(8.0), height: Some(8.0), overlay: true,
            fill_color: pk::PINK, corner_radius: 4.0, ..Default::default()
        });
        tree.add_child(parent, marker);
    }
    for clip in frame.clips().chain(node.clip_chain) {
        let Some(to_plane) = clip.plane_to_local.and_then(|matrix| matrix.try_inverse()) else { continue };
        let quad = corners(clip.rect).map(|point| plane_point(frame, node.canvas, to_plane.transform_point2(point.into()).to_array(), camera_plane));
        outline(tree, parent, viewport, quad, pk::IC_CANVAS, true);
    }
    if app.world.get::<me_scene::UiImage>(entity).is_some_and(|image| image.clip_children) {
        outline(tree, parent, viewport, quad, pk::IC_CANVAS, true);
    }
    if !world_root && let Some(rect) = app.world.get::<RectTransform>(entity) {
        let min = Vec2::from_array(node.parent_local_rect.min);
        let size = node.parent_local_rect.size();
        for x in [rect.anchor_min[0], rect.anchor_max[0]] {
            for y in [rect.anchor_min[1], rect.anchor_max[1]] {
                let plane = node.plane_from_parent.transform_point2(min + size * Vec2::new(x, y));
                if let Some(p) = plane_point(frame, node.canvas, plane.to_array(), camera_plane) {
                    decorate(tree, parent, [p.x - 2.0, p.y - 2.0, 4.0, 4.0], pk::IC_CANVAS, false);
                }
            }
        }
    }
}

fn guide_label(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, occupied: &mut Vec<UiRect>, position: Vec2, (entity, label): (Entity, &str), (color, selected): ([f32; 4], bool)) {
    const HEIGHT: f32 = 14.0;
    let font = if selected { FontKind::SansSemibold } else { FontKind::Sans };
    let width = (kit::measure(label, 11.0, font).max(24.0) + 4.0).min(viewport.width - 8.0);
    let bottom = viewport.height - 4.0 - HEIGHT;
    if width <= 0.0 || bottom < 4.0 || !position.is_finite() { return; }
    let x = (position.x + 6.0).clamp(4.0, (viewport.width - 4.0 - width).max(4.0));
    let above = (position.y - 15.0).min(bottom);
    let below = (position.y + 4.0).clamp(4.0, bottom);
    let free = |y: &f32| occupied.iter().all(|r| x >= r.x + r.width || x + width <= r.x || (y - r.y).abs() >= HEIGHT);
    let limit = (viewport.height / HEIGHT).ceil() as usize;
    let y = (0..limit).map(|i| above - i as f32 * HEIGHT).take_while(|y| *y >= 4.0).find(free)
        .or_else(|| (0..limit).map(|i| below + i as f32 * HEIGHT).take_while(|y| *y <= bottom).find(free));
    let Some(y) = y else { return };
    occupied.push(UiRect { x, y, width, height: HEIGHT });
    let title = kit::text(tree, format!("scene_view::canvas::{}", entity.to_bits()), label, 11.0, color, font, Some(width));
    let style = tree.get(title).unwrap().style;
    tree.set_style(title, UiStyle { absolute_pos: Some([x, y]), height: Some(HEIGHT), overlay: true, ..style });
    tree.add_child(parent, title);
}

fn outline(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, quad: [Option<Vec2>; 4], color: [f32; 4], dashed: bool) {
    for i in 0..4 {
        if let (Some(a), Some(b)) = (quad[i], quad[(i + 1) % 4]) {
            segment(tree, parent, viewport, a, b, color, dashed);
        }
    }
}

fn segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, a: Vec2, b: Vec2, color: [f32; 4], dashed: bool) {
    let delta = b - a;
    let length = delta.length();
    if !length.is_finite() || length <= f32::EPSILON { return; }
    let min = Vec2::new(viewport.x, viewport.y);
    let max = min + Vec2::new(viewport.width, viewport.height);
    let mut enter: f32 = 0.0;
    let mut exit: f32 = 1.0;
    for i in 0..2 {
        if delta[i].abs() < 1e-6 {
            if a[i] < min[i] || a[i] > max[i] { return; }
        } else {
            let lo = (min[i] - a[i]) / delta[i];
            let hi = (max[i] - a[i]) / delta[i];
            enter = enter.max(lo.min(hi));
            exit = exit.min(lo.max(hi));
        }
    }
    if enter > exit { return; }
    let start = a + delta * enter;
    let end = a + delta * exit;
    let span = end - start;
    if !dashed && (span.x.abs() < 0.1 || span.y.abs() < 0.1) {
        let inner = start.min(end);
        decorate(tree, parent, [inner.x, inner.y, span.x.abs().max(1.5), span.y.abs().max(1.5)], color, false);
        return;
    }
    let steps = (span.length() / 2.0).ceil().max(1.0) as u32;
    for i in 0..=steps {
        if dashed && i % 6 >= 3 { continue; }
        let p = start + span * (i as f32 / steps as f32);
        decorate(tree, parent, [p.x - 0.9, p.y - 0.9, 2.0, 2.0], color, false);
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
mod tests {
    use super::*;

    #[test]
    fn recovers_stretched_negative_width_in_either_direction() {
        let parent = CanvasRect { min: [10.0, 20.0], max: [110.0, 120.0] };
        let initial = RectTransform { anchor_min: [0.0, 0.5], anchor_max: [1.0, 0.5], size_delta: [-150.0, 30.0], ..Default::default() };
        let initial_box = me_ui_bridge::rect_spec(&initial).solve(parent);
        assert_eq!(collapsed_axes(initial_box), [true, false]);
        let handle = RectHandle::Recover([true, false]);
        for direction in [-1.0, 0.0, 1.0] {
            let mut rect = initial;
            edit_rect(&mut rect, initial_box, parent, Vec2::new(direction * 12.0, 100.0), handle, false, None);
            let expected = if direction < 0.0 { [48.0, 60.0] } else { [60.0, 60.0 + 12.0 * direction] };
            let recovered = me_ui_bridge::rect_spec(&rect).solve(parent);
            assert_eq!([recovered.min[0], recovered.max[0]], expected);
            assert_eq!([recovered.min[1], recovered.max[1]], [initial_box.min[1], initial_box.max[1]]);
            if direction == 0.0 { assert_eq!(rect, initial); }
        }
    }
}
