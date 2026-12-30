use super::finish_text_focus;
use crate::control_actions::toggle_play;
use crate::controls::EditorInputController;
use crate::external_project_ui::Shortcut;
use crate::panels::hierarchy_search;
use crate::state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, ViewportTab};
use crate::tool_state::{frame_debugger_actions as frame_debugger, frame_debugger_graph_actions as frame_debugger_graph};
use me_app::App;
use winit::keyboard::KeyCode;

impl EditorInputController {
    pub(super) fn scene_name_shortcut(&mut self, code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
        use winit::keyboard::{KeyCode::*, ModifiersState as Mods};
        let allowed = if self.modifiers == Mods::CONTROL {
            if secondary_panel(code, state, app) { return true; }
            matches!(code, KeyS | KeyP | Digit1 | Digit2 | Digit3 | Digit4 | Digit5 | Digit8)
        } else {
            self.modifiers == (Mods::CONTROL | Mods::SHIFT) && (code == KeyC
                || matches!(state.external_projects.preferences.shortcut(code, self.modifiers), Some(Shortcut::Save | Shortcut::Play)))
        };
        allowed && self.handle_global_shortcut(code, state, app)
    }

    pub(crate) fn handle_global_shortcut(&mut self, code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
        let prefs = &state.external_projects.preferences;
        let custom = prefs.shortcut(code, self.modifiers);
        let default_save = prefs.is_default(Shortcut::Save);
        let default_play = prefs.is_default(Shortcut::Play);
        let default_maximize = prefs.is_default(Shortcut::Maximize);
        let (code, modifiers) = match custom {
            Some(Shortcut::Save) => (KeyCode::KeyS, winit::keyboard::ModifiersState::CONTROL),
            Some(Shortcut::Play) => (KeyCode::KeyP, winit::keyboard::ModifiersState::CONTROL),
            Some(Shortcut::Maximize) => (KeyCode::Space, winit::keyboard::ModifiersState::SHIFT),
            None => (code, self.modifiers),
        };
        let (ctrl, shift, alt, super_key) = (modifiers.control_key(), modifiers.shift_key(), modifiers.alt_key(), modifiers.super_key());
        if matches!(code, KeyCode::Enter | KeyCode::Space) && self.modifiers.is_empty()
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.focused_input == FocusedInput::None && state.canvas_controls.focus.as_deref() == Some("PlayButton")
        {
            return crate::control_actions::handle_unity_command("PlayButton", state, app, None);
        }
        if ctrl && crate::asset_db::material_inspector::shortcut(state, app, code) { return true; }
        if ctrl && state.focus_panel == FocusPanel::Inspector && crate::inspector_skin2d::selected(state) && matches!(code, KeyCode::KeyS | KeyCode::KeyZ | KeyCode::KeyY) {
            if code == KeyCode::KeyS { finish_text_focus(state, app); }
            else if state.focused_input != FocusedInput::None { return false; }
            return crate::inspector_skin2d::shortcut(code, state);
        }
        match code {
            KeyCode::KeyF if ctrl && !shift && !self.modifiers.alt_key() && !self.modifiers.super_key()
                && state.focus_panel == FocusPanel::Hierarchy && state.open_menu == OpenMenu::None
                && state.active_modal == ActiveModal::None && matches!(state.focused_input, FocusedInput::None | FocusedInput::HierarchySearch) => {
                state.fold_hierarchy = false;
                state.focused_input = FocusedInput::HierarchySearch;
            }
            KeyCode::KeyP if (default_play || custom == Some(Shortcut::Play) || shift || alt) && playback_shortcut(code, me_platform::Modifiers { ctrl, shift, alt, super_key }) => {
                if alt {
                    crate::control_actions::handle_unity_command("StepButton", state, app, None);
                } else {
                    crate::inspector_panel::script_actions::prepare_play(state, app);
                    if shift {
                        state.toggle_audio_pause(app);
                    } else {
                        self.cancel_ik_inspector(state, app);
                        crate::inspector_particle_2d::prepare_for_play(state);
                        finish_text_focus(state, app);
                        toggle_play(state, app);
                    }
                }
            }
            KeyCode::KeyS if ctrl && (default_save || custom == Some(Shortcut::Save)) => {
                crate::inspector_panel::script_actions::prepare_play(state, app);
                if state.focus_panel == FocusPanel::Timeline { finish_text_focus(state, app); }
                crate::inspector_components::physics_3d::commit_field(state, app, false);
                if !crate::timeline_2d_actions::key(code, ctrl, state, app) && !crate::inspector_anim2d::key(code, ctrl, state, app) {
                    crate::scene_leave::finish_scene_text(state, app);
                    state.save_current_scene(app);
                }
            }
            KeyCode::KeyW if self.modifiers == winit::keyboard::ModifiersState::CONTROL
                && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
                && state.dock.maximized.is_none() && self.active_drag.is_none() && !state.game_capture_owned()
                && (state.focused_input == FocusedInput::None || state.focus_panel == FocusPanel::SpriteEditor) => {
                if let Some((path, index)) = focused_close_target(state) {
                    if state.focus_panel == FocusPanel::SpriteEditor {
                        finish_text_focus(state, app);
                        crate::sprite_authoring_ui::leave::request(state, crate::sprite_authoring_ui::leave::Leave::Close);
                    } else {
                        let command = format!("DockClose_{path}_{index}");
                        crate::control_actions::handle_unity_command(&command, state, app, None);
                    }
                }
            }
            KeyCode::Space if shift && (default_maximize || custom == Some(Shortcut::Maximize)) && state.focused_input == FocusedInput::None => state.toggle_maximize_focused_panel(),
            KeyCode::Escape => { if !self.dismiss_editor_escape(state, app) && state.game_input.captured { state.release_game_input(); } }
            KeyCode::KeyC if ctrl && shift => focus_panel(state, app, FocusPanel::Console, "console", "Console", &["project", "profiler"]),
            KeyCode::Digit1 if ctrl => focus_panel(state, app, FocusPanel::Scene, "scene_view", "Scene", &["game_view"]),
            KeyCode::Digit2 if ctrl => focus_panel(state, app, FocusPanel::Game, "game_view", "Game", &["scene_view"]),
            KeyCode::Digit3 if ctrl => focus_panel(state, app, FocusPanel::Inspector, "inspector", "Inspector", &["lighting"]),
            KeyCode::Digit4 if ctrl => focus_panel(state, app, FocusPanel::Hierarchy, "hierarchy", "Hierarchy", &["scene_view"]),
            KeyCode::Digit5 if ctrl => focus_panel(state, app, FocusPanel::Project, "project", "Project", &["console"]),
            KeyCode::Digit8 if ctrl => { finish_text_focus(state, app); self.cancel_camera_fly(); self.space_held = false; state.open_frame_debugger(); }
            key if ctrl && !shift && !alt && !super_key && matches!(state.focused_input, FocusedInput::CodeEditor | FocusedInput::AgentPrompt)
                && secondary_panel(key, state, app) => {}
            _ => return false,
        }
        if state.focus_panel != FocusPanel::Scene { self.cancel_camera_fly(); }
        true
    }

