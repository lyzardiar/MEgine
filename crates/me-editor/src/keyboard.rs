//! Panel-aware keyboard & IME input routing:
//! - `Shift+Space`: Toggle Maximize on the focused Dock panel (Unity signature shortcut!)
//! - Panel-aware `F2` (Rename asset in Project vs GameObject in Hierarchy), `Delete` (Delete asset vs GameObject),
//!   `Ctrl+D` (Duplicate asset vs GameObject), `Ctrl+X/C/V` & `Ctrl+Shift+V` (Entity clipboard), `Ctrl+Alt+C` (Copy Asset Path).

use crate::control_actions::{set_view_mode, toggle_play};
use crate::controls::{ActiveDrag, EditorInputController};
use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, ViewportTab};
use me_app::App;
use me_render::{DebugViewMode, GizmoMode, SceneRenderer};
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, PhysicalKey};

pub fn push_text(state: &mut EditorState, s: &str) {
    match state.focused_input {
        FocusedInput::AgentPrompt => state.agent_draft.push_str(s),
        FocusedInput::HierarchySearch => state.hierarchy_search.push_str(s),
        FocusedInput::HierarchyRename => state.rename_draft.push_str(s),
        FocusedInput::ProjectRename => state.asset_rename_draft.push_str(s),
        FocusedInput::InspectorName => state.insp_name_draft.push_str(s),
        FocusedInput::InspectorCanvas => {
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
            state.numeric_draft.push_str(s);
        }
        FocusedInput::InspectorNumber => {
            for ch in s.chars() {
                if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+') {
                    state.numeric_draft.push(ch);
                }
            }
        }
        FocusedInput::AssetSearch => state.asset_search.push_str(s),
        FocusedInput::ProjectSearch => state.project_search.push_str(s),
        FocusedInput::ConsoleSearch => state.console_search.push_str(s),
        FocusedInput::None => {}
    }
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
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if ctrl && code == Some(KeyCode::KeyP) {
            if pressed && !event.repeat {
                commit_canvas_draft(state, app);
                if alt {
                    state.step_play_frame(app);
                } else if shift {
                    state.toggle_pause();
                } else {
                    toggle_play(state, app);
                }
            }
            return;
        }
        if state.game_input.captured {
            if pressed && code == Some(KeyCode::Escape) {
                state.release_game_input();
            } else if pressed && ctrl && code == Some(KeyCode::KeyS) {
                state.save_current_scene(app);
            } else if let Some(code) = code {
                state.game_input.platform.set_key(crate::game_input::key_code(code), pressed);
                state.game_input.platform.modifiers = me_platform::Modifiers { ctrl, shift, alt, super_key: self.modifiers.super_key() };
                if pressed && !ctrl && let Some(text) = &event.text { state.game_input.platform.typed_chars.push_str(text); }
            }
            return;
        }
        if ctrl && pressed && code == Some(KeyCode::KeyS) {
            commit_canvas_draft(state, app);
            state.save_current_scene(app);
            return;
        }

        if state.focused_input != FocusedInput::None {
            if !pressed {
                return;
            }
            match code {
                Some(KeyCode::KeyA) if ctrl && state.focused_input == FocusedInput::InspectorCanvas => {
                    state.canvas_replace_draft = true;
                    return;
                }
                Some(KeyCode::Escape) => {
                    state.focused_input = FocusedInput::None;
                    state.rename_entity = None;
                    state.rename_asset_path = None;
                    state.numeric_field = None;
                    state.ime_preedit.clear();
                    return;
                }
                Some(KeyCode::Backspace) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => { state.agent_draft.pop(); }
                        FocusedInput::HierarchySearch => { state.hierarchy_search.pop(); state.hier_scroll = 0.0; }
                        FocusedInput::HierarchyRename => { state.rename_draft.pop(); }
                        FocusedInput::ProjectRename => { state.asset_rename_draft.pop(); }
                        FocusedInput::InspectorName => { state.insp_name_draft.pop(); }
                        FocusedInput::InspectorCanvas if std::mem::take(&mut state.canvas_replace_draft) => state.numeric_draft.clear(),
                        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => { state.numeric_draft.pop(); }
                        FocusedInput::AssetSearch => { state.asset_search.pop(); state.assets_scroll = 0.0; }
                        FocusedInput::ProjectSearch => { state.project_search.pop(); state.project_scroll = 0.0; }
                        FocusedInput::ConsoleSearch => { state.console_search.pop(); }
                        FocusedInput::None => {}
                    }
                    return;
                }
                Some(KeyCode::Enter) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => {
                            let prompt = std::mem::take(&mut state.agent_draft);
                            state.submit_agent_prompt(prompt, app, renderer);
                        }
                        FocusedInput::HierarchyRename => state.commit_rename(app),
                        FocusedInput::ProjectRename => state.commit_asset_rename(),
                        FocusedInput::InspectorName => commit_inspector_name(state, app),
                        FocusedInput::InspectorNumber => commit_inspector_number(state, app),
                        FocusedInput::InspectorCanvas => crate::inspector_2d_actions::commit_field(state, app),
                        _ => state.focused_input = FocusedInput::None,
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
        let in_project = matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets);

        match code {
            KeyCode::Escape if pressed => {
                if state.open_menu != OpenMenu::None {
                    state.close_menus();
                } else if state.active_modal != ActiveModal::None {
                    state.active_modal = ActiveModal::None;
                } else if state.dock_drag.is_some() {
                    state.dock_drag = None;
                    self.active_drag = None;
                }
            }
            KeyCode::Space if pressed && shift => state.toggle_maximize_focused_panel(),
            KeyCode::KeyB if pressed && ctrl && shift => state.active_modal = ActiveModal::BuildSettings,
            KeyCode::KeyZ if pressed && ctrl => { let _ = state.undo(app); }
            KeyCode::KeyY if pressed && ctrl => { let _ = state.redo(app); }
            KeyCode::KeyX if pressed && ctrl && !in_project => state.cut_selected_entity(app),
            KeyCode::KeyC if pressed && ctrl && alt => state.copy_selected_asset_path(),
            KeyCode::KeyC if pressed && ctrl && shift => state.open_dock_panel("console", "Console", &["project", "profiler"]),
            KeyCode::KeyC if pressed && ctrl && !in_project => state.copy_selected_entity(app),
            KeyCode::KeyV if pressed && ctrl && shift && !in_project => state.paste_entity(true, app),
            KeyCode::KeyV if pressed && ctrl && !in_project => state.paste_entity(false, app),
            KeyCode::KeyD if pressed && ctrl => {
                if in_project {
                    state.duplicate_selected_asset();
                } else {
                    state.duplicate_selected(app);
                }
            }
            KeyCode::KeyN if pressed && ctrl && shift => state.spawn_gameobject("empty", None, app),
            KeyCode::KeyN if pressed && alt && shift => state.spawn_gameobject("child", state.selected, app),
            KeyCode::KeyN if pressed && ctrl && alt => state.new_2d_scene(app),
            KeyCode::KeyN if pressed && ctrl => state.reset_default_scene(app),
            KeyCode::KeyF if pressed && ctrl && shift => state.align_selected_with_view(app),
            KeyCode::KeyF if pressed && ctrl && alt => state.move_selected_to_view(app),
            KeyCode::KeyR if pressed && ctrl => {
                state.refresh_assets();
                state.log("INFO", "Refreshed Asset Database");
            }
            KeyCode::Digit1 if pressed && ctrl => {
                state.viewport_tab = ViewportTab::Scene;
                state.open_dock_panel("scene_view", "Scene", &["game_view"]);
            }
            KeyCode::Digit2 if pressed && ctrl => {
                state.viewport_tab = ViewportTab::Game;
                state.open_dock_panel("game_view", "Game", &["scene_view"]);
            }
            KeyCode::Digit3 if pressed && ctrl => state.open_dock_panel("inspector", "Inspector", &["lighting"]),
            KeyCode::Digit4 if pressed && ctrl => state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]),
            KeyCode::Digit5 if pressed && ctrl => state.open_dock_panel("project", "Project", &["console"]),
            KeyCode::Digit6 if pressed && ctrl => state.open_dock_panel("timeline", "Timeline", &["console", "project"]),
            KeyCode::Digit7 if pressed && ctrl => state.open_dock_panel("profiler", "Profiler", &["console", "project"]),
            KeyCode::Digit9 if pressed && ctrl => state.open_dock_panel("animator", "Animator", &["scene_view", "timeline"]),
            KeyCode::F2 if pressed => {
                if in_project {
                    state.begin_rename_selected_asset();
                } else {
                    state.begin_rename_selected(app);
                }
            }
            KeyCode::KeyA if pressed && alt && shift => state.toggle_active_selected(app),
            KeyCode::ArrowDown if pressed && alt && state.focus_panel == FocusPanel::Hierarchy => state.move_sibling(app, 1),
            KeyCode::ArrowUp if pressed && alt && state.focus_panel == FocusPanel::Hierarchy => state.move_sibling(app, -1),
            KeyCode::ArrowDown if pressed && state.focus_panel == FocusPanel::Hierarchy => state.step_hierarchy_selection(1, app),
            KeyCode::ArrowUp if pressed && state.focus_panel == FocusPanel::Hierarchy => state.step_hierarchy_selection(-1, app),
            KeyCode::ArrowLeft if pressed && state.focus_panel == FocusPanel::Hierarchy => {
                if let Some(e) = state.selected {
                    state.collapsed_nodes.insert(e.to_bits());
                }
            }
            KeyCode::ArrowRight if pressed && state.focus_panel == FocusPanel::Hierarchy => {
                if let Some(e) = state.selected {
                    state.collapsed_nodes.remove(&e.to_bits());
                }
            }
            KeyCode::Delete if pressed => {
                if state.focus_panel == FocusPanel::Timeline
                    && let Some(sk) = state.tools.tl_selected_key.take()
                {
                    if let Some(e) = state.inspected_entity()
                        && let Some(mut tl) = app.world.get_mut::<me_anim::TimelinePlayer>(e)
                    {
                        tl.delete_key(sk.track, sk.index);
                        state.scene_dirty = true;
                    }
                } else if state.focus_panel == FocusPanel::Animator {
                    let _ = crate::tool_actions::handle_tool_command("AnimDelStateBtn", state, app);
                } else if in_project {
                    state.delete_selected_asset();
                } else {
                    state.delete_selected(app);
                }
            }
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW if !ctrl && !alt => {
                if pressed && !matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) {
                    state.set_rect_tool(false);
                    state.gizmo_mode = GizmoMode::Translate;
                }
                self.move_axes[2] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyS if !ctrl && !alt => self.move_axes[2] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyA if !ctrl && !alt => self.move_axes[0] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyD if !ctrl && !alt => self.move_axes[0] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyQ if !ctrl && !alt => {
                if pressed && !matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) {
                    state.set_rect_tool(false);
                    state.gizmo_mode = GizmoMode::View;
                }
                self.move_axes[1] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyE if !ctrl && !alt => {
                if pressed && !matches!(self.active_drag, Some(ActiveDrag::SceneRmbFly { .. })) {
                    state.set_rect_tool(false);
                    state.gizmo_mode = GizmoMode::Rotate;
                }
                self.move_axes[1] = if pressed { 1.0 } else { 0.0 };
            }
            KeyCode::KeyR if pressed && !ctrl && !alt => { state.set_rect_tool(false); state.gizmo_mode = GizmoMode::Scale; }
            KeyCode::KeyT if pressed && !ctrl && !alt => state.set_rect_tool(true),
            KeyCode::KeyX if pressed && !ctrl && !alt => {
                state.handle_space = match state.handle_space {
                    crate::state::HandleSpace::Global => crate::state::HandleSpace::Local,
                    crate::state::HandleSpace::Local => crate::state::HandleSpace::Global,
                };
            }
            KeyCode::KeyZ if pressed && !ctrl && !alt => {
                state.handle_pivot = match state.handle_pivot {
                    crate::state::HandlePivot::Pivot => crate::state::HandlePivot::Center,
                    crate::state::HandlePivot::Center => crate::state::HandlePivot::Pivot,
                };
            }
            KeyCode::Space if !shift => self.space_held = pressed,
            KeyCode::Digit1 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Lit),
            KeyCode::Digit2 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Normal),
            KeyCode::Digit3 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Albedo),
            KeyCode::Digit4 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Wireframe),
            KeyCode::Digit5 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Depth),
            KeyCode::Digit6 if pressed && !ctrl => set_view_mode(app, DebugViewMode::Overdraw),
            KeyCode::Digit7 if pressed && !ctrl => set_view_mode(app, DebugViewMode::ShadedWireframe),
            _ => {}
        }
    }

    pub fn handle_ime_commit(&self, text: &str, state: &mut EditorState) {
        if state.game_input.captured {
            state.game_input.platform.ime = me_platform::ImeState { committed: text.into(), ..Default::default() };
            state.game_input.platform.typed_chars.push_str(text);
            return;
        }
        state.ime_preedit.clear();
        push_text(state, text);
    }
}

fn commit_canvas_draft(state: &mut EditorState, app: &mut App) {
    if state.focused_input == FocusedInput::InspectorCanvas { crate::inspector_2d_actions::commit_field(state, app); }
}
