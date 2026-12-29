//! Independent Scene View camera (Perspective / Iso / 2D), Gizmo basis space & Grid Snapping helpers.

pub(crate) mod bounds;
use crate::state::{EditorState, HandleSpace};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_render::ExtractedCamera;
use std::f32::consts::{FRAC_PI_2, PI};

use me_base::{Mat3, Mat4};
use me_ecs::{World, WorldTransform};

mod target;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod navigation_tests;

const ORTHO_DISTANCE_SCALE: f32 = 0.45;
const ORTHO_MIN_HALF_HEIGHT: f32 = 0.5;
const SCENE_ZOOM_FAR: f32 = 300.0;
const FREE_PITCH_LIMIT: f32 = 1.46;

pub(crate) const DEFAULT_TARGET: Vec3 = Vec3::new(-0.3, 0.7, 0.0);
pub(crate) const DEFAULT_ANGLES: (f32, f32) = (0.30, -0.32);
pub(crate) const DEFAULT_DISTANCE: f32 = 5.8;
pub(crate) const DEFAULT_FOV: f32 = 55.0;

#[derive(Clone, Copy)]
pub(crate) struct SceneAxisView {
    pub button: &'static str,
    pub label: &'static str,
    pub back: Vec3,
    up: Vec3,
    yaw: f32,
    pitch: f32,
}

// These are the camera sides, so their look directions are the opposite vectors.
pub(crate) const SCENE_AXIS_VIEWS: [SceneAxisView; 6] = [
    SceneAxisView { button: "CamPreset_X", label: "+X", back: Vec3::X, up: Vec3::Y, yaw: FRAC_PI_2, pitch: 0.0 },
    SceneAxisView { button: "CamPreset_Y", label: "+Y", back: Vec3::Y, up: Vec3::NEG_Z, yaw: 0.0, pitch: -FRAC_PI_2 },
    SceneAxisView { button: "CamPreset_Z", label: "+Z", back: Vec3::Z, up: Vec3::Y, yaw: 0.0, pitch: 0.0 },
    SceneAxisView { button: "CamPreset_NegX", label: "-X", back: Vec3::NEG_X, up: Vec3::Y, yaw: -FRAC_PI_2, pitch: 0.0 },
    SceneAxisView { button: "CamPreset_NegY", label: "-Y", back: Vec3::NEG_Y, up: Vec3::Z, yaw: 0.0, pitch: FRAC_PI_2 },
    SceneAxisView { button: "CamPreset_NegZ", label: "-Z", back: Vec3::NEG_Z, up: Vec3::Y, yaw: PI, pitch: 0.0 },
];

impl EditorState {
    /// Kept as a no-op hook: the Scene View uses an independent editor camera (`build_scene_camera`)
    /// so `MainCamera` in the scene stays untouched for the `Game` viewport (Unity behaviour).
    pub fn apply_camera_to_world(&self, _app: &mut App) {}

    /// World-space position & rotation of the independent editor Scene View camera.
    pub fn scene_camera_pose(&self) -> (Vec3, Quat) {
        if self.scene_is_2d {
            let pos = Vec3::new(
                self.cam_target.x,
                self.cam_target.y,
                self.cam_target.z + self.cam_distance.max(1.0),
            );
            return (pos, Quat::IDENTITY);
        }
        let rot = self.scene_camera_rotation();
        let back = self.scene_axis_view().map_or_else(|| rot * Vec3::Z, |axis| axis.back);
        let pos = self.cam_target + back * self.cam_distance.max(0.5);
        (pos, rot)
    }

    pub(crate) fn scene_axis_view(&self) -> Option<SceneAxisView> {
        if self.scene_is_2d { return None; }
        SCENE_AXIS_VIEWS.into_iter().find(|axis| self.cam_yaw == axis.yaw && self.cam_pitch == axis.pitch)
    }

