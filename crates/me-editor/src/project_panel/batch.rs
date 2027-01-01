//! Explicit multi-file operations. Scene undo and single-asset commands stay independent.
mod operations;
#[cfg(test)]
mod tests;

use super::{EditorState, FocusPanel, FocusedInput, UiNodeId, UiTree, ic, kit, pk, selection};
use crate::{asset_db::{project_refs, trash}, menu_engine::{MenuEntry, item_ex, submenu}, state::ActiveModal};
use me_app::App;
use me_ui::FontKind;
use operations::{Asset, Step, execute};
use std::{cell::{Cell, RefCell}, io::{Error, Result}, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
use winit::keyboard::KeyCode;

const RENAME: &str = "ProjBatchRename";
const COPY: &str = "ProjBatchDuplicate";
const DELETE: &str = "ProjBatchDelete";
const CANCEL: &str = "ProjBatchCancel";
const ACTIONS: [(&str, char, &str, &str); 3] = [
    (RENAME, ic::PENCIL, "Rename files…", "F2"),
    (COPY, ic::COPY_PLUS, "Duplicate files", ""),
    (DELETE, ic::TRASH_2, "Delete files…", "Del"),
];

pub(crate) struct BatchSteps(Vec<Step>);

impl BatchSteps {
    pub(crate) fn execute(&mut self, state: &mut EditorState, app: &mut App) -> Result<Self> {
        execute(state, app, &mut self.0).map(Self)
    }

    pub(crate) fn is_delete(&self) -> bool {
        matches!(self.0.first(), Some(Step::Delete(..)))
    }
}

#[derive(Default)]
pub(crate) struct State {
    pending: RefCell<Option<Review>>,
    undo: Option<History>,
}

impl State {
    pub(super) fn cancel(&self) { self.pending.borrow_mut().take(); }
    pub(crate) fn clear_undo_matching(&mut self, batch_id: u64) {
        if self.undo.as_ref().is_some_and(|h| h.id == batch_id) {
            self.undo = None;
        }
    }
    pub(crate) fn sync_top(&self, app: &App) {
        if let Some(history) = &self.undo {
            let top = history.local_steps.is_some() || crate::unified_history::is_top_batch(app, history.id);
            history.is_top.set(top);
        }
    }
}

struct Review {
    id: u64,
    batch_id: Option<u64>,
    steps: Vec<Step>,
    index: usize,
    undo_copy: bool,
}

impl Review {
    fn rename(&self) -> bool { matches!(self.steps.first(), Some(Step::Rename(..))) }
    fn confirm(&self) -> String { format!("ProjBatchConfirm_{}", self.id) }
}

struct History {
    id: u64,
    project: PathBuf,
    assets: PathBuf,
    action: &'static str,
    count: usize,
    local_steps: Option<Vec<Step>>,
    is_top: Cell<bool>,
}

impl History {
    fn command(&self) -> String { format!("ProjBatchUndo_{}", self.id) }
    fn current(&self, state: &EditorState) -> bool { self.project == state.project_root && self.assets == state.assets_root }
    fn label(&self) -> String { format!("Undo {} ({} files)", self.action, self.count) }
    fn is_delete(&self, app: &App) -> bool {
        if let Some(steps) = &self.local_steps {
            return matches!(steps.first(), Some(Step::Delete(..)));
        }
        crate::unified_history::with_batch_inverse(app, self.id, |steps| matches!(steps.0.first(), Some(Step::Delete(..)))).unwrap_or(false)
    }
}

fn serial() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn begin(state: &mut EditorState, app: &mut App, action: &str) -> Result<()> {
    state.project_selection.batch.cancel();
    let paths = selection::batch_paths(state).map_err(Error::other)?;
    let mut steps = Vec::with_capacity(paths.len());
    for path in paths {
        let file = Asset::capture(state, path)?;
        steps.push(match action {
            RENAME => Step::Rename(file, String::new()),
            COPY => Step::Duplicate(file),
            DELETE => file.delete(state, app)?,
            _ => unreachable!(),
        });
    }
    if action == COPY { return commit(state, app, steps); }
    if action == RENAME {
        // Use the shared IME editor without arming a single-file rename on blur.
        state.asset_rename_draft.clear();
        crate::name_edit::begin(state, FocusedInput::ProjectRename);
        state.status_message = "Enter a base name. Files are numbered _001, _002, … in display order.".into();
    } else {
        state.status_message = format!("Move {} files and metadata to Project Trash? References may break.", steps.len());
    }
    state.project_selection.batch.pending.replace(Some(Review { id: serial(), batch_id: None, steps, index: 0, undo_copy: false }));
    Ok(())
}

fn commit(state: &mut EditorState, app: &mut App, mut steps: Vec<Step>) -> Result<()> {
    let inverse = execute(state, app, &mut steps)?;
    let (action, title) = match inverse.first() {
        Some(Step::Rename(..)) => ("rename", "Rename"),
        Some(Step::Restore(..)) => ("delete", "Delete"),
        _ => ("duplicate", "Duplicate"),
    };
    let count = inverse.len();
    let id = serial();
    let label = format!("Batch {title} ({count} files)");
    let local_steps = match crate::unified_history::record_project_batch(state, app, id, label, BatchSteps(inverse)) {
        Ok(_) => None,
        Err(BatchSteps(unrecorded)) => Some(unrecorded),
    };
    state.project_selection.batch.undo = Some(History {
        id,
        project: state.project_root.clone(),
        assets: state.assets_root.clone(),
        action,
        count,
        local_steps,
        is_top: Cell::new(true),
    });
    state.log("INFO", format!("Changed {} files. Use Undo in Project to revert this batch.", steps.len()));
    Ok(())
}

pub(crate) fn request_copy_undo_review(state: &mut EditorState, app: &App, batch_id: u64) -> bool {
    state.project_selection.batch.cancel();
    let Some((_, steps)) = crate::unified_history::take_batch_inverse(app, batch_id) else {
        state.log("WARN", "Project undo changed. Review the current batch.");
        return false;
    };
    let reviewed = operations::review_copies(state, app, &steps.0).map(|review_steps| {
        state.project_selection.batch.pending.replace(Some(Review {
            id: serial(),
            batch_id: Some(batch_id),
            steps: review_steps,
            index: 0,
            undo_copy: true,
        }));
    });
    crate::unified_history::restore_batch_inverse(app, batch_id, steps);
    match reviewed {
        Ok(()) => {
            state.focus_panel = FocusPanel::Project;
            state.status_message = "Review duplicated copies before moving them to Project Trash.".into();
            true
        }
        Err(error) => {
            state.log("WARN", format!("Undo copy blocked: {error}"));
            false
        }
    }
}

fn undo(state: &mut EditorState, app: &mut App, id: &str) -> Result<()> {
    let batch = &mut state.project_selection.batch;
    batch.cancel();
    let Some(mut history) = batch.undo.take() else { return Ok(()) };
    if !history.current(state) || history.command() != id {
        state.project_selection.batch.undo = Some(history);
        return Err(Error::other("Project undo changed. Review the current batch."));
    }
    let is_delete = history.is_delete(app);
    let local = history.local_steps.take();
    let (tx_id, mut steps) = match local {
        Some(steps) => (None, steps),
        None => match crate::unified_history::take_batch_inverse(app, history.id) {
            Some((tx_id, wrapped)) => (Some(tx_id), wrapped.0),
            None => {
                state.project_selection.batch.undo = Some(history);
                return Err(Error::other("Project undo changed. Review the current batch."));
            }
        },
    };
    let result = if is_delete {
        // Removing copies is destructive too. Reuse the same review and confirmation.
        let reviewed = operations::review_copies(state, app, &steps).map(|review_steps| {
            state.project_selection.batch.pending.replace(Some(Review { id: serial(), batch_id: Some(history.id), steps: review_steps, index: 0, undo_copy: true }));
        });
        if let Some(tx_id) = tx_id {
            let _ = tx_id;
            crate::unified_history::restore_batch_inverse(app, history.id, BatchSteps(steps));
        } else {
            history.local_steps = Some(steps);
        }
        reviewed
    } else {
        match execute(state, app, &mut steps) {
            Ok(redo_steps) => {
                if let Some(tx_id) = tx_id {
                    crate::unified_history::complete_batch_undo(app, history.id, tx_id, Some(BatchSteps(redo_steps)));
                }
                state.log("INFO", format!("Undid Project batch ({} files)", steps.len()));
                Ok(())
            }
            Err(error) => {
                if tx_id.is_some() {
                    crate::unified_history::restore_batch_inverse(app, history.id, BatchSteps(steps));
                } else {
                    history.local_steps = Some(steps);
                }
                Err(error)
            }
        }
    };
    if result.is_err() || is_delete {
        state.project_selection.batch.undo = Some(history);
    }
    result
}

fn review(state: &mut EditorState, app: &mut App, id: &str) -> Result<()> {
    let Some(mut pending) = state.project_selection.batch.pending.take() else { return Ok(()) };
    if !pending.undo_copy {
        let paths = selection::batch_paths(state).map_err(Error::other)?;
        if !paths.iter().map(PathBuf::as_path).eq(pending.steps.iter().map(Step::path)) {
            return Err(Error::other("Project selection changed. Review the batch again."));
        }
    }
    if id == pending.confirm() {
        if pending.rename() {
            let prefix = state.asset_rename_draft.trim();
            if prefix.is_empty() || prefix.starts_with('.') || prefix.contains(['/', '\\', ':']) {
                return Err(Error::other("Enter a base name without a path"));
            }
            for (i, step) in pending.steps.iter_mut().enumerate() {
                if let Step::Rename(_, name) = step { *name = format!("{prefix}_{:03}", i + 1); }
            }
        }
        if pending.undo_copy {
            match execute(state, app, &mut pending.steps) {
                Ok(redo_steps) => {
                    let completed_id = state.project_selection.batch.undo.take().map(|h| h.id).or(pending.batch_id);
                    if let Some(batch_id) = completed_id {
                        crate::unified_history::complete_batch_undo_if_top(app, batch_id, Some(BatchSteps(redo_steps)));
                    }
                    state.log("INFO", format!("Moved {} copies to Project Trash", pending.steps.len()));
                    return Ok(());
                }
                Err(error) => {
                    // A copy restored by rollback has a fresh change stamp. A retry
                    // must still verify all other files against the original review.
                    if let Some(history) = &mut state.project_selection.batch.undo {
                        if history.local_steps.is_some() {
                            history.local_steps = Some(pending.steps);
                        } else {
                            let _ = crate::unified_history::take_batch_inverse(app, history.id);
                            crate::unified_history::restore_batch_inverse(app, history.id, BatchSteps(pending.steps));
                        }
                    }
                    return Err(error);
                }
            }
        }
        return commit(state, app, pending.steps);
    }
    match id {
        "ProjBatchNext" => pending.index = (pending.index + 1) % pending.steps.len(),
        "ProjBatchRefs" | "ProjBatchScene" => {
            let inspected = state.selected_asset.replace(pending.steps[pending.index].path().to_owned());
            if id == "ProjBatchScene" {
                state.find_references_in_scene(app);
            } else {
                state.active_modal = ActiveModal::AssetDelete;
                project_refs::open(state, true);
                trash::cancel(state);
            }
            state.selected_asset = inspected;
        }
        _ => {}
    }
    state.project_selection.batch.pending.replace(Some(pending));
    Ok(())
}

fn dispatch(id: &str, state: &mut EditorState, app: &mut App) -> Result<()> {
    if id == CANCEL {
        if state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.is_none() { crate::name_edit::cancel(state); }
        state.project_selection.batch.cancel();
        return Ok(());
    }
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some()
        || state.active_modal != ActiveModal::None || state.pending_asset_delete.is_some()
        || state.rename_asset_path.is_some() || state.focused_input != FocusedInput::None || super::marquee::active(state)
    {
        return Err(Error::other("Finish editing and exit Play mode before changing Project files"));
    }
    if state.project_sprite_slice != 0 || trash::dirty_under(state, &state.assets_root)
        || state.render_texture.draft.as_ref().is_some_and(|d| d.candidate(state).0 != d.applied)
    {
        return Err(Error::other("Select whole files and apply or revert pending asset edits first"));
    }
    state.close_menus();
    state.focus_panel = FocusPanel::Project;
    // Synchronize the display revision before taking a pending confirmation.
    selection::count(state);
    match id {
        RENAME | COPY | DELETE => begin(state, app, id),
        _ if id.starts_with("ProjBatchUndo_") => undo(state, app, id),
        _ => review(state, app, id),
    }
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !id.starts_with("ProjBatch") { return false; }
    if let Err(error) = dispatch(id, state, app) { state.log("WARN", format!("Project batch stopped: {error}")); }
    true
}

pub(super) fn key(state: &mut EditorState, app: &mut App, code: KeyCode, repeat: bool) -> bool {
    let id = match code {
        KeyCode::Escape if state.project_selection.batch.pending.borrow().is_some() => CANCEL,
        KeyCode::F2 if selection::is_multi(state) => RENAME,
        KeyCode::Delete if selection::is_multi(state) => DELETE,
        _ => return false,
    };
    repeat || command(id, state, app)
}

pub(super) fn menu(state: &EditorState) -> MenuEntry {
    let children = ACTIONS.iter().map(|&(id, icon, label, key)| item_ex(id, Some(icon), label, key, true, false)).collect();
    submenu("ProjectBatch", Some(ic::COPY_PLUS), format!("{} selected", selection::count(state)), children)
}

fn icon(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, glyph: char, label: &str) {
    let button = kit::icon_btn(tree, state, id, glyph, 20.0, 13.0, false, pk::TEXT);
    tree.get_mut(button).unwrap().accessible_label = Some(label.into());
    tree.add_child(parent, button);
}

pub(super) fn footer(tree: &mut UiTree, foot: UiNodeId, state: &EditorState, count: usize) -> f32 {
    let mut width = 0.0;
    if count > 1 {
        for (id, glyph, label, _) in ACTIONS {
            icon(tree, foot, state, id, glyph, label);
            width += 26.0;
        }
    }
    if let Some(history) = &state.project_selection.batch.undo && history.current(state) && history.is_top.get() {
        icon(tree, foot, state, &history.command(), ic::UNDO_2, &history.label());
        width += 26.0;
    }
    width
}

pub(super) fn review_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) -> f32 {
    selection::count(state);
    let mut slot = state.project_selection.batch.pending.borrow_mut();
    let Some(review) = slot.as_ref() else { return 0.0 };
    let rename = review.rename();
    let editing = state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.is_none();
    if rename && !editing && state.asset_rename_draft.is_empty() { slot.take(); return 0.0; }
    let mut row = super::toolbar_row(tree, "ProjectBatchReview");
    let mut height = super::BAR_H;
    let count = review.steps.len();
    let action = if rename { format!("Rename {count}") } else { format!("Trash {count}") };
    let color = if rename { pk::HI } else { pk::ERR };
    if rename && editing {
        let input = super::spawn_asset_rename_input(tree, state, None, (width - 148.0).max(24.0));
        tree.add_child(row, input);
    } else {
        let path = state.asset_rel(review.steps[review.index].path());
        let text = if rename { format!("{}_{:03}  ←  {path}", state.asset_rename_draft.trim(), review.index + 1) }
            else { format!("{}/{}  {path} · References may break", review.index + 1, count) };
        let label = kit::text_grow(tree, "ProjBatchPreview", &text, 12.0, pk::HI, FontKind::Sans);
        tree.get_mut(label).unwrap().accessible_label = Some(text);
        tree.add_child(row, label);
        if width < 340.0 {
            tree.add_child(parent, row);
            row = super::toolbar_row(tree, "ProjectBatchActions");
            height += super::BAR_H;
        }
        icon(tree, row, state, "ProjBatchNext", ic::CHEVRON_RIGHT, "Review next file");
        icon(tree, row, state, "ProjBatchScene", ic::BOX, "Find references to this file in the current scene");
        icon(tree, row, state, "ProjBatchRefs", ic::SEARCH, "Review saved references for this file");
    }
    icon(tree, row, state, CANCEL, ic::X, "Cancel batch");
    let button = kit::text_btn(tree, state, &review.confirm(), None, &action, false, 22.0, true, false, color);
    tree.add_child(row, button);
    tree.add_child(parent, row);
    height
}
