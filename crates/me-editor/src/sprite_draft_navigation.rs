//! Resume the original editor operation only after resolving the current asset draft.

use crate::state::{ActiveModal, EditorState, FocusPanel};
use me_app::App;
use me_render::SceneRenderer;
use me_ui::{DockNode, FontKind, UiNodeId, UiTree};
use std::path::{Path, PathBuf};

pub(crate) struct PendingDraft {
    action: PendingAction,
    previous_focus: Option<String>,
}

pub(crate) enum PendingAction {
    Select { path: PathBuf, mode: AssetSelection, slice: u32, focus: FocusPanel },
    OpenEditor(PathBuf),
    CloseTab { group: String, index: usize, tab: String },
    CloseFloating(u64),
    ProjectCommand { name: String, double: bool },
}

#[derive(Clone, Copy)]
pub(crate) enum AssetSelection { Inspect, Open, Folder { toggle: bool }, Context { folder: bool } }

impl PendingAction {
    fn leaves_sprite(&self, state: &EditorState, current: &Path) -> bool {
        match self {
            Self::Select { path, .. } | Self::OpenEditor(path) => path != current,
            Self::CloseTab { tab, .. } => tab == "sprite_editor",
            Self::CloseFloating(id) => state.dock.floating.iter().filter(|window| window.window_id == *id)
                .any(|window| locate(&window.root, "", "sprite_editor").is_some()),
            Self::ProjectCommand { .. } => true,
        }
    }
}

fn locate(node: &DockNode, path: &str, id: &str) -> Option<(String, usize)> {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().position(|tab| tab.id == id).map(|index| (path.to_owned(), index)),
        DockNode::Split { first, second, .. } => locate(first, &format!("{path}0"), id).or_else(|| locate(second, &format!("{path}1"), id)),
    }
}

fn close_editor(state: &mut EditorState) {
    let found = locate(&state.dock.main, "r", "sprite_editor").or_else(|| state.dock.floating.iter()
        .find_map(|window| locate(&window.root, &format!("f{}_r", window.window_id), "sprite_editor")));
    if let Some((path, index)) = found { state.dock.close_tab(&path, index); }
}

pub(crate) fn request(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, action: PendingAction) {
    if state.sprite_pending.is_some() { return; }
    crate::keyboard::finish_text_focus(state, app);
    if state.sprite_import.as_ref().is_some_and(|draft| draft.dirty() && action.leaves_sprite(state, draft.path())) {
        state.close_menus();
        state.release_game_input();
        state.sprite_pending = Some(PendingDraft { action, previous_focus: state.sprite_focus.take() });
        state.active_modal = ActiveModal::SpriteDraft;
        state.sprite_focus = Some("SpriteDraftStay".into());
        return;
    }
    execute(state, app, renderer, action);
}

fn execute(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, action: PendingAction) {
    let leaves_sprite = state.sprite_import.as_ref().is_some_and(|draft| action.leaves_sprite(state, draft.path()));
    if leaves_sprite {
        state.sprite_import = None;
        state.sprite_import_scroll = 0.0;
        state.sprite_focus = None;
        if !matches!(action, PendingAction::CloseTab { .. } | PendingAction::CloseFloating(_)) { close_editor(state); }
    }
    match action {
        PendingAction::Select { path, mode, slice, focus } => {
            state.focus_panel = focus;
            match mode {
                AssetSelection::Folder { toggle } => {
                    state.selected_asset = None;
                    state.open_folder(path.clone());
                    if toggle { crate::control_actions::toggle_dir(state, path); }
                }
                _ => {
                    let folder = matches!(mode, AssetSelection::Context { folder: true });
                    let parent = if folder { Some(path.as_path()) } else { path.parent() };
                    if let Some(parent) = parent.filter(|parent| *parent != state.current_dir) { state.open_folder(parent.to_owned()); }
                    crate::control_actions::inspect_asset(state, path.clone());
                    state.project_sprite_slice = slice;
                    if matches!(mode, AssetSelection::Open) { state.open_asset(&path, app, renderer); }
                    if matches!(mode, AssetSelection::Context { .. }) { state.open_menu = crate::state::OpenMenu::ProjectContext; }
                }
            }
        }
        PendingAction::OpenEditor(path) => crate::sprite_importer::open_editor(state, &path),
        PendingAction::CloseTab { group, index, tab } => {
            if state.dock.get_tab(&group, index).is_some_and(|current| current.id == tab)
                && let Some(removed) = state.dock.close_tab(&group, index)
            {
                state.log("INFO", format!("Closed '{}' tab", removed.title));
            }
            if state.focus_panel == FocusPanel::SpriteEditor && !state.dock.is_tab_active("sprite_editor") { state.focus_panel = FocusPanel::Scene; }
        }
        PendingAction::CloseFloating(id) => {
            state.dock.floating.retain(|window| window.window_id != id);
            if state.focus_panel == FocusPanel::SpriteEditor && !state.dock.is_tab_active("sprite_editor") { state.focus_panel = FocusPanel::Scene; }
        }
        PendingAction::ProjectCommand { name, double } => crate::control_actions::route_dynamic_click(&name, double, state, app, renderer),
    }
}

pub(crate) fn stay(state: &mut EditorState) {
    state.sprite_focus = state.sprite_pending.take().and_then(|pending| pending.previous_focus);
    state.active_modal = ActiveModal::None;
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
    if state.active_modal != ActiveModal::SpriteDraft { return false; }
    match name {
        "SpriteDraftStay" | "ModalBackdrop" | "CloseModalBtn" => stay(state),
        "SpriteDraftApply" | "SpriteDraftDiscard" => {
            if name == "SpriteDraftApply" {
                let Some(path) = state.sprite_import.as_ref().map(|draft| draft.path().to_owned()) else { return true };
                if !crate::sprite_slice_editor::apply_checked(state, app, &path) { return true; }
            }
            let action = state.sprite_pending.take().map(|pending| pending.action);
            stay(state);
            if let Some(action) = action { execute(state, app, renderer, action); }
        }
        _ => {}
    }
    true
}

pub(super) fn build_prompt(tree: &mut UiTree, dialog: UiNodeId, state: &EditorState, width: f32) {
    use crate::{kit, sprite_slice_layout, theme_ext::pk};
    let Some(draft) = state.sprite_import.as_ref() else { return };
    let name = draft.path().file_name().unwrap_or_default().to_string_lossy();
    let row = kit::row(tree, "SpriteDraftSource", 28.0, 0.0, [12.0; 2]);
    let title = kit::text_grow(tree, "SpriteDraftSource::name", &name, 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(row, title);
    tree.add_child(dialog, row);
    let actions = kit::row(tree, "SpriteDraftActions", 28.0, 6.0, [12.0; 2]);
    let invalid = draft.validation();
    sprite_slice_layout::button(tree, state, actions, "SpriteDraftApply", "Apply", invalid.is_none());
    sprite_slice_layout::button(tree, state, actions, "SpriteDraftDiscard", "Discard", true);
    sprite_slice_layout::button(tree, state, actions, "SpriteDraftStay", "Stay", true);
    tree.add_child(dialog, actions);
    sprite_slice_layout::message(tree, dialog, "SpriteDraftPrompt",
        invalid.as_deref().or(draft.error.as_deref()).unwrap_or("Apply changes before leaving this Sprite draft?"), width, pk::WARN);
}