    pub(crate) fn scene_camera_rotation(&self) -> Quat {
        // Ordinary free orbit retains its existing pitch limit. A drag starting
        // at a pole can leave it smoothly through the higher angles.
        let pitch = if self.cam_pitch.abs() > FREE_PITCH_LIMIT { self.cam_pitch.clamp(-FRAC_PI_2, FRAC_PI_2) }
            else { self.cam_pitch.clamp(-1.45, 1.45) };
        Quat::from_rotation_y(self.cam_yaw) * Quat::from_rotation_x(pitch)
    }

    pub(crate) fn rotate_scene_camera(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        if dx == 0.0 && dy == 0.0 { return; }
        let limit = if self.cam_pitch.abs() > FREE_PITCH_LIMIT { FRAC_PI_2 - 0.0001 } else { FREE_PITCH_LIMIT };
        self.cam_yaw -= dx * sensitivity;
        self.cam_pitch = (self.cam_pitch - dy * sensitivity).clamp(-limit, limit);
    }

    /// Build the independent `ExtractedCamera` for the Scene View (Perspective or Iso/2D).
    pub fn build_scene_camera(&self, aspect: f32) -> ExtractedCamera {
        let (pos, rot) = self.scene_camera_pose();
        let axis = self.scene_axis_view();
        // Form a snapped view at the origin first. Adding a unit forward to a
        // far-away eye can round back to the eye before look_at sees it.
        let (origin, forward, up) = axis.map_or_else(
            || (pos, (rot * Vec3::NEG_Z).normalize_or_zero(), (rot * Vec3::Y).normalize_or_zero()),
            |axis| (Vec3::ZERO, -axis.back, axis.up),
        );
        let mut camera = if self.scene_is_iso || self.scene_is_2d {
            let half_height = self.scene_ortho_half_height();
            let mut camera = ExtractedCamera::from_pose_ortho(origin, forward, up, half_height, aspect);
            let measured_aspect = if self.scene_is_2d && aspect.is_finite() && aspect > 0.0 { aspect } else { aspect.clamp(0.25, 4.0) };
            if self.cam_distance * 3.0 > 500.0 || !(0.25..=4.0).contains(&measured_aspect) {
                let half_width = half_height * measured_aspect;
                camera.proj = glam::camera::rh::proj::directx::orthographic(
                    -half_width, half_width, -half_height, half_height, -200.0, (self.cam_distance * 3.0).max(500.0),
                );
            }
            camera
        } else {
            ExtractedCamera::from_pose_perspective(origin, forward, up, self.scene_cam_fov, aspect, 0.08, (self.cam_distance * 3.0).max(600.0))
        };
        if axis.is_some() {
            camera.view = camera.view * Mat4::from_translation(-pos);
            camera.position = pos;
        }
        camera
    }

    fn scene_ortho_half_height(&self) -> f32 {
        (self.cam_distance * ORTHO_DISTANCE_SCALE).max(ORTHO_MIN_HALF_HEIGHT)
    }

    pub(crate) fn pan_scene(&mut self, [dx, dy]: [f32; 2], viewport_height: f32) {
        if self.scene_is_2d {
            if viewport_height <= 0.0 || !viewport_height.is_finite() { return; }
            let world_per_pixel = 2.0 * self.scene_ortho_half_height() / viewport_height;
            self.cam_target += Vec3::new(-dx, dy, 0.0) * world_per_pixel;
        } else {
            let (_, rotation) = self.scene_camera_pose();
            let speed = (self.cam_distance * 0.0016).max(0.004);
            self.cam_target += (-(rotation * Vec3::X) * dx + (rotation * Vec3::Y) * dy) * speed;
        }
    }

