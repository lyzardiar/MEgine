//! Interactive input controller for the PinK editor:
//! - Typing + Backspace + Enter + Windows IME for every search box and the Agent composer
//! - RMB orbit / MMB pan / wheel zoom (scene only) / F focus / WASD+QE fly camera
//! - Wheel scrolling routed to the panel under the cursor (Hierarchy, Assets, Project, Console, Inspector)
//! - Drag scrub on Transform fields, sliders, panel splitters
//! - Click routing by stable node IDs; decorative `parent::part` children resolve to their parent.

use crate::control_actions::{
    apply_slider_value, handle_unity_command, route_dynamic_click, toggle_bottom,
    toggle_dir, toggle_right, toggle_set, zoom_camera,
};
use crate::gizmo_drag::{apply_gizmo_drag, scene_ray, try_begin_gizmo_drag, update_gizmo_hover, GizmoDragState};
use crate::insp_widgets::fmt_num;
use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::panels::SCENE_ROOT_KEY;
use crate::project_panel::ZOOM_MIN;
use crate::state::{
    euler_deg_to_quat, quat_to_euler_deg, AssetFavorite, BottomTab, EditorState,
    FocusPanel, FocusedInput, OpenMenu, RightTab, WindowAction,
};
use me_agent::{AgentRunState, ContextAttachment};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{pick_entity_ray_filtered, GizmoMode, SceneRenderer};
use me_ui::{UiNodeId, UiRect, UiTree};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::ModifiersState;

#[derive(Clone, Debug)]
pub(crate) enum ActiveDrag {
    Orbit,
    Pan,
    Gizmo(GizmoDragState),
    HierReparent { entity: Entity, start_y: f32, active: bool },
    ScrubTransform { kind: String, start_x: f32, initial: LocalTransform },
    Slider { id: String, rect: UiRect },
    Splitter { id: String, start_pos: [f32; 2], start_val: f32 },
}

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3],
    pub(crate) active_drag: Option<ActiveDrag>,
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

