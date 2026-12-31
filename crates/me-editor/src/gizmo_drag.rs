//! Interactive 3D Transform Gizmo hover, axis-drag projection (Translate / Rotate / Scale),
//! Local/Global basis handling, and Grid Snapping for the Scene View.

mod targets;
mod vertex_snap;
pub(crate) use targets::{move_to_view, world_rotation};
use crate::state::{EditorState, HandlePivot, HandleSpace};
use me_app::App;
use me_base::{Mat3, Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World, WorldTransform};
use me_render::{
    pick_gizmo_axis, ray_line_closest, ray_plane_intersect, screen_to_world_ray, GizmoAxis,
    GizmoMode,
};
use me_ui::{UiRect, UiTree};

mod batch_move;
pub(crate) use batch_move::draw_2d as draw_batch_move_2d;

#[derive(Clone, Debug)]
pub struct GizmoDragState {
    pub(crate) owner: me_ecs::Entity,
    pub(crate) started_in_play: bool,
    started_in_2d: bool,
    pub(crate) preview: LocalTransform,
    pub axis: GizmoAxis,
    pub mode: GizmoMode,
    pub origin: Vec3,
    pub basis_rot: Quat,
    pub vp_rect: UiRect,
    pub start_param: f32,
    pub start_plane_hit: Option<Vec3>,
    pub start_cursor_x: f32,
    pub start_angle: f32,
    ring_radius: Option<f32>,
    pub initial: LocalTransform,
    screen_plane: Option<Quat>,
    parent_at_start: Option<(Entity, WorldTransform)>,
    world_to_parent: Mat3,
    local_anchor: Vec3,
    rotation_axis_in_parent: Vec3,
    scale_component: Option<usize>,
    batch: Option<batch_move::BatchMove>,
    batch_plane_per_pixel: Option<Vec2>,
    start_cursor_y: f32,
    targets: Option<Box<targets::Targets>>,
    handle_length: f32,
    center: bool,
    local: bool,
    vertices: Option<Box<vertex_snap::Vertices>>,
}

pub fn scene_ray(state: &EditorState, cursor: [f32; 2], vp_rect: UiRect) -> me_ecs::spatial_bvh::Ray3 {
    let aspect = (vp_rect.width / vp_rect.height.max(1.0)).max(0.25);
    let cam = state.build_scene_camera(aspect);
    screen_to_world_ray(
        cursor[0] - vp_rect.x,
        cursor[1] - vp_rect.y,
        Vec2::new(vp_rect.width, vp_rect.height),
        cam.view,
        cam.proj,
        cam.position,
    )
}

pub fn gizmo_scale(state: &EditorState) -> f32 {
    (state.cam_distance * 0.16).clamp(0.35, 18.0)
}

/// Constant screen-space Unity gizmo scale based on actual camera-to-origin distance.
pub fn gizmo_scale_at(state: &EditorState, origin: Vec3) -> f32 {
    if state.scene_is_2d || state.scene_is_iso { return (state.cam_distance * 0.45).max(0.5) * 0.28; }
    let (cam_pos, _) = state.scene_camera_pose();
    let dist = (origin - cam_pos).length().max(0.5);
    let fov_factor = (state.scene_cam_fov.clamp(20.0, 120.0).to_radians() * 0.5).tan();
    (dist * fov_factor * 0.28).clamp(0.25, 32.0)
}

/// Pivot is the entity origin even when the mesh was authored far from it.
fn local_anchor(state: &EditorState, app: &App, e: me_ecs::Entity) -> Vec3 {
    if state.handle_pivot == crate::state::HandlePivot::Center
        && let Some(mesh) = app.world.get::<me_render::MeshRenderer>(e)
        && let Some(meta) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mesh.mesh_id)
    {
        return Vec3::from_array(meta.local_center());
    }
    Vec3::ZERO
}

pub fn gizmo_origin_for(state: &EditorState, app: &App, e: me_ecs::Entity) -> Option<Vec3> {
    if !state.scene_pickable(e) { return None; }
    if !uses_batch_move_2d(state) && state.handle_pivot == crate::state::HandlePivot::Center && state.selected_entities().len() > 1 {
        return crate::scene_camera::bounds::selection(state, app, state.selected_entities()).map(|(center, _)| center);
    }
    let wt = app.world.get::<WorldTransform>(e)?;
    let model = wt.to_mat4();
    if state.handle_pivot == crate::state::HandlePivot::Center
        && let Some(mesh) = app.world.get::<me_render::MeshRenderer>(e)
        && let Some(meta) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mesh.mesh_id)
    {
        let origin = crate::inspector_skinned_3d::posed_bounds(app, state, e, meta, model)
            .map_or_else(|| model.transform_point3(Vec3::from_array(meta.local_center())), |(center, _)| center);
        return origin.is_finite().then_some(origin);
    }
    let origin = model.transform_point3(local_anchor(state, app, e));
    origin.is_finite().then_some(origin)
}

// A world-space rotation D requires P^-1 D P in parent space. Check a quarter turn
// once at press time: if it is a rigid rotation, the entire drag can be represented.
// Mirroring the parent also reverses the handedness of the angular increment.
fn rotation_axis_in_parent(parent: Mat3, inverse: Mat3, axis: Vec3) -> Option<Vec3> {
    let local = (inverse * axis).try_normalize()? * parent.determinant().signum();
    let quarter = |axis| Mat3::from_axis_angle(axis, std::f32::consts::FRAC_PI_2);
    (inverse * quarter(axis) * parent).abs_diff_eq(quarter(local), 1e-4).then_some(local)
}

