//! Full interactive input controller for `me-editor`:
//! - Real typing + Backspace + Enter + Windows IME into Agent Chat & Hierarchy Search
//! - RMB Orbit / MMB Pan / Wheel Zoom / F Focus / WASD+QE Fly Camera
//! - Live horizontal drag Scrub on Inspector Transform XYZ & fine-track Sliders
//! - Draggable Panel Splitters (`Splitter_Left`, `Splitter_Insp`, `Splitter_Agent`, `Splitter_Bottom`)
//! - Full UI routing across Top-Bar Dropdown Menus, Activity Rail, Viewport HUD, Inspector, Assets & Agent.

use crate::inspector_panel::COLOR_SWATCHES;
use crate::state::{
    AssetFilter, BottomTab, CenterTab, EditorState, FocusedInput, OpenMenu, RailTab,
};
use me_agent::{AgentRunState, ContextAttachment};
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{
    pick_entity_ray, screen_to_world_ray, Camera3D, DebugViewMode, ExtractedScene, GizmoMode,
    SceneRenderer,
};
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

#[derive(Clone, Debug)]
enum ActiveDrag {
    Orbit,
    Pan,
    ScrubTransform {
        kind: String,
        start_x: f32,
        initial: LocalTransform,
    },
    Slider {
        id: String,
        rect: UiRect,
    },
    Splitter {
        id: String,
        start_pos: [f32; 2],
        start_val: f32,
    },
}

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3],
    active_drag: Option<ActiveDrag>,
}

