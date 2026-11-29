//! Interactive input controller for the PinK editor:
//! - Typing + Backspace + Enter + Windows IME for every search box and the Agent composer
//! - RMB orbit / MMB pan / wheel zoom (scene only) / F focus / WASD+QE fly camera
//! - Wheel scrolling routed to the panel under the cursor (Hierarchy, Assets, Project, Console, Inspector)
//! - Drag scrub on Transform fields, sliders, panel splitters
//! - Click routing by stable node IDs; decorative `parent::part` children resolve to their parent.

use crate::control_actions::{
    apply_slider_value, click_asset, handle_unity_command, set_view_mode, toggle_bottom,
    toggle_dir, toggle_filter, toggle_play, toggle_right, toggle_set, zoom_camera,
};
use crate::project_panel::ZOOM_MIN;
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, AssetFavorite, BottomTab, ConsoleFilter, EditorState,
    FocusPanel, FocusedInput, OpenMenu, RightTab, ViewportTab, WindowAction,
};
use crate::panels::SCENE_ROOT_KEY;
use me_agent::{AgentRunState, ContextAttachment};
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{pick_entity_ray, screen_to_world_ray, DebugViewMode, ExtractedScene, GizmoMode, SceneRenderer};
use me_ui::{UiNodeId, UiRect, UiTree};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

#[derive(Clone, Debug)]
enum ActiveDrag {
    Orbit,
    Pan,
    ScrubTransform { kind: String, start_x: f32, initial: LocalTransform },
    Slider { id: String, rect: UiRect },
    Splitter { id: String, start_pos: [f32; 2], start_val: f32 },
}

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3],
    active_drag: Option<ActiveDrag>,
}

/// Climb from the hit node to the first interactive ancestor (names without `::`).
pub fn resolve_hit(tree: &UiTree, mut id: UiNodeId) -> Option<(String, UiRect)> {
    loop {
        let n = tree.get(id)?;
        if !n.name.contains("::") {
            return Some((n.name.clone(), n.computed_rect));
        }
        id = n.parent?;
    }
}

/// Name of the interactive node under the cursor (used for hover styling).
pub fn hover_name(tree: &UiTree, x: f32, y: f32) -> String {
    tree.hit_test(x, y).and_then(|id| resolve_hit(tree, id)).map(|(n, _)| n).unwrap_or_default()
}

/// First ancestor (inclusive) whose name is one of `regions`.
fn region_at(tree: &UiTree, x: f32, y: f32, regions: &[&str]) -> Option<String> {
    let mut id = tree.hit_test(x, y)?;
    loop {
        let n = tree.get(id)?;
        if regions.contains(&n.name.as_str()) {
            return Some(n.name.clone());
        }
        id = n.parent?;
    }
}

fn push_text(state: &mut EditorState, s: &str) {
    match state.focused_input {
        FocusedInput::AgentPrompt => state.agent_draft.push_str(s),
        FocusedInput::HierarchySearch => state.hierarchy_search.push_str(s),
        FocusedInput::AssetSearch => state.asset_search.push_str(s),
        FocusedInput::ProjectSearch => state.project_search.push_str(s),
        FocusedInput::ConsoleSearch => state.console_search.push_str(s),
        FocusedInput::None => {}
    }
}

