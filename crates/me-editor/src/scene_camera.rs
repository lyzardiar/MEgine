//! Independent Scene View camera (Perspective / Iso / 2D), Gizmo basis space & Grid Snapping helpers.

use crate::state::{EditorState, HandleSpace};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::ExtractedCamera;
use std::f32::consts::FRAC_PI_2;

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
        let pitch = self.cam_pitch.clamp(-1.45, 1.45);
        let rot = Quat::from_rotation_y(self.cam_yaw) * Quat::from_rotation_x(pitch);
        let pos = self.cam_target + rot * Vec3::new(0.0, 0.0, self.cam_distance.max(0.5));
        (pos, rot)
    }

    /// Build the independent `ExtractedCamera` for the Scene View (Perspective or Iso/2D).
    pub fn build_scene_camera(&self, aspect: f32) -> ExtractedCamera {
        let (pos, rot) = self.scene_camera_pose();
        let forward = (rot * Vec3::NEG_Z).normalize_or_zero();
        let up = (rot * Vec3::Y).normalize_or_zero();
        if self.scene_is_iso || self.scene_is_2d {
            ExtractedCamera::from_pose_ortho(pos, forward, up, (self.cam_distance * 0.45).max(0.5), aspect)
        } else {
            ExtractedCamera::from_pose_perspective(pos, forward, up, self.scene_cam_fov, aspect, 0.08, 600.0)
        }
    }

    pub fn gizmo_basis_rotation(&self, app: &App, entity: Entity) -> Quat {
        match self.handle_space {
            HandleSpace::Global => Quat::IDENTITY,
            HandleSpace::Local => app
                .world
                .get::<LocalTransform>(entity)
                .map(|t| Quat::from_array(t.rotation).normalize())
                .unwrap_or(Quat::IDENTITY),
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

    pub fn set_camera_preset(&mut self, preset: &str, app: &mut App) {
        self.scene_is_2d = false;
        let (yaw, pitch) = match preset {
            "X" => (FRAC_PI_2, -0.02),
            "Y" => (0.0, -1.42),
            "Z" => (0.0, -0.02),
            _ => (0.30, -0.32),
        };
        self.cam_yaw = yaw;
        self.cam_pitch = pitch;
        self.apply_camera_to_world(app);
        self.log("INFO", format!("Scene camera -> {preset} axis preset"));
    }

    pub fn focus_selected(&mut self, app: &mut App) {
        if let Some(e) = self.selected
            && let Some(tr) = app.world.get::<LocalTransform>(e)
        {
            self.cam_target = Vec3::from_array(tr.translation);
            self.cam_distance = self.cam_distance.clamp(2.5, 14.0);
            self.apply_camera_to_world(app);
            self.log("INFO", "Focused camera on selected entity");
        }
    }

    pub fn align_selected_with_view(&mut self, app: &mut App) {
        let (pos, rot) = self.scene_camera_pose();
        self.edit_selected_transform(
            app,
            |t| {
                t.translation = pos.to_array();
                t.rotation = rot.to_array();
            },
            "align_with_view",
        );
    }

    pub fn move_selected_to_view(&mut self, app: &mut App) {
        let target = self.cam_target;
        self.edit_selected_transform(
            app,
            |t| {
                t.translation = target.to_array();
            },
            "move_to_view",
        );
    }
}
