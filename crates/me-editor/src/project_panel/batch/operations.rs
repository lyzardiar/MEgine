//! Each operation uses the same publisher, paired rename, or Project Trash command
//! as a single file. Keep the inverse of each completed step until the batch ends.
use super::super::preview_stamp::FileStamp;
use crate::{
    asset_db::{creation, relocation::{self, MoveSource}, trash},
    state::{ActiveModal, EditorState, FocusPanel},
};
use me_app::App;
use std::{fs, io::{Error, Read, Result}, path::{Path, PathBuf}};

pub(super) struct Asset {
    path: PathBuf,
    source: MoveSource,
}

impl Asset {
    pub(super) fn capture(state: &EditorState, path: PathBuf) -> Result<Self> {
        let source = MoveSource::capture(state, &path)?;
        if !path.is_file() { return Err(Error::other("Select files only. Folders cannot be processed in a batch.")); }
        Ok(Self { path, source })
    }

    fn changed(state: &EditorState, path: PathBuf) -> Result<Self> {
        Self::capture(state, path.clone()).map_err(|e| Error::other(format!(
            "File changed but cannot be tracked for rollback. Check {}: {e}", path.display()
        )))
    }

    fn check(&self, state: &EditorState) -> Result<()> {
        if !self.source.current(state, &self.path) {
            return Err(Error::other(format!("Asset or metadata changed: {}", self.path.display())));
        }
        if let Some(reason) = crate::scene_document::prefab::asset_mutation_reason(state, &self.path) {
            return Err(Error::other(reason));
        }
        if trash::dirty_under(state, &self.path) {
            return Err(Error::other("Apply or revert pending edits before changing assets"));
        }
        Ok(())
    }

    pub(super) fn delete(self, state: &mut EditorState, app: &App) -> Result<Step> {
        let pending = request(state, app, &self.path)?;
        Ok(Step::Delete(self, Some(pending)))
    }
}

pub(super) enum Step {
    Rename(Asset, String),
    Duplicate(Asset),
    Delete(Asset, Option<Box<trash::PendingDelete>>),
    Restore(PathBuf, FileStamp),
}

// Freeze the native delete snapshot (including live scene references) at review time.
// Do not leave any single-asset confirmation armed while showing the batch UI.
fn request(state: &mut EditorState, app: &App, path: &Path) -> Result<Box<trash::PendingDelete>> {
    let inspected = state.selected_asset.replace(path.to_owned());
    state.delete_selected_asset(app);
    state.selected_asset = inspected;
    let pending = state.pending_asset_delete.take();
    trash::cancel(state);
    pending.map(Box::new).ok_or_else(|| Error::other(state.status_message.clone()))
}

impl Step {
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::Rename(file, _) | Self::Duplicate(file) | Self::Delete(file, _) => &file.path,
            Self::Restore(path, _) => path,
        }
    }

    fn apply(&mut self, state: &mut EditorState, app: &mut App) -> Result<Self> {
        match self {
            Self::Rename(file, name) => {
                let source = MoveSource::capture(state, &file.path)?;
                file.check(state)?;
                let old = file.path.file_name().and_then(|s| s.to_str()).ok_or_else(|| Error::other("Invalid filename"))?;
                if file.path.extension().is_none() && name.contains('.') {
                    return Err(Error::other("Keep extensionless assets without an extension"));
                }
                state.selected_asset = Some(file.path.clone());
                state.rename_asset_path = Some(file.path.clone());
                state.rename_asset_source = Some(source);
                state.asset_rename_draft.clone_from(name);
                if !state.commit_asset_rename() {
                    return Err(Error::other(format!("Cannot rename {old}. Check the name and destination. {}", state.status_message)));
                }
                let path = state.selected_asset.clone().ok_or_else(|| Error::other("Check the moved file in Project"))?;
                relocation::refresh_live(state, app, &file.path, &path, false);
                Ok(Self::Rename(Asset::changed(state, path)?, old.to_owned()))
            }
            Self::Duplicate(file) => {
                file.check(state)?;
                state.selected_asset = Some(file.path.clone());
                state.duplicate_selected_asset_live(app);
                let Some(path) = state.selected_asset.clone().filter(|path| path != &file.path) else {
                    return Err(Error::other(state.status_message.clone()));
                };
                Ok(Self::Delete(Asset::changed(state, path)?, None))
            }
            Self::Delete(file, pending) => {
                file.check(state)?;
                let pending = match pending.take() {
                    Some(pending) => pending,
                    None => request(state, app, &file.path)?,
                };
                let handle = me_project::open_plain_file(&file.path, false, false)?;
                state.selected_asset = Some(file.path.clone());
                state.pending_asset_delete = Some(*pending);
                state.active_modal = ActiveModal::AssetDelete;
                trash::command("AssetDeleteConfirm", state, app);
                if state.active_modal == ActiveModal::AssetDelete {
                    trash::cancel(state);
                    return Err(Error::other("Scene references changed. Review the batch again."));
                }
                if state.selected_asset.is_some() { return Err(Error::other(state.status_message.clone())); }
                let stamp = FileStamp::from_open(&handle).ok_or_else(|| Error::other("Check the moved file in Project Trash"))?;
                Ok(Self::Restore(file.path.clone(), stamp))
            }
            Self::Restore(..) => {
                // Recheck the top before each pop. A competing writer at the
                // destination must never become a delete target during rollback.
                let payload = check_trash(state, std::slice::from_ref(self))?;
                let path = self.path();
                trash::restore(state, app);
                let restored = Asset::capture(state, path.to_owned()).map_err(|_| Error::other(state.status_message.clone()))?;
                let actual = me_project::open_plain_file(path, false, false)?;
                if !me_project::same_open_file(&payload, &actual)? {
                    return Err(Error::other(format!("Restore target changed. Check {} and Project Trash.", path.display())));
                }
                Ok(Self::Delete(restored, None))
            }
        }
    }
}

