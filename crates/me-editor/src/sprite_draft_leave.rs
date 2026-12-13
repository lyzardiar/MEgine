//! Confirmation for leaving a dirty asset Inspector or closing the Sprite Editor.

use crate::control_actions::{handle_unity_command, inspect_asset, parse_dock_tab_id};
use crate::sprite_draft_feedback::{guarded_action, issue};
use crate::inspector_panel::tile_inspector_actions as tile;
use crate::state::{ActiveModal, EditorState, FocusPanel};
use crate::theme_ext::pk;
use me_app::App;
use me_render::SceneRenderer;
use me_ui::{DockNode, FontKind, UiNodeId, UiTree};
use std::path::{Path, PathBuf};

pub(crate) enum LeaveAction {
    Dynamic(crate::project_panel::hit::Deferred),
    Command(String),
    AtlasLocate(crate::sprite_atlas_ui::SourceLocation),
    Slice(PathBuf, Option<me_asset::SpriteKey>),
    Reveal(PathBuf),
    ProjectContext(crate::project_panel::hit::Context),
}

#[derive(Clone, Copy)]
enum DraftKind { Atlas, Sprite, Tile }

pub(crate) struct PendingLeave {
    kind: DraftKind,
    action: LeaveAction,
}

fn request(state: &mut EditorState, kind: Option<DraftKind>, action: LeaveAction) -> bool {
    let Some(kind) = kind else { return false };
    state.pending_sprite_leave = Some(PendingLeave { kind, action });
    state.active_modal = ActiveModal::SpriteDraftLeave;
    true
}

fn leaving_asset(state: &EditorState, next: Option<&Path>) -> Option<DraftKind> {
    let current = state.selected_asset.as_deref();
    if current != next && tile::draft(state).is_some_and(|draft| draft.dirty()) {
        return Some(DraftKind::Tile);
    }
    if state.sprite_atlas.as_ref().is_some_and(|draft| draft.dirty() && current == Some(draft.path()) && next != Some(draft.path())) {
        return Some(DraftKind::Atlas);
    }
    if state.sprite_import.as_ref().is_some_and(|draft| draft.dirty() && next != Some(draft.path())
        && (current == Some(draft.path()) || next.is_some_and(crate::canvas_ops::image_asset)))
    {
        return Some(DraftKind::Sprite);
    }
    None
}

fn atlas_packing(state: &EditorState, next: Option<&Path>) -> bool {
    state.sprite_atlas.as_ref().is_some_and(|draft| draft.packing() && next != Some(draft.path()))
}

pub(crate) fn guard_dynamic(name: &str, dbl: bool, state: &mut EditorState) -> bool {
    let target = if let Some(index) = name.strip_prefix("ProjItem_").and_then(|raw| raw.parse::<usize>().ok()) {
        state.project_item(index).filter(|entry| !entry.is_dir).map(|entry| entry.path)
    } else if let Some(index) = ["ProjDir_", "AssetRow_"].into_iter().find_map(|prefix| name.strip_prefix(prefix).and_then(|raw| raw.parse::<usize>().ok())) {
        state.asset_index.get(index).filter(|entry| !entry.is_dir).map(|entry| entry.path.clone())
    } else if matches!(name, "AssetDir_Root" | "ProjDir_Root" | "HierSceneRoot") || ["Fav_", "Crumb_", "EntityRow_"].into_iter().any(|prefix| name.starts_with(prefix)) {
        None
    } else { return false };
    if atlas_packing(state, target.as_deref()) { return true; }
    let kind = leaving_asset(state, target.as_deref());
    let Some(kind) = kind else { return false };
    let action = crate::project_panel::hit::Deferred::click(state, name, dbl);
    request(state, Some(kind), LeaveAction::Dynamic(action))
}

pub(crate) fn guard_context(state: &mut EditorState, context: &crate::project_panel::hit::Context) -> bool {
    if atlas_packing(state, context.path()) { return true; }
    let kind = leaving_asset(state, context.path());
    request(state, kind, LeaveAction::ProjectContext(context.clone()))
}

pub(crate) fn select_slice(state: &mut EditorState, path: PathBuf, id: u32) {
    if atlas_packing(state, Some(&path)) || crate::font_importer::guard_slice(state, &path, id) { return; }
    if let Some(kind) = leaving_asset(state, Some(&path)) {
        let key = if id == 0 { None } else {
            let Some(source) = state.project_sprite_sources.get(&path) else { return };
            Some(me_asset::SpriteKey { guid: source.guid, slice_id: id })
        };
        request(state, Some(kind), LeaveAction::Slice(path, key));
    } else {
        state.focus_panel = FocusPanel::Project;
        inspect_asset(state, path);
        state.project_sprite_slice = id;
    }
}

pub(crate) fn reveal_asset(state: &mut EditorState, path: PathBuf) {
    if atlas_packing(state, Some(&path)) { return; }
    if let Some(kind) = leaving_asset(state, Some(&path)) {
        request(state, Some(kind), LeaveAction::Reveal(path));
    } else {
        state.insp_scroll = 0.0;
        crate::tile_palette::ping_path(state, path);
    }
}

fn contains_tab(node: &DockNode, id: &str) -> bool {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().any(|tab| tab.id == id),
        DockNode::Split { first, second, .. } => contains_tab(first, id) || contains_tab(second, id),
    }
}

pub(crate) fn closes_tab(name: &str, state: &EditorState, id: &str) -> bool {
    if let Some(window) = name.strip_prefix("FloatClose_").and_then(|raw| raw.parse::<u64>().ok()) {
        return state.dock.floating.iter().any(|floating| floating.window_id == window && contains_tab(&floating.root, id));
    }
    let tab = if name == "DockCtx_Close" { state.context_dock_target.clone() } else { parse_dock_tab_id(name, "DockClose_") };
    tab.and_then(|(path, index)| state.dock.get_tab(&path, index)).is_some_and(|tab| tab.id == id)
}

