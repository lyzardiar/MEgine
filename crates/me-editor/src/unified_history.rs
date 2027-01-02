//! Unified cross-asset history timeline (Scene + Project Move + Batch + Material + Meta)
//! and bounded persistent history journal (`Library/EditorHistory/<blake3>.history.ron`).

use crate::{asset_db::relocation::ProjectMove, project_panel::batch::BatchSteps, state::EditorState};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::bevy_ecs;
use me_ecs::bevy_ecs::prelude::Resource;
use me_project::atomic_bytes_checked;
use me_scene::{SceneOp, TransactionLog};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    sync::Mutex,
};

#[cfg(test)]
mod tests;

pub(crate) const MAX_PERSISTED_ENTRIES: usize = 64;
pub(crate) const MAX_JOURNAL_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_ASSET_HASH_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const JOURNAL_SCHEMA_VERSION: u32 = 1;
const HISTORY_DIR: &str = "Library/EditorHistory";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum HistoryCategory { Scene, Asset, Batch, Material, Meta }

impl HistoryCategory {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::Scene => "[Scene]", Self::Asset => "[Asset]", Self::Batch => "[Batch]",
            Self::Material => "[Material]", Self::Meta => "[Meta]",
        }
    }
}

/// Multi-file Project batch (`Rename`, `Duplicate`, `Delete`) recorded on `TransactionLog`.
pub(crate) struct ProjectBatchHistory {
    pub(crate) batch_id: u64,
    pub(crate) label: String,
    pub(crate) project: PathBuf,
    pub(crate) assets: PathBuf,
    pub(crate) inverse_steps: Mutex<Option<BatchSteps>>,
    pub(crate) redo_steps: Mutex<Option<BatchSteps>>,
    #[allow(dead_code)]
    pub(crate) kind: HistoryCategory,
}

/// Disk-verified material asset edit recorded on `TransactionLog` when applied/saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct MaterialEditHistory {
    pub(crate) label: String,
    pub(crate) path: PathBuf,
    pub(crate) guid: Option<AssetGuid>,
    pub(crate) before_bytes: Vec<u8>,
    pub(crate) after_bytes: Vec<u8>,
    pub(crate) before_hash: [u8; 32],
    pub(crate) after_hash: [u8; 32],
}