// Restore Last Deleted Asset is a stack. Check the entire prefix before popping
// anything, including the original path, the moved file identity and sidecar hash.
// For a single pop, retain the payload handle across the native restore.
fn check_trash(state: &EditorState, steps: &[Step]) -> Result<fs::File> {
    #[derive(serde::Deserialize)]
    struct Origin {
        relative: PathBuf,
        flat_project: bool,
        folder: bool,
        meta_hash: Option<[u8; 32]>,
    }

    let library = state.project_root.join("Library");
    let root = library.join("ProjectTrash");
    let _project = me_project::pin_plain_directory(&state.project_root)?;
    let _library = me_project::pin_plain_directory(&library)?;
    let _trash = me_project::pin_plain_directory(&root)?;
    let mut entries = fs::read_dir(&root)?.map(|item| item.map(|item| item.path())).collect::<Result<Vec<_>>>()?;
    entries.sort_unstable();
    let mut expected = steps.iter();
    for entry in entries.iter().rev() {
        let Some((time, key)) = entry.file_name().and_then(|n| n.to_str()).and_then(|s| s.split_once('-')) else { continue };
        if time.len() != 32 || key.len() != 32 || !time.bytes().chain(key.bytes()).all(|b| b.is_ascii_hexdigit()) { continue; }
        let _entry = me_project::pin_plain_directory(entry)?;
        let payload = entry.join("payload");
        if fs::symlink_metadata(&payload).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) { continue; }
        let Some(Step::Restore(path, stamp)) = expected.next() else { break };
        let mut text = String::new();
        me_project::open_plain_file(&entry.join("origin.ron"), false, false)?.take(128 * 1024).read_to_string(&mut text)?;
        let origin: Origin = ron::from_str(&text).map_err(Error::other)?;
        let file = me_project::open_plain_file(&payload, false, false)?;
        let meta = me_asset::AssetMeta::sidecar_path(&payload);
        let hash = match me_project::open_plain_file(&meta, false, false) {
            Ok(mut file) => {
                let mut hash = blake3::Hasher::new();
                std::io::copy(&mut file, &mut hash)?;
                Some(*hash.finalize().as_bytes())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if origin.folder || FileStamp::from_open(&file).as_ref() != Some(stamp) || origin.meta_hash != hash
            || origin.flat_project != (state.project_root == state.assets_root)
            || path.strip_prefix(&state.assets_root).ok() != Some(&origin.relative)
        {
            return Err(Error::other("Project Trash changed. Review the latest deletion first."));
        }
        drop(creation::check_vacant(state, path)?);
        if expected.len() == 0 { return Ok(file); }
    }
    Err(Error::other("Batch no longer at the top of Project Trash"))
}

fn run(state: &mut EditorState, app: &mut App, steps: &mut [Step]) -> Result<Vec<Step>> {
    if steps.len() > 1 && matches!(steps.first(), Some(Step::Restore(..))) { check_trash(state, steps)?; }
    let mut inverse = Vec::with_capacity(steps.len());
    for step in steps.iter_mut() {
        match step.apply(state, app) {
            Ok(undo) => inverse.push(undo),
            Err(error) => {
                inverse.reverse();
                if inverse.len() > 1 && matches!(inverse.first(), Some(Step::Restore(..))) {
                    check_trash(state, &inverse).map_err(|cause| Error::other(format!(
                        "{error}. Rollback stopped: {cause}. Recover files from Library/ProjectTrash."
                    )))?;
                }
                for (i, undo) in (0..inverse.len()).rev().zip(&mut inverse) {
                    steps[i] = undo.apply(state, app).map_err(|rollback| Error::other(format!(
                        "{error}. Rollback failed at {}: {rollback}. Check Project Trash.", undo.path().display()
                    )))?;
                }
                return Err(error);
            }
        }
    }
    inverse.reverse();
    Ok(inverse)
}

pub(super) fn review_copies(state: &mut EditorState, app: &App, copies: &[Step]) -> Result<Vec<Step>> {
    copies.iter().map(|step| {
        let Step::Delete(file, _) = step else { return Err(Error::other("Expected a duplicate")); };
        let captured = Asset::capture(state, file.path.clone())?;
        file.check(state)?;
        captured.delete(state, app)
    }).collect()
}

pub(super) fn execute(state: &mut EditorState, app: &mut App, steps: &mut [Step]) -> Result<Vec<Step>> {
    for step in steps.iter() {
        match step {
            Step::Rename(file, _) | Step::Duplicate(file) | Step::Delete(file, _) => file.check(state)?,
            Step::Restore(..) => {}
        }
    }
    let previous = state.selected_asset.clone();
    super::super::selection::clear(state);
    state.project_keyboard_cursor = None;
    let result = run(state, app, steps);
    state.focus_panel = FocusPanel::Project;
    if result.is_err() {
        state.selected_asset = previous.filter(|p| p.exists());
        if let Some(path) = state.selected_asset.clone() { crate::control_actions::inspect_asset(state, path); }
    }
    result
}