pub(crate) fn guard_command(name: &str, state: &mut EditorState) -> bool {
    if atlas_packing(state, None) && (closes_tab(name, state, "inspector") || name == "AssetCreate_SpriteAtlas" || name.starts_with("SpriteAtlasLocate_")) {
        return true;
    }
    let kind = if name.starts_with("DockClose_") || name.starts_with("FloatClose_") || name == "DockCtx_Close" {
        if closes_tab(name, state, "sprite_editor") && state.sprite_import.as_ref().is_some_and(|draft| draft.dirty()) {
            Some(DraftKind::Sprite)
        } else if closes_tab(name, state, "inspector") { leaving_asset(state, None) } else { None }
    } else if name == "AssetCreate_SpriteAtlas" {
        leaving_asset(state, None)
    } else if name == "SpriteEditorOpenBtn" {
        leaving_asset(state, state.selected_asset.as_deref())
    } else { return false };
    request(state, kind, LeaveAction::Command(name.into()))
}

pub(crate) fn guard_atlas_locate(state: &mut EditorState, location: crate::sprite_atlas_ui::SourceLocation) -> bool {
    let kind = leaving_asset(state, None);
    request(state, kind, LeaveAction::AtlasLocate(location))
}

pub(crate) fn stay(state: &mut EditorState) {
    if let Some(draft) = &mut state.sprite_import { draft.confirm_removed.clear(); }
    state.pending_sprite_leave = None;
    state.active_modal = ActiveModal::None;
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
    if state.active_modal != ActiveModal::SpriteDraftLeave { return false; }
    if matches!(name, "SpriteDraftStay" | "CloseModalBtn" | "ModalBackdrop") { stay(state); return true; }
    let Some(pending) = state.pending_sprite_leave.as_ref() else { return false };
    if matches!(name, "SpriteDraftApply" | "SpriteDraftDiscard") {
        let stale = match &pending.action {
            LeaveAction::Slice(path, Some(key)) if !state.project_slice_is_current(path, *key) =>
                Some("Sprite slice changed. Draft kept. Refresh Project and select again."),
            LeaveAction::AtlasLocate(location) if !location.is_current(state) =>
                Some("Atlas source changed. Draft kept. Refresh Project and select again."),
            _ => None,
        };
        if let Some(message) = stale {
            stay(state);
            state.status_message = message.into();
            return true;
        }
    }
    match name {
        "SpriteDraftApply" => {
            let applied = match pending.kind {
                DraftKind::Tile => {
                    tile::apply(state, app);
                    tile::draft(state).is_some_and(|draft| !draft.dirty())
                }
                DraftKind::Atlas => crate::sprite_atlas_ui::save(state, false),
                DraftKind::Sprite => state.sprite_import.as_ref().map(|draft| draft.path().to_owned())
                    .is_some_and(|path| crate::sprite_slice_editor::apply_checked(state, app, &path)),
            };
            if !applied { return true; }
        }
        "SpriteDraftDiscard" => match pending.kind {
            DraftKind::Tile => tile::discard(state),
            DraftKind::Atlas => crate::sprite_atlas_ui::revert(state),
            DraftKind::Sprite => crate::sprite_importer::revert(state),
        },
        _ => return false,
    }
    let action = state.pending_sprite_leave.take().unwrap().action;
    state.active_modal = ActiveModal::None;
    match action {
        LeaveAction::Dynamic(action) => action.run(state, app, renderer),
        LeaveAction::Command(name) => { handle_unity_command(&name, state, app, renderer); }
        LeaveAction::AtlasLocate(location) => location.reveal(state),
        LeaveAction::Slice(path, key) => {
            if key.is_none_or(|key| state.project_slice_is_current(&path, key)) {
                select_slice(state, path, key.map_or(0, |key| key.slice_id));
            }
        }
        LeaveAction::Reveal(path) => reveal_asset(state, path),
        LeaveAction::ProjectContext(context) => context.open(state, app),
    }
    true
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(pending) = &state.pending_sprite_leave else { return };
    let (path, error, can_apply) = match pending.kind {
        DraftKind::Tile => {
            let (Some(path), Some(draft)) = (state.selected_asset.as_deref(), tile::draft(state)) else { return };
            (path, draft.error.clone(), !state.is_playing && !state.inspector_locked)
        }
        DraftKind::Atlas => {
            let Some(draft) = &state.sprite_atlas else { return };
            (draft.path(), draft.leave_error(), draft.can_apply())
        }
        DraftKind::Sprite => {
            let Some(draft) = &state.sprite_import else { return };
            (draft.path(), draft.diagnostics().next(), draft.can_apply())
        }
    };
    let content = crate::kit::row(tree, "SpriteDraftLeaveActions", 30.0, 8.0, [12.0, 0.0]);
    for (id, label, enabled) in [("SpriteDraftApply", "Apply", can_apply), ("SpriteDraftDiscard", "Discard", true), ("SpriteDraftStay", "Stay", true)] {
        guarded_action(tree, state, content, id, label, enabled);
    }
    tree.add_child(parent, content);
    let title = crate::kit::text(tree, "SpriteDraftLeaveAsset", &path.file_name().unwrap_or_default().to_string_lossy(), 12.0, pk::TEXT, FontKind::Sans, Some(width - 20.0));
    tree.add_child(parent, title);
    if let Some(error) = error { issue(tree, parent, "SpriteDraftLeaveError", &error, width - 20.0); }
}