/// Disk-verified `.meta` sidecar edit recorded on `TransactionLog`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct AssetMetaHistory {
    pub(crate) label: String,
    pub(crate) meta_path: PathBuf,
    pub(crate) before_bytes: Vec<u8>,
    pub(crate) after_bytes: Vec<u8>,
    pub(crate) before_hash: [u8; 32],
    pub(crate) after_hash: [u8; 32],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum PersistentPayload {
    Scene { ops: Vec<SceneOp> },
    Material(MaterialEditHistory),
    Meta(AssetMetaHistory),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct PersistentEntry {
    pub(crate) tx_id: u64,
    pub(crate) label: String,
    pub(crate) category: HistoryCategory,
    pub(crate) payload: PersistentPayload,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct PersistentHistoryJournal {
    pub(crate) schema_version: u32,
    pub(crate) scene_key: String,
    pub(crate) entries: Vec<PersistentEntry>,
}

/// Sidecar ledger mirroring serializable payloads for `TransactionLog` entries.
#[derive(Resource, Default)]
pub(crate) struct HistoryJournalLedger {
    entries: BTreeMap<u64, PersistentEntry>,
    pub(crate) saved_count: Mutex<Option<(PathBuf, String, usize)>>,
}

impl HistoryJournalLedger {
    fn insert(&mut self, entry: PersistentEntry) {
        self.entries.insert(entry.tx_id, entry);
        while self.entries.len() > MAX_PERSISTED_ENTRIES * 4 {
            let Some(first) = self.entries.keys().next().copied() else { break; };
            self.entries.remove(&first);
        }
    }
}

pub(crate) fn clear_for_scene_switch(app: &mut App) {
    if !app.world.contains_resource::<HistoryJournalLedger>() {
        app.world.insert_resource(HistoryJournalLedger::default());
        return;
    }
    let mut ledger = app.world.resource_mut::<HistoryJournalLedger>();
    ledger.entries.clear();
    if let Ok(mut guard) = ledger.saved_count.lock() {
        *guard = None;
    }
}

pub(crate) fn hash_bytes(bytes: &[u8]) -> [u8; 32] { *blake3::hash(bytes).as_bytes() }

fn record_ledger_entry(app: &mut App, entry: PersistentEntry) {
    if !app.world.contains_resource::<HistoryJournalLedger>() {
        app.world.insert_resource(HistoryJournalLedger::default());
    }
    app.world.resource_mut::<HistoryJournalLedger>().insert(entry);
}

pub(crate) fn record_project_batch(
    state: &EditorState, app: &mut App, batch_id: u64, label: String, inverse: BatchSteps,
) -> Result<u64, BatchSteps> {
    let Some(mut log) = app.world.get_resource_mut::<TransactionLog>() else { return Err(inverse); };
    let entry = ProjectBatchHistory {
        batch_id, label: label.clone(), project: state.project_root.clone(), assets: state.assets_root.clone(),
        inverse_steps: Mutex::new(Some(inverse)), redo_steps: Mutex::new(None), kind: HistoryCategory::Batch,
    };
    Ok(log.record_editor_history(label, entry, Vec::new()))
}

fn top_batch_if(app: &App, batch_id: u64) -> Option<(u64, std::sync::Arc<ProjectBatchHistory>)> {
    let (tx_id, batch, _) = app.world.get_resource::<TransactionLog>()?.editor_history::<ProjectBatchHistory>(false)?;
    (batch.batch_id == batch_id).then_some((tx_id, batch))
}

pub(crate) fn is_top_batch(app: &App, batch_id: u64) -> bool {
    top_batch_if(app, batch_id).is_some()
}

pub(crate) fn with_batch_inverse<R>(app: &App, batch_id: u64, f: impl FnOnce(&BatchSteps) -> R) -> Option<R> {
    let (_, batch) = top_batch_if(app, batch_id)?;
    batch.inverse_steps.lock().ok()?.as_ref().map(f)
}

pub(crate) fn take_batch_inverse(app: &App, batch_id: u64) -> Option<(u64, BatchSteps)> {
    let (tx_id, batch) = top_batch_if(app, batch_id)?;
    let steps = batch.inverse_steps.lock().ok()?.take()?;
    Some((tx_id, steps))
}

pub(crate) fn restore_batch_inverse(app: &App, batch_id: u64, steps: BatchSteps) -> bool {
    let Some((_, batch)) = top_batch_if(app, batch_id) else { return false; };
    if let Ok(mut guard) = batch.inverse_steps.lock() { *guard = Some(steps); return true; }
    false
}

pub(crate) fn complete_batch_undo(app: &mut App, batch_id: u64, tx_id: u64, redo_steps: Option<BatchSteps>) {
    let Some(mut log) = app.world.get_resource_mut::<TransactionLog>() else { return; };
    if let Some((cur_id, batch, _)) = log.editor_history::<ProjectBatchHistory>(false)
        && batch.batch_id == batch_id && cur_id == tx_id
    {
        if let Some(redo) = redo_steps && let Ok(mut guard) = batch.redo_steps.lock() { *guard = Some(redo); }
        let _ = log.finish_editor_history(false, tx_id);
    }
}

pub(crate) fn complete_batch_undo_if_top(app: &mut App, batch_id: u64, redo_steps: Option<BatchSteps>) {
    if let Some((tx_id, _)) = top_batch_if(app, batch_id) {
        complete_batch_undo(app, batch_id, tx_id, redo_steps);
    }
}

pub(crate) fn record_material_edit(
    state: &EditorState, app: &mut App, rel_label: &str, path: PathBuf, guid: Option<AssetGuid>, before_bytes: Vec<u8>, after_bytes: Vec<u8>,
) -> Option<u64> {
    if before_bytes == after_bytes { return None; }
    let label = format!("Material: {rel_label}");
    let entry = MaterialEditHistory {
        label: label.clone(), path, guid,
        before_hash: hash_bytes(&before_bytes), after_hash: hash_bytes(&after_bytes), before_bytes, after_bytes,
    };
    let tx_id = app.world.get_resource_mut::<TransactionLog>()?.record_editor_history(label.clone(), entry.clone(), Vec::new());
    record_ledger_entry(app, PersistentEntry { tx_id, label, category: HistoryCategory::Material, payload: PersistentPayload::Material(entry) });
    save_persistent_history_if_enabled(state, app);
    Some(tx_id)
}

pub(crate) fn record_asset_meta_edit(
    state: &EditorState, app: &mut App, rel_label: &str, meta_path: PathBuf, before_bytes: Vec<u8>, after_bytes: Vec<u8>,
) -> Option<u64> {
    if before_bytes == after_bytes { return None; }
    let label = format!("Meta: {rel_label}");
    let entry = AssetMetaHistory {
        label: label.clone(), meta_path,
        before_hash: hash_bytes(&before_bytes), after_hash: hash_bytes(&after_bytes), before_bytes, after_bytes,
    };
    let tx_id = app.world.get_resource_mut::<TransactionLog>()?.record_editor_history(label.clone(), entry.clone(), Vec::new());
    record_ledger_entry(app, PersistentEntry { tx_id, label, category: HistoryCategory::Meta, payload: PersistentPayload::Meta(entry) });
    save_persistent_history_if_enabled(state, app);
    Some(tx_id)
}

pub(crate) fn record_scene_commit(app: &mut App, tx_id: u64, label: &str, ops: &[SceneOp]) {
    let serializable: Vec<SceneOp> = ops.iter().filter(|op| ron::to_string(op).is_ok()).cloned().collect();
    if serializable.is_empty() { return; }
    record_ledger_entry(app, PersistentEntry {
        tx_id, label: label.to_owned(), category: HistoryCategory::Scene, payload: PersistentPayload::Scene { ops: serializable },
    });
}

pub(crate) fn has_unified_entry(app: &App, redo: bool) -> bool {
    let Some(log) = app.world.get_resource::<TransactionLog>() else { return false; };
    log.is_editor_history::<ProjectMove>(redo)
        || log.is_editor_history::<ProjectBatchHistory>(redo)
        || log.is_editor_history::<MaterialEditHistory>(redo)
        || log.is_editor_history::<AssetMetaHistory>(redo)
}

/// Returns `Some(Some(label))` on success, `Some(None)` when blocked, or `None` if not a unified entry.
pub(crate) fn replay_unified_entry(state: &mut EditorState, app: &mut App, redo: bool) -> Option<Option<String>> {
    let log = app.world.get_resource::<TransactionLog>()?;
    if let Some((id, movement, targets)) = log.editor_history::<ProjectMove>(redo) {
        return Some(movement.replay(state, app, id, targets, redo));
    }
    if let Some((id, batch, _)) = log.editor_history::<ProjectBatchHistory>(redo) {
        return Some(replay_batch(state, app, id, &batch, redo));
    }
    if let Some((id, mat, _)) = log.editor_history::<MaterialEditHistory>(redo) {
        return Some(replay_file_edit(state, app, id, &mat.path, &mat.before_bytes, &mat.after_bytes, mat.before_hash, mat.after_hash, redo, true));
    }
    if let Some((id, meta, _)) = log.editor_history::<AssetMetaHistory>(redo) {
        return Some(replay_file_edit(state, app, id, &meta.meta_path, &meta.before_bytes, &meta.after_bytes, meta.before_hash, meta.after_hash, redo, false));
    }
    None
}

fn replay_batch(state: &mut EditorState, app: &mut App, id: u64, batch: &ProjectBatchHistory, redo: bool) -> Option<String> {
    let action = if redo { "Redo" } else { "Undo" };
    if batch.project != state.project_root || batch.assets != state.assets_root {
        state.log("WARN", format!("{action} batch blocked: project root changed."));
        return None;
    }
    if !redo {
        let is_delete = batch.inverse_steps.lock().ok().is_some_and(|g| g.as_ref().is_some_and(BatchSteps::is_delete));
        if is_delete {
            crate::project_panel::batch::request_copy_undo_review(state, app, batch.batch_id);
            return None;
        }
    }
    let (src_slot, dst_slot) = if redo { (&batch.redo_steps, &batch.inverse_steps) } else { (&batch.inverse_steps, &batch.redo_steps) };
    let Some(mut steps) = src_slot.lock().ok().and_then(|mut g| g.take()) else {
        state.log("WARN", format!("{action} batch blocked: no replay steps stored."));
        return None;
    };
    match steps.execute(state, app) {
        Ok(next_inverse) => {
            if let Ok(mut g) = dst_slot.lock() { *g = Some(next_inverse); }
            if !redo { state.project_selection.batch.clear_undo_matching(batch.batch_id); }
            let label = app.world.resource_mut::<TransactionLog>().finish_editor_history(redo, id)
                .unwrap_or_else(|| batch.label.clone());
            state.log("INFO", format!("{action} `{label}`"));
            Some(label)
        }
        Err(error) => {
            if let Ok(mut g) = src_slot.lock() { *g = Some(steps); }
            state.log("WARN", format!("{action} `{}` blocked: {error}", batch.label));
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn replay_file_edit(
    state: &mut EditorState, app: &mut App, id: u64, path: &Path,
    before_bytes: &[u8], after_bytes: &[u8], before_hash: [u8; 32], after_hash: [u8; 32],
    redo: bool, is_material: bool,
) -> Option<String> {
    let action = if redo { "Redo" } else { "Undo" };
    let kind = if is_material { "material" } else { "metadata" };
    let (expected_hash, target_bytes) = if redo { (before_hash, after_bytes) } else { (after_hash, before_bytes) };
    if let Err(error) = verify_and_write_asset_file(&state.assets_root, path, expected_hash, target_bytes) {
        state.log("WARN", format!("{action} {kind} blocked ({}): {error}", state.asset_rel(path)));
        return None;
    }
    let label = app.world.resource_mut::<TransactionLog>().finish_editor_history(redo, id).unwrap_or_else(|| kind.to_owned());
    if is_material { crate::asset_db::material_inspector::force_reload_path(state, path); } else { state.refresh_assets(); }
    state.log("INFO", format!("{action} `{label}`"));
    Some(label)
}

fn verify_and_write_asset_file(assets_root: &Path, path: &Path, expected_hash: [u8; 32], target_bytes: &[u8]) -> Result<(), String> {
    let root = assets_root.canonicalize().map_err(|e| e.to_string())?;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() { return Err("file is missing or linked".into()); }
    if !path.canonicalize().map_err(|e| e.to_string())?.starts_with(&root) {
        return Err("file is outside the project assets directory".into());
    }
    if hash_bytes(&fs::read(path).map_err(|e| e.to_string())?) != expected_hash {
        return Err("file was modified externally on disk".into());
    }
    crate::scene_document::atomic_write(path, target_bytes).map_err(|e| e.to_string())
}

pub(crate) fn entry_category_tag(tx: &TransactionLog, is_redo: bool, index: usize) -> &'static str {
    let len = if is_redo { tx.redo_len() } else { tx.undo_len() };
    if index + 1 == len {
        if tx.is_editor_history::<ProjectMove>(is_redo) { return HistoryCategory::Asset.tag(); }
        if tx.is_editor_history::<ProjectBatchHistory>(is_redo) { return HistoryCategory::Batch.tag(); }
        if tx.is_editor_history::<MaterialEditHistory>(is_redo) { return HistoryCategory::Material.tag(); }
        if tx.is_editor_history::<AssetMetaHistory>(is_redo) { return HistoryCategory::Meta.tag(); }
    }
    let labels = if is_redo { tx.redo_labels() } else { tx.undo_labels() };
    let label = labels.get(index).map_or("", |(_, s)| s.as_str());
    if label.starts_with("Batch ") { HistoryCategory::Batch.tag() }
    else if label.starts_with("Material: ") { HistoryCategory::Material.tag() }
    else if label.starts_with("Meta: ") { HistoryCategory::Meta.tag() }
    else if matches!(label, "Move Asset" | "Rename Asset") { HistoryCategory::Asset.tag() }
    else { HistoryCategory::Scene.tag() }
}

pub(crate) fn scene_history_key(scene_path: Option<&Path>, scene_name: &str) -> String {
    let raw = scene_path.map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_else(|| scene_name.to_owned());
    let hash = blake3::hash(raw.as_bytes()).to_hex();
    let stem = scene_path.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| scene_name.to_owned());
    let safe: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).take(40).collect();
    let prefix = if safe.trim_matches('_').is_empty() { "scene" } else { safe.trim_matches('_') };
    format!("{prefix}_{}", &hash[..12])
}

pub(crate) fn journal_path(project_root: &Path, scene_key: &str) -> PathBuf {
    let key_hash = blake3::hash(scene_key.as_bytes()).to_hex();
    project_root.join(HISTORY_DIR).join(format!("{key_hash}.history.ron"))
}

fn strip_windows_verbatim(path: &Path) -> &Path {
    #[cfg(windows)]
    if let Some(s) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        return Path::new(s);
    }
    path
}

fn validate_history_dir(project_root: &Path, create: bool) -> Result<PathBuf, String> {
    let library = project_root.join("Library");
    let history = project_root.join(HISTORY_DIR);
    for dir in [&library, &history] {
        match fs::symlink_metadata(dir) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(format!("History directory is a symlink or not a directory: {}", dir.display()));
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {
                if create {
                    fs::create_dir(dir).map_err(|e| e.to_string())?;
                }
            }
            Err(err) => return Err(err.to_string()),
        }
    }
    if history.exists() {
        let canonical_root = project_root.canonicalize().map_err(|e| e.to_string())?;
        let canonical_dir = history.canonicalize().map_err(|e| e.to_string())?;
        if !canonical_dir.starts_with(&canonical_root) {
            return Err("History directory escapes project root".into());
        }
    }
    Ok(history)
}

