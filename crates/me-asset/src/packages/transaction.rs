use super::{Installed, MARKER, MAX_JSON, Outcome, at, limited, parse, tree};
use me_project::{DirectoryFileId, ProjectError, StagingDir, atomic_bytes_checked, directory_file_id, rename_exclusive};
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path};

pub(super) fn exists(path: &Path) -> Outcome<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(at(path)(err)),
    }
}

pub(super) fn optional(path: &Path) -> Outcome<Option<Vec<u8>>> {
    exists(path)?.then(|| limited(path, MAX_JSON)).transpose()
}

pub(super) fn read_installed(target: &Path) -> Outcome<Option<Installed>> {
    if !exists(target)? { return Ok(None); }
    tree::directory(target)?;
    let marker = target.join(MARKER);
    let bytes = optional(&marker)?.ok_or_else(|| format!("unmanaged directory: {}", target.display()))?;
    let state: Installed = parse(&marker, &bytes)?;
    state.current.selected()?;
    if let Some(previous) = &state.previous { previous.selected()?; }
    Ok(Some(state))
}

/// A missing whole package can be rebuilt. Never discard extra files, edits or partial trees.
pub(super) fn verify_installed(target: &Path, state: &Installed) -> Outcome<()> {
    let mut guids = Default::default();
    for entry in fs::read_dir(target).map_err(at(target))? {
        let entry = entry.map_err(at(target))?;
        let name = entry.file_name().into_string().map_err(|_| "invalid installed package name")?;
        if name == MARKER { continue; }
        let item = state.current.packages.get(&name).ok_or_else(|| format!("unmanaged package entry: {name}"))?;
        if tree::snapshot(&item.package, &entry.path(), None, &mut guids)? != item.hash {
            return Err(format!("locally modified package: {name}"));
        }
    }
    Ok(())
}

pub(super) fn installed(target: &Path) -> Outcome<Option<Installed>> {
    let state = read_installed(target)?;
    if let Some(state) = &state { verify_installed(target, state)?; }
    Ok(state)
}

pub(super) fn check_pending(target: &Path) -> Outcome<()> {
    let journal = target.with_file_name(JOURNAL);
    if exists(&journal)? { return Err(format!("package transaction recovery pending: {}", journal.display())); }
    Ok(())
}

pub(super) fn check_backup(target: &Path) -> Outcome<()> {
    let backup = target.with_file_name(BACKUP);
    if exists(&backup)? { return Err(format!("unexpected package backup: {}", backup.display())); }
    Ok(())
}

const BACKUP: &str = ".mengine-packages-backup";
const JOURNAL: &str = ".mengine-packages.pending";

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Generation {
    id: DirectoryFileId,
    marker: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    before: Option<Generation>,
    after: Generation,
    old_lock: Option<String>,
    new_lock: String,
    stage: String,
}

fn digest(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

fn generation(path: &Path) -> Outcome<Option<Generation>> {
    // A directory ID survives in-place edits. Check the full tree before retiring any generation.
    installed(path)?.map(|state| Ok(Generation {
        id: directory_file_id(path).map_err(at(path))?,
        marker: digest(&super::json(&state)?),
    })).transpose()
}

fn retire(path: &Path) -> Outcome<()> {
    let cleanup = StagingDir::new(path.parent().unwrap()).map_err(|err| err.to_string())?;
    rename_exclusive(path, &cleanup.path().join("retired")).map_err(at(path))
}

impl Pending {
    fn record(stage: &StagingDir, target: &Path, lock: &Path, bytes: &[u8]) -> Outcome<Self> {
        let transaction = Self {
            before: generation(target)?,
            after: generation(stage.path())?.ok_or("missing staged packages")?,
            old_lock: optional(lock)?.as_deref().map(digest),
            new_lock: digest(bytes),
            stage: stage.path().file_name().unwrap().to_string_lossy().into_owned(),
        };
        let journal = target.with_file_name(JOURNAL);
        atomic_bytes_checked(&journal, target.parent().unwrap(), &super::json(&transaction)?, false, || Ok(())).map_err(|err| err.to_string())?;
        Ok(transaction)
    }

    // The portable lock is the commit point. Every interrupted rename is recoverable and idempotent.
    fn finish(&self, target: &Path, committed: bool) -> Outcome<()> {
        let backup = target.with_file_name(BACKUP);
        if !self.stage.strip_prefix(".mengine-stage-").is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("invalid package staging directory".into());
        }
        let stage = target.with_file_name(&self.stage);
        let staged = generation(&stage)?;
        let live = generation(target)?;
        let saved = generation(&backup)?;
        let conflict = || format!("unexpected package revision, preserved files in {}", target.parent().unwrap().display());
        if staged.as_ref().is_some_and(|item| item != &self.after) || saved.is_some() && saved != self.before { return Err(conflict()); }
        if committed {
            if live.as_ref() != Some(&self.after) { return Err(conflict()); }
            if saved.is_some() { retire(&backup)?; }
        } else if live != self.before || saved.is_some() {
            if saved != self.before || live.as_ref().is_some_and(|item| item != &self.after) { return Err(conflict()); }
            if live.is_some() { retire(target)?; }
            if saved.is_some() { rename_exclusive(&backup, target).map_err(at(target))?; }
        }
        if staged.is_some() { retire(&stage)?; }
        let journal = target.with_file_name(JOURNAL);
        fs::remove_file(&journal).map_err(at(&journal))
    }
}

