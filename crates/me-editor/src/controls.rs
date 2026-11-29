//! Live keyboard/mouse & UI click routing for `me-editor`:
//! - Clickable `me-ui` toolbar, hierarchy rows, and VS Code Agent controls
//! - `W/E/R` Gizmo mode, `1/2/3` debug view, `Space` Play Mode, `Ctrl+Z/Y` unified Undo/Redo
//! - `WASD+QE` fly camera and BVH raycast entity picking inside the 3D Viewport.

use crate::state::EditorState;
use me_agent::{ContextAttachment, AgentRunState};
use me_app::App;
use me_base::{Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{
    pick_entity_ray, screen_to_world_ray, Camera3D, DebugViewMode, ExtractedScene, GizmoMode,
    SceneRenderer,
};
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3],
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
                let _ = state.undo(app);
            }
            KeyCode::KeyY if pressed && ctrl => {
                let _ = state.redo(app);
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
                    state.exit_play_mode(app);
                } else {
                    state.enter_play_mode(app);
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

    pub fn handle_click(
        &self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        if button != MouseButton::Left || btn_state != ElementState::Pressed {
            return;
        }
        let Some(hit_id) = tree.hit_test(self.cursor_px[0], self.cursor_px[1]) else {
            return;
        };
        let Some(node) = tree.get(hit_id) else {
            return;
        };
        let name = node.name.clone();
        let rect = node.computed_rect;

        match name.as_str() {
            "PlayButton" => {
                if state.is_playing {
                    state.exit_play_mode(app);
                } else {
                    state.enter_play_mode(app);
                }
            }
            "GizmoMoveBtn" => state.gizmo_mode = GizmoMode::Translate,
            "GizmoRotBtn" => state.gizmo_mode = GizmoMode::Rotate,
            "GizmoScaleBtn" => state.gizmo_mode = GizmoMode::Scale,
            "UndoButton" => {
                let _ = state.undo(app);
            }
            "RedoButton" => {
                let _ = state.redo(app);
            }
            "ViewLitBtn" => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Lit;
            }
            "ViewNormBtn" => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Normal;
            }
            "ViewAlbBtn" => {
                app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Albedo;
            }
            "CopilotButton" | "AgentCloseBtn" => {
                state.show_agent_panel = !state.show_agent_panel;
            }
            "AgentNewChatBtn" => {
                let model = state.agent.sessions.active().model_id.clone();
                state.agent.sessions.new_session(model);
                state.status_message = "Created new Agent chat session".into();
            }
            "AgentHistoryBtn" => {
                state.show_sessions_drawer = !state.show_sessions_drawer;
            }
            "AgentMaxBtn" => {
                state.agent_panel_maximized = !state.agent_panel_maximized;
            }
            "AgentModeBtn" => {
                let next = state.agent.sessions.active().mode.next();
                state.agent.sessions.active_mut().mode = next;
                state.status_message = format!("Agent mode -> {}", next.label());
            }
            "AgentModelBtn" => {
                let cur = state.agent.sessions.active().model_id.clone();
                let next = state.agent.providers.next_model_id(&cur);
                state.agent.sessions.active_mut().model_id = next.clone();
                state.status_message = format!("Agent model -> {next}");
            }
            "AgentAttachBtn" => {
                state
                    .agent
                    .sessions
                    .active_mut()
                    .attach(ContextAttachment::ActiveScene);
                state.status_message = "Attached ActiveScene context chip".into();
            }
            "AgentSendBtn" => {
                if state.agent.run_state == AgentRunState::Running {
                    state.agent.cancel_run();
                } else {
                    let prompt = if state.agent_draft.trim().is_empty() {
                        "/perf".to_string()
                    } else {
                        std::mem::take(&mut state.agent_draft)
                    };
                    state.submit_agent_prompt(prompt, app, renderer);
                }
            }
            "StarterBtn_Spawn" => {
                state.submit_agent_prompt("spawn red cube & ground snap".into(), app, renderer);
            }
            "StarterBtn_Perf" => {
                state.submit_agent_prompt("/perf".into(), app, renderer);
            }
            "StarterBtn_Capture" => {
                state.submit_agent_prompt("/capture".into(), app, renderer);
            }
            "scene_view" => {
                let cam = app.world.resource::<ExtractedScene>().camera;
                let ray = screen_to_world_ray(
                    self.cursor_px[0] - rect.x,
                    self.cursor_px[1] - rect.y,
                    Vec2::new(rect.width, rect.height),
                    cam.view,
                    cam.proj,
                    cam.position,
                );
                let picked = pick_entity_ray(&mut app.world, ray).map(|h| h.entity);
                state.select_entity(picked, app);
            }
            other => {
                if let Some(bits_str) = other.strip_prefix("EntityRow_")
                    && let Ok(bits) = bits_str.parse::<u64>()
                {
                    state.select_entity(Some(Entity::from_bits(bits)), app);
                } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
                    state.agent.sessions.switch_to(sid);
                    state.show_sessions_drawer = false;
                }
            }
        }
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