pub(crate) fn validate_contained_plain_file(project_root: &Path, path: &Path) -> Result<PathBuf, String> {
    let candidate = if path.is_relative() { project_root.join(path) } else { path.to_path_buf() };
    let meta = fs::symlink_metadata(&candidate).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("path is a symlink or not a regular file".into());
    }
    let canonical_root = project_root.canonicalize().map_err(|e| e.to_string())?;
    let canonical_path = candidate.canonicalize().map_err(|e| e.to_string())?;
    if !canonical_path.starts_with(&canonical_root) {
        return Err("path escapes project root".into());
    }
    let stripped_cand = strip_windows_verbatim(&candidate);
    let (base, rel) = if let Ok(rel) = stripped_cand.strip_prefix(strip_windows_verbatim(project_root)) {
        (project_root, rel)
    } else if let Ok(rel) = stripped_cand.strip_prefix(strip_windows_verbatim(&canonical_root)) {
        (canonical_root.as_path(), rel)
    } else {
        return Err("path escapes project root".into());
    };
    let mut cur = base.to_path_buf();
    for component in rel.components() {
        cur.push(component);
        let step_meta = fs::symlink_metadata(&cur).map_err(|e| e.to_string())?;
        if step_meta.file_type().is_symlink() {
            return Err("path contains a symlink component".into());
        }
    }
    Ok(canonical_path)
}

