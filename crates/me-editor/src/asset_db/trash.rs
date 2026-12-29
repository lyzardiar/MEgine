//! Project deletion is separate from the scene undo stack. Only the explicit
//! Move button authorizes a filesystem change. Recovery survives an editor restart.

mod storage;
pub(super) use storage::{move_pair, pin_asset_parents};
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_app::App;
use me_ui::{UiNodeId, UiTree};
use std::path::{Path, PathBuf};

pub(crate) struct PendingDelete {
    path: PathBuf,
    before: storage::Snapshot,
    live: Vec<super::scene_refs::Hit>,
    changed: bool,
}

fn blocked(state: &EditorState, target: &Path) -> Option<&'static str> {
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() {
        return Some("Exit Play Mode before deleting assets");
    }
    if state.project_sprite_slice != 0 {
        return Some("Select the source texture or edit slices in the Sprite Editor");
    }
    if let Some(reason) = crate::scene_document::prefab::asset_mutation_reason(state, target) {
        return Some(reason);
    }
    if state
        .active_scene_path
        .as_ref()
        .is_some_and(|scene| scene.ancestors().any(|path| me_project::same_absolute_path(path, target)))
    {
        return Some("Open another scene before deleting the active scene or its folder");
    }
    if dirty_under(state, target) {
        return Some("Finish editing or packing this asset before deleting it");
    }
    None
}

pub(crate) fn dirty_under(state: &EditorState, target: &Path) -> bool {
    state
        .sprite_import
        .as_ref()
        .is_some_and(|d| d.path().starts_with(target) && d.dirty())
        || state
            .sprite_atlas
            .as_ref()
            .is_some_and(|d| d.path().starts_with(target) && (d.dirty() || d.packing()))
        || state
            .audio
            .draft
            .as_ref()
            .is_some_and(|d| d.path.starts_with(target) && d.dirty())
        || state.font_import.dirty_under(target)
        || crate::inspector_panel::data_asset::dirty_under(state, target)
        || crate::localization_table_ui::dirty_under(state, target)
        || crate::inspector_panel::tile_inspector_actions::draft(state).is_some_and(|d| d.dirty())
        || crate::rule_tile_actions::draft(state).is_some_and(|d| d.dirty())
        || crate::rule_tile_variant::selected_dirty(state)
        || state
            .anim2d
            .active
            .as_ref()
            .is_some_and(|r| state.project_root.join(&r.path).starts_with(target) && state.anim2d.dirty())
        || state.animator2d.active.as_ref().is_some_and(|r| {
            state.project_root.join(&r.path).starts_with(target) && crate::inspector_anim2d::controller_dirty(state)
        })
}

impl EditorState {
    /// Menu and keyboard share this request. No filesystem writes until confirmation.
    pub fn delete_selected_asset(&mut self, app: &App) {
        if self.active_modal != ActiveModal::None {
            return;
        }
        let Some(path) = self.selected_asset.clone() else { return };
        if let Some(reason) = blocked(self, &path) {
            self.log("WARN", reason);
            return;
        }
        match storage::inspect(self, &path) {
            Ok(before) => {
                self.project_split.cancel();
                self.close_menus();
                let live = super::scene_refs::deletion_impact(self, app, &path, before.folder);
                self.project_refs = None;
                self.pending_asset_delete = Some(PendingDelete { path, before, live, changed: false });
                self.active_modal = ActiveModal::AssetDelete;
            }
            Err(e) => self.log("WARN", format!("Cannot delete '{}': {e}", self.asset_rel(&path))),
        }
    }
}

pub(crate) fn cancel(state: &mut EditorState) {
    if state.active_modal != ActiveModal::AssetDelete {
        return;
    }
    state.pending_asset_delete = None;
    state.project_refs = None;
    state.active_modal = ActiveModal::None;
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.active_modal != ActiveModal::AssetDelete {
        return false;
    }
    match name {
        "AssetDeleteReview" => {
            if state.pending_asset_delete.as_ref().is_some_and(|request| state.selected_asset.as_ref() == Some(&request.path)) {
                super::project_refs::open(state, true);
            } else {
                cancel(state);
                state.log("WARN", "Selection changed. Delete cancelled.");
            }
        }
        "AssetDeleteConfirm" => confirm(state, app),
        "AssetDeleteCancel" | "CloseModalBtn" | "ModalBackdrop" => cancel(state),
        _ => {}
    }
    true
}

