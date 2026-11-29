//! Interactive input controller for the Unity-aligned native editor:
//! - True recursive Dock tab drag-and-drop (5-zone split/merge + float detach), dynamic splitters, floating window move/resize
//! - Zero-blind-spot right-click routing across Project, Hierarchy, Scene (click vs orbit drag), Inspector components, Dock tabs, Console
//! - Cascading submenu hover-open + top menu bar hover-switch
//! - Interactive 3D Preview orbit/zoom + Transform/UV drag scrub + Gizmo ray picking.

use crate::control_actions::{
    apply_slider_value, handle_unity_command, parse_dock_tab_id, route_dynamic_click, toggle_dir,
    toggle_set,
};
pub use crate::controls_ctx::{hover_name, resolve_hit};
use crate::controls_ctx::{
    apply_scrub_transform, apply_scrub_uv, commit_transform_drag, compute_dock_drop,
    dispatch_right_click, route_wheel_scroll, sync_focus_panel_from_tab, update_menu_hover,
};
use crate::gizmo_drag::{apply_gizmo_drag, scene_ray, try_begin_gizmo_drag, update_gizmo_hover, GizmoDragState};
use crate::insp_widgets::fmt_num;
use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::panels::SCENE_ROOT_KEY;
use crate::project_panel::ZOOM_MIN;
use crate::state::{
    quat_to_euler_deg, AssetFavorite, DockDragPreview, EditorState, FocusPanel, FocusedInput,
    OpenMenu, WindowAction,
};
use me_agent::{AgentRunState, ContextAttachment};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use me_render::{pick_entity_ray_filtered, GizmoMode, MeshRenderer, SceneRenderer};
use me_ui::{SplitAxis, UiRect, UiTree};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::ModifiersState;

#[derive(Clone, Debug)]
pub(crate) enum ActiveDrag {
    SceneRmb { start_pos: [f32; 2], rect: UiRect, orbiting: bool },
    Pan,
    PreviewOrbit,
    Gizmo(GizmoDragState),
    HierReparent { entity: Entity, start_y: f32, active: bool },
    DockTab { src_path: String, src_idx: usize, label: String, start_pos: [f32; 2], active: bool },
    DockSplitter { path: String, axis: SplitAxis, parent_rect: UiRect },
    FloatMove { wid: u64, offset: [f32; 2] },
    FloatResize { wid: u64, start_pos: [f32; 2], start_size: [f32; 2] },
    ScrubTransform { kind: String, start_x: f32, initial: LocalTransform },
    ScrubUv { kind: String, start_x: f32, initial: [f32; 4] },
    Slider { id: String, rect: UiRect },
    LeftSplitV { start_y: f32, start_val: f32 },
}

#[derive(Default)]
pub struct EditorInputController {
    pub modifiers: ModifiersState,
    pub cursor_px: [f32; 2],
    pub move_axes: [f32; 3],
    pub(crate) active_drag: Option<ActiveDrag>,
}