impl EditorInputController {
    pub fn handle_key_event(&mut self, event: &KeyEvent, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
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
                        FocusedInput::AgentPrompt => { state.agent_draft.pop(); }
                        FocusedInput::HierarchySearch => { state.hierarchy_search.pop(); state.hier_scroll = 0.0; }
                        FocusedInput::AssetSearch => { state.asset_search.pop(); state.assets_scroll = 0.0; }
                        FocusedInput::ProjectSearch => { state.project_search.pop(); state.project_scroll = 0.0; }
                        FocusedInput::ConsoleSearch => { state.console_search.pop(); }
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
                    push_text(state, &clean);
                    state.hier_scroll = 0.0;
                    state.assets_scroll = 0.0;
                    state.project_scroll = 0.0;
                }
            }
            return;
        }

        let Some(code) = code else { return };
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        match code {
            KeyCode::Escape if pressed => state.open_menu = OpenMenu::None,
            KeyCode::KeyZ if pressed && ctrl => { let _ = state.undo(app); }
            KeyCode::KeyY if pressed && ctrl => { let _ = state.redo(app); }
            KeyCode::KeyD if pressed && ctrl => state.duplicate_selected(app),
            KeyCode::KeyS if pressed && ctrl => state.save_current_scene(app),
            KeyCode::KeyN if pressed && ctrl && shift => state.spawn_gameobject("empty", None, app),
            KeyCode::KeyN if pressed && alt && shift => state.spawn_gameobject("child", state.selected, app),
            KeyCode::KeyN if pressed && ctrl => state.reset_default_scene(app),
            KeyCode::KeyF if pressed && ctrl && shift => state.align_selected_with_view(app),
            KeyCode::KeyF if pressed && ctrl && alt => state.move_selected_to_view(app),
            KeyCode::KeyP if pressed && ctrl && alt => state.step_play_frame(app),
            KeyCode::KeyP if pressed && ctrl && shift => state.toggle_pause(),
            KeyCode::KeyP if pressed && ctrl => toggle_play(state, app),
            KeyCode::KeyR if pressed && ctrl => { state.refresh_assets(); state.log("INFO", "Refreshed Asset Database"); }
            KeyCode::KeyC if pressed && ctrl && shift => toggle_bottom(state, BottomTab::Console, false),
            KeyCode::Digit1 if pressed && ctrl => state.viewport_tab = ViewportTab::Scene,
            KeyCode::Digit2 if pressed && ctrl => state.viewport_tab = ViewportTab::Game,
            KeyCode::Digit7 if pressed && ctrl => toggle_bottom(state, BottomTab::Profiler, false),
            KeyCode::KeyB if pressed && ctrl => state.show_sidebar = !state.show_sidebar,
            KeyCode::KeyJ if pressed && ctrl => state.show_bottom = !state.show_bottom,
            KeyCode::Delete if pressed => state.delete_selected(app),
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW if !ctrl => {
                if pressed { state.gizmo_mode = GizmoMode::Translate; }
                self.move_axes[2] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyS if !ctrl => self.move_axes[2] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyA if !ctrl => self.move_axes[0] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyD if !ctrl => self.move_axes[0] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyQ if !ctrl => self.move_axes[1] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyE if !ctrl => {
                if pressed { state.gizmo_mode = GizmoMode::Rotate; }
                self.move_axes[1] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyR if pressed && !ctrl => state.gizmo_mode = GizmoMode::Scale,
            KeyCode::Space if pressed => toggle_play(state, app),
            KeyCode::Digit1 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Lit),
            KeyCode::Digit2 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Normal),
            KeyCode::Digit3 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Albedo),
            KeyCode::Digit4 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Wireframe),
            KeyCode::Digit5 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Depth),
            KeyCode::Digit6 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Overdraw),
            _ => {}
        }
    }

    pub fn handle_ime_commit(&self, text: &str, state: &mut EditorState) {
        state.ime_preedit.clear();
        push_text(state, text);
    }

    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, state: &mut EditorState, app: &mut App) {
        let dx = x - self.cursor_px[0];
        let dy = y - self.cursor_px[1];
        self.cursor_px = [x, y];
        let Some(drag) = self.active_drag.clone() else { return };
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
                let rot_delta = (x - start_x) * 0.5;
                if let Some(e) = state.selected
                    && let Some(mut tr) = app.world.get_mut::<LocalTransform>(e)
                {
                    *tr = initial;
                    let rot = |axis: usize| {
                        let mut deg = quat_to_euler_deg(initial.rotation);
                        deg[axis] += rot_delta;
                        euler_deg_to_quat(deg)
                    };
                    match kind.as_str() {
                        "Pos_X" => tr.translation[0] += delta,
                        "Pos_Y" => tr.translation[1] += delta,
                        "Pos_Z" => tr.translation[2] += delta,
                        "Rot_X" => tr.rotation = rot(0),
                        "Rot_Y" => tr.rotation = rot(1),
                        "Rot_Z" => tr.rotation = rot(2),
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
                "Splitter_Left" => state.left_w = (start_val + (x - start_pos[0])).clamp(200.0, 520.0),
                "Splitter_LeftV" => state.left_split_ratio = (start_val + (y - start_pos[1]) / 700.0).clamp(0.2, 0.8),
                "Splitter_Insp" => state.insp_w = (start_val - (x - start_pos[0])).clamp(260.0, 560.0),
                "Splitter_Bottom" => state.bottom_h = (start_val - (y - start_pos[1])).clamp(120.0, 640.0),
                _ => {}
            },
        }
    }

    /// Wheel: scroll the panel under the cursor; zoom the camera only over the scene viewport.
    pub fn handle_wheel(&self, delta: MouseScrollDelta, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 40.0,
        };
        let region = tree.and_then(|t| {
            region_at(
                t,
                self.cursor_px[0],
                self.cursor_px[1],
                &["scene_view", "HierarchySection", "AssetsSection", "ProjectMain", "ConsoleBody", "InspectorBody", "ProjectFolders"],
            )
        });
        let max = state.scroll_max.get();
        let step = lines * 3.0 * 22.0;
        match region.as_deref() {
            Some("HierarchySection") => state.hier_scroll = (state.hier_scroll - step).clamp(0.0, max[0]),
            Some("AssetsSection") => state.assets_scroll = (state.assets_scroll - step).clamp(0.0, max[1]),
            Some("ProjectMain") => state.project_scroll = (state.project_scroll - step).clamp(0.0, max[2]),
            Some("InspectorBody") => state.insp_scroll = (state.insp_scroll - step).clamp(0.0, max[3]),
            Some("ConsoleBody") => state.console_scroll = (state.console_scroll + lines * 3.0).clamp(0.0, state.console_logs.len() as f32),
            Some("scene_view") => zoom_camera(state, app, lines),
            None if tree.is_none() => zoom_camera(state, app, lines),
            _ => {}
        }
    }

    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        btn_state: ElementState,
        tree: &UiTree,
        state: &mut EditorState,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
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

        let Some((name, rect)) = tree.hit_test(self.cursor_px[0], self.cursor_px[1]).and_then(|id| resolve_hit(tree, id)) else {
            state.open_menu = OpenMenu::None;
            return;
        };

        if name == "scene_view" && button != MouseButton::Left {
            state.open_menu = OpenMenu::None;
            state.focus_panel = FocusPanel::Scene;
            self.active_drag = Some(if button == MouseButton::Right { ActiveDrag::Orbit } else { ActiveDrag::Pan });
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        if !matches!(
            name.as_str(),
            "AgentPromptInput" | "HierarchySearchInput" | "AssetSearchInput" | "ProjectSearchInput" | "ConsoleSearchInput"
        ) {
            state.focused_input = FocusedInput::None;
        }

        if name.starts_with("Splitter_") {
            let start_val = match name.as_str() {
                "Splitter_Left" => state.left_w,
                "Splitter_LeftV" => state.left_split_ratio,
                "Splitter_Insp" => state.insp_w,
                "Splitter_Bottom" => state.bottom_h,
                _ => 0.0,
            };
            self.active_drag = Some(ActiveDrag::Splitter { id: name, start_pos: self.cursor_px, start_val });
            state.open_menu = OpenMenu::None;
            return;
        }
        if let Some(kind) = name.strip_prefix("Scrub_")
            && let Some(e) = state.selected
            && let Some(initial) = app.world.get::<LocalTransform>(e).copied()
        {
            self.active_drag = Some(ActiveDrag::ScrubTransform { kind: kind.to_string(), start_x: self.cursor_px[0], initial });
            state.open_menu = OpenMenu::None;
            state.focus_panel = FocusPanel::Inspector;
            return;
        }
        if name.starts_with("Slider_") {
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            apply_slider_value(&name, t, state, app);
            self.active_drag = Some(ActiveDrag::Slider { id: name, rect });
            state.open_menu = OpenMenu::None;
            return;
        }

        // Popover triggers (toggle).
        let menu_for = match name.as_str() {
            "Menu_File" => Some(OpenMenu::File),
            "Menu_Edit" => Some(OpenMenu::Edit),
            "Menu_Assets" => Some(OpenMenu::Assets),
            "Menu_GameObject" => Some(OpenMenu::GameObject),
            "Menu_Component" => Some(OpenMenu::Component),
            "Menu_Window" => Some(OpenMenu::Window),
            "Menu_Help" => Some(OpenMenu::Help),
            "LayoutMenuBtn" => Some(OpenMenu::Layout),
            "Hier_Create" => Some(OpenMenu::Create),
            "OpenAddCompBtn" => Some(OpenMenu::AddComponent),
            "InspMeshField" => Some(OpenMenu::MeshPick),
            "CycleShaderBtn" => Some(OpenMenu::ShaderPick),
            "ShadingBtn" => Some(OpenMenu::Shading),
            "GameAspectBtn" => Some(OpenMenu::GameAspect),
            _ => None,
        };
        if let Some(m) = menu_for {
            state.open_menu = if state.open_menu == m { OpenMenu::None } else { m };
            return;
        }
        state.open_menu = OpenMenu::None;
        let dbl = state.register_click(&name);

        if handle_unity_command(&name, state, app, renderer.as_deref_mut()) {
            return;
        }

        match name.as_str() {
            // Window chrome
            "WinMinBtn" => state.window_action = Some(WindowAction::Minimize),
            "WinMaxBtn" => state.window_action = Some(WindowAction::ToggleMaximize),
            "WinCloseBtn" => state.window_action = Some(WindowAction::Close),
            "TitleDragArea" => state.window_action = Some(if dbl { WindowAction::ToggleMaximize } else { WindowAction::Drag }),

            // Text inputs
            "AgentPromptInput" => state.focused_input = FocusedInput::AgentPrompt,
            "HierarchySearchInput" => { state.focused_input = FocusedInput::HierarchySearch; state.focus_panel = FocusPanel::Hierarchy; }
            "AssetSearchInput" => { state.focused_input = FocusedInput::AssetSearch; state.focus_panel = FocusPanel::Assets; }
            "ProjectSearchInput" => { state.focused_input = FocusedInput::ProjectSearch; state.focus_panel = FocusPanel::Project; }
            "ConsoleSearchInput" => state.focused_input = FocusedInput::ConsoleSearch,

            // Activity bar / layout
            "Act_Sidebar" | "ToggleSidebarBtn" => state.show_sidebar = !state.show_sidebar,
            "Act_Project" | "Win_Project" => toggle_bottom(state, BottomTab::Project, name == "Act_Project"),
            "Act_Console" | "Win_Console" | "StatusProblemsBtn" => toggle_bottom(state, BottomTab::Console, name == "Act_Console"),
            "Act_Chat" | "Win_Chat" => toggle_right(state, RightTab::Chat, name == "Act_Chat"),
            "Win_Inspector" => toggle_right(state, RightTab::Inspector, false),
            "ToggleBottomBtn" => state.show_bottom = !state.show_bottom,
            "ToggleRightBtn" => state.show_right = !state.show_right,
            "RightTab_Inspector" => state.right_tab = RightTab::Inspector,
            "RightTab_Chat" => state.right_tab = RightTab::Chat,
            "Tab_Project" => state.bottom_tab = BottomTab::Project,
            "Tab_Console" => state.bottom_tab = BottomTab::Console,

            // Edit
            "UndoButton" => { let _ = state.undo(app); }
            "RedoButton" => { let _ = state.redo(app); }
            "HierDupBtn" => state.duplicate_selected(app),
            "HierDelBtn" => state.delete_selected(app),
            "InspFocusBtn" => state.focus_selected(app),

            // Scene view
            "GizmoMoveBtn" => state.gizmo_mode = GizmoMode::Translate,
            "GizmoRotBtn" => state.gizmo_mode = GizmoMode::Rotate,
            "GizmoScaleBtn" => state.gizmo_mode = GizmoMode::Scale,
            "ToggleGridBtn" => state.show_grid = !state.show_grid,
            "CamPreset_X" => state.set_camera_preset("X", app),
            "CamPreset_Y" => state.set_camera_preset("Y", app),
            "CamPreset_Z" => state.set_camera_preset("Z", app),
            "CamPreset_Persp" => state.set_camera_preset("Persp", app),
            "scene_view" => {
                state.focus_panel = FocusPanel::Scene;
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

            // Hierarchy
            "Fold_Hierarchy" => state.fold_hierarchy = !state.fold_hierarchy,
            "Fold_SceneRoot" => toggle_set(&mut state.collapsed_nodes, SCENE_ROOT_KEY),
            "HierSceneRoot" => { state.focus_panel = FocusPanel::Hierarchy; state.select_entity(None, app); }
            "HierCollapseAll" => {
                let all: Vec<u64> = app.world.query_filtered::<Entity, me_ecs::With<me_ecs::ParentEntity>>().iter(&app.world).filter_map(|e| app.world.get::<me_ecs::ParentEntity>(e).map(|p| p.0.to_bits())).collect();
                state.collapsed_nodes.extend(all);
                state.hier_scroll = 0.0;
            }

            // Inspector
            "Fold_Transform" => state.fold_transform = !state.fold_transform,
            "Fold_Mesh" => state.fold_mesh = !state.fold_mesh,
            "Fold_Light" => state.fold_light = !state.fold_light,
            "Fold_Camera" => state.fold_camera = !state.fold_camera,
            "InspResetTransformBtn" => state.edit_selected_transform(app, |t| *t = LocalTransform::IDENTITY, "reset_transform"),

            // Assets / Project
            "Fold_Assets" => state.fold_assets = !state.fold_assets,
            "AssetRefreshBtn" => {
                state.refresh_assets();
                state.log("INFO", format!("Asset database refreshed ({} entries)", state.asset_index.len()));
            }
            "AssetCollapseAll" => {
                let root = state.assets_root.clone();
                state.expanded_dirs.clear();
                state.expanded_dirs.insert(root);
                state.assets_scroll = 0.0;
            }
            "AssetFold_Root" => toggle_dir(state, state.assets_root.clone()),
            "AssetDir_Root" | "ProjDir_Root" => {
                state.focus_panel = if name == "AssetDir_Root" { FocusPanel::Assets } else { FocusPanel::Project };
                state.selected_asset = None;
                let root = state.assets_root.clone();
                state.open_folder(root);
            }
            "Fav_Models" | "Fav_Textures" | "Fav_Scenes" => {
                state.focus_panel = FocusPanel::Project;
                state.project_favorite = Some(match name.as_str() {
                    "Fav_Models" => AssetFavorite::AllModels,
                    "Fav_Textures" => AssetFavorite::AllTextures,
                    _ => AssetFavorite::AllScenes,
                });
                state.project_scroll = 0.0;
                state.selected_asset = None;
            }
            "ProjZoomList" => state.project_zoom = ZOOM_MIN,
            "ProjZoomGrid" => state.project_zoom = 96.0,

            // Console
            "ConsoleClearBtn" => state.clear_console(),
            "ConsoleFilter_Info" => toggle_filter(state, ConsoleFilter::Info),
            "ConsoleFilter_Warn" => toggle_filter(state, ConsoleFilter::Warn),
            "ConsoleFilter_Err" => toggle_filter(state, ConsoleFilter::Error),

            // Agent
            "AgentNewChatBtn" => {
                let model = state.agent.sessions.active().model_id.clone();
                state.agent.sessions.new_session(model);
                state.show_sessions_drawer = false;
            }
            "AgentHistoryBtn" => state.show_sessions_drawer = !state.show_sessions_drawer,
            "AgentModeBtn" => {
                let next = state.agent.sessions.active().mode.next();
                state.agent.sessions.active_mut().mode = next;
            }
            "AgentModelBtn" => {
                let cur = state.agent.sessions.active().model_id.clone();
                let next = state.agent.providers.next_model_id(&cur);
                state.agent.sessions.active_mut().model_id = next;
            }
            "AgentAttachBtn" => state.agent.sessions.active_mut().attach(ContextAttachment::ActiveScene),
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

            other => self.route_dynamic(other, dbl, state, app, renderer),
        }
    }

    fn route_dynamic(&mut self, other: &str, dbl: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Some(bits) = other.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
            state.focus_panel = FocusPanel::Hierarchy;
            state.select_entity(Some(Entity::from_bits(bits)), app);
            if dbl {
                state.focus_selected(app);
            }
        } else if let Some(bits) = other.strip_prefix("Fold_Ent_").and_then(|s| s.parse::<u64>().ok()) {
            toggle_set(&mut state.collapsed_nodes, bits);
        } else if let Some(i) = other.strip_prefix("AssetFold_").and_then(|s| s.parse::<usize>().ok()) {
            if let Some(e) = state.asset_index.get(i) {
                toggle_dir(state, e.path.clone());
            }
        } else if let Some(i) = other.strip_prefix("AssetRow_").and_then(|s| s.parse::<usize>().ok()) {
            state.focus_panel = FocusPanel::Assets;
            if let Some(e) = state.asset_index.get(i).cloned() {
                click_asset(state, e.path, e.is_dir, dbl, app, renderer);
            }
        } else if let Some(i) = other.strip_prefix("ProjDir_").and_then(|s| s.parse::<usize>().ok()) {
            state.focus_panel = FocusPanel::Project;
            if let Some(e) = state.asset_index.get(i).cloned() {
                state.selected_asset = None;
                state.open_folder(e.path);
                if dbl {
                    let p = state.current_dir.clone();
                    toggle_dir(state, p);
                }
            }
        } else if let Some(i) = other.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
            state.focus_panel = FocusPanel::Project;
            if let Some(e) = state.project_items().get(i).cloned() {
                if dbl {
                    state.open_asset(&e.path, app, renderer);
                } else {
                    state.selected_asset = Some(e.path);
                }
            }
        } else if let Some(i) = other.strip_prefix("Crumb_").and_then(|s| s.parse::<usize>().ok()) {
            let rel = state.current_dir.strip_prefix(&state.assets_root).map(|p| p.to_path_buf()).unwrap_or_default();
            let mut dir = state.assets_root.clone();
            for comp in rel.components().take(i) {
                dir.push(comp);
            }
            state.selected_asset = None;
            state.open_folder(dir);
        } else if let Some(mid) = other.strip_prefix("MatMesh_").and_then(|s| s.parse::<u32>().ok()) {
            state.edit_selected_mesh(app, |m| m.mesh_id = mid);
        } else if let Some(sm) = other.strip_prefix("Shader_").and_then(|s| s.parse::<u32>().ok()) {
            state.edit_selected_mesh(app, |m| m.shading_model = sm);
        } else if let Some(idx) = other.strip_prefix("AgentChip_").and_then(|s| s.parse::<usize>().ok()) {
            state.agent.sessions.active_mut().detach(idx);
        } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
            state.agent.sessions.switch_to(sid);
            state.show_sessions_drawer = false;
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
        state.cam_target += rot * delta * (7.0 * dt);
        state.apply_camera_to_world(app);
    }
}