    pub(crate) fn zoom_scene(&mut self, log_factor: f32) {
        if log_factor == 0.0 || !log_factor.is_finite() { return; }
        let near = if self.scene_is_2d || self.scene_is_iso {
            ORTHO_MIN_HALF_HEIGHT / ORTHO_DISTANCE_SCALE
        } else {
            0.5
        };
        let current = if self.cam_distance > 0.0 && self.cam_distance.is_finite() { self.cam_distance } else { near };
        // Framing can legitimately leave the manual range. Permit gradual zoom
        // toward that range, without jumping or expanding farther from it.
        self.cam_distance = (current * log_factor.exp()).clamp(near.min(current), SCENE_ZOOM_FAR.max(current));
    }

    pub fn gizmo_basis_rotation(&self, app: &App, entity: Entity) -> Quat {
        match self.handle_space {
            HandleSpace::Global => Quat::IDENTITY,
            HandleSpace::Local => crate::gizmo_drag::world_rotation(app, entity).unwrap_or(Quat::IDENTITY),
        }
    }

    pub fn snap_val(&self, v: f32, force_snap: bool) -> f32 {
        if self.snap_enabled || force_snap {
            let step = self.snap_increment.max(0.05);
            (v / step).round() * step
        } else {
            v
        }
    }

    pub fn snap_angle_rad(&self, rad: f32, force_snap: bool) -> f32 {
        if self.snap_enabled || force_snap {
            let step = 15.0f32.to_radians();
            (rad / step).round() * step
        } else {
            rad
        }
    }

    pub(crate) fn select_scene_gizmo(&mut self, mode: me_render::GizmoMode, app: &mut App) {
        use me_render::GizmoMode;
        if matches!(mode, GizmoMode::Rotate | GizmoMode::Scale) && crate::gizmo_drag::block_multi_transform_tool(self) {
            return;
        }
        self.skin2d.brush.exit();
        crate::tile_palette::deactivate_tool(self, "Tool changed");
        self.set_rect_tool(false);
        crate::inspector_components::physics_3d::joint_tool::cancel(self, app);
        self.gizmo_mode = mode;
    }

    pub(crate) fn set_scene_2d(&mut self, enabled: bool, app: &mut App) {
        if self.scene_is_2d == enabled { return; }
        crate::inspector_ik2d::cancel(self, app);
        crate::scene_ik2d_overlay::finish(self, app, false);
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        crate::inspector_components::physics_3d::joint_tool::cancel(self, app);
        self.canvas_nav.pick = None;
        self.skin2d.brush.exit();
        self.lod_inspector.cancel();
        self.clear_lod_scene_preview();
        if !enabled {
            crate::tile_palette::deactivate_tool(self, "Scene 2D closed");
            crate::polygon_vertices::close(self);
            self.set_rect_tool(false);
        }
        self.scene_is_2d = enabled;
        self.apply_2d_multi_selection_gizmo();
    }

    pub(crate) fn set_camera_preset(&mut self, axis: Option<SceneAxisView>, app: &mut App) {
        crate::physics_2d::joints_gizmo::finish(self, app, false);
        self.set_scene_2d(false, app);
        self.set_rect_tool(false);
        let (yaw, pitch) = axis.map_or(DEFAULT_ANGLES, |axis| (axis.yaw, axis.pitch));
        self.cam_yaw = yaw;
        self.cam_pitch = pitch;
        self.apply_camera_to_world(app);
        let label = axis.map_or("Default", |axis| axis.label);
        self.log("INFO", format!("Scene camera -> {label}"));
    }

