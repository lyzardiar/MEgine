//! Atomic file-backed save slots with exclusive lock and backup fallback.

use super::{
    LoadedSlot, MAX_FILE_BYTES, MAX_SLOTS, SaveRequest, SlotError, SlotMetadata, SlotRecord,
    decode_and_verify, encode_record, slot_id, sort_metadata, validate_save_request,
    validate_slot_name,
};
use me_project::{atomic_bytes_checked, cache_paths::is_reparse_or_symlink};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const PRIMARY_SUFFIX: &str = ".slot.json";
const BACKUP_SUFFIX: &str = ".slot.bak.json";

fn slot_paths(folder: &Path, id: &str) -> (PathBuf, PathBuf) {
    (folder.join(format!("{id}{PRIMARY_SUFFIX}")), folder.join(format!("{id}{BACKUP_SUFFIX}")))
}

fn check_folder(folder: &Path, create: bool) -> Result<bool, SlotError> {
    if create {
        if let Some(parent) = folder.parent() {
            fs::create_dir_all(parent).map_err(|e| SlotError::new("ioError", e.to_string()))?;
        }
    }
    let mut exists = true;
    for dir in folder.ancestors().take(2).collect::<Vec<_>>().into_iter().rev() {
        if create {
            match fs::create_dir(dir) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                    return Err(SlotError::new("ioError", e.to_string()));
                }
                _ => {}
            }
        }
        match dir.symlink_metadata() {
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => {
                exists = false;
                break;
            }
            Ok(m) if m.is_dir() && !is_reparse_or_symlink(&m) => {}
            Ok(_) => return Err(SlotError::new("ioError", "Expected a regular save slots directory")),
            Err(e) => return Err(SlotError::new("ioError", e.to_string())),
        }
    }
    Ok(exists)
}

fn regular(path: &Path) -> Result<bool, SlotError> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && !is_reparse_or_symlink(&m) && m.len() <= MAX_FILE_BYTES => Ok(true),
        Ok(m) if m.is_file() && !is_reparse_or_symlink(&m) => Err(SlotError::new("corrupted", "Save slot file exceeds maximum size")),
        Ok(_) => Err(SlotError::new("ioError", "Invalid or linked save slot file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(SlotError::new("ioError", e.to_string())),
    }
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, SlotError> {
    if !regular(path)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(path).map_err(|e| SlotError::new("ioError", e.to_string()))?;
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| SlotError::new("ioError", e.to_string()))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(SlotError::new("corrupted", "Save slot file exceeds maximum size"));
    }
    Ok(Some(bytes))
}

fn acquire_lock(folder: &Path) -> Result<fs::File, SlotError> {
    let lock_path = folder.join("writer.lock");
    regular(&lock_path)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|e| SlotError::new("ioError", e.to_string()))?;
    lock.try_lock().map_err(|e| SlotError::new("locked", e.to_string()))?;
    Ok(lock)
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn is_valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn collect_ids(folder: &Path) -> Result<BTreeSet<String>, SlotError> {
    let mut ids = BTreeSet::new();
    for entry in fs::read_dir(folder).map_err(|e| SlotError::new("ioError", e.to_string()))? {
        let entry = entry.map_err(|e| SlotError::new("ioError", e.to_string()))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue; };
        let id = name.strip_suffix(PRIMARY_SUFFIX).or_else(|| name.strip_suffix(BACKUP_SUFFIX));
        if let Some(id) = id.filter(|id| is_valid_id(id)) {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids)
}