// A stretch along u has linear part I + delta * u u^T. In the object's basis
// this projector must select just one scale component. Otherwise it adds shear.
fn scale_component(parent: Mat3, inverse: Mat3, rotation: Quat, axis: Vec3) -> Option<usize> {
    let rotation = Mat3::from_quat(rotation);
    let u = rotation.transpose() * (inverse * axis);
    let v = (parent * rotation).transpose() * axis;
    let projector = Mat3::from_cols(u * v.x, u * v.y, u * v.z);
    [Vec3::X, Vec3::Y, Vec3::Z].into_iter().position(|unit| {
        projector.abs_diff_eq(Mat3::from_diagonal(unit), 1e-4)
    })
}

pub(crate) fn uses_batch_move_2d(state: &EditorState) -> bool {
    state.scene_is_2d && state.multi_selected() && state.gizmo_mode == GizmoMode::Translate
}

pub(crate) fn handle_basis(state: &EditorState, app: &App, entity: Entity) -> Quat {
    let basis = state.gizmo_basis_rotation(app, entity);
    if state.scene_is_2d && state.multi_selected() {
        let x = basis * Vec3::X;
        Quat::from_rotation_z(x.y.atan2(x.x))
    } else { basis }
}

// A disabled, previously selected mesh must not leave an invisible click target
// on top of the next visible surface. Meshless objects still have transforms.
pub(crate) fn visible_owner(state: &EditorState, app: &App, entity: Entity) -> bool {
    state.scene_pickable(entity) && EditorState::is_entity_active(app, entity)
        && (state.scene_is_2d || app.world.get::<me_render::MeshRenderer>(entity).is_none_or(|mesh| mesh.enabled))
}

pub(crate) fn handles_visible(state: &EditorState, app: &App, entity: Entity) -> bool {
    visible_owner(state, app, entity) && state.gizmo_mode != GizmoMode::View && !state.rect_tool && state.tile_brush.mode().is_none()
        && (!state.multi_selected() || !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none())
        && !state.tools.frame_dbg.frozen(0)
        && !crate::inspector_components::physics_3d::joint_tool::tool_active(state)
        && !crate::polygon_vertices::is_editing(state, app, entity)
}

fn pick_scene_handle(state: &EditorState, ray: me_ecs::Ray3, origin: Vec3, basis: Quat) -> Option<GizmoAxis> {
    let scale = gizmo_scale_at(state, origin);
    if !state.scene_is_2d && state.gizmo_mode == GizmoMode::Translate && me_render::gizmo::pick_move_center(ray, origin, scale) {
        return Some(GizmoAxis::All);
    }
    if state.scene_is_2d && state.gizmo_mode == GizmoMode::Rotate {
        return me_render::gizmo::pick_planar_rotation_axis(ray, origin, basis, scale)
            .filter(|axis| !state.multi_selected() || *axis == GizmoAxis::Z);
    }
    // Match the rendered outer ring even when the object is off center.
    // Axis hit bands are intentionally wider, so test this narrow band first.
    if !state.scene_is_2d && state.gizmo_mode == GizmoMode::Rotate
        && let Some(normal) = (state.scene_camera_pose().0 - origin).try_normalize()
        && let Some(hit) = ray_plane_intersect(ray, origin, normal)
        && (hit.distance(origin) - scale * me_render::gizmo::VIEW_RING_RADIUS).abs() < scale * 0.047
    {
        return Some(GizmoAxis::All);
    }
    pick_gizmo_axis(ray, state.gizmo_mode, origin, basis, scale)
        .filter(|axis| !state.scene_is_2d || !state.multi_selected() || *axis != GizmoAxis::Z)
}

fn drag_parent(world: &World, owner: Entity) -> Option<Option<(Entity, WorldTransform)>> {
    match world.get::<ParentEntity>(owner) {
        Some(parent) => Some(Some((parent.0, *world.get::<WorldTransform>(parent.0)?))),
        None => Some(None),
    }
}

/// Update `state.hovered_gizmo_axis` when moving the cursor over `scene_view`.
pub fn update_gizmo_hover(
    tree: &UiTree,
    cursor: [f32; 2],
    state: &mut EditorState,
    app: &App,
) {
    let Some(vp_rect) = crate::workspace::find_rect(tree, "scene_view") else {
        state.hovered_gizmo_axis = None;
        return;
    };
    if !vp_rect.contains(cursor[0], cursor[1]) {
        state.hovered_gizmo_axis = None;
        return;
    }
    let Some(e) = state.selected else {
        state.hovered_gizmo_axis = None;
        return;
    };
    if !handles_visible(state, app, e) || crate::timeline_panel::preview::current(state).is_some_and(|p| p.owner == e) {
        state.hovered_gizmo_axis = None;
        return;
    }
    let Some(origin) = gizmo_origin_for(state, app, e) else {
        state.hovered_gizmo_axis = None;
        return;
    };
    let basis = handle_basis(state, app, e);
    let ray = scene_ray(state, cursor, vp_rect);
    state.hovered_gizmo_axis = if uses_batch_move_2d(state) {
        batch_move::pick_2d(state, origin, vp_rect, cursor).map(|(axis, _)| axis)
    } else {
        pick_scene_handle(state, ray, origin, basis)
    };
}

/// Try to start a 3D Gizmo drag on left-click inside `scene_view`.
pub fn try_begin_gizmo_drag(
    cursor: [f32; 2],
    vp_rect: UiRect,
    state: &mut EditorState,
    app: &App,
) -> Option<GizmoDragState> {
    begin_gizmo_press(cursor, vp_rect, state, app)?.ok()
}