impl EditorInputController {
    pub fn handle_cursor_moved(&mut self, x: f32, y: f32, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        let dx = x - self.cursor_px[0];
        let dy = y - self.cursor_px[1];
        self.cursor_px = [x, y];

        if let Some(t) = tree {
            update_menu_hover(t, x, y, state);
        }

        let Some(drag) = self.active_drag.clone() else {
            if let Some(t) = tree {
                update_gizmo_hover(t, [x, y], state, app);
            }
            return;
        };

        match drag {
            ActiveDrag::SceneRmb { start_pos, rect, mut orbiting } => {
                if !orbiting && ((x - start_pos[0]).hypot(y - start_pos[1]) >= 3.5) {
                    orbiting = true;
                    self.active_drag = Some(ActiveDrag::SceneRmb { start_pos, rect, orbiting });
                }
                if orbiting && !state.scene_is_2d {
                    state.cam_yaw -= dx * 0.006;
                    state.cam_pitch = (state.cam_pitch - dy * 0.006).clamp(-1.45, 1.45);
                }
            }
            ActiveDrag::Pan => {
                let (_, rot) = state.scene_camera_pose();
                let speed = state.cam_distance * 0.0018;
                state.cam_target += (-(rot * Vec3::X) * dx + (rot * Vec3::Y) * dy) * speed;
            }
            ActiveDrag::PreviewOrbit => {
                state.preview_yaw += dx * 0.012;
                state.preview_pitch = (state.preview_pitch + dy * 0.012).clamp(-1.35, 1.35);
            }
            ActiveDrag::Gizmo(g) => apply_gizmo_drag(&g, [x, y], self.modifiers.control_key(), state, app),
            ActiveDrag::HierReparent { entity, start_y, mut active } => {
                if !active && (y - start_y).abs() > 5.0 {
                    active = true;
                    state.hier_drag_entity = Some(entity);
                    self.active_drag = Some(ActiveDrag::HierReparent { entity, start_y, active });
                }
                if active
                    && let Some(t) = tree
                {
                    let over = hover_name(t, x, y);
                    state.hier_drop_target = if over == "HierSceneRoot" {
                        Some(SCENE_ROOT_KEY)
                    } else {
                        over.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()).filter(|&b| b != entity.to_bits())
                    };
                }
            }
            ActiveDrag::DockTab { src_path, src_idx, label, start_pos, mut active } => {
                if !active && (x - start_pos[0]).hypot(y - start_pos[1]) > 6.5 {
                    active = true;
                    self.active_drag = Some(ActiveDrag::DockTab {
                        src_path: src_path.clone(),
                        src_idx,
                        label: label.clone(),
                        start_pos,
                        active,
                    });
                }
                if active {
                    let (target, float_drop) = compute_dock_drop(state, x, y);
                    state.dock_drag = Some(DockDragPreview {
                        src_path,
                        src_idx,
                        label,
                        cursor: [x, y],
                        target,
                        float_drop,
                    });
                }
            }
            ActiveDrag::DockSplitter { path, axis, parent_rect } => {
                let r = match axis {
                    SplitAxis::Horizontal => (x - parent_rect.x) / parent_rect.width.max(1.0),
                    SplitAxis::Vertical => (y - parent_rect.y) / parent_rect.height.max(1.0),
                };
                state.dock.set_split_ratio(&path, r);
            }
            ActiveDrag::FloatMove { wid, offset } => {
                if let Some(fl) = state.dock.floating.iter_mut().find(|f| f.window_id == wid) {
                    fl.position = [x - offset[0], y - offset[1]];
                }
            }
            ActiveDrag::FloatResize { wid, start_pos, start_size } => {
                if let Some(fl) = state.dock.floating.iter_mut().find(|f| f.window_id == wid) {
                    fl.size = [
                        (start_size[0] + (x - start_pos[0])).clamp(260.0, 1400.0),
                        (start_size[1] + (y - start_pos[1])).clamp(180.0, 900.0),
                    ];
                }
            }
            ActiveDrag::LeftSplitV { start_y, start_val } => {
                state.left_split_ratio = (start_val + (y - start_y) / 700.0).clamp(0.2, 0.8);
            }
            ActiveDrag::ScrubTransform { kind, start_x, initial } => apply_scrub_transform(&kind, x, start_x, initial, state, app),
            ActiveDrag::ScrubUv { kind, start_x, initial } => apply_scrub_uv(&kind, x, start_x, initial, state, app),
            ActiveDrag::Slider { id, rect } => {
                let t = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                apply_slider_value(&id, t, state, app);
            }
        }
    }

    pub fn handle_wheel(&self, delta: MouseScrollDelta, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) {
        route_wheel_scroll(self.cursor_px, delta, tree, state, app);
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
            match released {
                Some(ActiveDrag::SceneRmb { rect, orbiting: false, .. }) => {
                    let ray = scene_ray(state, self.cursor_px, rect);
                    let hidden = &state.hidden_entities;
                    let locked = &state.locked_entities;
                    let hit = pick_entity_ray_filtered(&mut app.world, ray, |e| {
                        let b = e.to_bits();
                        !hidden.contains(&b) && !locked.contains(&b)
                    })
                    .filter(|h| EditorState::is_entity_active(app, h.entity));
                    if let Some(h) = hit {
                        state.select_entity(Some(h.entity), app);
                        state.scene_ctx_hit = Some((h.entity, h.point));
                    } else {
                        state.scene_ctx_hit = None;
                    }
                    state.context_pos = self.cursor_px;
                    state.submenu_id = None;
                    state.open_menu = OpenMenu::SceneContext;
                    return;
                }
                Some(ActiveDrag::DockTab { active: true, .. }) => {
                    if let Some(preview) = state.dock_drag.take() {
                        if let Some((dst_path, _, zone)) = preview.target {
                            if state.dock.dock_drop(&preview.src_path, preview.src_idx, &dst_path, zone) {
                                state.layout = crate::state::EditorLayout::Custom;
                                state.log("INFO", format!("Docked '{}' -> {zone:?}", preview.label));
                            }
                        } else if preview.float_drop {
                            let pos = [self.cursor_px[0].max(24.0), self.cursor_px[1].max(48.0)];
                            if state.dock.float_existing_tab(&preview.src_path, preview.src_idx, pos, [460.0, 320.0]).is_some() {
                                state.layout = crate::state::EditorLayout::Custom;
                                state.log("INFO", format!("Detached '{}' to Floating Window", preview.label));
                            }
                        }
                    }
                    return;
                }
                Some(ActiveDrag::DockTab { .. }) => {
                    state.dock_drag = None;
                    return;
                }
                Some(ActiveDrag::HierReparent { entity, active: true, .. }) => {
                    if let Some(target) = state.hier_drop_target.take() {
                        let new_parent = if target == SCENE_ROOT_KEY { None } else { Some(Entity::from_bits(target)) };
                        state.reparent_entity(entity, new_parent, app);
                    }
                    state.hier_drag_entity = None;
                    return;
                }
                Some(ActiveDrag::ScrubUv { kind, start_x, initial }) => {
                    if (self.cursor_px[0] - start_x).abs() < 3.0 {
                        let cur_val = match kind.as_str() {
                            "UvTile_X" => initial[0],
                            "UvTile_Y" => initial[1],
                            "UvOff_X" => initial[2],
                            _ => initial[3],
                        };
                        state.numeric_field = Some(kind);
                        state.numeric_draft = fmt_num(cur_val);
                        state.focused_input = FocusedInput::InspectorNumber;
                    }
                    return;
                }
                Some(ActiveDrag::ScrubTransform { kind, start_x, initial }) => {
                    if (self.cursor_px[0] - start_x).abs() < 3.0 {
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
                    commit_transform_drag(state, app, initial, "scrub_transform");
                }
                Some(ActiveDrag::Gizmo(g)) => commit_transform_drag(state, app, g.initial, "gizmo_transform"),
                _ => {}
            }
            state.hier_drag_entity = None;
            state.hier_drop_target = None;
            return;
        }

        let Some((name, rect)) = tree.hit_test(self.cursor_px[0], self.cursor_px[1]).and_then(|id| resolve_hit(tree, id)) else {
            state.close_menus();
            return;
        };

        if name == "scene_view" && button != MouseButton::Left {
            state.close_menus();
            state.focus_panel = FocusPanel::Scene;
            self.active_drag = Some(if button == MouseButton::Right {
                ActiveDrag::SceneRmb { start_pos: self.cursor_px, rect, orbiting: false }
            } else {
                ActiveDrag::Pan
            });
            return;
        }

        if button == MouseButton::Right {
            self.handle_right_click(&name, tree, state, app);
            return;
        }
        if button != MouseButton::Left {
            return;
        }

        if !matches!(
            name.as_str(),
            "AgentPromptInput" | "HierarchySearchInput" | "HierRenameInput" | "ProjRenameInput" | "InspEntityName" | "AssetSearchInput" | "ProjectSearchInput" | "ConsoleSearchInput"
        ) && !name.starts_with("Scrub_")
        {
            match state.focused_input {
                FocusedInput::HierarchyRename => state.commit_rename(app),
                FocusedInput::ProjectRename => state.commit_asset_rename(),
                FocusedInput::InspectorName => commit_inspector_name(state, app),
                FocusedInput::InspectorNumber => commit_inspector_number(state, app),
                _ => {}
            }
            state.focused_input = FocusedInput::None;
        }

        // Clicking a cascading Submenu header toggles/opens its flyout without closing the root menu!
        if let Some(sub) = name.strip_prefix("MenuSub_") {
            state.submenu_id = Some(sub.to_owned());
            return;
        }
        if name == "ActivePopoverMenu" || name == "ActiveSubPopoverMenu" || name == "ColorPickerPopover" {
            return;
        }

        let dbl = state.register_click(&name);

        // Dock Tab click / double-click Maximize / drag start
        if let Some((path, idx)) = parse_dock_tab_id(&name, "DockTab_") {
            state.close_menus();
            state.dock.activate_tab(&path, idx);
            if let Some(tab) = state.dock.get_tab(&path, idx) {
                sync_focus_panel_from_tab(state, &tab.id);
                if dbl {
                    state.dock.toggle_maximize(tab);
                    return;
                }
                self.active_drag = Some(ActiveDrag::DockTab {
                    src_path: path,
                    src_idx: idx,
                    label: tab.title,
                    start_pos: self.cursor_px,
                    active: false,
                });
            }
            return;
        }
        // Recursive Dock Splitter drag
        if let Some(path) = name.strip_prefix("DockSplit_") {
            state.close_menus();
            if let Some((_, axis, prect)) = state.dock_split_rects.borrow().iter().find(|(p, _, _)| p == path).cloned() {
                self.active_drag = Some(ActiveDrag::DockSplitter { path: path.to_owned(), axis, parent_rect: prect });
            }
            return;
        }
        if name == "Splitter_LeftV" {
            self.active_drag = Some(ActiveDrag::LeftSplitV { start_y: self.cursor_px[1], start_val: state.left_split_ratio });
            return;
        }
        // Floating Dock Window move & resize
        if let Some(wid) = name.strip_prefix("FloatBar_").and_then(|s| s.parse::<u64>().ok()) {
            if let Some(fl) = state.dock.floating.iter().find(|f| f.window_id == wid) {
                self.active_drag = Some(ActiveDrag::FloatMove {
                    wid,
                    offset: [self.cursor_px[0] - fl.position[0], self.cursor_px[1] - fl.position[1]],
                });
            }
            return;
        }
        if let Some(wid) = name.strip_prefix("FloatResize_").and_then(|s| s.parse::<u64>().ok()) {
            if let Some(fl) = state.dock.floating.iter().find(|f| f.window_id == wid) {
                self.active_drag = Some(ActiveDrag::FloatResize { wid, start_pos: self.cursor_px, start_size: fl.size });
            }
            return;
        }

        if name == "MaterialPreviewViewport" {
            state.focus_panel = FocusPanel::Inspector;
            self.active_drag = Some(ActiveDrag::PreviewOrbit);
            return;
        }

        if let Some(bits) = name.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
            self.active_drag = Some(ActiveDrag::HierReparent { entity: Entity::from_bits(bits), start_y: self.cursor_px[1], active: false });
        }

        if let Some(kind) = name.strip_prefix("Scrub_")
            && let Some(e) = state.inspected_entity()
        {
            state.close_menus();
            state.focus_panel = FocusPanel::Inspector;
            if kind.starts_with("Uv") {
                if let Some(mr) = app.world.get::<MeshRenderer>(e) {
                    self.active_drag = Some(ActiveDrag::ScrubUv {
                        kind: kind.to_owned(),
                        start_x: self.cursor_px[0],
                        initial: [mr.uv_tiling[0], mr.uv_tiling[1], mr.uv_offset[0], mr.uv_offset[1]],
                    });
                }
            } else if let Some(initial) = app.world.get::<LocalTransform>(e).copied() {
                self.active_drag = Some(ActiveDrag::ScrubTransform { kind: kind.to_owned(), start_x: self.cursor_px[0], initial });
            }
            return;
        }

        if name.starts_with("Slider_") {
            let t = ((self.cursor_px[0] - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
            apply_slider_value(&name, t, state, app);
            self.active_drag = Some(ActiveDrag::Slider { id: name.clone(), rect });
            if !name.starts_with("Slider_Color") {
                state.close_menus();
            }
            return;
        }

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
            "ShadowModePickBtn" => Some(OpenMenu::ShadowModePick),
            "AlbedoTexPickBtn" => Some(OpenMenu::AlbedoTexPick),
            "NormalTexPickBtn" => Some(OpenMenu::NormalTexPick),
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
            state.submenu_id = None;
            state.open_menu = if state.open_menu == m { OpenMenu::None } else { m };
            return;
        }
        state.close_menus();

        if handle_unity_command(&name, state, app, renderer.as_deref_mut()) {
            return;
        }

        match name.as_str() {
            "WinMinBtn" => state.window_action = Some(WindowAction::Minimize),
            "WinMaxBtn" => state.window_action = Some(WindowAction::ToggleMaximize),
            "WinCloseBtn" => state.window_action = Some(WindowAction::Close),
            "TitleDragArea" => state.window_action = Some(if dbl { WindowAction::ToggleMaximize } else { WindowAction::Drag }),

            "AgentPromptInput" => state.focused_input = FocusedInput::AgentPrompt,
            "HierarchySearchInput" => { state.focused_input = FocusedInput::HierarchySearch; state.focus_panel = FocusPanel::Hierarchy; }
            "AssetSearchInput" => { state.focused_input = FocusedInput::AssetSearch; state.focus_panel = FocusPanel::Assets; }
            "ProjectSearchInput" => { state.focused_input = FocusedInput::ProjectSearch; state.focus_panel = FocusPanel::Project; }
            "ConsoleSearchInput" => { state.focused_input = FocusedInput::ConsoleSearch; state.focus_panel = FocusPanel::Console; }

            "UndoButton" => { let _ = state.undo(app); }
            "RedoButton" => { let _ = state.redo(app); }
            "HierDupBtn" => state.duplicate_selected(app),
            "HierDelBtn" => state.delete_selected(app),
            "InspFocusBtn" => state.focus_selected(app),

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

            "Fold_Hierarchy" => state.fold_hierarchy = !state.fold_hierarchy,
            "Fold_SceneRoot" => toggle_set(&mut state.collapsed_nodes, SCENE_ROOT_KEY),
            "HierSceneRoot" => { state.focus_panel = FocusPanel::Hierarchy; state.select_entity(None, app); }
            "HierCollapseAll" => {
                let all: Vec<u64> = app.world.query_filtered::<Entity, me_ecs::With<me_ecs::ParentEntity>>().iter(&app.world).filter_map(|e| app.world.get::<me_ecs::ParentEntity>(e).map(|p| p.0.to_bits())).collect();
                state.collapsed_nodes.extend(all);
                state.hier_scroll = 0.0;
            }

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
            "ConsoleClearBtn" => state.clear_console(),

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

    fn handle_right_click(&self, name: &str, tree: &UiTree, state: &mut EditorState, app: &mut App) {
        dispatch_right_click(self.cursor_px, name, tree, state, app);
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