    pub fn focus_selected(&mut self, app: &mut App) {
        crate::panels::hierarchy_order::reveal_selection(app, self);
        if crate::rect_tool::focus(self, app) { return; }
        if bounds::focus(self, app) || self.multi_selected() { return; }
        let Some(entity) = self.selected else { return };
        let Some(world) = focus_matrix(&app.world, entity) else { return };
        let bounds = app.world.get::<me_render::MeshRenderer>(entity)
            .filter(|mesh| mesh.enabled && mesh.mesh_id != u32::MAX)
            .and_then(|mesh| crate::mesh_inspector::resolve_mesh_meta(self, mesh.mesh_id));
        let framed = if let Some(bounds) = bounds {
            if let Some((posed, size)) = crate::inspector_skinned_3d::posed_bounds(app, self, entity, &bounds, world) {
                self.cam_target = posed;
                self.cam_distance = (size.length() * 0.5 * 2.35).clamp(1.6, 85.0);
                true
            } else {
                let corners = std::array::from_fn::<_, 8, _>(|corner| world.transform_point3(Vec3::from_array(
                    std::array::from_fn(|axis| if corner & (1 << axis) == 0 { bounds.aabb_min[axis] } else { bounds.aabb_max[axis] })
                )));
                self.frame_world_points(&corners, 1.15, 1.6)
            }
        } else {
            self.frame_world_points(&[world.w_axis.truncate()], 1.0, 3.76)
        };
        if framed { self.log("INFO", "Focused camera on selected entity"); }
    }

    pub(crate) fn frame_world_points(&mut self, points: &[Vec3], margin: f32, minimum_distance: f32) -> bool {
        let Some(&first) = points.first() else { return false; };
        if points.iter().any(|point| !point.is_finite()) { return false; }
        let (min, max) = points.iter().fold((first, first), |(min, max), &point| (min.min(point), max.max(point)));
        let center = min * 0.5 + max * 0.5;
        let inverse_camera = self.scene_camera_pose().1.inverse();
        let aspect = self.scene_view_aspect.get();
        // Use the slot aspect even in narrow docks. The Scene projection can be narrower
        // than a very wide slot, so keep that upper projection bound when measuring fit.
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect.clamp(0.01, 4.0) } else { 16.0 / 9.0 };
        let tan_y = (self.scene_cam_fov.clamp(15.0, 140.0).to_radians() * 0.5).tan();
        let ortho = self.scene_is_2d || self.scene_is_iso;
        if !inverse_camera.is_finite() || !ortho && !tan_y.is_finite() { return false; }
        let mut distance = minimum_distance;
        for point in points {
            let offset = inverse_camera * (*point - center);
            let half_height = offset.y.abs().max(offset.x.abs() / aspect) * margin;
            let required = if ortho { (half_height / 0.45).max(offset.z + 0.1) }
                else { offset.z + (half_height / tan_y).max(0.1) };
            distance = distance.max(required);
        }
        if !center.is_finite() || !distance.is_finite() { return false; }
        self.cam_target = center;
        self.cam_distance = distance;
        true
    }

    pub fn align_selected_with_view(&mut self, app: &mut App) {
        if self.multi_selected() { self.move_group_in_view(app, true); return; }
        let (position, rotation) = self.scene_camera_pose();
        self.move_selected_world(app, position, Some(rotation), "Align With View");
    }

    pub fn move_selected_to_view(&mut self, app: &mut App) {
        if self.multi_selected() { self.move_group_in_view(app, false); return; }
        self.move_selected_world(app, self.cam_target, None, "Move To View");
    }

    fn move_group_in_view(&mut self, app: &mut App, align: bool) {
        if let Err(reason) = self.selected_roots(app) { self.status_message = reason.into(); return; }
        crate::gizmo_drag::move_to_view(self, app, align);
    }

    pub(crate) fn scene_context_position(&self) -> Option<Vec3> {
        if self.scene_is_2d { self.scene_ctx_point_2d }
        else { self.scene_ctx_hit.map(|(_, point)| point).or(self.scene_ctx_ground) }
    }

    pub(crate) fn move_selected_here(&mut self, app: &mut App) {
        if self.open_menu != crate::state::OpenMenu::SceneContext { return; }
        let target = if self.scene_is_2d {
            self.scene_ctx_point_2d.zip(self.selected.and_then(|entity| entity_matrix(&app.world, entity)))
                .map(|(point, world)| Vec3::new(point.x, point.y, world.w_axis.z))
        } else {
            self.scene_context_position()
        };
        if let Some(target) = target { self.move_selected_world(app, target, None, "Move Selected Here"); }
    }

    pub(crate) fn can_move_selected_in_view(&self, app: &App) -> bool {
        if self.multi_selected() { return self.selected_roots(app).is_ok(); }
        !self.is_playing && self.selected.is_some_and(|entity| {
            self.scene_pickable(entity) && app.world.get::<LocalTransform>(entity).is_some()
        })
    }

    fn move_selected_world(&mut self, app: &mut App, position: Vec3, rotation: Option<Quat>, label: &str) {
        if self.multi_selected() || !self.can_move_selected_in_view(app) { return; }
        let Some(entity) = self.selected else { return };
        let original = *app.world.get::<LocalTransform>(entity).unwrap();
        let parent = match app.world.get::<ParentEntity>(entity) {
            Some(parent) => entity_matrix(&app.world, parent.0),
            None => Some(Mat4::IDENTITY),
        };
        let Some(next) = parent.and_then(|parent| local_pose(parent, original, position, rotation)) else {
            self.log("WARN", format!("{label} requires an invertible, finite transform"));
            return;
        };
        if original != next { self.edit_transform(app, entity, |transform| *transform = next, label); }
    }
}