/// A blocked handle still owns the press. Never pass it through to picking behind the handle.
pub(crate) fn begin_gizmo_press(
    cursor: [f32; 2],
    vp_rect: UiRect,
    state: &mut EditorState,
    app: &App,
) -> Option<Result<GizmoDragState, &'static str>> {
    let e = state.selected?;
    if !handles_visible(state, app, e) { return None; }
    let initial = app.world.get::<LocalTransform>(e).copied()?;
    let origin = gizmo_origin_for(state, app, e)?;
    let batch_2d = uses_batch_move_2d(state);
    let basis_rot = if batch_2d { Quat::IDENTITY } else { handle_basis(state, app, e) };
    let ray = scene_ray(state, cursor, vp_rect);
    let handle_length = gizmo_scale_at(state, origin);
    let center = state.handle_pivot == HandlePivot::Center;
    let local = state.handle_space == HandleSpace::Local;
    let (axis, batch_plane_per_pixel) = if batch_2d {
        let (axis, scale) = batch_move::pick_2d(state, origin, vp_rect, cursor)?;
        (axis, Some(scale))
    } else {
        (pick_scene_handle(state, ray, origin, basis_rot)?, None)
    };
    state.hovered_gizmo_axis = None;
    let batch = if batch_2d {
        match batch_move::BatchMove::start(state, app, vp_rect) {
            Ok(batch) => Some(batch),
            Err(reason) => return Some(Err(reason)),
        }
    } else { None };
    let targets = if !batch_2d && state.multi_selected() {
        if state.scene_is_2d {
            for &entity in state.selected_entities() {
                if let Err(reason) = batch_move::validate_space(state, app, entity) { return Some(Err(reason)); }
            }
        }
        let moves = center || state.gizmo_mode == GizmoMode::Translate;
        let Some(targets) = targets::Targets::capture(state, app, moves) else {
            return Some(Err("Selection contains locked or invalid transforms."));
        };
        if state.scene_is_2d && !targets.planar_supported(state.gizmo_mode, axis, basis_rot) {
            return Some(Err("This drag would shear a selected transform. Check the parent scale or use uniform scale."));
        }
        Some(Box::new(targets))
    } else { None };
    if !initial.rotation_quat().is_normalized() || !initial.scale_vec().is_finite() || !initial.translation_vec().is_finite() {
        return Some(Err("Correct the invalid Transform values in the Inspector first."));
    }
    let local_anchor = local_anchor(state, app, e);
    if targets.is_none() && (state.gizmo_mode == GizmoMode::Translate || local_anchor != Vec3::ZERO)
        && crate::inspector_panel::prefab::prefab_ops::nested_placement_locked(app, e, "transform.translation")
    {
        return Some(Err("The nested Prefab root position is locked."));
    }
    let invalid_parent = "The parent transform is missing or singular.";
    let Some(parent_at_start) = drag_parent(&app.world, e) else { return Some(Err(invalid_parent)); };
    let parent = parent_at_start.map_or(Mat3::IDENTITY, |(_, world)| Mat3::from_mat4(world.to_mat4()));
    let determinant = parent.determinant();
    if determinant == 0.0 || !determinant.is_finite() { return Some(Err(invalid_parent)); }
    let world_to_parent = parent.inverse();
    if !world_to_parent.is_finite() { return Some(Err(invalid_parent)); }
    let (basis_rot, axis_dir) = if state.gizmo_mode == GizmoMode::Rotate && axis == GizmoAxis::All {
        let normal = (state.scene_camera_pose().0 - origin).try_normalize()?;
        (Quat::from_rotation_arc(Vec3::Z, normal), normal)
    } else {
        (basis_rot, (basis_rot * axis.unit()).try_normalize()?)
    };
    let rotation_axis_in_parent = if targets.is_none() && state.gizmo_mode == GizmoMode::Rotate {
        let Some(direction) = rotation_axis_in_parent(parent, world_to_parent, axis_dir) else {
            return Some(Err("This rotation would shear the object. Check the parent scale."));
        };
        direction
    } else { Vec3::ZERO };
    let scale_component = if targets.is_none() && state.gizmo_mode == GizmoMode::Scale && axis != GizmoAxis::All {
        let Some(index) = scale_component(parent, world_to_parent, initial.rotation_quat(), axis_dir) else {
            return Some(Err("This axis would shear the object. Use Local axes or uniform scale."));
        };
        Some(index)
    } else { None };
    let (start_param, _) = ray_line_closest(ray, origin, axis_dir);
    let screen_plane = (state.gizmo_mode == GizmoMode::Translate && axis == GizmoAxis::All).then(|| state.scene_camera_pose().1);
    let plane_normal = screen_plane.map(|rotation| rotation * Vec3::Z)
        .or_else(|| axis.plane_normal().map(|normal| (basis_rot * normal).normalize_or_zero()));
    let start_plane_hit = plane_normal.and_then(|normal| ray_plane_intersect(ray, origin, normal));
    let ring_radius = (!state.scene_is_2d && state.gizmo_mode == GizmoMode::Rotate)
        .then(|| gizmo_scale_at(state, origin) * me_render::gizmo::AXIS_RING_RADIUS);
    let start_angle = if state.gizmo_mode == GizmoMode::Rotate {
        let Some(angle) = compute_ring_angle(ray, origin, basis_rot, axis, ring_radius) else {
            return Some(Err("Cannot resolve the rotation ring at this pointer position."));
        };
        angle
    } else { 0.0 };
    state.hovered_gizmo_axis = Some(axis);
    Some(Ok(GizmoDragState {
        owner: e,
        started_in_play: state.is_playing,
        started_in_2d: state.scene_is_2d,
        preview: initial,
        axis,
        mode: state.gizmo_mode,
        origin,
        basis_rot,
        vp_rect,
        start_param,
        start_plane_hit,
        start_cursor_x: cursor[0],
        start_angle,
        ring_radius,
        initial,
        screen_plane,
        parent_at_start,
        world_to_parent,
        local_anchor,
        rotation_axis_in_parent,
        scale_component,
        batch,
        batch_plane_per_pixel,
        start_cursor_y: cursor[1],
        targets,
        handle_length,
        center,
        local,
        vertices: (state.scene_is_2d && state.snap_vertices && state.gizmo_mode == GizmoMode::Translate && matches!(axis, GizmoAxis::X | GizmoAxis::Y | GizmoAxis::XY | GizmoAxis::All))
            .then(|| vertex_snap::Vertices::capture(state, app, vp_rect, origin)).flatten().map(Box::new),
    }))
}

