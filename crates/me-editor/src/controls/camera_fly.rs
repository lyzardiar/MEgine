use super::{ActiveDrag, App, EditorInputController, EditorState, FocusedInput, Quat, Vec3};

impl EditorInputController {
    pub fn apply_camera_fly(&mut self, state: &mut EditorState, app: &mut App, dt: f32) {
        if state.focused_input != FocusedInput::None || state.scene_is_2d {
            return;
        }
        // Unity authentic Flythrough: WASD+QE fly ONLY while holding RMB in Scene View!
        let Some(ActiveDrag::SceneRmbFly { start_pos, rect, .. }) = self.active_drag else {
            return;
        };
        let local = Vec3::new(self.move_axes[0], 0.0, self.move_axes[2]);
        let world_y = self.move_axes[1];
        if local.length_squared() < 1e-4 && world_y.abs() < 1e-4 {
            return;
        }
        self.active_drag = Some(ActiveDrag::SceneRmbFly { start_pos, rect, moved: true });
        let rot = Quat::from_rotation_y(state.cam_yaw) * Quat::from_rotation_x(state.cam_pitch);
        let boost = if self.modifiers.shift_key() { 3.0 } else { 1.0 };
        let step = (rot * local + Vec3::Y * world_y) * (self.fly_speed * boost * dt);
        state.cam_target += step;
        state.apply_camera_to_world(app);
    }
}
