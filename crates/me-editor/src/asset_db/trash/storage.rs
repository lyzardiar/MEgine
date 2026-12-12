//! Recoverable Project deletion. Never recursively delete a selected path.
//! Store the receipt BEFORE moving any bytes. Do not put the payload in a
//! StagingDir: its Drop implementation would erase it after a failed rollback.

use crate::state::EditorState;
use me_asset::AssetMeta;
use me_project::{cache_paths::is_reparse_or_symlink, pin_plain_directory, rename_exclusive};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Error, ErrorKind, Read, Result},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const RECORD: &str = "origin.ron";
const PAYLOAD: &str = "payload";
const TRASH: &str = "ProjectTrash";

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Snapshot {
    pub folder: bool,
    id: Option<me_project::DirectoryFileId>,
    modified: SystemTime,
    created: Option<SystemTime>,
    length: u64,
    meta_hash: Option<[u8; 32]>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    relative: PathBuf,
    flat_project: bool,
    folder: bool,
    meta_hash: Option<[u8; 32]>,
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Ok(m) if is_reparse_or_symlink(&m) || !(m.is_dir() || m.is_file()) => Err(Error::other(format!(
            "Unsupported link or special file at {}",
            path.display()
        ))),
        other => other.map(Some),
    }
}

fn snapshot(path: &Path) -> Result<Snapshot> {
    let m = metadata(path)?.ok_or_else(|| Error::other("Asset is missing"))?;
    let sidecar = AssetMeta::sidecar_path(path);
    let meta_hash = match metadata(&sidecar)? {
        Some(meta) if meta.is_file() => {
            let mut file = me_project::open_plain_file(&sidecar, false, false)?;
            let mut hash = blake3::Hasher::new();
            io::copy(&mut file, &mut hash)?;
            Some(*hash.finalize().as_bytes())
        }
        Some(_) => return Err(Error::other("Expected a regular .meta file")),
        None => None,
    };
    Ok(Snapshot {
        folder: m.is_dir(),
        id: m.is_dir().then(|| me_project::directory_file_id(path)).transpose()?,
        modified: m.modified()?,
        created: m.created().ok(),
        length: m.len(),
        meta_hash,
    })
}

// Validate both live selections and untrusted on-disk receipts. Pin from the
// project root down, so intermediate directory aliases are rejected too.
pub(in crate::asset_db) fn pin_asset_parents(state: &EditorState, path: &Path) -> Result<Vec<File>> {
    let root = &state.assets_root;
    if root != &state.project_root && *root != state.project_root.join("assets") {
        return Err(Error::other("Cannot edit an external asset mount"));
    }
    let relative = path.strip_prefix(root).map_err(Error::other)?;
    let normalized = me_project::relative_path(relative).map_err(Error::other)?;
    let reserved = normalized.iter().any(|part| {
        let name = part.to_string_lossy();
        name.starts_with('.')
            || ["Library", "target", "tmp", me_project::PROJECT_FILE]
                .iter()
                .any(|item| name.eq_ignore_ascii_case(item))
    });
    if relative != normalized
        || reserved
        || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("meta"))
        || (root == &state.project_root
            && normalized
                .iter()
                .next()
                .is_some_and(|p| p.eq_ignore_ascii_case("ProjectSettings")))
        || (root == &state.project_root && relative.as_os_str().eq_ignore_ascii_case("scenes"))
    {
        return Err(Error::other("Protected or invalid Project path"));
    }
    let mut pins = vec![pin_plain_directory(&state.project_root)?];
    let mut current = root.clone();
    if root != &state.project_root {
        pins.push(pin_plain_directory(root)?);
    }
    for part in normalized.parent().unwrap_or(Path::new("")).iter() {
        current.push(part);
        pins.push(pin_plain_directory(&current)?);
    }
    Ok(pins)
}

pub(super) fn inspect(state: &EditorState, path: &Path) -> Result<Snapshot> {
    let _pins = pin_asset_parents(state, path)?;
    snapshot(path)
}

fn trash_root(state: &EditorState, create: bool) -> Result<(PathBuf, Vec<File>)> {
    let mut root = state.project_root.clone();
    let mut pins = vec![pin_plain_directory(&root)?];
    for part in ["Library", TRASH] {
        root.push(part);
        if create
            && let Err(e) = fs::create_dir(&root)
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err(e);
        }
        pins.push(pin_plain_directory(&root)?);
    }
    Ok((root, pins))
}