pub(crate) fn saved_entry_count(app: &App, project_root: &Path, scene_key: &str) -> usize {
    if let Some(ledger) = app.world.get_resource::<HistoryJournalLedger>()
        && let Ok(mut guard) = ledger.saved_count.lock()
    {
        if let Some((cached_root, cached_key, count)) = guard.as_ref()
            && cached_root == project_root && cached_key == scene_key
        {
            return *count;
        }
        let count = load_persistent_history(project_root, scene_key).map_or(0, |j| j.entries.len());
        *guard = Some((project_root.to_path_buf(), scene_key.to_owned(), count));
        return count;
    }
    load_persistent_history(project_root, scene_key).map_or(0, |j| j.entries.len())
}

pub(crate) fn save_persistent_history_if_enabled(state: &EditorState, app: &mut App) {
    if !state.persist_editor_history || state.is_playing { return; }
    let key = scene_history_key(state.active_scene_path.as_deref(), &state.active_scene_name);
    let Some(log) = app.world.get_resource::<TransactionLog>() else { return; };
    if let Ok(saved) = save_persistent_history(&state.project_root, &key, log, app.world.get_resource::<HistoryJournalLedger>()) {
        if !app.world.contains_resource::<HistoryJournalLedger>() {
            app.world.insert_resource(HistoryJournalLedger::default());
        }
        let ledger = app.world.resource::<HistoryJournalLedger>();
        if let Ok(mut guard) = ledger.saved_count.lock() {
            *guard = Some((state.project_root.clone(), key, saved));
        }
    }
}