impl EditorInputController {
    pub fn handle_key_event(
        &mut self,
        event: &KeyEvent,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        let pressed = event.state.is_pressed();
        let ctrl = self.modifiers.control_key();
        let code = match event.physical_key {
            PhysicalKey::Code(c) => Some(c),
            PhysicalKey::Unidentified(_) => None,
        };

        if state.focused_input != FocusedInput::None {
            if !pressed {
                return;
            }
            match code {
                Some(KeyCode::Escape) => {
                    state.focused_input = FocusedInput::None;
                    state.ime_preedit.clear();
                    return;
                }
                Some(KeyCode::Backspace) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => {
                            state.agent_draft.pop();
                        }
                        FocusedInput::HierarchySearch => {
                            state.hierarchy_search.pop();
                        }
                        FocusedInput::None => {}
                    }
                    return;
                }
                Some(KeyCode::Enter) => {
                    if state.focused_input == FocusedInput::AgentPrompt {
                        let prompt = std::mem::take(&mut state.agent_draft);
                        state.submit_agent_prompt(prompt, app, renderer);
                    }
                    return;
                }
                _ => {}
            }
            if !ctrl
                && let Some(text) = &event.text
            {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                if !clean.is_empty() {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => state.agent_draft.push_str(&clean),
                        FocusedInput::HierarchySearch => state.hierarchy_search.push_str(&clean),
                        FocusedInput::None => {}
                    }
                }
            }
            return;
        }

        let Some(code) = code else { return };
        match code {
            KeyCode::Escape if pressed => state.open_menu = OpenMenu::None,
            KeyCode::KeyZ if pressed && ctrl => {
                let _ = state.undo(app);
            }
            KeyCode::KeyY if pressed && ctrl => {
                let _ = state.redo(app);
            }
            KeyCode::KeyD if pressed && ctrl => state.duplicate_selected(app),
            KeyCode::KeyS if pressed && ctrl => state.save_current_scene(app),
            KeyCode::Delete if pressed => state.delete_selected(app),
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW if !ctrl => {
                if pressed {
                    state.gizmo_mode = GizmoMode::Translate;
                }
                self.move_axes[2] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyS if !ctrl => self.move_axes[2] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyA if !ctrl => self.move_axes[0] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyD if !ctrl => self.move_axes[0] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyQ if !ctrl => self.move_axes[1] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyE if !ctrl => {
                if pressed {
                    state.gizmo_mode = GizmoMode::Rotate;
                }
                self.move_axes[1] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyR if pressed && !ctrl => state.gizmo_mode = GizmoMode::Scale,
            KeyCode::Space if pressed => {
                if state.is_playing {
                    state.exit_play_mode(app);
                } else {
                    state.enter_play_mode(app);
                }
            }
            KeyCode::Digit1 if pressed => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Lit,
            KeyCode::Digit2 if pressed => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Normal,
            KeyCode::Digit3 if pressed => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Albedo,
            _ => {}
        }
    }

    pub fn handle_ime_commit(&self, text: &str, state: &mut EditorState) {
        state.ime_preedit.clear();
        match state.focused_input {
            FocusedInput::AgentPrompt => state.agent_draft.push_str(text),
            FocusedInput::HierarchySearch => state.hierarchy_search.push_str(text),
            FocusedInput::None => {}
        }
    }

    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, state: &mut EditorState, app: &mut App) {
        let dx = x - self.cursor_px[0];
        let dy = y - self.cursor_px[1];
        self.cursor_px = [x, y];

        let Some(drag) = self.active_drag.clone() else {
            return;
        };
        match drag {
            ActiveDrag::Orbit => {
                state.cam_yaw -= dx * 0.006;
                state.cam_pitch = (state.cam_pitch - dy * 0.006).clamp(-1.45, 1.45);
                state.apply_camera_to_world(app);
            }
            ActiveDrag::Pan => {
                let rot = Quat::from_rotation_y(state.cam_yaw) * Quat::from_rotation_x(state.cam_pitch);
                let right = rot * Vec3::X;
                let up = rot * Vec3::Y;
                let speed = state.cam_distance * 0.0018;
                state.cam_target += (-right * dx + up * dy) * speed;
                state.apply_camera_to_world(app);
            }
            ActiveDrag::ScrubTransform { kind, start_x, initial } => {
                let delta = (x - start_x) * 0.02;
                if let Some(e) = state.selected
                    && let Some(mut tr) = app.world.get_mut::<LocalTransform>(e)
                {
                    *tr = initial;
                    match kind.as_str() {
                        "Pos_X" => tr.translation[0] += delta,
                        "Pos_Y" => tr.translation[1] += delta,
                        "Pos_Z" => tr.translation[2] += delta,
                        "Scale_X" => tr.scale[0] = (tr.scale[0] + delta).max(0.05),
                        "Scale_Y" => tr.scale[1] = (tr.scale[1] + delta).max(0.05),
                        "Scale_Z" => tr.scale[2] = (tr.scale[2] + delta).max(0.05),
                        _ => {}
                    }
                }
            }
            ActiveDrag::Slider { id, rect } => {
                let t = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                apply_slider_value(&id, t, state, app);
            }
            ActiveDrag::Splitter { id, start_pos, start_val } => match id.as_str() {
                "Splitter_Left" => state.left_w = (start_val + (x - start_pos[0])).clamp(165.0, 360.0),
                "Splitter_Insp" => state.insp_w = (start_val - (x - start_pos[0])).clamp(220.0, 420.0),
                "Splitter_Agent" => state.agent_w = (start_val - (x - start_pos[0])).clamp(240.0, 520.0),
                "Splitter_Bottom" => state.bottom_h = (start_val - (y - start_pos[1])).clamp(115.0, 360.0),
                _ => {}
            },
        }
    }

    pub fn handle_wheel(&self, delta: MouseScrollDelta, state: &mut EditorState, app: &mut App) {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 40.0,
        };
        state.cam_distance = (state.cam_distance * (1.0 - lines * 0.12)).clamp(1.2, 220.0);
        state.apply_camera_to_world(app);
    }

    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) {
        if btn_state == ElementState::Released {
            if let Some(ActiveDrag::ScrubTransform { initial, .. }) = self.active_drag.take()
                && let Some(e) = state.selected
                && let Some(final_tr) = app.world.get::<LocalTransform>(e).copied()
                && final_tr != initial
            {
                if let Some(mut cur) = app.world.get_mut::<LocalTransform>(e) {
                    *cur = initial;
                }
                state.edit_selected_transform(app, |t| *t = final_tr, "scrub_transform");
            }
            self.active_drag = None;
            return;
        }

        let Some(hit_id) = tree.hit_test(self.cursor_px[0], self.cursor_px[1]) else {
            state.open_menu = OpenMenu::None;
            return;
        };
        let Some(node) = tree.get(hit_id) else {
            return;
        };
        let is_sub_part = node.name.ends_with("_Fill")
            || node.name.ends_with("_Track")
            || node.name.ends_with("_Thumb")
            || node.name.ends_with("_Stripe");
        let (name, rect) = if is_sub_part
            && let Some(pid) = node.parent
            && let Some(parent) = tree.get(pid)
        {
            (parent.name.clone(), parent.computed_rect)
        } else {
            (node.name.clone(), node.computed_rect)
        };

        if button == MouseButton::Right && name == "scene_view" {
            self.active_drag = Some(ActiveDrag::Orbit);
            state.open_menu = OpenMenu::None;
            return;
        }
        if button == MouseButton::Middle && name == "scene_view" {
            self.active_drag = Some(ActiveDrag::Pan);
            state.open_menu = OpenMenu::None;
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        if name != "AgentPromptInput" && name != "HierarchySearchInput" {
            state.focused_input = FocusedInput::None;
        }

        // Draggable Panel Splitters
        if name.starts_with("Splitter_") {
            let start_val = match name.as_str() {
                "Splitter_Left" => state.left_w,
                "Splitter_Insp" => state.insp_w,
                "Splitter_Agent" => state.agent_w,
                "Splitter_Bottom" => state.bottom_h,
                _ => 200.0,
            };
            self.active_drag = Some(ActiveDrag::Splitter {
                id: name,
                start_pos: self.cursor_px,
                start_val,
            });
            state.open_menu = OpenMenu::None;
            return;
        }

        // Inspector Drag Scrub / Sliders
        if let Some(kind) = name.strip_prefix("Scrub_")
            && let Some(e) = state.selected
            && let Some(initial) = app.world.get::<LocalTransform>(e).copied()
        {
            self.active_drag = Some(ActiveDrag::ScrubTransform {
                kind: kind.to_string(),
                start_x: self.cursor_px[0],
                initial,
            });
            state.open_menu = OpenMenu::None;
            return;
        }
        if name.starts_with("Slider_") {
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            apply_slider_value(&name, t, state, app);
            self.active_drag = Some(ActiveDrag::Slider { id: name, rect });
            state.open_menu = OpenMenu::None;
            return;
        }

        // Top-Bar Menu & Add Component Popover Triggers
        match name.as_str() {
            "Menu_File" => {
                state.open_menu = if state.open_menu == OpenMenu::File { OpenMenu::None } else { OpenMenu::File };
                return;
            }
            "Menu_Edit" => {
                state.open_menu = if state.open_menu == OpenMenu::Edit { OpenMenu::None } else { OpenMenu::Edit };
                return;
            }
            "Menu_GameObject" => {
                state.open_menu = if state.open_menu == OpenMenu::GameObject { OpenMenu::None } else { OpenMenu::GameObject };
                return;
            }
            "Menu_Window" => {
                state.open_menu = if state.open_menu == OpenMenu::Window { OpenMenu::None } else { OpenMenu::Window };
                return;
            }
            "OpenAddCompBtn" => {
                state.last_add_comp_pos = [rect.x, rect.y];
                state.open_menu = if state.open_menu == OpenMenu::AddComponent {
                    OpenMenu::None
                } else {
                    OpenMenu::AddComponent
                };
                return;
            }
            _ => {
                state.open_menu = OpenMenu::None;
            }
        }

        match name.as_str() {
            "AgentPromptInput" => state.focused_input = FocusedInput::AgentPrompt,
            "HierarchySearchInput" => state.focused_input = FocusedInput::HierarchySearch,
            "SaveSceneBtn" => state.save_current_scene(app),
            "ResetDefaultSceneBtn" => state.reset_default_scene(app),
            "LoadSunTempleBtn" => state.load_suntemple_into_viewport(app, renderer),
            "AccentBtn" => {
                state.accent = state.accent.next();
                state.log("THEME", format!("Theme accent -> {}", state.accent.label()));
            }
            "PlayButton" => {
                if state.is_playing {
                    state.exit_play_mode(app);
                } else {
                    state.enter_play_mode(app);
                }
            }
            "CenterTab_Scene" => state.center_tab = CenterTab::Scene,
            "CenterTab_Game" => state.center_tab = CenterTab::Game,
            "CenterTab_Animator" => state.center_tab = CenterTab::Animator,
            "CenterTab_Timeline" => state.center_tab = CenterTab::Timeline,
            "CamPreset_X" => state.set_camera_preset("X", app),
            "CamPreset_Y" => state.set_camera_preset("Y", app),
            "CamPreset_Z" => state.set_camera_preset("Z", app),
            "CamPreset_Persp" => state.set_camera_preset("Persp", app),
            "Rail_Scene" => {
                state.rail_tab = RailTab::Scene;
                state.center_tab = CenterTab::Scene;
            }
            "Rail_Assets" => {
                state.rail_tab = RailTab::Assets;
                state.bottom_tab = BottomTab::Assets;
            }
            "Rail_Console" => {
                state.rail_tab = RailTab::Console;
                state.bottom_tab = BottomTab::Console;
            }
            "Rail_Profiler" => {
                state.rail_tab = RailTab::Profiler;
                state.bottom_tab = BottomTab::Profiler;
            }
            "Fold_Transform" => state.fold_transform = !state.fold_transform,
            "Fold_Mesh" => state.fold_mesh = !state.fold_mesh,
            "Fold_Light" => state.fold_light = !state.fold_light,
            "GizmoMoveBtn" => state.gizmo_mode = GizmoMode::Translate,
            "GizmoRotBtn" => state.gizmo_mode = GizmoMode::Rotate,
            "GizmoScaleBtn" => state.gizmo_mode = GizmoMode::Scale,
            "ToggleGridBtn" => state.show_grid = !state.show_grid,
            "UndoButton" => {
                let _ = state.undo(app);
            }
            "RedoButton" => {
                let _ = state.redo(app);
            }
            "ViewLitBtn" => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Lit,
            "ViewNormBtn" => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Normal,
            "ViewAlbBtn" => app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Albedo,
            "CopilotButton" | "AgentCloseBtn" => state.show_agent_panel = !state.show_agent_panel,
            "CreateCubeBtn" => state.spawn_primitive("cube", app),
            "CreateSphereBtn" => state.spawn_primitive("sphere", app),
            "CreatePlaneBtn" => state.spawn_primitive("plane", app),
            "CreateLightBtn" => state.spawn_primitive("light", app),
            "HierDupBtn" | "InspDupBtn" => state.duplicate_selected(app),
            "HierDelBtn" | "InspDelBtn" => state.delete_selected(app),
            "InspFocusBtn" => state.focus_selected(app),
            "InspResetTransformBtn" => {
                state.edit_selected_transform(app, |t| *t = LocalTransform::IDENTITY, "reset_transform");
            }
            "AddComp_Mesh" => state.add_component_selected(app, "mesh"),
            "AddComp_Light" => state.add_component_selected(app, "light"),
            "Tab_Assets" => state.bottom_tab = BottomTab::Assets,
            "Tab_Console" => state.bottom_tab = BottomTab::Console,
            "Tab_Profiler" => state.bottom_tab = BottomTab::Profiler,
            "Tab_History" => state.bottom_tab = BottomTab::History,
            "AssetDir_Root" => state.navigate_to_subdir(""),
            "AssetDir_Samples" => state.navigate_to_subdir("samples-v2"),
            "AssetDir_Sun" => state.navigate_to_subdir("samples-v2/orca-suntemple"),
            "AssetDir_Crates" => state.navigate_to_subdir("crates"),
            "AssetDir_Plugins" => state.navigate_to_subdir("plugins"),
            "AssetUpBtn" => {
                if let Some(p) = state.current_dir.parent() {
                    state.current_dir = p.to_path_buf();
                    state.refresh_disk_entries();
                }
            }
            "Filter_All" => {
                state.asset_filter = AssetFilter::All;
                state.refresh_disk_entries();
            }
            "Filter_Scenes" => {
                state.asset_filter = AssetFilter::Scenes;
                state.refresh_disk_entries();
            }
            "Filter_Models" => {
                state.asset_filter = AssetFilter::Models;
                state.refresh_disk_entries();
            }
            "Filter_Scripts" => {
                state.asset_filter = AssetFilter::Scripts;
                state.refresh_disk_entries();
            }
            "Filter_Tex" => {
                state.asset_filter = AssetFilter::Textures;
                state.refresh_disk_entries();
            }
            "AgentNewChatBtn" => {
                let model = state.agent.sessions.active().model_id.clone();
                state.agent.sessions.new_session(model);
                state.log("AGENT", "Started new Agent session");
            }
            "AgentHistoryBtn" => state.show_sessions_drawer = !state.show_sessions_drawer,
            "AgentMaxBtn" => state.agent_panel_maximized = !state.agent_panel_maximized,
            "AgentModeBtn" => {
                let next = state.agent.sessions.active().mode.next();
                state.agent.sessions.active_mut().mode = next;
                state.log("AGENT", format!("Agent mode -> {}", next.label()));
            }
            "AgentModelBtn" => {
                let cur = state.agent.sessions.active().model_id.clone();
                let next = state.agent.providers.next_model_id(&cur);
                state.agent.sessions.active_mut().model_id = next.clone();
                state.log("AGENT", format!("Agent model -> {next}"));
            }
            "AgentAttachBtn" => {
                state.agent.sessions.active_mut().attach(ContextAttachment::ActiveScene);
                state.log("AGENT", "Attached ActiveScene context chip");
            }
            "AgentSendBtn" => {
                if state.agent.run_state == AgentRunState::Running {
                    state.agent.cancel_run();
                } else {
                    let prompt = std::mem::take(&mut state.agent_draft);
                    if !prompt.trim().is_empty() {
                        state.submit_agent_prompt(prompt, app, renderer);
                    }
                }
            }
            "StarterBtn_Spawn" => state.submit_agent_prompt("spawn red cube & ground snap".into(), app, renderer),
            "StarterBtn_Perf" => state.submit_agent_prompt("/perf".into(), app, renderer),
            "StarterBtn_Capture" => state.submit_agent_prompt("/capture".into(), app, renderer),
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
                if let Some(bits) = other.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
                    state.select_entity(Some(Entity::from_bits(bits)), app);
                } else if let Some(idx) = other.strip_prefix("AssetEntry_").and_then(|s| s.parse::<usize>().ok()) {
                    state.open_disk_entry(idx, app, renderer);
                } else if let Some(mid) = other.strip_prefix("MatMesh_").and_then(|s| s.parse::<u32>().ok()) {
                    state.edit_selected_mesh(app, |m| m.mesh_id = mid);
                } else if let Some(sid) = other.strip_prefix("MatShade_").and_then(|s| s.parse::<u32>().ok()) {
                    state.edit_selected_mesh(app, |m| m.shading_model = sid);
                } else if let Some(cid) = other.strip_prefix("MatColor_").and_then(|s| s.parse::<usize>().ok())
                    && let Some(&(_, rgba)) = COLOR_SWATCHES.get(cid)
                {
                    state.edit_selected_mesh(app, |m| m.base_color = rgba);
                } else if let Some(idx) = other.strip_prefix("AgentChip_").and_then(|s| s.parse::<usize>().ok()) {
                    state.agent.sessions.active_mut().detach(idx);
                } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
                    state.agent.sessions.switch_to(sid);
                    state.show_sessions_drawer = false;
                }
            }
        }
    }

    pub fn apply_camera_fly(&self, state: &mut EditorState, app: &mut App, dt: f32) {
        if state.focused_input != FocusedInput::None {
            return;
        }
        let delta = Vec3::new(self.move_axes[0], self.move_axes[1], self.move_axes[2]);
        if delta.length_squared() < 1e-4 {
            return;
        }
        let rot = Quat::from_rotation_y(state.cam_yaw) * Quat::from_rotation_x(state.cam_pitch);
        let world_delta = rot * delta * (7.0 * dt);
        state.cam_target += world_delta;
        state.apply_camera_to_world(app);
    }
}

fn apply_slider_value(id: &str, t: f32, state: &mut EditorState, app: &mut App) {
    match id {
        "Slider_Metallic" => state.edit_selected_mesh(app, |m| m.metallic = t),
        "Slider_Roughness" => state.edit_selected_mesh(app, |m| m.roughness = 0.05 + t * 0.95),
        "Slider_LightIntensity" => state.edit_selected_light(app, t * 20.0),
        "Slider_CamFov" => {
            if let Some(e) = state.selected
                && let Some(mut cam) = app.world.get_mut::<Camera3D>(e)
            {
                cam.fov_y_degrees = 25.0 + t * 85.0;
                app.tick(0.0);
            }
        }
        _ => {}
    }
}