impl GizmoDragState {
    pub(crate) fn restore(&self, app: &mut App) {
        if let Some(targets) = &self.targets {
            targets.restore(app);
        } else if let Some(mut live) = app.world.get_mut::<LocalTransform>(self.owner) {
            *live = self.initial;
        }
    }
}

fn translate_delta(drag: &GizmoDragState, cursor: [f32; 2], force_snap: bool, state: &EditorState) -> Option<Vec3> {
    if let Some(vertices) = drag.vertices.as_ref().filter(|_| state.snap_vertices) {
        if let Some(delta) = translate_with(drag, cursor, state, |value| value)
            && let Some(snapped) = vertices.snap(state, drag, delta)
        { return Some(snapped); }
    }
    translate_with(drag, cursor, state, |value| state.snap_val(value, force_snap))
}

fn translate_with(drag: &GizmoDragState, cursor: [f32; 2], state: &EditorState, snap: impl Fn(f32) -> f32) -> Option<Vec3> {
    if let Some(per_pixel) = drag.batch_plane_per_pixel {
        let x = (cursor[0] - drag.start_cursor_x) * per_pixel.x;
        let y = (drag.start_cursor_y - cursor[1]) * per_pixel.y;
        return Some(Vec3::new(
            if drag.axis == GizmoAxis::Y { 0.0 } else { snap(x) },
            if drag.axis == GizmoAxis::X { 0.0 } else { snap(y) },
            0.0,
        ));
    }
    let ray = scene_ray(state, cursor, drag.vp_rect);
    let axis_dir = (drag.basis_rot * drag.axis.unit()).normalize_or_zero();
    let world_delta = if let Some(rotation) = drag.screen_plane {
        let (Some(start), Some(hit)) = (drag.start_plane_hit, ray_plane_intersect(ray, drag.origin, rotation * Vec3::Z)) else { return None; };
        let delta = rotation.conjugate() * (hit - start);
        rotation * Vec3::new(snap(delta.x), snap(delta.y), 0.0)
    } else if let Some(pn_local) = drag.axis.plane_normal() {
        let pn = (drag.basis_rot * pn_local).normalize_or_zero();
        let (Some(start_hit), Some(cur_hit)) = (drag.start_plane_hit, ray_plane_intersect(ray, drag.origin, pn)) else { return None; };
        let delta = drag.basis_rot.conjugate() * (cur_hit - start_hit);
        let snapped = Vec3::new(snap(delta.x), snap(delta.y), snap(delta.z));
        drag.basis_rot * (snapped * (Vec3::ONE - pn_local))
    } else {
        let (cur_param, _) = ray_line_closest(ray, drag.origin, axis_dir);
        let delta = snap(cur_param - drag.start_param);
        axis_dir * delta
    };
    world_delta.is_finite().then_some(world_delta)
}