pub(crate) fn restore_persistent_history_if_enabled(state: &mut EditorState, app: &mut App) {
    if !state.persist_editor_history { return; }
    let key = scene_history_key(state.active_scene_path.as_deref(), &state.active_scene_name);
    let Ok(journal) = load_persistent_history(&state.project_root, &key) else { return; };
    let mut restored_entries = Vec::new();
    let restored = if let Some(mut log) = app.world.get_resource_mut::<TransactionLog>() {
        restore_into_log_with_entries(&state.project_root, &journal, &mut log, &mut restored_entries)
    } else {
        0
    };
    if !app.world.contains_resource::<HistoryJournalLedger>() {
        app.world.insert_resource(HistoryJournalLedger::default());
    }
    let mut ledger = app.world.resource_mut::<HistoryJournalLedger>();
    for entry in restored_entries { ledger.insert(entry); }
    if let Ok(mut guard) = ledger.saved_count.lock() {
        *guard = Some((state.project_root.clone(), key, journal.entries.len()));
    }
    if restored > 0 {
        state.log("INFO", format!("Restored {restored} persisted history entries"));
    }
}

#[derive(Serialize)]
struct JournalRef<'a> {
    schema_version: u32,
    scene_key: &'a str,
    entries: &'a [PersistentEntry],
}

