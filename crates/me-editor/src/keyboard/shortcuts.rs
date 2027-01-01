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
        let shortcut = state.external_projects.preferences.shortcut(code, self.modifiers);
        matches!(shortcut, Some(Shortcut::Save | Shortcut::Play | Shortcut::QuickSearch | Shortcut::Scene | Shortcut::Game | Shortcut::Inspector
            | Shortcut::Hierarchy | Shortcut::Project | Shortcut::Timeline | Shortcut::Profiler | Shortcut::FrameDebugger | Shortcut::Animator | Shortcut::Console))
            && self.handle_global_shortcut(code, state, app)
    }

    pub(crate) fn handle_global_shortcut(&mut self, code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
        use winit::keyboard::ModifiersState as Mods;
        let shortcut = state.external_projects.preferences.shortcut(code, self.modifiers);
        let context_key = if shortcut == Some(Shortcut::Save) { Some(KeyCode::KeyS) }
            else if self.modifiers.control_key() && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) && shortcut.is_none() { Some(code) }
            else { None };
        if matches!(code, KeyCode::Enter | KeyCode::Space) && self.modifiers.is_empty()
            && state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
            && state.focused_input == FocusedInput::None && state.canvas_controls.focus.as_deref() == Some("PlayButton")
        {
            return crate::control_actions::handle_unity_command("PlayButton", state, app, None);
        }
        if let Some(key) = context_key {
            if crate::asset_db::material_inspector::shortcut(state, app, key) { return true; }
            if state.focus_panel == FocusPanel::Inspector && crate::inspector_skin2d::selected(state) {
                if key == KeyCode::KeyS { finish_text_focus(state, app); }
                else if state.focused_input != FocusedInput::None { return false; }
                return crate::inspector_skin2d::shortcut(key, state);
            }
        }
        match shortcut {
            Some(Shortcut::Play) => {
                crate::inspector_panel::script_actions::prepare_play(state, app);
                self.cancel_ik_inspector(state, app);
                crate::inspector_particle_2d::prepare_for_play(state);
                finish_text_focus(state, app);
                toggle_play(state, app);
            }
            Some(Shortcut::Pause) => {
                crate::inspector_panel::script_actions::prepare_play(state, app);
                state.toggle_audio_pause(app);
            }
            Some(Shortcut::Step) => { crate::control_actions::handle_unity_command("StepButton", state, app, None); }
            Some(Shortcut::Save) => {
                let code = KeyCode::KeyS;
                crate::inspector_panel::script_actions::prepare_play(state, app);
                if state.focus_panel == FocusPanel::Timeline { finish_text_focus(state, app); }
                crate::inspector_components::physics_3d::commit_field(state, app, false);
                if !crate::timeline_2d_actions::key(code, true, state, app) && !crate::inspector_anim2d::key(code, true, state, app) {
                    crate::scene_leave::finish_scene_text(state, app);
                    state.save_current_scene(app);
                }
            }
            Some(Shortcut::ClosePanel) if state.active_modal == ActiveModal::None && state.open_menu == OpenMenu::None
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
            Some(Shortcut::Maximize) if state.focused_input == FocusedInput::None => state.toggle_maximize_focused_panel(),
            Some(Shortcut::QuickSearch) => return crate::control_actions::handle_unity_command("QuickSearchBtn", state, app, None),
            Some(Shortcut::Console) => focus_panel(state, app, FocusPanel::Console, "console", "Console", &["project", "profiler"]),
            Some(Shortcut::Scene) => focus_panel(state, app, FocusPanel::Scene, "scene_view", "Scene", &["game_view"]),
            Some(Shortcut::Game) => focus_panel(state, app, FocusPanel::Game, "game_view", "Game", &["scene_view"]),
            Some(Shortcut::Inspector) => focus_panel(state, app, FocusPanel::Inspector, "inspector", "Inspector", &["lighting"]),
            Some(Shortcut::Hierarchy) => focus_panel(state, app, FocusPanel::Hierarchy, "hierarchy", "Hierarchy", &["scene_view"]),
            Some(Shortcut::Project) => focus_panel(state, app, FocusPanel::Project, "project", "Project", &["console"]),
            Some(Shortcut::Timeline) => focus_panel(state, app, FocusPanel::Timeline, "timeline", "Timeline", &["console", "project"]),
            Some(Shortcut::Profiler) => focus_panel(state, app, FocusPanel::Profiler, "profiler", "Profiler", &["console", "project"]),
            Some(Shortcut::Animator) => focus_panel(state, app, FocusPanel::Animator, "animator", "Animator", &["scene_view", "timeline"]),
            Some(Shortcut::FrameDebugger) => { finish_text_focus(state, app); self.cancel_camera_fly(); self.space_held = false; state.open_frame_debugger(); }
            None if code == KeyCode::Escape => { if !self.dismiss_editor_escape(state, app) && state.game_input.captured { state.release_game_input(); } }
            None if code == KeyCode::KeyF && self.modifiers == Mods::CONTROL
                && state.focus_panel == FocusPanel::Hierarchy && state.open_menu == OpenMenu::None
                && state.active_modal == ActiveModal::None && matches!(state.focused_input, FocusedInput::None | FocusedInput::HierarchySearch) => {
                state.fold_hierarchy = false;
                state.focused_input = FocusedInput::HierarchySearch;
            }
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
        if self.cancel_rect_drag(state, app) || self.cancel_bone_drag(state) { return true; }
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
        if matches!(self.active_drag, Some(crate::controls::ActiveDrag::Timeline2d(crate::timeline_2d_actions::PointerDrag::Curve(_) | crate::timeline_2d_actions::PointerDrag::Tangent(_)))) {
            crate::timeline_2d_actions::curve::cancel(state);
            self.active_drag = None;
            return true;
        }
        if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref().is_some_and(crate::timeline_curves::is_number_field) {
            crate::name_edit::clear(state);
            state.focused_input = FocusedInput::None;
            state.numeric_field = None;
            state.numeric_draft.clear();
            state.canvas_replace_draft = false;
            state.ime_preedit.clear();
            return true;
        }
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
        if state.focused_input == FocusedInput::ProfRemoteAddr { crate::tool_state::remote_profiler_client::addr_cancel(state); return true; }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{external_project_ui, keyboard::EditorKeyInput};
    use winit::keyboard::ModifiersState;

    const CTRL_SHIFT: ModifiersState = ModifiersState::CONTROL.union(ModifiersState::SHIFT);

    fn press(code: KeyCode) -> EditorKeyInput<'static> {
        EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }
    }

    fn bind(state: &mut EditorState, app: &mut App, setting: &str, code: KeyCode, modifiers: ModifiersState) {
        assert!(external_project_ui::command(external_project_ui::PREFERENCES, state, app));
        assert!(external_project_ui::command(setting, state, app));
        assert!(external_project_ui::key(press(code), modifiers, state, app));
        assert!(external_project_ui::command("ExternalCancel", state, app));
    }

    #[test]
    fn rebound_console_does_not_claim_default_chord() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_shell_app(true);
        let mut input = EditorInputController::default();
        bind(&mut state, &mut app, "PrefConsoleShortcut", KeyCode::KeyJ, CTRL_SHIFT);
        state.focus_panel = FocusPanel::Scene;
        input.modifiers = CTRL_SHIFT;
        input.route_key(press(KeyCode::KeyC), &mut state, &mut app, None);
        assert_eq!(state.focus_panel, FocusPanel::Scene);
        input.route_key(press(KeyCode::KeyJ), &mut state, &mut app, None);
        assert_eq!(state.focus_panel, FocusPanel::Console);
    }

    #[test]
    fn rebound_quick_search_wins_over_project_copy_path() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_shell_app(true);
        let mut input = EditorInputController::default();
        let modifiers = CTRL_SHIFT | ModifiersState::ALT;
        bind(&mut state, &mut app, "PrefQuickSearchShortcut", KeyCode::KeyC, modifiers);
        state.focus_panel = FocusPanel::Project;
        crate::project_panel::selection::single(&state, crate::project_panel::rows::Cursor::Asset("Asset.ron".into()));
        assert_eq!(crate::project_panel::selection::count(&state), 1);
        input.modifiers = modifiers;
        input.route_key(press(KeyCode::KeyC), &mut state, &mut app, None);
        assert_eq!(state.active_modal, ActiveModal::QuickSearch);
    }

    #[test]
    fn rebound_dock_close_tracks_actual_key() {
        use me_ui::{DockNode, DockTab};
        let mut state = EditorState::default();
        let mut app = crate::build_editor_shell_app(true);
        let mut input = EditorInputController::default();
        bind(&mut state, &mut app, "PrefClosePanelShortcut", KeyCode::KeyJ, CTRL_SHIFT);
        state.dock.main = DockNode::Tabs {
            tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("project", "Project", true)],
            active: 0,
        };
        state.context_dock_target = Some(("r".into(), 1));
        state.open_menu = OpenMenu::DockTabContext;
        input.modifiers = CTRL_SHIFT;
        input.route_key(press(KeyCode::KeyJ), &mut state, &mut app, None);
        assert!(!state.dock.is_tab_present("project"));
        assert!(input.editor_shortcut_keys.contains(&KeyCode::KeyJ));
        assert!(!input.editor_shortcut_keys.contains(&KeyCode::KeyW));
    }

    #[test]
    fn save_as_requires_exact_modifiers() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_shell_app(true);
        let mut input = EditorInputController::default();
        input.modifiers = CTRL_SHIFT | ModifiersState::ALT;
        input.route_key(press(KeyCode::KeyS), &mut state, &mut app, None);
        assert!(!input.editor_shortcut_keys.contains(&KeyCode::KeyS));
        input.modifiers = CTRL_SHIFT;
        input.route_key(press(KeyCode::KeyS), &mut state, &mut app, None);
        assert!(input.editor_shortcut_keys.contains(&KeyCode::KeyS));
    }
}
