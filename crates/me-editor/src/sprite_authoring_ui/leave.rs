use crate::state::{EditorState, FocusPanel, ViewportTab};
use me_app::App;
use me_ui::DockNode;

#[derive(Clone, PartialEq)]
pub(crate) enum Leave {
    Close,
    Activate { path: String, index: usize },
    Open { path: std::path::PathBuf, slice: u32 },
}

pub(crate) fn request(state: &mut EditorState, leave: Leave) {
    if state.sprite_import.as_ref().is_some_and(crate::sprite_importer::SpriteImportDraft::dirty) {
        if !state.dock.is_tab_active("sprite_editor") {
            state.open_dock_panel("sprite_editor", "Sprite Editor", &["scene_view", "game_view"]);
        }
        state.focus_panel = FocusPanel::SpriteEditor;
        state.sprite_ui.leave = Some(leave);
        state.sprite_ui.target = None;
    } else {
        finish(state, leave);
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, "SpriteLeaveApply" | "SpriteLeaveDiscard" | "SpriteLeaveStay") { return false; }
    let Some(leave) = state.sprite_ui.leave.clone() else { return true; };
    if name == "SpriteLeaveStay" {
        if let Some(draft) = &mut state.sprite_import { draft.confirm_removed.clear(); }
        state.sprite_ui.leave = None;
    } else if name == "SpriteLeaveDiscard" || crate::sprite_slice_editor::apply(state, app) {
        finish(state, leave);
    } else if !state.sprite_import.as_ref().is_some_and(|draft| draft.confirm_removed.busy()) {
        state.sprite_ui.leave = None;
        state.sprite_ui.properties_scroll = 0.0;
    }
    state.sprite_ui.target = None;
    true
}

pub(crate) fn request_switch(state: &mut EditorState, path: &str, index: usize) -> bool {
    if !state.sprite_import.as_ref().is_some_and(crate::sprite_importer::SpriteImportDraft::dirty) { return false; }
    let Some(DockNode::Tabs { tabs, active }) = state.dock.node_ref(path) else { return false; };
    if *active == index || tabs.get(*active).is_none_or(|tab| tab.id != "sprite_editor") { return false; }
    request(state, Leave::Activate { path: path.to_owned(), index });
    true
}

pub(crate) fn request_switch_to(state: &mut EditorState, id: &str) -> bool {
    if state.focus_panel != FocusPanel::SpriteEditor { return false; }
    let Some((path, _)) = tab_path(&state.dock.main, "r") else { return false; };
    let Some(DockNode::Tabs { tabs, .. }) = state.dock.node_ref(&path) else { return false; };
    let Some(index) = tabs.iter().position(|tab| tab.id == id) else { return false; };
    request_switch(state, &path, index)
}

pub(crate) fn finish(state: &mut EditorState, leave: Leave) {
    state.sprite_ui.leave = None;
    state.sprite_ui.target = None;
    state.sprite_import = None;
    match leave {
        Leave::Close => {
            let found = tab_path(&state.dock.main, "r").or_else(|| state.dock.floating.iter().find_map(|window| tab_path(&window.root, &format!("f{}_r", window.window_id))));
            if let Some((path, index)) = found { state.dock.close_tab(&path, index); }
            state.focus_panel = if state.dock.is_tab_active("game_view") { FocusPanel::Game } else { FocusPanel::Scene };
        }
        Leave::Activate { path, index } => {
            if state.dock.maximized.as_ref().is_some_and(|tab| tab.id == "sprite_editor") { state.dock.maximized = None; }
            state.dock.activate_tab(&path, index);
            if let Some(tab) = state.dock.get_tab(&path, index) {
                match tab.id.as_str() {
                    "scene_view" => state.viewport_tab = ViewportTab::Scene,
                    "game_view" => state.viewport_tab = ViewportTab::Game,
                    _ => {}
                }
                crate::controls_ctx::sync_focus_panel_from_tab(state, &tab.id);
            }
        }
        Leave::Open { path, slice } => crate::sprite_importer::open_editor(state, &path, slice),
    }
}

fn tab_path(node: &DockNode, path: &str) -> Option<(String, usize)> {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().position(|tab| tab.id == "sprite_editor").map(|index| (path.to_owned(), index)),
        DockNode::Split { first, second, .. } => tab_path(first, &format!("{path}0")).or_else(|| tab_path(second, &format!("{path}1"))),
    }
}