fn encode_journal(scene_key: &str, entries: &[PersistentEntry]) -> Result<String, String> {
    let view = JournalRef { schema_version: JOURNAL_SCHEMA_VERSION, scene_key, entries };
    ron::ser::to_string_pretty(&view, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
}

pub(crate) fn save_persistent_history(
    project_root: &Path, scene_key: &str, log: &TransactionLog, ledger: Option<&HistoryJournalLedger>,
) -> Result<usize, String> {
    let mut entries: Vec<PersistentEntry> = ledger.map(|l| {
        log.undo_labels().into_iter().filter_map(|(id, _)| l.entries.get(&id).cloned()).collect()
    }).unwrap_or_default();
    if entries.len() > MAX_PERSISTED_ENTRIES { entries.drain(0..(entries.len() - MAX_PERSISTED_ENTRIES)); }
    let full = encode_journal(scene_key, &entries)?;
    let (kept, encoded) = if full.len() <= MAX_JOURNAL_BYTES {
        (entries.len(), full)
    } else {
        let (mut start, mut hi) = (1usize, entries.len());
        let mut best: Option<(usize, String)> = None;
        while start <= hi {
            let mid = start + (hi - start) / 2;
            let candidate = encode_journal(scene_key, &entries[mid..])?;
            if candidate.len() <= MAX_JOURNAL_BYTES {
                best = Some((entries.len() - mid, candidate));
                if mid == 0 { break; }
                hi = mid - 1;
            } else {
                start = mid + 1;
            }
        }
        best.ok_or_else(|| "Persistent history journal exceeds size limit".to_owned())?
    };
    let dir = validate_history_dir(project_root, true)?;
    let path = journal_path(project_root, scene_key);
    if let Ok(meta) = fs::symlink_metadata(&path) && (meta.file_type().is_symlink() || !meta.is_file()) {
        return Err("Persistent history journal target is a symlink or not a regular file".into());
    }
    atomic_bytes_checked(&path, &dir, encoded.as_bytes(), path.exists(), || Ok(())).map_err(|e| e.message)?;
    Ok(kept)
}

pub(crate) fn load_persistent_history(project_root: &Path, scene_key: &str) -> Result<PersistentHistoryJournal, String> {
    validate_history_dir(project_root, false)?;
    let path = journal_path(project_root, scene_key);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(PersistentHistoryJournal { schema_version: JOURNAL_SCHEMA_VERSION, scene_key: scene_key.to_owned(), entries: Vec::new() });
        }
        Err(err) => return Err(err.to_string()),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Persistent history journal is a symlink or not a regular file".into());
    }
    if meta.len() > MAX_JOURNAL_BYTES as u64 {
        return Err("Persistent history journal exceeds 2 MiB limit".into());
    }
    let file = fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut text = String::new();
    file.take((MAX_JOURNAL_BYTES + 1) as u64).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if text.len() > MAX_JOURNAL_BYTES { return Err("Persistent history journal exceeds 2 MiB limit".into()); }
    let mut journal: PersistentHistoryJournal =
        ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("Corrupt history journal: {e}"))?;
    if journal.schema_version != JOURNAL_SCHEMA_VERSION {
        return Err(format!("Unsupported history journal schema version {}", journal.schema_version));
    }
    journal.entries.retain(|entry| match &entry.payload {
        PersistentPayload::Scene { ops } => !ops.is_empty(),
        PersistentPayload::Material(mat) => file_hash_matches(project_root, &mat.path, mat.after_hash),
        PersistentPayload::Meta(meta) => file_hash_matches(project_root, &meta.meta_path, meta.after_hash),
    });
    if journal.entries.len() > MAX_PERSISTED_ENTRIES {
        journal.entries.drain(0..(journal.entries.len() - MAX_PERSISTED_ENTRIES));
    }
    Ok(journal)
}