/// Apply live drag delta to the selected entity's `LocalTransform` (atomic Undo committed on release).
pub fn apply_gizmo_drag(
    drag: &GizmoDragState,
    cursor: [f32; 2],
    force_snap: bool,
    state: &EditorState,
    app: &mut App,
) {
    let e = drag.owner;
    if drag.batch.is_some() { return; }
    if let Some(targets) = &drag.targets {
        if !targets.valid(state, app) || !cursor.into_iter().all(f32::is_finite) { return; }
        let ray = scene_ray(state, cursor, drag.vp_rect);
        let axis_dir = (drag.basis_rot * drag.axis.unit()).normalize_or_zero();
        match drag.mode {
            GizmoMode::View => {}
            GizmoMode::Translate => {
                let Some(delta) = translate_delta(drag, cursor, force_snap, state) else { return };
                targets.preview(app, |t| LocalTransform { translation: t.translate_world(delta), ..t.initial });
            }
            GizmoMode::Rotate => {
                let Some(current) = compute_ring_angle(ray, drag.origin, drag.basis_rot, drag.axis, drag.ring_radius) else { return };
                let delta = current - drag.start_angle;
                let angle = state.snap_angle_rad(delta.sin().atan2(delta.cos()), force_snap);
                let view_ring = drag.axis == GizmoAxis::All;
                let rotation = Quat::from_axis_angle(if view_ring { drag.basis_rot * Vec3::Z } else { axis_dir }, angle);
                targets.preview(app, |t| {
                    let mut next = t.initial;
                    if angle == 0.0 { return next; }
                    next.rotation = if drag.started_in_2d {
                        t.rotate_planar(angle)
                    } else if drag.local && !drag.center && !view_ring {
                        (t.initial.rotation_quat() * Quat::from_axis_angle(drag.axis.unit(), angle)).normalize().to_array()
                    } else { t.rotate_world(rotation) };
                    if drag.center {
                        let offset = t.position - drag.origin;
                        next.translation = t.translate_world(rotation * offset - offset);
                    }
                    next
                });
            }
            GizmoMode::Scale => {
                let delta = if drag.axis == GizmoAxis::All { (cursor[0] - drag.start_cursor_x) * 0.008 } else {
                    let (current, _) = ray_line_closest(ray, drag.origin, axis_dir);
                    (current - drag.start_param) / drag.handle_length
                };
                let factor = state.snap_val(delta, force_snap).clamp(-0.95, 19.0);
                let delta = factor * drag.axis.unit() * if drag.started_in_2d { Vec3::new(1.0, 1.0, 0.0) } else { Vec3::ONE };
                targets.preview(app, |t| {
                    let mut next = t.initial;
                    next.scale = if drag.started_in_2d { t.scale_planar(drag.axis, drag.basis_rot, factor) }
                        else { (t.initial.scale_vec() * (Vec3::ONE + delta)).to_array() };
                    if drag.center {
                        let offset = drag.basis_rot.inverse() * (t.position - drag.origin);
                        next.translation = t.translate_world(drag.basis_rot * (offset * delta));
                    }
                    next
                });
            }
        }
        return;
    }
    if state.selected != Some(e) || !state.scene_pickable(e) { return; }
    let ray = scene_ray(state, cursor, drag.vp_rect);
    let axis_dir = (drag.basis_rot * drag.axis.unit()).normalize_or_zero();
    let mut tr = drag.initial;

    match drag.mode {
        GizmoMode::View => return,
        GizmoMode::Translate => {
            let Some(world_delta) = translate_delta(drag, cursor, force_snap, state) else { return };
            // The visible center may be offset from the entity pivot, and the delta is in world space.
            let translation = Vec3::from_array(drag.initial.translation) + drag.world_to_parent * world_delta;
            if translation.is_finite() {
                tr.translation = translation.to_array();
            }
        }
        GizmoMode::Rotate => {
            let Some(angle) = compute_ring_angle(ray, drag.origin, drag.basis_rot, drag.axis, drag.ring_radius) else { return };
            let delta = angle - drag.start_angle;
            let angle = state.snap_angle_rad(delta.sin().atan2(delta.cos()), force_snap);
            if angle != 0.0 {
                let rotation = Quat::from_axis_angle(drag.rotation_axis_in_parent, angle);
                tr.rotation = (rotation * drag.initial.rotation_quat()).normalize().to_array();
            }
        }
        GizmoMode::Scale => {
            if let Some(index) = drag.scale_component {
                let (cur_param, _) = ray_line_closest(ray, drag.origin, axis_dir);
                let delta = state.snap_val(cur_param - drag.start_param, force_snap);
                let original = drag.initial.scale[index];
                let magnitude = (original.abs() + delta).max(original.abs().min(0.05));
                tr.scale[index] = magnitude.copysign(original);
            } else {
                let delta = state.snap_val((cursor[0] - drag.start_cursor_x) * 0.008, force_snap);
                let factor = (1.0 + delta).clamp(0.05, 20.0);
                tr.scale = (drag.initial.scale_vec() * factor).to_array();
            }
        }
    }

    if matches!(drag.mode, GizmoMode::Rotate | GizmoMode::Scale) && drag.local_anchor != Vec3::ZERO {
        // The anchor's old and new positions are both in parent space, even under nonuniform scale.
        let offset = |t: LocalTransform| t.rotation_quat() * (t.scale_vec() * drag.local_anchor);
        tr.translation = (drag.initial.translation_vec() + (offset(drag.initial) - offset(tr))).to_array();
    }
    if tr.translation_vec().is_finite() && tr.scale_vec().is_finite() && tr.rotation_quat().is_finite()
        && let Some(mut live) = app.world.get_mut::<LocalTransform>(e)
    {
        *live = tr;
    }
}

impl crate::controls::EditorInputController {
    pub(crate) fn move_gizmo_to_cursor(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        use crate::controls::ActiveDrag;
        let Some(ActiveDrag::Gizmo(drag)) = self.active_drag.as_mut() else { return false; };
        if !drag.current_target(state, app) {
            self.finish_gizmo_drag(state, app, false);
        } else if state.code.debugger.paused.is_none() && drag.batch.is_some() {
            if let Some(delta) = translate_delta(drag, self.cursor_px, self.modifiers.control_key(), state)
                && let Some(batch) = drag.batch.as_mut()
                && !batch.preview(&mut app.world, delta)
            {
                self.finish_gizmo_drag(state, app, false);
                state.status_message = "The selection cannot represent that move in its parent coordinate spaces.".into();
            }
        } else if state.code.debugger.paused.is_none() {
            apply_gizmo_drag(drag, self.cursor_px, self.modifiers.control_key(), state, app);
            if let Some(live) = app.world.get::<LocalTransform>(drag.owner) { drag.preview = *live; }
        }
        true
    }

    pub(crate) fn update_gizmo_modifiers(&mut self, modifiers: winit::keyboard::ModifiersState, state: &mut EditorState, app: &mut App) {
        let changed = self.modifiers.control_key() != modifiers.control_key();
        self.modifiers = modifiers;
        if changed && self.updates_gizmo_at_release() { self.move_gizmo_to_cursor(state, app); }
    }

    pub(crate) fn center_handle_dragging(&self) -> bool {
        matches!(self.active_drag.as_ref(), Some(crate::controls::ActiveDrag::Gizmo(drag)) if drag.axis == GizmoAxis::All && !drag.started_in_2d)
    }

    pub(crate) fn updates_gizmo_at_release(&self) -> bool {
        self.center_handle_dragging() || matches!(self.active_drag.as_ref(), Some(crate::controls::ActiveDrag::Gizmo(drag)) if drag.batch.is_some() || drag.targets.is_some() && drag.started_in_2d || drag.mode == GizmoMode::Rotate && !drag.started_in_2d)
    }