pub(super) fn recover(target: &Path, lock: &Path) -> Outcome<()> {
    let journal = target.with_file_name(JOURNAL);
    let Some(bytes) = optional(&journal)? else { return Ok(()); };
    let transaction: Pending = parse(&journal, &bytes)?;
    let current = optional(lock)?.as_deref().map(digest);
    let published = current.as_ref() == Some(&transaction.new_lock) && generation(target)?.as_ref() == Some(&transaction.after);
    if !published && current != transaction.old_lock { return Err("lock changed during interrupted package installation, preserved both generations".into()); }
    transaction.finish(target, published)
}

pub(super) fn publish(stage: StagingDir, target: &Path, before: Option<&Installed>, lock: &Path, bytes: &[u8], recheck: impl Fn() -> Outcome<bool>) -> Outcome<()> {
    let backup = target.with_file_name(BACKUP);
    check_backup(target)?;
    let replace = recheck()?;
    if installed(target)?.as_ref() != before { return Err("installed packages changed during installation".into()); }
    let transaction = Pending::record(&stage, target, lock, bytes)?;
    let result = (|| {
        if before.is_some() { rename_exclusive(target, &backup).map_err(at(target))?; }
        stage.publish(target).map_err(|err| err.to_string())?;
        atomic_bytes_checked(lock, lock.parent().unwrap(), bytes, replace, || {
            recheck().map(|_| ()).map_err(|err| ProjectError::at("PackageRevisionChanged", lock, err))
        }).map_err(|err| err.to_string())
    })();
    transaction.finish(target, result.is_ok()).map_err(|err| format!("package recovery pending at {}: {err}", target.display()))?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::{Lock, SCHEMA, json};

    fn fixture() -> (StagingDir, std::path::PathBuf, Installed, StagingDir) {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let parent = root.path().canonicalize().unwrap();
        let target = parent.join("Packages");
        fs::create_dir(&target).unwrap();
        let old = Installed { current: Lock { schema: SCHEMA, dependencies: Default::default(), packages: Default::default() }, previous: None };
        fs::write(target.join(MARKER), json(&old).unwrap()).unwrap();
        let stage = StagingDir::new(&parent).unwrap();
        let next = Installed { current: old.current.clone(), previous: Some(old.current.clone()) };
        fs::write(stage.path().join(MARKER), json(&next).unwrap()).unwrap();
        (root, target, old, stage)
    }

    #[test]
    fn lock_publication_failure_restores_the_previous_generation() {
        let (_root, target, old, stage) = fixture();
        let lock = target.with_file_name("lock");
        fs::write(&lock, b"concurrent write").unwrap();
        let result = publish(stage, &target, Some(&old), &lock, b"unpublished", || Ok(false));
        assert!(result.is_err());
        assert_eq!(fs::read(lock).unwrap(), b"concurrent write");
        assert_eq!(installed(&target).unwrap(), Some(old));
        assert!(!target.with_file_name(BACKUP).exists());
        assert!(!target.with_file_name(JOURNAL).exists());
    }

    #[test]
    fn interrupted_renames_recover_against_the_published_lock() {
        for step in 0..=4 {
            let (_root, target, old, stage) = fixture();
            let lock = target.with_file_name("lock");
            let backup = target.with_file_name(BACKUP);
            let staged = stage.path().to_owned();
            fs::write(&lock, b"original").unwrap();
            Pending::record(&stage, &target, &lock, b"new").unwrap();
            if step >= 1 { rename_exclusive(&target, &backup).unwrap(); }
            if step >= 2 { stage.publish(&target).unwrap(); }
            if step >= 3 { fs::write(&lock, b"new").unwrap(); }
            if step >= 4 { retire(&backup).unwrap(); }
            recover(&target, &lock).unwrap();
            recover(&target, &lock).unwrap();
            assert_eq!(installed(&target).unwrap() == Some(old), step < 3);
            assert!(!backup.exists() && !staged.exists() && !target.with_file_name(JOURNAL).exists());
        }
    }

    #[test]
    fn concurrent_edit_during_rollback_preserves_both_generations() {
        let (_root, target, old, stage) = fixture();
        let lock = target.with_file_name("lock");
        let edited = target.join("external.txt");
        let result = publish(stage, &target, Some(&old), &lock, b"new", || {
            if target.with_file_name(BACKUP).exists() {
                fs::write(&edited, b"keep").unwrap();
                return Err("injected concurrent change".into());
            }
            Ok(false)
        });
        assert!(result.is_err());
        assert!(recover(&target, &lock).is_err());
        assert_eq!(fs::read(edited).unwrap(), b"keep");
        assert_eq!(installed(&target.with_file_name(BACKUP)).unwrap(), Some(old));
        assert!(!lock.exists());
    }
}
