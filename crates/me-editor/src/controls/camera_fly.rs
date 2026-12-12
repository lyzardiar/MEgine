use super::{ActiveDrag, App, EditorInputController, EditorState, FocusPanel, FocusedInput, KeyCode, OpenMenu, Quat, Vec3};

impl EditorInputController {
    pub(crate) fn cancel_camera_fly(&mut self) {
        self.fly_keys.clear();
        if matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) { self.active_drag = None; }
    }

    pub fn apply_camera_fly(&mut self, state: &mut EditorState, app: &mut App, dt: f32) {
        if state.focus_panel != FocusPanel::Scene || state.focused_input != FocusedInput::None
            || state.open_menu != OpenMenu::None || state.active_modal != crate::state::ActiveModal::None {
            self.cancel_camera_fly();
            return;
        }
        if state.scene_is_2d { return; }
        // Unity authentic Flythrough: WASD+QE fly ONLY while holding RMB in Scene View!
        let Some(ActiveDrag::SceneRmbFly { start_pos, rect, .. }) = self.active_drag else {
            return;
        };
        let down = |key| u8::from(self.fly_keys.contains(&key)) as f32;
        let local = Vec3::new(down(KeyCode::KeyD) - down(KeyCode::KeyA), 0.0, down(KeyCode::KeyS) - down(KeyCode::KeyW));
        let world_y = down(KeyCode::KeyE) - down(KeyCode::KeyQ);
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