    /// Commit transforms owned by this drag and leave independently edited targets intact.
    pub(crate) fn finish_gizmo_drag(&mut self, state: &mut EditorState, app: &mut App, commit: bool) {
        use crate::controls::ActiveDrag;
        if !matches!(self.active_drag, Some(ActiveDrag::Gizmo(_))) { return; }
        let Some(ActiveDrag::Gizmo(drag)) = self.active_drag.take() else { return; };
        let same_mode = drag.started_in_play == state.is_playing;
        let valid = drag.current_target(state, app) && state.code.debugger.paused.is_none();
        let (owner, initial, preview) = (drag.owner, drag.initial, drag.preview);
        state.hovered_gizmo_axis = None;
        if let Some(batch) = drag.batch {
            batch.finish(state, app, commit && valid);
            return;
        }
        if let Some(targets) = drag.targets {
            if commit && valid {
                targets.finish(state, app);
            } else {
                targets.restore(app);
                state.sync_after_scene_edit(app);
            }
            return;
        }
        if !same_mode || initial == preview || app.world.get::<LocalTransform>(owner) != Some(&preview) { return; }
        if commit && valid {
            crate::controls_ctx::commit_transform_drag(state, app, initial, "gizmo_transform");
        } else if let Some(mut live) = app.world.get_mut::<LocalTransform>(owner) {
            *live = initial;
            drop(live);
            state.sync_after_scene_edit(app);
        }
    }
}

impl GizmoDragState {
    fn current_target(&self, state: &EditorState, app: &App) -> bool {
        if let Some(batch) = &self.batch {
            return self.started_in_2d == state.scene_is_2d && batch.current(state, app, self.vp_rect);
        }
        if let Some(targets) = &self.targets {
            return self.started_in_2d == state.scene_is_2d && self.mode == state.gizmo_mode && targets.valid(state, app);
        }
        !state.multi_selected() && self.started_in_play == state.is_playing && self.started_in_2d == state.scene_is_2d
            && state.selected == Some(self.owner) && visible_owner(state, app, self.owner)
            && app.world.get::<LocalTransform>(self.owner) == Some(&self.preview)
            && drag_parent(&app.world, self.owner) == Some(self.parent_at_start)
    }
}

fn compute_ring_angle(
    ray: me_ecs::spatial_bvh::Ray3,
    origin: Vec3,
    basis_rot: Quat,
    axis: GizmoAxis,
    radius: Option<f32>,
) -> Option<f32> {
    // The view ring uses +Z of the basis frozen at mouse-down.
    let axis = if axis == GizmoAxis::All { GizmoAxis::Z } else { axis };
    let normal = (basis_rot * axis.unit()).normalize_or_zero();
    let (u, v) = match axis {
        GizmoAxis::X => (basis_rot * Vec3::Y, basis_rot * Vec3::Z),
        GizmoAxis::Y => (basis_rot * Vec3::Z, basis_rot * Vec3::X),
        GizmoAxis::Z => (basis_rot * Vec3::X, basis_rot * Vec3::Y),
        _ => return None,
    };
    let d = match radius {
        Some(radius) => me_render::gizmo::rotation_ring_direction(ray, origin, normal, radius)?,
        None => (ray_plane_intersect(ray, origin, normal)? - origin).try_normalize()?,
    };
    Some(d.dot(v).atan2(d.dot(u)))
}