fn confirm(state: &mut EditorState, app: &mut App) {
    state.active_modal = ActiveModal::None;
    state.project_refs = None;
    let Some(PendingDelete { path, before, live, .. }) = state.pending_asset_delete.take() else {
        return;
    };
    if state.selected_asset.as_ref() != Some(&path) {
        state.log("WARN", "Selection changed. Delete cancelled.");
        return;
    }
    if let Some(reason) = blocked(state, &path) {
        state.log("WARN", reason);
        return;
    }
    let current = super::scene_refs::deletion_impact(state, app, &path, before.folder);
    if current != live {
        // Keep the original file snapshot. Reconfirming must not authorize
        // deletion of a replacement that appeared while the dialog was open.
        state.pending_asset_delete = Some(PendingDelete { path, before, live: current, changed: true });
        state.active_modal = ActiveModal::AssetDelete;
        return;
    }
    let location = match storage::store(state, &path, &before) {
        Ok(location) => location,
        Err(e) => {
            state.log(
                "ERR",
                format!("Could not move '{}' to Project Trash: {e}", state.asset_rel(&path)),
            );
            return;
        }
    };
    state.selected_asset = None;
    state.project_sprite_slice = 0;
    state.material_assets.deleted(&path);
    state.expanded_dirs.retain(|dir| !dir.starts_with(&path));
    if state.rename_asset_path.as_ref().is_some_and(|p| p.starts_with(&path)) {
        state.rename_asset_path = None;
        state.rename_asset_source = None;
        state.focused_input = FocusedInput::None;
    }
    if state.current_dir.starts_with(&path) {
        state.open_folder(path.parent().unwrap().to_owned());
    }
    if state.audio.draft.as_ref().is_some_and(|draft| draft.path.starts_with(&path)) {
        crate::state::audio::importer::invalidate_preview(state, app);
        state.audio.draft = None;
    }
    refresh(state, app, &path);
    state.log(
        "INFO",
        format!(
            "Moved '{}' to {}. Use Assets > Restore Last Deleted Asset.",
            state.asset_rel(&path),
            location.display()
        ),
    );
}

fn refresh(state: &mut EditorState, app: &mut App, path: &Path) {
    state.refresh_assets();
    if state.audio.indexed_paths.is_some() || crate::state::audio::is_audio(path) {
        crate::state::audio::input::index_project(state, app);
    }
    state.font_watcher.request();
}

pub(crate) struct RestoreProbe {
    root: PathBuf,
    mount: PathBuf,
    revision: u64,
    checked: std::time::Instant,
    reason: Option<&'static str>,
}

fn restore_gate(state: &EditorState) -> Option<&'static str> {
    if state.active_modal != ActiveModal::None { return Some("Close dialog"); }
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() { return Some("Stop Play"); }
    if crate::project_panel::selection::is_multi(state) || crate::project_panel::selection::has_foreign_target(state) {
        return Some("Single selection");
    }
    if state.assets_root != state.project_root && state.assets_root != state.project_root.join("assets") {
        return Some("External mount");
    }
    None
}

fn restore_reason(state: &EditorState) -> Option<&'static str> {
    if let Some(reason) = restore_gate(state) { return Some(reason); }
    let mut cache = state.restore_probe.borrow_mut();
    if let Some(probe) = cache.as_ref()
        && probe.root == state.project_root && probe.mount == state.assets_root
        && probe.revision == state.asset_index_revision && probe.checked.elapsed().as_secs() < 2
    {
        return probe.reason;
    }
    let reason = storage::restore_blocked(state);
    *cache = Some(RestoreProbe {
        root: state.project_root.clone(), mount: state.assets_root.clone(), revision: state.asset_index_revision,
        checked: std::time::Instant::now(), reason,
    });
    reason
}

pub(crate) fn delete_entry(state: &EditorState) -> crate::menu_engine::MenuEntry {
    let reason = state.selected_asset.as_deref().and_then(|path| blocked(state, path));
    crate::menu_engine::item_ex("AssetDelBtn", Some(me_ui::icons::lucide::TRASH_2), "Delete...", reason.unwrap_or("Del"),
        state.selected_asset.is_some() && reason.is_none() && !crate::project_panel::selection::has_foreign_target(state), false)
}

pub(crate) fn restore_entry(state: &EditorState) -> crate::menu_engine::MenuEntry {
    let reason = restore_reason(state);
    crate::menu_engine::item_ex("AssetRestoreBtn", Some(me_ui::icons::lucide::HISTORY), "Restore Last Deleted Asset",
        reason.unwrap_or_default(), reason.is_none(), false)
}