fn entity_matrix(world: &World, entity: Entity) -> Option<Mat4> {
    if let Some(value) = world.get::<WorldTransform>(entity) { return Some(value.to_mat4()); }
    if world.get::<ParentEntity>(entity).is_some() { return None; }
    world.get::<LocalTransform>(entity).map(|local| Mat4::from(local.to_affine()))
}

pub(crate) fn focus_matrix(world: &World, mut entity: Entity) -> Option<Mat4> {
    let mut from_local = Mat4::IDENTITY;
    for _ in 0..=128 {
        if let Some(value) = world.get::<WorldTransform>(entity) { return Some(value.to_mat4() * from_local); }
        from_local = Mat4::from(world.get::<LocalTransform>(entity)?.to_affine()) * from_local;
        let Some(parent) = world.get::<ParentEntity>(entity) else { return Some(from_local); };
        entity = parent.0;
    }
    None
}

fn local_pose(parent: Mat4, mut local: LocalTransform, position: Vec3, rotation: Option<Quat>) -> Option<LocalTransform> {
    let determinant = parent.determinant();
    if !determinant.is_finite() || determinant == 0.0 { return None; }
    let inverse = parent.inverse();
    let translation = inverse.transform_point3(position);
    if !translation.is_finite() { return None; }
    local.translation = translation.to_array();
    if let Some(rotation) = rotation {
        if local.scale[1] == 0.0 || local.scale[2] == 0.0 { return None; }
        // Camera extraction uses the world Y and Z directions. Work in the parent's inverse basis,
        // then remove the depth component from up so scale or shear cannot tilt the framed view.
        let back = inverse.transform_vector3(rotation * Vec3::Z * local.scale[2].signum()).try_normalize()?;
        let up = inverse.transform_vector3(rotation * Vec3::Y * local.scale[1].signum());
        let up = (up - back * up.dot(back)).try_normalize()?;
        let basis = Mat3::from_cols(up.cross(back), up, back);
        local.rotation = Quat::from_mat3(&basis).normalize().to_array();
    }
    Some(local)
}

pub(crate) fn ground_point(ray: me_ecs::Ray3) -> Option<Vec3> {
    if ray.direction.y.abs() <= 1e-6 { return None; }
    let time = -ray.origin.y / ray.direction.y;
    if time < 0.0 || !time.is_finite() { return None; }
    let point = ray.origin + ray.direction * time;
    point.is_finite().then_some(Vec3::new(point.x, 0.0, point.z))
}

pub(crate) fn placement_ground(state: &EditorState, ray: me_ecs::Ray3) -> Option<Vec3> {
    let reach = (state.cam_distance * 8.0).max(12.0);
    ground_point(ray).filter(|point| point.distance(state.cam_target) <= reach)
}

