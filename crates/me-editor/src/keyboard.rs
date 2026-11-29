//! Keyboard & IME input routing for `EditorInputController` (text inputs + Unity shortcuts).

use crate::control_actions::{set_view_mode, toggle_bottom, toggle_play};
use crate::controls::{ActiveDrag, EditorInputController};
use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::state::{ActiveModal, BottomTab, EditorState, FocusPanel, FocusedInput, OpenMenu, ViewportTab};
use me_app::App;
use me_render::{DebugViewMode, GizmoMode, SceneRenderer};
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, PhysicalKey};

pub fn push_text(state: &mut EditorState, s: &str) {
    match state.focused_input {
        FocusedInput::AgentPrompt => state.agent_draft.push_str(s),
        FocusedInput::HierarchySearch => state.hierarchy_search.push_str(s),
        FocusedInput::HierarchyRename => state.rename_draft.push_str(s),
        FocusedInput::InspectorName => state.insp_name_draft.push_str(s),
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

        if state.focused_input != FocusedInput::None {
            if !pressed {
                return;
            }
            match code {
                Some(KeyCode::Escape) => {
                    state.focused_input = FocusedInput::None;
                    state.rename_entity = None;
                    state.numeric_field = None;
                    state.ime_preedit.clear();
                    return;
                }
                Some(KeyCode::Backspace) => {
                    match state.focused_input {
                        FocusedInput::AgentPrompt => { state.agent_draft.pop(); }
                        FocusedInput::HierarchySearch => { state.hierarchy_search.pop(); state.hier_scroll = 0.0; }
                        FocusedInput::HierarchyRename => { state.rename_draft.pop(); }
                        FocusedInput::InspectorName => { state.insp_name_draft.pop(); }
                        FocusedInput::InspectorNumber => { state.numeric_draft.pop(); }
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
                    } else if state.focused_input == FocusedInput::HierarchyRename {
                        state.commit_rename(app);
                    } else if state.focused_input == FocusedInput::InspectorName {
                        commit_inspector_name(state, app);
                    } else if state.focused_input == FocusedInput::InspectorNumber {
                        commit_inspector_number(state, app);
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
            KeyCode::Escape if pressed => {
                if state.open_menu != OpenMenu::None {
                    state.open_menu = OpenMenu::None;
                } else if state.active_modal != ActiveModal::None {
                    state.active_modal = ActiveModal::None;
                }
            }
            KeyCode::KeyB if pressed && ctrl && shift => {
                state.active_modal = ActiveModal::BuildSettings;
            }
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
            KeyCode::KeyR if pressed && ctrl => {
                state.refresh_assets();
                state.log("INFO", "Refreshed Asset Database");
            }
            KeyCode::KeyC if pressed && ctrl && shift => toggle_bottom(state, BottomTab::Console, false),
            KeyCode::Digit1 if pressed && ctrl => state.viewport_tab = ViewportTab::Scene,
            KeyCode::Digit2 if pressed && ctrl => state.viewport_tab = ViewportTab::Game,
            KeyCode::Digit7 if pressed && ctrl => toggle_bottom(state, BottomTab::Profiler, false),
            KeyCode::KeyB if pressed && ctrl => state.show_sidebar = !state.show_sidebar,
            KeyCode::KeyJ if pressed && ctrl => state.show_bottom = !state.show_bottom,
            KeyCode::F2 if pressed => state.begin_rename_selected(app),
            KeyCode::KeyA if pressed && alt && shift => state.toggle_active_selected(app),
            KeyCode::ArrowDown if pressed && state.focus_panel == FocusPanel::Hierarchy => {
                state.step_hierarchy_selection(1, app);
            }
            KeyCode::ArrowUp if pressed && state.focus_panel == FocusPanel::Hierarchy => {
                state.step_hierarchy_selection(-1, app);
            }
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
            KeyCode::Delete if pressed => state.delete_selected(app),
            KeyCode::KeyF if pressed && !ctrl => state.focus_selected(app),
            KeyCode::KeyW if !ctrl => {
                if pressed { state.gizmo_mode = GizmoMode::Translate; }
                self.move_axes[2] = if pressed { -1.0 } else { 0.0 };
            }
            KeyCode::KeyS if !ctrl => self.move_axes[2] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyA if !ctrl => self.move_axes[0] = if pressed { -1.0 } else { 0.0 },
            KeyCode::KeyD if !ctrl => self.move_axes[0] = if pressed { 1.0 } else { 0.0 },
            KeyCode::KeyQ if !ctrl => {
                if pressed && !matches!(self.active_drag, Some(ActiveDrag::Orbit)) {
                    state.gizmo_mode = GizmoMode::View;
                }
                self.move_axes[1] = if pressed { -1.0 } else { 0.0 };
            }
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
}
