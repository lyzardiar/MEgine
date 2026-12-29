use super::{Change, Result, files::{self, Companion, check, digest, pin_parents, read}};
use me_project::{PROJECT_FILE, ProjectError, StagingDir, atomic_bytes_checked, cache_paths::valid_tx_id, unique_id};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::{Path, PathBuf}};

pub(super) const BASE: &str = "Library/UpgradeBackups";
const INDEX: &str = "manifest.ron";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    nonce: String,
    project: String,
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: PathBuf,
    from: u32,
    to: u32,
    before: String,
    after: String,
    companion: Option<Companion>,
}

fn publish(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    atomic_bytes_checked(&dir.join(name), dir, bytes, false, || Ok(())).map_err(|err| err.to_string())
}

// An immutable backup is published in full before the first author file changes.
// The backup ID binds its manifest. File digests, not a mutable cursor, identify
// the precise recovery point even if the process stopped immediately after rename.
pub(super) fn save(root: &Path, revision: &str, plan: &[Change]) -> Result<String> {
    let base = Path::new(BASE);
    let _pins = pin_parents(root, &base.join(INDEX), true)?;
    let stage = StagingDir::new(&root.join(base)).map_err(|err| err.to_string())?;
    let mut entries = Vec::with_capacity(plan.len());
    for (index, item) in plan.iter().enumerate() {
        let file = format!("{index}.original");
        publish(stage.path(), &file, &item.before)?;
        let before = digest(&item.before);
        check(stage.path(), Path::new(&file), &before)?;
        entries.push(Entry { path: item.path.clone(), from: item.from, to: item.to, before, after: digest(&item.after), companion: item.companion.clone() });
    }
    let manifest = Manifest { schema: 1, nonce: unique_id().map_err(|err| err.to_string())?, project: revision.into(), entries };
    let encoded = ron::to_string(&manifest).map_err(|err| err.to_string())?;
    let hash = digest(encoded.as_bytes());
    let id = &hash[..32];
    publish(stage.path(), INDEX, encoded.as_bytes())?;
    check(stage.path(), Path::new(INDEX), &hash)?;
    stage.publish(&root.join(base).join(id)).map_err(|err| err.to_string())?;
    Ok(id.to_owned())
}

pub(super) fn restore(root: &Path, revision: &str, id: &str, paths: &BTreeSet<PathBuf>) -> Result<(Vec<Change>, usize)> {
    if !valid_tx_id(id) { return Err("invalid backup ID".into()); }
    let dir = Path::new(BASE).join(id);
    let bytes = read(root, &dir.join(INDEX))?;
    if !digest(&bytes).starts_with(id) { return Err("backup manifest checksum mismatch".into()); }
    let manifest: Manifest = ron::de::from_bytes(&bytes).map_err(|err| err.to_string())?;
    if manifest.schema != 1 || manifest.project != revision || manifest.entries.is_empty() {
        return Err("backup belongs to another project revision or format".into());
    }
    let mut changing = BTreeSet::new();
    for entry in &manifest.entries {
        if !paths.contains(&entry.path) || !changing.insert(entry.path.clone()) || entry.from >= entry.to || entry.before == entry.after {
            return Err(format!("{}: invalid or missing backup target", entry.path.display()));
        }
    }
    let mut plan = Vec::new();
    for (index, entry) in manifest.entries.into_iter().enumerate() {
        let original = read(root, &dir.join(format!("{index}.original")))?;
        if digest(&original) != entry.before { return Err(format!("{}: backup checksum mismatch", entry.path.display())); }
        if files::companion(root, &entry.path, &changing)? != entry.companion {
            return Err(format!("{}: companion modified", entry.path.display()));
        }
        let current = read(root, &entry.path)?;
        if current == original { continue; }
        if digest(&current) != entry.after { return Err(format!("{}: modified since upgrade", entry.path.display())); }
        plan.push(Change { path: entry.path, from: entry.to, to: entry.from, before: current, after: original, companion: entry.companion });
    }
    let skipped = changing.len() - plan.len();
    Ok((plan, skipped))
}

fn replace(root: &Path, revision: &str, item: &Change, undo: bool) -> Result<()> {
    let path = root.join(&item.path);
    let _pins = pin_parents(root, &item.path, false)?;
    let (source, target) = if undo { (&item.after, &item.before) } else { (&item.before, &item.after) };
    let hash = digest(source);
    atomic_bytes_checked(&path, path.parent().unwrap(), target, true, || {
        let conflict = |error| ProjectError::at("UpgradeConflict", &path, error);
        check(root, Path::new(PROJECT_FILE), revision).map_err(conflict)?;
        if let Some(mate) = &item.companion { mate.verify(root).map_err(conflict)?; }
        check(root, &item.path, &hash).map_err(conflict)
    }).map_err(|error| error.to_string())
}

pub(super) fn apply(root: &Path, revision: &str, plan: &[Change]) -> Result<()> {
    for (index, item) in plan.iter().enumerate() {
        if let Err(error) = replace(root, revision, item, false) {
            let mut errors = vec![error];
            for previous in plan[..index].iter().rev() {
                if let Err(error) = replace(root, revision, previous, true) { errors.push(format!("rollback: {error}")); }
            }
            return Err(errors.join("\n"));
        }
    }
    Ok(())
}
