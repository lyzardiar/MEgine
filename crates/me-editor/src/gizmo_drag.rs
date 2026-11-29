//! Interactive 3D Transform Gizmo hover, axis-drag projection (Translate / Rotate / Scale),
//! Local/Global basis handling, and Grid Snapping for the Scene View.

use crate::state::EditorState;
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::LocalTransform;
use me_render::{
    pick_gizmo_axis, ray_line_closest, ray_plane_intersect, screen_to_world_ray, GizmoAxis,
    GizmoMode,
};
use me_ui::{UiRect, UiTree};

#[derive(Clone, Debug)]
pub struct GizmoDragState {
    pub axis: GizmoAxis,
    pub mode: GizmoMode,
    pub origin: Vec3,
    pub basis_rot: Quat,
    pub vp_rect: UiRect,
    pub start_param: f32,
    pub start_plane_hit: Option<Vec3>,
    pub start_cursor_x: f32,
    pub start_angle: f32,
    pub initial: LocalTransform,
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
    let (cam_pos, _) = state.scene_camera_pose();
    let dist = (origin - cam_pos).length().max(0.5);
    let fov_factor = (state.scene_cam_fov.clamp(20.0, 120.0).to_radians() * 0.5).tan();
    (dist * fov_factor * 0.28).clamp(0.25, 32.0)
}

/// Resolve the world-space 3D Gizmo origin for `e`: respects `HandlePivot::Center`, and also snaps
/// baked-world meshes (e.g. ORCA Bistro/SunTemple GLBs whose `LocalTransform` is at origin while
/// their geometry sits far away) to their real mesh bounding center!
pub fn gizmo_origin_for(state: &EditorState, app: &App, e: me_ecs::Entity) -> Option<Vec3> {
    let wt = app.world.get::<me_ecs::WorldTransform>(e)?;
    if let Some(mr) = app.world.get::<me_render::MeshRenderer>(e)
        && let Some(meta) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mr.mesh_id)
    {
        let local_center = Vec3::from_array(meta.local_center());
        if state.handle_pivot == crate::state::HandlePivot::Center || local_center.length() > 0.75 {
            return Some(wt.to_mat4().transform_point3(local_center));
        }
    }
    Some(wt.translation())
}

/// Update `state.hovered_gizmo_axis` when moving the cursor over `scene_view`.
pub fn update_gizmo_hover(
    tree: &UiTree,
    cursor: [f32; 2],
    state: &mut EditorState,
    app: &App,
) {
    if !state.show_gizmos || state.gizmo_mode == GizmoMode::View {
        state.hovered_gizmo_axis = None;
        return;
    }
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
    let Some(origin) = gizmo_origin_for(state, app, e) else {
        state.hovered_gizmo_axis = None;
        return;
    };
    let basis = state.gizmo_basis_rotation(app, e);
    let ray = scene_ray(state, cursor, vp_rect);
    state.hovered_gizmo_axis = pick_gizmo_axis(ray, state.gizmo_mode, origin, basis, gizmo_scale_at(state, origin));
}

/// Try to start a 3D Gizmo drag on left-click inside `scene_view`.
pub fn try_begin_gizmo_drag(
    cursor: [f32; 2],
    vp_rect: UiRect,
    state: &mut EditorState,
    app: &App,
) -> Option<GizmoDragState> {
    if !state.show_gizmos || state.gizmo_mode == GizmoMode::View {
        return None;
    }
    let e = state.selected?;
    let initial = app.world.get::<LocalTransform>(e).copied()?;
    let origin = gizmo_origin_for(state, app, e).unwrap_or_else(|| Vec3::from_array(initial.translation));
    let basis_rot = state.gizmo_basis_rotation(app, e);
    let ray = scene_ray(state, cursor, vp_rect);
    let axis = pick_gizmo_axis(ray, state.gizmo_mode, origin, basis_rot, gizmo_scale_at(state, origin))?;
    state.hovered_gizmo_axis = Some(axis);
    let axis_dir = (basis_rot * axis.unit()).normalize_or_zero();
    let (start_param, _) = ray_line_closest(ray, origin, axis_dir);
    let start_plane_hit = axis
        .plane_normal()
        .and_then(|pn| ray_plane_intersect(ray, origin, (basis_rot * pn).normalize_or_zero()));
    let start_angle = compute_ring_angle(ray, origin, basis_rot, axis).unwrap_or(0.0);
    Some(GizmoDragState {
        axis,
        mode: state.gizmo_mode,
        origin,
        basis_rot,
        vp_rect,
        start_param,
        start_plane_hit,
        start_cursor_x: cursor[0],
        start_angle,
        initial,
    })
}

