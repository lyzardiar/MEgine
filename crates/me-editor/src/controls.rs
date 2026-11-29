//! Live keyboard/mouse viewport controls for `me-editor`:
//! `W/E/R` Gizmo mode, `1/2/3` debug view (`Lit`/`Normal`/`Albedo`), `Space` Play Mode,
//! `Ctrl+Z/Y` unified Undo/Redo, `WASD+QE` fly camera, and BVH raycast entity picking.

use crate::state::EditorState;
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::LocalTransform;
use me_render::{pick_entity_ray, screen_to_world_ray, Camera3D, DebugViewMode, ExtractedScene, GizmoMode};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3], // x: A/D, y: Q/E, z: W/S
}

impl EditorInputController {
    pub fn handle_key(
        &mut self,
        code: KeyCode,
        pressed: bool,
        state: &mut EditorState,
        app: &mut App,
    ) {
        let ctrl = self.modifiers.control_key();
        match code {
            KeyCode::KeyZ if pressed && ctrl => {
                if let Some(label) = state.undo(app) {
                    tracing::info!(tx = %label, "Ctrl+Z Undo");
                }
            }
            KeyCode::KeyY if pressed && ctrl => {
                if let Some(label) = state.redo(app) {
                    tracing::info!(tx = %label, "Ctrl+Y Redo");
                }
            }
            KeyCode::KeyW if !ctrl => {
                if pressed && !self.modifiers.shift_key() {
                    state.gizmo_mode = GizmoMode::Translate;
                }
                self.move_axes[2] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyS if !ctrl => {
                self.move_axes[2] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyA if !ctrl => {
                self.move_axes[0] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyD if !ctrl => {
                self.move_axes[0] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyQ if !ctrl => {
                self.move_axes[1] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyE if !ctrl => {
                if pressed {
                    state.gizmo_mode = GizmoMode::Rotate;
                }
                self.move_axes[1] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyR if pressed && !ctrl => {
                state.gizmo_mode = GizmoMode::Scale;
            }
            KeyCode::Space if pressed => {
                if state.is_playing {
                    let ms = state.exit_play_mode(app);
                    tracing::info!(restore_ms = ms, "exited Play Mode");
                } else {
                    let ms = state.enter_play_mode(app);
                    tracing::info!(snapshot_ms = ms, "entered Play Mode");
                }
            }
            KeyCode::Digit1 if pressed => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Lit;
            }
            KeyCode::Digit2 if pressed => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Normal;
            }
            KeyCode::Digit3 if pressed => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Albedo;
            }
            _ => {}
        }
    }

    pub fn handle_mouse_button(
        &self,
        button: MouseButton,
        btn_state: ElementState,
        viewport_size: [f32; 2],
        state: &mut EditorState,
        app: &mut App,
    ) {
        if button != MouseButton::Left || btn_state != ElementState::Pressed {
            return;
        }
        let cam = app.world.resource::<ExtractedScene>().camera;
        let ray = screen_to_world_ray(
            self.cursor_px[0],
            self.cursor_px[1],
            Vec2::from_array(viewport_size),
            cam.view,
            cam.proj,
            cam.position,
        );
        state.selected = pick_entity_ray(&mut app.world, ray).map(|hit| hit.entity);
    }

    pub fn apply_camera_fly(&self, app: &mut App, dt: f32) {
        let delta = Vec3::new(self.move_axes[0], self.move_axes[1], self.move_axes[2]);
        if delta.length_squared() < 1e-4 {
            return;
        }
        let step = delta * (6.0 * dt);
        let mut q = app.world.query_filtered::<&mut LocalTransform, me_ecs::With<Camera3D>>();
        for mut tr in q.iter_mut(&mut app.world) {
            tr.translation[0] += step.x;
            tr.translation[1] += step.y;
            tr.translation[2] += step.z;
        }
    }

    pub fn key_code(physical: PhysicalKey) -> Option<KeyCode> {
        match physical {
            PhysicalKey::Code(code) => Some(code),
            PhysicalKey::Unidentified(_) => None,
        }
    }
}