fn file_hash_matches(project_root: &Path, path: &Path, expected: [u8; 32]) -> bool {
    let Ok(validated) = validate_contained_plain_file(project_root, path) else { return false; };
    let Ok(file) = fs::File::open(&validated) else { return false; };
    if file.metadata().ok().is_some_and(|m| m.len() > MAX_ASSET_HASH_BYTES as u64) {
        return false;
    }
    let mut buf = Vec::new();
    if file.take((MAX_ASSET_HASH_BYTES + 1) as u64).read_to_end(&mut buf).is_err() {
        return false;
    }
    buf.len() <= MAX_ASSET_HASH_BYTES && hash_bytes(&buf) == expected
}

/// Restores validated file-backed entries into a fresh `TransactionLog`.
#[cfg(test)]
pub(crate) fn restore_persistent_history_into_log(
    project_root: &Path, journal: &PersistentHistoryJournal, log: &mut TransactionLog,
) -> usize {
    let mut ignored = Vec::new();
    restore_into_log_with_entries(project_root, journal, log, &mut ignored)
}

fn restore_into_log_with_entries(
    project_root: &Path, journal: &PersistentHistoryJournal, log: &mut TransactionLog, out_entries: &mut Vec<PersistentEntry>,
) -> usize {
    let mut restored = 0usize;
    for entry in &journal.entries {
        match &entry.payload {
            PersistentPayload::Material(mat) if file_hash_matches(project_root, &mat.path, mat.after_hash) => {
                let tx_id = log.record_editor_history(entry.label.clone(), mat.clone(), Vec::new());
                out_entries.push(PersistentEntry { tx_id, ..entry.clone() });
                restored += 1;
            }
            PersistentPayload::Meta(meta) if file_hash_matches(project_root, &meta.meta_path, meta.after_hash) => {
                let tx_id = log.record_editor_history(entry.label.clone(), meta.clone(), Vec::new());
                out_entries.push(PersistentEntry { tx_id, ..entry.clone() });
                restored += 1;
            }
            _ => {}
        }
    }
    restored
}