pub(crate) fn placement_in_view(state: &EditorState, ray: me_ecs::Ray3) -> Option<Vec3> {
    let (_, rotation) = state.scene_camera_pose();
    let forward = rotation * Vec3::NEG_Z;
    let denominator = ray.direction.dot(forward);
    if denominator <= 1e-6 { return None; }
    let time = (state.cam_target - ray.origin).dot(forward) / denominator;
    let point = ray.origin + ray.direction * time;
    (time >= 0.0 && point.is_finite()).then_some(point)
}

pub(crate) fn placement_point(app: &mut App, state: &EditorState, cursor: [f32; 2], rect: me_ui::UiRect, renderer: Option<&me_render::SceneRenderer>) -> Option<Vec3> {
    let ray = crate::gizmo_drag::scene_ray(state, cursor, rect);
    pick_mesh_at(app, state, cursor, rect, renderer, false).map(|hit| hit.point).filter(|point| point.is_finite())
        .or_else(|| placement_ground(state, ray)).or_else(|| placement_in_view(state, ray))
}

pub(crate) fn local_placement(world: &World, parent: Option<Entity>, position: Option<Vec3>) -> Option<[f32; 3]> {
    let Some(position) = position else { return Some([0.0; 3]); };
    let parent = parent.map_or(Some(Mat4::IDENTITY), |parent| entity_matrix(world, parent))?;
    local_pose(parent, LocalTransform::IDENTITY, position, None).map(|local| local.translation)
}

pub(crate) fn pick_scene_mesh(app: &mut App, state: &EditorState, cursor: [f32; 2], rect: me_ui::UiRect, renderer: Option<&me_render::SceneRenderer>) -> Option<me_ecs::RayHit3> {
    pick_mesh_at(app, state, cursor, rect, renderer, true)
}

pub(crate) fn pick_scene_object(app: &mut App, state: &EditorState, cursor: [f32; 2], rect: me_ui::UiRect, renderer: Option<&me_render::SceneRenderer>) -> Option<me_ecs::RayHit3> {
    let mesh = pick_scene_mesh(app, state, cursor, rect, renderer).filter(|hit| EditorState::is_entity_active(app, hit.entity));
    if !rect.width.is_finite() || !rect.height.is_finite() || rect.width < 1.0 || rect.height < 1.0 { return mesh; }
    let ray = crate::gizmo_drag::scene_ray(state, cursor, rect);
    let geometry = crate::inspector_components::physics_3d::projection::pick_geometry(app, state, ray, mesh.map_or(10000.0, |hit| hit.distance));
    geometry.filter(|hit| mesh.is_none_or(|mesh| hit.distance < mesh.distance)).or(mesh)
}

fn pick_mesh_at(app: &mut App, state: &EditorState, cursor: [f32; 2], rect: me_ui::UiRect, renderer: Option<&me_render::SceneRenderer>, skip_locked: bool) -> Option<me_ecs::RayHit3> {
    // Orthographic Scene views draw the same meshes. Their empty AABB corners
    // must also pass through to objects behind them, including without a GPU.
    if state.tools.frame_dbg.frozen(0) || !rect.width.is_finite() || !rect.height.is_finite()
        || rect.width < 1.0 || rect.height < 1.0 { return None; }
    let uv = [(cursor[0] - rect.x) / rect.width, (cursor[1] - rect.y) / rect.height];
    let size = crate::game_input::viewport_dimensions(&app.world, [rect.width, rect.height]);
    let scene = crate::viewport_scene::build_mesh_pick_scene(app, state, rect.width / rect.height);
    me_render::pbr_pipeline::pick_scene_view(renderer, &scene, size, uv, state.lod_preview_override(),
        |entity| !skip_locked || !state.locked_entities.contains(&entity.to_bits()),
        |entity, id| me_scene::skinning_3d::resident_pick_weights(&app.world, entity, id))
}
