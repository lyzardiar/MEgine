//! Dock tab and floating window command routing.

use super::{App, DockTab, EditorState, FocusPanel, OpenMenu, parse_dock_tab_id};

pub(crate) fn close_floating(state: &mut EditorState, wid: u64) -> bool {
    if !state.dock.can_close_window(wid) { return false; }
    let Some(index) = state.dock.floating.iter().position(|window| window.window_id == wid) else {
        return false;
    };
    let name = format!("FloatClose_{wid}");
    let closes = |id: &str| crate::sprite_draft_leave::closes_tab(&name, state, id);
    let sprite = closes("sprite_editor");
    let palette = closes(crate::tile_palette::ID);
    let mixer = closes(crate::audio_mixer_actions::PANEL);
    let maximized = state.dock.maximized.as_ref().is_some_and(|tab| closes(&tab.id));
    state.dock.floating.remove(index);
    if maximized { state.dock.maximized = None; }
    if palette {
        state.tile_palette.deactivate();
        state.tile_brush.deactivate("Tile Palette closed");
    }
    if sprite {
        // Dirty drafts were resolved by sprite_draft_leave before the mixer guard.
        state.sprite_ui.leave = None;
        state.sprite_ui.target = None;
        state.sprite_import = None;
    }
    if (sprite && state.focus_panel == FocusPanel::SpriteEditor)
        || (palette && state.focus_panel == FocusPanel::TilePalette)
        || (mixer && state.focus_panel == FocusPanel::AudioMixer)
    {
        state.focus_panel = if state.dock.is_tab_active("game_view") { FocusPanel::Game } else { FocusPanel::Scene };
    }
    crate::console_panel::reconcile_dock_focus(state);
    true
}

pub(super) fn handle_dock_widget_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(wid) = name.strip_prefix("FloatClose_").and_then(|s| s.parse::<u64>().ok()) {
        if crate::sprite_draft_leave::closes_tab(name, state, crate::audio_mixer_actions::PANEL) {
            if crate::audio_mixer_actions::request_leave(state, app, crate::audio_mixer_actions::MixerLeave::Floating(wid)) {
                return true;
            }
            state.mixer.stop_audition(app);
        }
        close_floating(state, wid);
        return true;
    }
    let target = parse_dock_tab_id(name, "DockClose_");
    let closing = target.is_some();
    if let Some((path, index)) = &target
        && state.dock.get_tab(path, *index).is_some_and(|tab| tab.id == "audio_mixer")
    {
        if crate::audio_mixer_actions::request_leave(state, app, crate::audio_mixer_actions::MixerLeave::Tab(path.clone(), *index)) { return true; }
        state.mixer.stop_audition(app);
    }
    if let Some((path, index)) = target && state.dock.get_tab(&path, index).is_some_and(|tab| tab.id == "sprite_editor") {
        use crate::sprite_authoring_ui::leave::{self, Leave};
        leave::request(state, Leave::Close);
        return true;
    }
    let palette_was_open = closing && state.dock.is_tab_present("tile_palette");
    let input_actions = crate::state::input_actions_editor::ID;
    let input_actions_was_open = closing && state.dock.is_tab_present(input_actions);
    let input_actions_was_active = closing && state.dock.is_tab_active(input_actions);
    let result = route_dock_widget_command(name, state);
    if result { crate::console_panel::reconcile_dock_focus(state); }
    if palette_was_open && !state.dock.is_tab_present("tile_palette") { state.tile_brush.deactivate("Tile Palette closed"); }
    if input_actions_was_open && !state.dock.is_tab_present(input_actions)
        || input_actions_was_active && !state.dock.is_tab_active(input_actions)
    {
        state.input_actions.suspend_capture();
        if state.focus_panel == FocusPanel::InputActions { state.focus_panel = FocusPanel::Hierarchy; }
    }
    result
}

fn maximize_dock_tab(state: &mut EditorState, path: &str, idx: usize, tab: DockTab) {
    let console_related = tab.id == "console" || state.focus_panel == FocusPanel::Console;
    if console_related {
        state.dock.activate_tab(path, idx);
        crate::controls_ctx::sync_focus_panel_from_tab(state, &tab.id);
    }
    state.dock.toggle_maximize(tab);
}

fn route_dock_widget_command(name: &str, state: &mut EditorState) -> bool {
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockClose_") {
        if let Some(removed) = state.dock.close_tab(&path, idx) {
            if removed.id == "timeline" { state.tools.tl_preview = None; }
            if removed.id == crate::tile_palette::ID {
                state.tile_palette.deactivate();
                if state.focus_panel == FocusPanel::TilePalette { state.focus_panel = FocusPanel::Project; }
            }
            state.log("INFO", format!("Closed '{}' tab", removed.title));
        }
        return true;
    }
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockMax_") {
        // The maximized header occupies a synthetic r/0 in the view tree.
        if path == "r" && idx == 0 && state.dock.maximized.take().is_some() {
            return true;
        }
        if let Some(tab) = state.dock.get_tab(&path, idx) {
            maximize_dock_tab(state, &path, idx, tab);
        }
        return true;
    }
    if let Some((path, idx)) = parse_dock_tab_id(name, "DockMenu_") {
        state.context_dock_target = Some((path, idx));
        state.context_anchor_id = name.to_owned();
        state.submenu_id = None;
        state.open_menu = OpenMenu::DockTabContext;
        return true;
    }
    if let Some(wid) = name.strip_prefix("FloatRedock_").and_then(|s| s.parse::<u64>().ok()) {
        let moved = if state.native_docks.enabled() {
            state.dock.redock_native_window(wid)
        } else {
            state.dock.redock_window(wid)
        };
        if moved { state.layout = crate::state::EditorLayout::Custom; }
        return true;
    }
    if let Some(panel_id) = name.strip_prefix("DockAdd_") {
        let title = match panel_id {
            "scene_view" => "Scene",
            "game_view" => "Game",
            "hierarchy" => "Hierarchy",
            "project" => "Project",
            "console" => "Console",
            "inspector" => "Inspector",
            crate::state::input_actions_editor::ID => crate::state::input_actions_editor::TITLE,
            "lighting" => "Lighting",
            "ai_navigation" => "Navigation",
            "profiler" => "Profiler",
            "audio_mixer" => "Audio Mixer",
            "timeline" => "Timeline",
            "animator" => "Animator",
            "code_editor" => "Code",
            "copilot" => "AI Chat",
            _ => return false,
        };
        let target_path = state.context_dock_target.as_ref().map(|(p, _)| p.clone()).unwrap_or_else(|| "r".into());
        state.dock.add_tab_to_group(&target_path, DockTab::new(panel_id, title, panel_id != "scene_view"));
        crate::controls_ctx::sync_focus_panel_from_tab(state, panel_id);
        return true;
    }
    match name {
        "DockCtx_Maximize" => {
            if state.dock.maximized.take().is_some() { return true; }
            if let Some((path, idx)) = state.context_dock_target.clone()
                && let Some(tab) = state.dock.get_tab(&path, idx)
            {
                maximize_dock_tab(state, &path, idx, tab);
            } else {
                state.toggle_maximize_focused_panel();
            }
            true
        }
        "DockCtx_Float" => {
            if let Some((path, idx)) = state.context_dock_target.clone()
                && state.dock.float_existing_tab(&path, idx, [360.0, 140.0], [480.0, 340.0]).is_some()
            {
                state.layout = crate::state::EditorLayout::Custom;
            }
            true
        }
        _ => false,
    }
}