#[cfg(test)]
mod transform_tests;
#[cfg(test)]
mod ring_input_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::{ParentEntity, WorldTransform};
    use me_app::CorePlugin;
    use me_render::{MeshMetadata, MeshRenderer};

    pub(super) const VIEWPORT: UiRect = UiRect { x: 30.0, y: 70.0, width: 1280.0, height: 720.0 };

    pub(super) fn cursor_for(state: &EditorState, point: Vec3) -> [f32; 2] {
        let cam = state.build_scene_camera(VIEWPORT.width / VIEWPORT.height);
        let ndc = (cam.proj * cam.view).project_point3(point);
        [VIEWPORT.x + (1.0 + ndc.x) * 0.5 * VIEWPORT.width, VIEWPORT.y + (1.0 - ndc.y) * 0.5 * VIEWPORT.height]
    }

    fn point_on_handle(state: &mut EditorState, axis: GizmoAxis, origin: Vec3, basis: Quat) -> Vec3 {
        state.cam_target = origin;
        for yaw in [0.72, -0.72, 2.3, -2.3] {
            state.cam_yaw = yaw;
            state.cam_pitch = -0.55;
            let scale = gizmo_scale_at(state, origin);
            let offset = match axis.plane_normal() {
                Some(normal) => (Vec3::ONE - normal) * 0.33,
                None => axis.unit() * 0.90,
            };
            let point = origin + basis * offset * scale;
            let ray = scene_ray(state, cursor_for(state, point), VIEWPORT);
            if pick_gizmo_axis(ray, GizmoMode::Translate, origin, basis, scale) == Some(axis) {
                return point;
            }
        }
        panic!("Could not pick the {axis:?} translation handle");
    }

    pub(super) fn assert_vec(actual: Vec3, expected: Vec3, axis: GizmoAxis) {
        assert!(actual.abs_diff_eq(expected, 0.002), "{axis:?}: expected {expected:?}, got {actual:?}");
    }

    pub(super) fn register_mesh(state: &mut EditorState, mesh_id: u32, center: Vec3) {
        state.mesh_registry_snapshot.push(MeshMetadata {
            mesh_id,
            name: "Bistro Vespa".into(),
            source_path: None,
            is_builtin: false,
            vertex_count: 0,
            triangle_count: 0,
            submesh_count: 0,
            vertex_stride: 0,
            skin_vertex_stride: 0,
            skin_bounds: None,
            vram_bytes: 0,
            aabb_min: (center - Vec3::ONE).to_array(),
            aabb_max: (center + Vec3::ONE).to_array(),
            sphere_center: center.to_array(),
            sphere_radius: 1.0,
        });
    }

    #[test]
    fn translate_bistro_offset_mesh_on_all_axes_and_planes() {
        let center = Vec3::new(-15.878, 0.89, 12.515);
        for (parented, local_space) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut app = App::new();
            app.add_plugin(CorePlugin);
            let local_rotation = Quat::from_rotation_y(0.31);
            let initial = LocalTransform { translation: if parented { [1.0, 2.0, 3.0] } else { [0.0; 3] }, rotation: local_rotation.to_array(), ..LocalTransform::IDENTITY };
            let child = app.world.spawn((initial, WorldTransform::IDENTITY, MeshRenderer::default())).id();
            let mut parent_rotation = Quat::IDENTITY;
            if parented {
                let grand = LocalTransform { translation: [9.0, -4.0, 8.0], rotation: Quat::from_rotation_z(0.48).to_array(), scale: [2.0, 0.7, 1.3], ..LocalTransform::IDENTITY };
                let parent = LocalTransform { translation: [-2.0, 3.0, 6.0], rotation: Quat::from_rotation_x(-0.4).to_array(), scale: [0.9, 1.6, 0.5], ..LocalTransform::IDENTITY };
                parent_rotation = Quat::from_array(grand.rotation) * Quat::from_array(parent.rotation);
                let grand_id = app.world.spawn((grand, WorldTransform::IDENTITY)).id();
                let parent_id = app.world.spawn((parent, WorldTransform::IDENTITY, ParentEntity(grand_id))).id();
                app.world.entity_mut(child).insert(ParentEntity(parent_id));
            }
            app.tick_edit_only();
            let mut state = EditorState::default();
            state.selected = Some(child);
            state.gizmo_mode = GizmoMode::Translate;
            state.handle_pivot = HandlePivot::Center;
            state.handle_space = if local_space { HandleSpace::Local } else { HandleSpace::Global };
            state.snap_enabled = false;
            state.snap_increment = 0.5;
            register_mesh(&mut state, app.world.get::<MeshRenderer>(child).unwrap().mesh_id, center);
            let original_world = *app.world.get::<WorldTransform>(child).unwrap();
            let origin = original_world.to_mat4().transform_point3(center);
            let basis = if local_space { (parent_rotation * local_rotation).normalize() } else { Quat::IDENTITY };
            assert!(state.gizmo_basis_rotation(&app, child).abs_diff_eq(basis, 0.0001));
            for axis in [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z, GizmoAxis::XY, GizmoAxis::XZ, GizmoAxis::YZ] {
                let start = point_on_handle(&mut state, axis, origin, basis);
                let cursor = cursor_for(&state, start);
                let drag = try_begin_gizmo_drag(cursor, VIEWPORT, &mut state, &app).expect("translation handle");
                assert_eq!(drag.axis, axis);
                assert_vec(drag.origin, origin, axis);
                apply_gizmo_drag(&drag, cursor, false, &state, &mut app);
                assert_vec(Vec3::from_array(app.world.get::<LocalTransform>(child).unwrap().translation), Vec3::from_array(initial.translation), axis);

                let mask = axis.plane_normal().map_or_else(|| axis.unit(), |normal| Vec3::ONE - normal);
                let delta = Vec3::new(0.43, -0.79, 1.24) * mask;
                let end = cursor_for(&state, start + basis * delta);
                for snap in [false, true] {
                    apply_gizmo_drag(&drag, end, snap, &state, &mut app);
                    app.tick_edit_only();
                    let observed = app.world.get::<WorldTransform>(child).unwrap().translation() - original_world.translation();
                    let expected = if snap { Vec3::new(0.5, -1.0, 1.0) * mask } else { delta };
                    assert_vec(observed, basis * expected, axis);
                }
                *app.world.get_mut::<LocalTransform>(child).unwrap() = initial;
                app.tick_edit_only();
            }
        }
    }

    #[test]
    fn rotation_rings_follow_positive_right_handed_axes() {
        for (axis, start, end) in [
            (GizmoAxis::X, Vec3::Y, Vec3::Z),
            (GizmoAxis::Y, Vec3::Z, Vec3::X),
            (GizmoAxis::Z, Vec3::X, Vec3::Y),
        ] {
            let normal = axis.unit();
            let angle = |point: Vec3| compute_ring_angle(
                me_ecs::spatial_bvh::Ray3 { origin: point + normal * 4.0, direction: -normal },
                Vec3::ZERO, Quat::IDENTITY, axis, Some(1.0),
            ).unwrap();
            let rotation = Quat::from_axis_angle(normal, angle(end) - angle(start));
            assert_vec(rotation * start, end, axis);
        }
    }

    fn begin_live_preview() -> (App, EditorState, crate::controls::EditorInputController, me_ecs::Entity) {
        let mut app = crate::build_editor_app(true);
        let owner = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        app.tick_edit_only();
        let mut state = EditorState::default();
        state.selected = Some(owner);
        state.focus_panel = crate::state::FocusPanel::Scene;
        state.gizmo_mode = GizmoMode::Translate;
        state.show_gizmos = true;
        state.scene_is_2d = false;
        state.scene_is_iso = false;
        state.snap_enabled = false;
        let start = point_on_handle(&mut state, GizmoAxis::X, Vec3::ZERO, Quat::IDENTITY);
        let cursor = cursor_for(&state, start);
        let drag = try_begin_gizmo_drag(cursor, VIEWPORT, &mut state, &app).unwrap();
        let mut controls = crate::controls::EditorInputController::default();
        controls.active_drag = Some(crate::controls::ActiveDrag::Gizmo(drag));
        let [x, y] = cursor_for(&state, start + Vec3::X);
        controls.handle_cursor_moved(x, y, None, &mut state, &mut app);
        assert_vec(Vec3::from_array(app.world.get::<LocalTransform>(owner).unwrap().translation), Vec3::X, GizmoAxis::X);
        (app, state, controls, owner)
    }

    #[test]
    fn scene_transform_handle_is_pickable_with_auxiliary_gizmos_hidden() {
        let mut app = crate::build_editor_app(true);
        let owner = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        app.tick_edit_only();
        let mut state = EditorState::default();
        state.selected = Some(owner);
        state.show_gizmos = false;
        let point = point_on_handle(&mut state, GizmoAxis::X, Vec3::ZERO, Quat::IDENTITY);
        let config = crate::viewport_scene::overlay_cfg(&app, &state);
        assert!(!config.show_gizmos);
        assert_eq!(config.gizmo_origin, Some(Vec3::ZERO));
        let cursor = cursor_for(&state, point);
        assert_eq!(begin_gizmo_press(cursor, VIEWPORT, &mut state, &app).unwrap().unwrap().axis, GizmoAxis::X);
        state.gizmo_mode = GizmoMode::View;
        assert!(begin_gizmo_press(cursor, VIEWPORT, &mut state, &app).is_none());
    }

    #[test]
    fn hidden_mesh_mid_drag_releases_the_handle_and_restores_the_preview() {
        let (mut app, mut state, mut controls, owner) = begin_live_preview();
        app.world.entity_mut(owner).insert(MeshRenderer { enabled: false, ..Default::default() });
        controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Released,
            &UiTree::new(), &mut state, &mut app, None);
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
        assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    }

    #[test]
    fn scene_target_hidden_or_locked_gizmo_cannot_start_continue_or_commit() {
        for hidden in [true, false] {
            let (mut app, mut state, mut controls, owner) = begin_live_preview();
            app.world.entity_mut(owner).insert(me_render::MeshRenderer::default());
            if hidden { state.hidden_entities.insert(owner.to_bits()); }
            else { state.locked_entities.insert(owner.to_bits()); }
            let overlay = crate::viewport_scene::overlay_cfg(&app, &state);
            assert!(overlay.gizmo_origin.is_none() && overlay.selection_model.is_none() && overlay.selection_aabb.is_none());
            if hidden { controls.handle_cursor_moved(100.0, 122.0, None, &mut state, &mut app); }
            controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Released,
                &UiTree::new(), &mut state, &mut app, None);
            assert_eq!(app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
            assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
            let start = point_on_handle(&mut state, GizmoAxis::X, Vec3::ZERO, Quat::IDENTITY);
            let cursor = cursor_for(&state, start);
            assert!(begin_gizmo_press(cursor, VIEWPORT, &mut state, &app).is_none());
        }
    }

    #[test]
    fn selection_change_restores_the_drag_owner_only() {
        let (mut app, mut state, mut controls, owner) = begin_live_preview();
        let other_initial = LocalTransform { translation: [8.0, 5.0, 2.0], ..LocalTransform::IDENTITY };
        let other = app.world.spawn((other_initial, WorldTransform::IDENTITY)).id();
        state.selected = Some(other);
        controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Released,
            &UiTree::new(), &mut state, &mut app, None);
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
        assert_eq!(app.world.get::<LocalTransform>(other), Some(&other_initial));
        assert!(controls.active_drag.is_none());
    }

    #[test]
    fn escape_blur_and_duplicate_never_keep_an_uncommitted_preview() {
        use winit::keyboard::{KeyCode, ModifiersState};
        for key in [Some(KeyCode::Escape), None, Some(KeyCode::KeyD)] {
            let (mut app, mut state, mut controls, owner) = begin_live_preview();
            if key == Some(KeyCode::KeyD) { controls.modifiers = ModifiersState::CONTROL; }
            if let Some(code) = key {
                controls.route_key(crate::keyboard::EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None },
                    &mut state, &mut app, None);
            } else {
                controls.handle_window_focus_lost(&mut state, &mut app);
            }
            assert!(controls.active_drag.is_none());
            assert_eq!(app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
            if key == Some(KeyCode::KeyD) {
                let copy = state.selected.unwrap();
                assert_ne!(copy, owner);
                assert_eq!(app.world.get::<LocalTransform>(copy), Some(&LocalTransform::IDENTITY));
            }
        }
    }

    #[test]
    fn external_transform_edit_wins_over_a_stale_preview() {
        let (mut app, mut state, mut controls, owner) = begin_live_preview();
        let external = LocalTransform { translation: [99.0, 1.0, 0.0], ..LocalTransform::IDENTITY };
        *app.world.get_mut::<LocalTransform>(owner).unwrap() = external;
        controls.handle_cursor_moved(22.0, 16.0, None, &mut state, &mut app);
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&external));
        assert!(controls.active_drag.is_none());
    }

    #[test]
    fn gizmo_release_commits_one_reversible_transform() {
        let (mut app, mut state, mut controls, owner) = begin_live_preview();
        let preview = *app.world.get::<LocalTransform>(owner).unwrap();
        controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Released,
            &UiTree::new(), &mut state, &mut app, None);
        assert!(controls.active_drag.is_none());
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&preview));
        assert!(state.undo(&mut app).is_some());
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&LocalTransform::IDENTITY));
        assert!(state.redo(&mut app).is_some());
        assert_eq!(app.world.get::<LocalTransform>(owner), Some(&preview));
    }

    #[test]
    fn translate_refuses_a_singular_parent() {
        let mut app = App::new();
        app.add_plugin(CorePlugin);
        let parent = LocalTransform { scale: [0.0, 1.0, 1.0], ..LocalTransform::IDENTITY };
        let parent_id = app.world.spawn((parent, WorldTransform::IDENTITY)).id();
        let child = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, ParentEntity(parent_id))).id();
        app.tick_edit_only();
        let mut state = EditorState::default();
        state.selected = Some(child);
        state.gizmo_mode = GizmoMode::Translate;
        let start = point_on_handle(&mut state, GizmoAxis::Y, Vec3::ZERO, Quat::IDENTITY);
        let cursor = cursor_for(&state, start);
        assert!(try_begin_gizmo_drag(cursor, VIEWPORT, &mut state, &app).is_none());
    }
}