impl EditorInputController {
    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        let dx = x - self.cursor_px[0];
        let dy = y - self.cursor_px[1];
        self.cursor_px = [x, y];
        let Some(drag) = self.active_drag.clone() else {
            if let Some(t) = tree {
                update_gizmo_hover(t, [x, y], state, app);
            }
            return;
        };
        match drag {
            ActiveDrag::Orbit => {
                if !state.scene_is_2d {
                    state.cam_yaw -= dx * 0.006;
                    state.cam_pitch = (state.cam_pitch - dy * 0.006).clamp(-1.45, 1.45);
                }
            }
            ActiveDrag::Pan => {
                let (_, rot) = state.scene_camera_pose();
                let right = rot * Vec3::X;
                let up = rot * Vec3::Y;
                let speed = state.cam_distance * 0.0018;
                state.cam_target += (-right * dx + up * dy) * speed;
            }
            ActiveDrag::Gizmo(g) => {
                apply_gizmo_drag(&g, [x, y], self.modifiers.control_key(), state, app);
            }
            ActiveDrag::HierReparent { entity, start_y, mut active } => {
                if !active && (y - start_y).abs() > 5.0 {
                    active = true;
                    state.hier_drag_entity = Some(entity);
                    self.active_drag = Some(ActiveDrag::HierReparent { entity, start_y, active });
                }
                if active && let Some(t) = tree {
                    let over = hover_name(t, x, y);
                    state.hier_drop_target = if over == "HierSceneRoot" {
                        Some(SCENE_ROOT_KEY)
                    } else {
                        over.strip_prefix("EntityRow_")
                            .and_then(|s| s.parse::<u64>().ok())
                            .filter(|&b| b != entity.to_bits())
                    };
                }
            }
            ActiveDrag::ScrubTransform { kind, start_x, initial } => {
                if (x - start_x).abs() < 3.0 {
                    return;
                }
                let delta = (x - start_x) * 0.02;
                let rot_delta = (x - start_x) * 0.5;
                if let Some(e) = state.inspected_entity()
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
                        "Scale_X" => {
                            let v = (tr.scale[0] + delta).max(0.05);
                            if state.uniform_scale_lock { tr.scale = [v; 3]; } else { tr.scale[0] = v; }
                        }
                        "Scale_Y" => {
                            let v = (tr.scale[1] + delta).max(0.05);
                            if state.uniform_scale_lock { tr.scale = [v; 3]; } else { tr.scale[1] = v; }
                        }
                        "Scale_Z" => {
                            let v = (tr.scale[2] + delta).max(0.05);
                            if state.uniform_scale_lock { tr.scale = [v; 3]; } else { tr.scale[2] = v; }
                        }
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
            let released = self.active_drag.take();
            if let Some(ActiveDrag::HierReparent { entity, active: true, .. }) = released {
                if let Some(target) = state.hier_drop_target.take() {
                    let new_parent = if target == SCENE_ROOT_KEY { None } else { Some(Entity::from_bits(target)) };
                    state.reparent_entity(entity, new_parent, app);
                }
                state.hier_drag_entity = None;
                return;
            }
            state.hier_drag_entity = None;
            state.hier_drop_target = None;
            let commit_initial = match released {
                Some(ActiveDrag::ScrubTransform { kind, start_x, initial }) => {
                    if (self.cursor_px[0] - start_x).abs() < 3.0 {
                        // Click without drag -> focus numeric text input!
                        let cur_val = match kind.as_str() {
                            "Pos_X" => initial.translation[0],
                            "Pos_Y" => initial.translation[1],
                            "Pos_Z" => initial.translation[2],
                            "Rot_X" => quat_to_euler_deg(initial.rotation)[0],
                            "Rot_Y" => quat_to_euler_deg(initial.rotation)[1],
                            "Rot_Z" => quat_to_euler_deg(initial.rotation)[2],
                            "Scale_X" => initial.scale[0],
                            "Scale_Y" => initial.scale[1],
                            "Scale_Z" => initial.scale[2],
                            _ => 0.0,
                        };
                        state.numeric_field = Some(kind);
                        state.numeric_draft = fmt_num(cur_val);
                        state.focused_input = FocusedInput::InspectorNumber;
                        return;
                    }
                    Some((initial, "scrub_transform"))
                }
                Some(ActiveDrag::Gizmo(g)) => Some((g.initial, "gizmo_transform")),
                _ => None,
            };
            if let Some((initial, label)) = commit_initial
                && let Some(e) = state.selected
                && let Some(final_tr) = app.world.get::<LocalTransform>(e).copied()
                && final_tr != initial
            {
                if let Some(mut cur) = app.world.get_mut::<LocalTransform>(e) {
                    *cur = initial;
                }
                state.edit_selected_transform(app, |t| *t = final_tr, label);
            }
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
        if button == MouseButton::Right {
            if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
                state.focus_panel = FocusPanel::Hierarchy;
                state.select_entity(Some(Entity::from_bits(bits)), app);
                state.context_pos = self.cursor_px;
                state.open_menu = OpenMenu::HierContext;
            } else if name == "HierSceneRoot" || name == "HierarchyBody" || name == "HierarchySection" {
                state.focus_panel = FocusPanel::Hierarchy;
                state.context_pos = self.cursor_px;
                state.open_menu = OpenMenu::HierContext;
            } else if let Some(i) = name.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
                state.focus_panel = FocusPanel::Project;
                if let Some(e) = state.project_items().get(i).cloned() {
                    state.selected_asset = Some(e.path);
                }
                state.context_pos = self.cursor_px;
                state.open_menu = OpenMenu::ProjectContext;
            } else if name == "ProjectGrid" || name == "ProjectMain" || name == "ProjectBody" {
                state.focus_panel = FocusPanel::Project;
                state.context_pos = self.cursor_px;
                state.open_menu = OpenMenu::ProjectContext;
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        if !matches!(
            name.as_str(),
            "AgentPromptInput" | "HierarchySearchInput" | "HierRenameInput" | "InspEntityName" | "AssetSearchInput" | "ProjectSearchInput" | "ConsoleSearchInput"
        ) && !name.starts_with("Scrub_")
        {
            match state.focused_input {
                FocusedInput::HierarchyRename => state.commit_rename(app),
                FocusedInput::InspectorName => commit_inspector_name(state, app),
                FocusedInput::InspectorNumber => commit_inspector_number(state, app),
                _ => {}
            }
            state.focused_input = FocusedInput::None;
        }
        if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
            self.active_drag = Some(ActiveDrag::HierReparent {
                entity: Entity::from_bits(bits),
                start_y: self.cursor_px[1],
                active: false,
            });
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
            self.active_drag = Some(ActiveDrag::Slider { id: name.clone(), rect });
            if !name.starts_with("Slider_Color") {
                state.open_menu = OpenMenu::None;
            }
            return;
        }
        if name == "ColorPickerPopover" {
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
            "InspTagPick" => Some(OpenMenu::TagPick),
            "InspLayerPick" => Some(OpenMenu::LayerPick),
            "RbKindPickBtn" => Some(OpenMenu::BodyKindPick),
            "ColShapePickBtn" => Some(OpenMenu::ColliderShapePick),
            "AudioClipPickBtn" => Some(OpenMenu::AudioClipPick),
            "ProjCreateBtn" => Some(OpenMenu::ProjectCreate),
            "ProjTypeFilterBtn" => Some(OpenMenu::ProjectTypeFilter),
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
            "game_view" => state.focus_panel = FocusPanel::Game,
            "scene_view" => {
                state.focus_panel = FocusPanel::Scene;
                if state.gizmo_mode == GizmoMode::View {
                    self.active_drag = Some(ActiveDrag::Pan);
                } else if let Some(g) = try_begin_gizmo_drag(self.cursor_px, rect, state, app) {
                    self.active_drag = Some(ActiveDrag::Gizmo(g));
                } else {
                    let ray = scene_ray(state, self.cursor_px, rect);
                    let hidden = &state.hidden_entities;
                    let locked = &state.locked_entities;
                    let picked = pick_entity_ray_filtered(&mut app.world, ray, |e| {
                        let b = e.to_bits();
                        !hidden.contains(&b) && !locked.contains(&b)
                    })
                    .map(|h| h.entity)
                    .filter(|&e| EditorState::is_entity_active(app, e));
                    state.select_entity(picked, app);
                }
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
            "Fav_Models" | "Fav_Textures" | "Fav_Scenes" | "Fav_Materials" | "Fav_Scripts" => {
                state.focus_panel = FocusPanel::Project;
                state.project_favorite = Some(match name.as_str() {
                    "Fav_Models" => AssetFavorite::AllModels,
                    "Fav_Textures" => AssetFavorite::AllTextures,
                    "Fav_Scenes" => AssetFavorite::AllScenes,
                    "Fav_Materials" => AssetFavorite::AllMaterials,
                    _ => AssetFavorite::AllScripts,
                });
                state.project_scroll = 0.0;
                state.selected_asset = None;
            }
            "ProjZoomList" => state.project_zoom = ZOOM_MIN,
            "ProjZoomGrid" => state.project_zoom = 96.0,

            // Console
            "ConsoleClearBtn" => state.clear_console(),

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

            other => route_dynamic_click(other, dbl, state, app, renderer),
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