pub(crate) fn restore(state: &mut EditorState, app: &mut App) {
    if let Some(reason) = restore_gate(state) {
        state.status_message = format!("Cannot restore asset: {reason}");
        return;
    }
    state.close_menus();
    match storage::restore(state) {
        Ok(path) => {
            refresh(state, app, &path);
            state.log("INFO", format!("Restored '{}'", state.asset_rel(&path)));
        }
        Err(e) => {
            let notice = format!("Cannot restore asset: {e}. Check Library/ProjectTrash.");
            state.log("WARN", notice.clone());
            state.status_message = notice;
        }
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(request) = &state.pending_asset_delete else { return };
    use crate::kit;
    let width = width - 32.0;
    let warning = if request.before.folder {
        "Move this folder, its contents and metadata?"
    } else {
        "Move this asset and its metadata?"
    };
    let note = "References may break. Use Assets > Restore Last Deleted Asset before clearing Library.";
    let body = tree.spawn(
        "AssetDeleteBody",
        me_ui::WidgetKind::Panel,
        me_ui::UiStyle {
            width: Some(width + 32.0),
            flex_grow: 1.0,
            direction: me_ui::FlexDir::Column,
            pad: Some([14.0, 12.0, 14.0, 12.0]),
            gap: 4.0,
            ..Default::default()
        },
    );
    crate::canvas_binding_ui::wrapped_label(tree, body, "AssetDeleteWarning", warning, pk::HI, width);
    let path = state.asset_rel(&request.path);
    let mut display = path.as_str();
    if kit::measure(display, 12.0, me_ui::FontKind::Sans) > width - 4.0 {
        // Keep the leaf visible even for a deep selection. Never push actions out of the dialog.
        let mut visible = "";
        for (index, _) in display.char_indices().rev().take(160) {
            if kit::measure(&display[index..], 12.0, me_ui::FontKind::Sans) > width - 24.0 { break; }
            visible = &display[index..];
        }
        display = visible;
    }
    let text = if path == display { path.clone() } else { format!("…{display}") };
    let label = kit::text(tree, "AssetDeletePath", &text, 12.0, pk::HI, me_ui::FontKind::SansSemibold, Some(width));
    tree.get_mut(label).unwrap().accessible_label = Some(path);
    tree.add_child(body, label);
    let rule = kit::hline(tree, "AssetDeleteDivider");
    tree.add_child(body, rule);
    let prefix = if request.changed { "Changed · Confirm again" } else { "Current scene" };
    let kind = if request.before.folder { "folder path matches" } else { "referencing objects" };
    let live = format!("{prefix} · {kind}  {}", request.live.len());
    let color = if request.live.is_empty() && !request.changed { pk::TEXT } else { pk::WARN };
    crate::canvas_binding_ui::wrapped_label(tree, body, "AssetDeleteLive", &live, color, width);
    let saved = super::project_refs::trash_summary(state, &request.path).unwrap_or_else(|| "Saved files not checked".into());
    let review = kit::row(tree, "AssetDeleteReport", 30.0, 6.0, [0.0, 0.0]);
    let label = kit::text_grow(tree, "AssetDeleteSaved", &saved, 11.0, pk::TEXT, me_ui::FontKind::Sans);
    tree.add_child(review, label);
    let check = kit::text_btn(tree, state, "AssetDeleteReview", None, if width < 400.0 { "Review" } else { "Review References" },
        false, 24.0, true, false, pk::TEXT);
    tree.add_child(review, check);
    tree.add_child(body, review);
    crate::canvas_binding_ui::wrapped_label(tree, body, "AssetDeleteRecovery", note, pk::WARN, width);
    let space = kit::spacer(tree, "AssetDeleteBodySpace");
    tree.add_child(body, space);
    let actions = kit::row(tree, "AssetDeleteActions", 30.0, 8.0, [0.0, 0.0]);
    let space = kit::spacer(tree, "AssetDeleteActionSpace");
    tree.add_child(actions, space);
    let cancel = kit::text_btn(tree, state, "AssetDeleteCancel", None, "Cancel", false, 26.0, true, false, pk::HI);
    tree.add_child(actions, cancel);
    let confirm = kit::text_btn(tree, state, "AssetDeleteConfirm", Some(me_ui::icons::lucide::TRASH_2),
        "Move to Trash", false, 26.0, true, false, pk::ERR);
    tree.add_child(actions, confirm);
    tree.add_child(body, actions);
    tree.add_child(parent, body);
}