    pub(super) fn dismiss_canvas_authoring_escape(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if crate::prefab_input::finish(app, state, false) || crate::color_picker::cancel_linked_color_drag(app, state) {
            self.active_drag = None;
            state.close_menus();
            return true;
        }
        if self.cancel_rect_drag(app) || self.cancel_bone_drag(state) { return true; }
        let softness = crate::inspector_canvas_control_actions::cancel_softness_draft(state);
        if crate::inspector_components::physics_3d::joint_tool::finish(state, app, false) || crate::physics_2d::joints_gizmo::finish(state, app, false) || self.cancel_one_way_drag(state, app) || self.cancel_canvas_field_drag(state, app) || softness { return true; }
        if crate::canvas_nav_actions::active_pick(state, &app.world).is_some() {
            state.canvas_nav.pick = None;
            return true;
        }
        if self.cancel_sprite_preview_drag(state) { return true; }
        if state.canvas_nav.focus_color.is_some() {
            crate::color_picker::finish_input_color_drag(app, state, true);
            state.close_menus();
            self.active_drag = None;
            return true;
        }
        false
    }

    pub(crate) fn dismiss_editor_escape(&mut self, state: &mut EditorState, app: &mut App) -> bool {
        if crate::rig_3d::cancel_drag(state) || crate::rig_3d::finish_field(state, app, true) { return true; }
        if crate::animator_override_layers::key(KeyCode::Escape, state, app) || crate::animator_override_preview::cancel_draft(state) { return true; }
        if crate::skinning_3d::finish_slider(state, app, None, false) { self.active_drag = None; return true; }
        if crate::legacy_animation::cancel_drag(state) { self.active_drag = None; return true; }
        if state.focus_panel == FocusPanel::Timeline && state.tools.tl_preview.take().is_some() {
            self.cancel_timeline_preview_scrub();
            return true;
        }
        if state.focus_panel == FocusPanel::Timeline && crate::legacy_animation::clear_preview(state) { return true; }
        if crate::inspector_anim2d::blend::escape(state) { return true; }
        if state.open_menu == OpenMenu::None
            && crate::animator_sub_state_machine::key(KeyCode::Escape, self.modifiers.control_key(), self.modifiers.alt_key(), state, app) { return true; }
        if state.open_menu == OpenMenu::None && crate::timeline_2d_actions::events::escape(state) { return true; }
        if self.dismiss_canvas_authoring_escape(state, app) { return true; }
        if state.sprite_normal_preview.drag.take().is_some() { return true; }
        if self.cancel_scene_handles(state, app, false) { return true; }
        if crate::tile_palette::escape(state) { return true; }
        if crate::inspector_panel::script_input::cancel(state, app) { return true; }
        if state.focused_input == FocusedInput::FrameDebugGraphSearch { return frame_debugger_graph::search_key(Some(KeyCode::Escape), state); }
        if state.focused_input == FocusedInput::FrameDebugSearch { return frame_debugger::search_key(Some(KeyCode::Escape), state); }
        if state.focus_panel == FocusPanel::FrameDebugger && frame_debugger::key(KeyCode::Escape, state, self.modifiers.control_key(), self.modifiers.shift_key(), self.modifiers.alt_key()) { return true; }
        if state.focus_panel == FocusPanel::Profiler && state.focused_input == FocusedInput::None
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.dock.is_tab_active("profiler") && !self.modifiers.control_key() && !self.modifiers.alt_key() && !self.modifiers.super_key()
            && crate::gpu_profiler_ui::key(KeyCode::Escape, state, app, self.modifiers.shift_key())
        {
            return true;
        }
        if crate::inspector_raw_image::cancel(state) { return true; }
        if self.cancel_sprite_asset_drag(state) { return true; }
        if state.focus_panel == FocusPanel::Hierarchy && state.open_menu == OpenMenu::None
            && state.active_modal == ActiveModal::None && matches!(state.focused_input, FocusedInput::None | FocusedInput::HierarchySearch)
            && !state.hierarchy_search.is_empty() {
            hierarchy_search::clear(state);
            return true;
        }
        if state.focused_input != FocusedInput::None {
            if state.focused_input == FocusedInput::InspectorNumber { crate::name_edit::clear(state); }
            crate::inspector_components::physics_3d::cancel_field(state);
            crate::physics_2d::cancel_draft(state);
            state.focused_input = FocusedInput::None;
            state.rename_entity = None;
            state.rename_asset_path = None;
            state.rename_asset_source = None;
            state.numeric_field = None;
            state.numeric_draft.clear();
            state.canvas_replace_draft = false;
            state.ime_preedit.clear();
        } else if state.open_menu != OpenMenu::None || state.tile_brush.menu_open {
            state.close_menus();
        } else if state.active_modal == ActiveModal::SpriteDraftLeave {
            crate::sprite_draft_leave::stay(state);
        } else if state.active_modal != ActiveModal::None {
            state.active_modal = ActiveModal::None;
        } else if state.tile_brush.captured() {
            state.tile_brush.cancel("");
            self.tile_brush_pointer_left(state);
        } else if state.tile_brush.mode().is_some() {
            crate::tile_palette::deactivate_tool(state, "");
        } else if crate::lighting_2d_input::exit_polygon(state) {
        } else if state.dock_drag.is_some() {
            state.dock_drag = None;
            self.active_drag = None;
        } else if state.anim2d.slice_picker_anchor.is_some() {
            state.anim2d.slice_picker_anchor = None;
        } else if state.multi_selected() {
            state.select_entity(None, app);
            state.status_message = "Selection cleared".into();
        } else {
            return false;
        }
        true
    }
}