fn load_pair(folder: &Path, id: &str, expected_slot: Option<&str>) -> Result<Option<(SlotRecord, bool)>, SlotError> {
    let (primary, backup) = slot_paths(folder, id);
    let mut saw_corrupt = false;
    match read_bytes(&primary) {
        Ok(Some(bytes)) => match decode_and_verify(&bytes, expected_slot, Some(id)) {
            Ok(record) => return Ok(Some((record, false))),
            Err(error) => {
                tracing::warn!(%id, code = error.code, message = %error.message, "Primary save slot is corrupted; trying backup copy");
                saw_corrupt = true;
            }
        },
        Ok(None) => {}
        Err(error) if error.code == "corrupted" => {
            tracing::warn!(%id, message = %error.message, "Primary save slot is unreadable; trying backup copy");
            saw_corrupt = true;
        }
        Err(error) => return Err(error),
    }

    match read_bytes(&backup) {
        Ok(Some(bytes)) => match decode_and_verify(&bytes, expected_slot, Some(id)) {
            Ok(record) => Ok(Some((record, true))),
            Err(error) => {
                tracing::warn!(%id, code = error.code, message = %error.message, "Backup save slot is corrupted");
                Err(error)
            }
        },
        Ok(None) => {
            if saw_corrupt {
                Err(SlotError::new("corrupted", "Save slot is corrupted and no valid backup exists"))
            } else {
                Ok(None)
            }
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn save(folder: &Path, mut request: SaveRequest) -> Result<SlotMetadata, SlotError> {
    validate_save_request(&mut request)?;
    let slot_name = request.slot.clone();
    let id = slot_id(&slot_name);
    let (record, bytes) = encode_record(request, now_millis())?;

    check_folder(folder, true)?;
    let _lock = acquire_lock(folder)?;
    let existing = collect_ids(folder)?;
    if !existing.contains(&id) && existing.len() >= MAX_SLOTS {
        return Err(SlotError::new("slotLimit", "Maximum number of save slots (64) reached"));
    }

    let (primary, backup) = slot_paths(folder, &id);
    if let Some(prev_bytes) = read_bytes(&primary)? {
        if decode_and_verify(&prev_bytes, Some(&slot_name), Some(&id)).is_ok() {
            atomic_bytes_checked(&backup, folder, &prev_bytes, true, || Ok(()))
                .map_err(|e| SlotError::new("ioError", e.to_string()))?;
        } else {
            tracing::warn!(slot = %slot_name, "Preserving existing backup because primary save slot is corrupted");
        }
    }
    atomic_bytes_checked(&primary, folder, &bytes, true, || Ok(()))
        .map_err(|e| SlotError::new("ioError", e.to_string()))?;
    Ok(record.into_metadata(false, false))
}

pub(crate) fn load(folder: &Path, slot: &str, include_thumbnail: bool) -> Result<LoadedSlot, SlotError> {
    validate_slot_name(slot)?;
    if !check_folder(folder, false)? {
        return Err(SlotError::new("notFound", "Save slot not found"));
    }
    let id = slot_id(slot);
    let Some((record, recovered)) = load_pair(folder, &id, Some(slot))? else {
        return Err(SlotError::new("notFound", "Save slot not found"));
    };
    let data_json = record.data_json.clone();
    let meta = record.into_metadata(include_thumbnail, recovered);
    Ok(LoadedSlot { data_json, meta })
}

pub(crate) fn list(folder: &Path, include_thumbnail: bool) -> Result<Vec<SlotMetadata>, SlotError> {
    if !check_folder(folder, false)? {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for id in collect_ids(folder)? {
        match load_pair(folder, &id, None) {
            Ok(Some((record, recovered))) => items.push(record.into_metadata(include_thumbnail, recovered)),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%id, code = error.code, message = %error.message, "Skipping unreadable save slot during list");
            }
        }
    }
    sort_metadata(&mut items);
    Ok(items)
}

pub(crate) fn delete(folder: &Path, slot: &str) -> Result<bool, SlotError> {
    validate_slot_name(slot)?;
    if !check_folder(folder, false)? {
        return Ok(false);
    }
    let _lock = acquire_lock(folder)?;
    let (primary, backup) = slot_paths(folder, &slot_id(slot));
    let mut deleted = false;
    for path in [primary, backup] {
        if regular(&path)? {
            fs::remove_file(&path).map_err(|e| SlotError::new("ioError", e.to_string()))?;
            deleted = true;
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(slot: &str, data: &str, version: u32, thumbnail: Option<Vec<u8>>) -> SaveRequest {
        SaveRequest {
            slot: slot.into(),
            data_json: data.into(),
            schema_version: version,
            app_version: Some("0.9.0".into()),
            thumbnail,
        }
    }

    #[test]
    fn native_save_load_list_delete_and_backup_recovery() {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let folder = temp.path().join("scope").join("slots");

        assert!(list(&folder, false).unwrap().is_empty());
        assert_eq!(load(&folder, "slot-1", false).unwrap_err().code, "notFound");
        assert!(!delete(&folder, "slot-1").unwrap());

        let m1 = save(&folder, req("slot-1", r#"{"hp":100}"#, 1, Some(vec![1, 2, 3, 4]))).unwrap();
        assert_eq!(m1.slot, "slot-1");
        assert!(m1.has_thumbnail);
        assert_eq!(m1.thumbnail_bytes, 4);
        assert_eq!(m1.thumbnail, None);

        // Second save promotes v1 to backup and writes v2 to primary.
        let m2 = save(&folder, req("slot-1", r#"{"hp":80}"#, 2, None)).unwrap();
        assert_eq!(m2.schema_version, 2);
        let (primary, backup) = slot_paths(&folder, &slot_id("slot-1"));
        assert!(primary.is_file());
        assert!(backup.is_file());

        let loaded = load(&folder, "slot-1", false).unwrap();
        assert_eq!(loaded.data_json, r#"{"hp":80}"#);
        assert!(!loaded.meta.recovered_from_backup);

        // Corrupt primary: load and list must fall back to backup.
        fs::write(&primary, b"{corrupt").unwrap();
        let recovered = load(&folder, "slot-1", true).unwrap();
        assert_eq!(recovered.data_json, r#"{"hp":100}"#);
        assert!(recovered.meta.recovered_from_backup);
        assert_eq!(recovered.meta.thumbnail, Some(vec![1, 2, 3, 4]));

        let listed = list(&folder, false).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].recovered_from_backup);
        assert_eq!(listed[0].thumbnail, None);

        // Saving over a corrupt primary must preserve the valid backup.
        let prev_backup = fs::read(&backup).unwrap();
        save(&folder, req("slot-1", r#"{"hp":60}"#, 3, None)).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), prev_backup);

        // Corrupt both primary and backup -> corrupted error on load, skipped on list.
        fs::write(&primary, b"bad").unwrap();
        fs::write(&backup, b"bad").unwrap();
        assert_eq!(load(&folder, "slot-1", false).unwrap_err().code, "corrupted");
        assert!(list(&folder, false).unwrap().is_empty());

        assert!(delete(&folder, "slot-1").unwrap());
        assert!(!primary.exists() && !backup.exists());
        assert!(!delete(&folder, "slot-1").unwrap());
    }

    #[test]
    fn native_enforces_slot_limit_and_lock() {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let folder = temp.path().join("scope").join("slots");
        for i in 0..MAX_SLOTS {
            save(&folder, req(&format!("s{i}"), "{}", 1, None)).unwrap();
        }
        assert_eq!(save(&folder, req("overflow", "{}", 1, None)).unwrap_err().code, "slotLimit");
        // Overwriting an existing slot succeeds even when full.
        assert!(save(&folder, req("s0", r#"{"ok":true}"#, 1, None)).is_ok());

        let lock = fs::File::create(folder.join("writer.lock")).unwrap();
        lock.try_lock().unwrap();
        assert_eq!(save(&folder, req("s0", "{}", 1, None)).unwrap_err().code, "locked");
        assert_eq!(delete(&folder, "s0").unwrap_err().code, "locked");
        drop(lock);
        assert!(delete(&folder, "s0").unwrap());
    }
}