pub(in crate::asset_db) fn move_pair(source: &Path, destination: &Path, paired: bool) -> Result<()> {
    let from_meta = AssetMeta::sidecar_path(source);
    let to_meta = AssetMeta::sidecar_path(destination);
    if metadata(destination)?.is_some() || metadata(&to_meta)?.is_some() {
        return Err(Error::other(format!(
            "Asset or .meta already exists at {}",
            destination.display()
        )));
    }
    rename_exclusive(source, destination)?;
    if paired && let Err(error) = rename_exclusive(&from_meta, &to_meta) {
        if let Err(rollback) = rename_exclusive(destination, source) {
            return Err(Error::other(format!(
                "Metadata move failed ({error}), rollback failed ({rollback}). Recover {} and {} manually",
                destination.display(),
                from_meta.display()
            )));
        }
        return Err(Error::other(format!("Metadata move failed, rolled back asset ({error})")));
    }
    Ok(())
}

pub(super) fn store(state: &EditorState, path: &Path, expected: &Snapshot) -> Result<PathBuf> {
    let _assets = pin_asset_parents(state, path)?;
    if &snapshot(path)? != expected {
        return Err(Error::other("The selection changed on disk. Review it before deleting"));
    }
    let (root, _trash) = trash_root(state, true)?;
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_err(Error::other)?.as_nanos();
    let token = me_project::unique_id().map_err(Error::other)?;
    let entry = root.join(format!("{time:032x}-{token}"));
    fs::create_dir(&entry)?;
    let _entry = pin_plain_directory(&entry)?;
    let receipt = Receipt {
        relative: path.strip_prefix(&state.assets_root).map_err(Error::other)?.to_owned(),
        flat_project: state.assets_root == state.project_root,
        folder: expected.folder,
        meta_hash: expected.meta_hash,
    };
    me_project::atomic_ron(&entry.join(RECORD), &receipt, false).map_err(Error::other)?;
    move_pair(path, &entry.join(PAYLOAD), receipt.meta_hash.is_some())?;
    Ok(entry)
}

struct Recovery {
    original: PathBuf,
    entry: PathBuf,
    paired: bool,
    pin: File,
    _trash: Vec<File>,
    _assets: Vec<File>,
}

// The menu drops the plan immediately. Execution prepares it again with fresh
// pins and hashes, then holds these handles until both moves have finished.
fn prepare_restore(state: &EditorState) -> Result<Option<Recovery>> {
    let (root, _trash) = match trash_root(state, false) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut entries = Vec::new();
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name();
        let Some((time, nonce)) = name.to_str().and_then(|s| s.split_once('-')) else {
            continue;
        };
        if time.len() == 32 && nonce.len() == 32 && time.bytes().chain(nonce.bytes()).all(|b| b.is_ascii_hexdigit()) {
            entries.push(item.path());
        }
    }
    entries.sort_unstable();
    for entry in entries.into_iter().rev() {
        let pin = pin_plain_directory(&entry)?;
        let payload = entry.join(PAYLOAD);
        if metadata(&payload)?.is_none() {
            continue;
        } // Failed move or already restored.
        let record = entry.join(RECORD);
        let mut text = String::new();
        me_project::open_plain_file(&record, false, false)?
            .take(128 * 1024)
            .read_to_string(&mut text)?;
        let receipt: Receipt = ron::from_str(&text).map_err(Error::other)?;
        let stored = snapshot(&payload)?;
        if receipt.flat_project != (state.project_root == state.assets_root)
            || receipt.folder != stored.folder
            || receipt.meta_hash != stored.meta_hash
        {
            return Err(Error::other(format!(
                "Check the recovery record and .meta in {}",
                entry.display()
            )));
        }
        let relative = me_project::relative_path(&receipt.relative).map_err(Error::other)?;
        let original = state.assets_root.join(relative);
        let _assets = pin_asset_parents(state, &original)?;
        if metadata(&original)?.is_some() || metadata(&AssetMeta::sidecar_path(&original))?.is_some() {
            return Err(Error::new(ErrorKind::AlreadyExists, format!("Asset or .meta already exists at {}", original.display())));
        }
        return Ok(Some(Recovery { original, entry, paired: stored.meta_hash.is_some(), pin, _trash, _assets }));
    }
    Ok(None)
}

pub(super) fn restore_blocked(state: &EditorState) -> Option<&'static str> {
    let error = match prepare_restore(state) {
        Ok(Some(_)) => return None,
        Ok(None) => return Some("Trash empty"),
        Err(error) => error,
    };
    Some(match error.kind() {
        ErrorKind::NotFound => "Missing file or folder",
        ErrorKind::AlreadyExists => "Path in use",
        ErrorKind::PermissionDenied => "Access denied",
        _ => "Check backup",
    })
}

pub(super) fn restore(state: &EditorState) -> Result<PathBuf> {
    let Recovery { original, entry, paired, pin, _trash, _assets } = prepare_restore(state)?
        .ok_or_else(|| Error::other("Project Trash is empty"))?;
    move_pair(&entry.join(PAYLOAD), &original, paired)?;
    // Only an empty receipt folder is disposable, never the payload.
    let _ = fs::remove_file(entry.join(RECORD));
    drop(pin);
    let _ = fs::remove_dir(entry);
    Ok(original)
}