pub(crate) fn playback_shortcut(code: KeyCode, modifiers: me_platform::Modifiers) -> bool {
    code == KeyCode::KeyP && modifiers.ctrl && !modifiers.super_key && !(modifiers.shift && modifiers.alt)
}

fn focused_close_target(state: &EditorState) -> Option<(String, usize)> {
    fn find(node: &me_ui::DockNode, path: &str, id: &str) -> Option<(String, usize)> {
        match node {
            me_ui::DockNode::Tabs { tabs, active } => {
                (tabs.get(*active)?.id == id).then(|| (path.to_owned(), *active))
            }
            me_ui::DockNode::Split { first, second, .. } => find(first, &format!("{path}0"), id)
                .or_else(|| find(second, &format!("{path}1"), id)),
        }
    }
    let id = state.focused_dock_panel().0;
    find(&state.dock.main, "r", id).or_else(|| state.dock.floating.iter().find_map(|window|
        find(&window.root, &format!("f{}_r", window.window_id), id)))
        .filter(|(path, index)| state.dock.can_close_tab(path, *index))
}

pub(super) fn secondary_panel(code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    match code {
        KeyCode::Digit6 => focus_panel(state, app, FocusPanel::Timeline, "timeline", "Timeline", &["console", "project"]),
        KeyCode::Digit7 => focus_panel(state, app, FocusPanel::Profiler, "profiler", "Profiler", &["console", "project"]),
        KeyCode::Digit9 => focus_panel(state, app, FocusPanel::Animator, "animator", "Animator", &["scene_view", "timeline"]),
        _ => return false,
    }
    true
}

pub(super) fn focus_panel(state: &mut EditorState, app: &mut App, panel: FocusPanel, id: &str, title: &str, siblings: &[&str]) {
    finish_text_focus(state, app);
    if matches!(panel, FocusPanel::Scene | FocusPanel::Game) && crate::sprite_authoring_ui::leave::request_switch_to(state, id) { return; }
    match panel {
        FocusPanel::Scene => state.viewport_tab = ViewportTab::Scene,
        FocusPanel::Game => state.viewport_tab = ViewportTab::Game,
        _ => {}
    }
    if panel != FocusPanel::Game && state.game_input.captured { state.release_game_input(); }
    if panel != FocusPanel::Scene { crate::inspector_panel::line_renderer_2d::scene::blur(state); }
    state.focus_panel = panel;
    state.open_dock_panel(id, title, siblings);
}