/// Apply live drag delta to the selected entity's `LocalTransform` (atomic Undo committed on release).
pub fn apply_gizmo_drag(
    drag: &GizmoDragState,
    cursor: [f32; 2],
    force_snap: bool,
    state: &EditorState,
    app: &mut App,
) {
    let Some(e) = state.selected else { return };
    let ray = scene_ray(state, cursor, drag.vp_rect);
    let axis_dir = (drag.basis_rot * drag.axis.unit()).normalize_or_zero();
    let Some(mut tr) = app.world.get_mut::<LocalTransform>(e) else { return };
    *tr = drag.initial;

    match drag.mode {
        GizmoMode::View => {}
        GizmoMode::Translate => {
            if let (Some(pn_local), Some(start_hit)) = (drag.axis.plane_normal(), drag.start_plane_hit) {
                let pn = (drag.basis_rot * pn_local).normalize_or_zero();
                if let Some(cur_hit) = ray_plane_intersect(ray, drag.origin, pn) {
                    let delta = cur_hit - start_hit;
                    let snapped = Vec3::new(
                        state.snap_val(delta.x, force_snap),
                        state.snap_val(delta.y, force_snap),
                        state.snap_val(delta.z, force_snap),
                    );
                    tr.translation = (drag.origin + snapped).to_array();
                }
            } else {
                let (cur_param, _) = ray_line_closest(ray, drag.origin, axis_dir);
                let delta = state.snap_val(cur_param - drag.start_param, force_snap);
                tr.translation = (drag.origin + axis_dir * delta).to_array();
            }
        }
        GizmoMode::Rotate => {
            if let Some(cur_angle) = compute_ring_angle(ray, drag.origin, drag.basis_rot, drag.axis) {
                let d_angle = state.snap_angle_rad(cur_angle - drag.start_angle, force_snap);
                let init_q = Quat::from_array(drag.initial.rotation).normalize();
                let delta_q = Quat::from_axis_angle(axis_dir, d_angle);
                tr.rotation = (delta_q * init_q).normalize().to_array();
            }
        }
        GizmoMode::Scale => {
            if drag.axis == GizmoAxis::All {
                let factor = (1.0 + (cursor[0] - drag.start_cursor_x) * 0.008).clamp(0.05, 20.0);
                tr.scale = [
                    (drag.initial.scale[0] * factor).max(0.05),
                    (drag.initial.scale[1] * factor).max(0.05),
                    (drag.initial.scale[2] * factor).max(0.05),
                ];
            } else {
                let (cur_param, _) = ray_line_closest(ray, drag.origin, axis_dir);
                let delta = state.snap_val(cur_param - drag.start_param, force_snap);
                let idx = match drag.axis {
                    GizmoAxis::X => 0,
                    GizmoAxis::Y => 1,
                    GizmoAxis::Z => 2,
                    _ => 0,
                };
                tr.scale[idx] = (drag.initial.scale[idx] + delta).max(0.05);
            }
        }
    }
}

fn compute_ring_angle(
    ray: me_ecs::spatial_bvh::Ray3,
    origin: Vec3,
    basis_rot: Quat,
    axis: GizmoAxis,
) -> Option<f32> {
    let normal = (basis_rot * axis.unit()).normalize_or_zero();
    let (u, v) = match axis {
        GizmoAxis::X => (basis_rot * Vec3::Y, basis_rot * Vec3::Z),
        GizmoAxis::Y => (basis_rot * Vec3::X, basis_rot * Vec3::Z),
        GizmoAxis::Z => (basis_rot * Vec3::X, basis_rot * Vec3::Y),
        _ => return None,
    };
    let hit = ray_plane_intersect(ray, origin, normal)?;
    let d = hit - origin;
    Some(d.dot(v).atan2(d.dot(u)))
}
