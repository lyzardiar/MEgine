//! Read-only prefab identity lookup and atomic authoring publication.

use crate::{AssetMeta, ImporterKind, file, sprite_index::project_asset_files};
use me_base::AssetGuid;
use std::{collections::BTreeMap, io::ErrorKind, path::{Path, PathBuf}};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefabAssetLocation {
    pub guid: Option<AssetGuid>,
    pub relative: String,
    pub path: PathBuf,
}

impl PrefabAssetLocation {
    /// Snapshot the authoring pair for a conditional update of the existing asset.
    pub fn read_for_apply(&self) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
        self.read_revision_inner(true)
    }

    /// Capture a dependency fingerprint even when the dependency is read-only.
    pub fn read_revision(&self) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
        self.read_revision_inner(false)
    }

    fn read_revision_inner(&self, writable: bool) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
        let sidecar = AssetMeta::sidecar_path(&self.path);
        for path in [&self.path, &sidecar] {
            let metadata = std::fs::symlink_metadata(path)?;
            if !metadata.is_file() || file::is_link(&metadata) {
                return Err(std::io::Error::new(ErrorKind::InvalidInput, format!("{}: expected a regular file", path.display())));
            }
            if writable && path == &self.path && metadata.permissions().readonly() {
                return Err(std::io::Error::new(ErrorKind::PermissionDenied, format!("{}: source is read-only", path.display())));
            }
        }
        let meta = std::fs::read(&sidecar)?;
        let parsed = AssetMeta::parse_bytes(&meta).map_err(|error| std::io::Error::new(ErrorKind::InvalidData, error))?;
        if Some(parsed.guid) != self.guid || parsed.guid.is_zero() || !matches!(parsed.importer, ImporterKind::Raw | ImporterKind::Prefab) {
            return Err(std::io::Error::new(ErrorKind::InvalidData, "Prefab sidecar identity changed"));
        }
        Ok((std::fs::read(&self.path)?, meta))
    }

    /// Replace only the Prefab payload, after checking the confirmed source and sidecar again.
    pub fn replace_for_apply(&self, expected: &(Vec<u8>, Vec<u8>), bytes: &[u8]) -> std::io::Result<()> {
        self.replace_for_apply_checked(expected, bytes, || Ok(()))
    }

    /// Recheck dependencies immediately before publication, under the same lock as ordinary Apply.
    pub fn replace_for_apply_checked(&self, expected: &(Vec<u8>, Vec<u8>), bytes: &[u8], mut recheck: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
        static APPLY: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _write = APPLY.lock().map_err(|_| std::io::Error::other("Prefab publication lock is poisoned"))?;
        file::atomic_replace(&self.path, bytes, || {
            if self.read_for_apply()? != *expected {
                return Err(std::io::Error::new(ErrorKind::AlreadyExists, "Prefab source or sidecar changed"));
            }
            recheck()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefabAssetMatch<'a> {
    pub source: &'a PrefabAssetLocation,
    /// The requested GUID was absent and the path recovered the asset.
    pub recovered_by_path: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PrefabIndexError {
    #[error("missing Prefab asset")]
    Missing,
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone, Default)]
pub struct PrefabAssetIndex {
    flat: bool,
    project: PathBuf,
    paths: BTreeMap<String, Result<PrefabAssetLocation, PrefabIndexError>>,
    guids: BTreeMap<AssetGuid, Vec<String>>,
}

impl PrefabAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, PrefabIndexError> {
        let (flat, files) = project_asset_files(project).map_err(|err| invalid(err.to_string()))?;
        let mut index = Self::empty(project, flat);
        for (relative, path) in files.into_iter().filter(|(relative, _)| is_prefab_path(relative)) {
            index.add_file(relative, path);
        }
        Ok(index)
    }

    /// Build a prefab index from a reusable [`crate::ProjectFileSnapshot`] without re-walking disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Self {
        let mut index = Self::empty(snapshot.root(), snapshot.is_flat());
        for (relative, path) in snapshot.files() {
            if is_prefab_path(relative) {
                index.add_file(relative.clone(), path.clone());
            }
        }
        index
    }

    pub(crate) fn empty(project: &Path, flat: bool) -> Self {
        Self { flat, project: std::path::absolute(project).unwrap_or_else(|_| project.to_owned()), ..Self::default() }
    }

    pub fn project_root(&self) -> Option<&Path> { self.project.is_absolute().then_some(self.project.as_path()) }

    pub(crate) fn add_file(&mut self, relative: String, path: PathBuf) {
        let result = read_guid(&path, &relative).and_then(|(guid, importer)| {
            if let Some(guid) = guid {
                self.guids.entry(guid).or_default().push(relative.clone());
            }
            if !matches!(importer, ImporterKind::Raw | ImporterKind::Prefab) {
                return Err(invalid(format!("{relative}: unexpected Prefab importer {importer:?}")));
            }
            Ok(PrefabAssetLocation { guid, relative: relative.clone(), path })
        });
        self.paths.insert(relative, result);
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<PrefabAssetMatch<'_>, PrefabIndexError> {
        let guid = guid.filter(|guid| !guid.is_zero());
        if let Some(guid) = guid && let Some(paths) = self.guids.get(&guid) {
            let [path] = paths.as_slice() else { return Err(duplicate(guid)); };
            return Ok(PrefabAssetMatch { source: self.location(path)?, recovered_by_path: false });
        }
        let relative = normalized_relative(hint, self.flat).ok_or(PrefabIndexError::Missing)?;
        let source = self.location(&relative)?;
        if let Some(guid) = source.guid && self.guids[&guid].len() > 1 { return Err(duplicate(guid)); }
        Ok(PrefabAssetMatch { source, recovered_by_path: guid.is_some() })
    }

    /// Variant dependencies require a safe hint and exact identity when a GUID is supplied.
    pub fn resolve_strict(&self, guid: Option<AssetGuid>, hint: &str) -> Result<&PrefabAssetLocation, PrefabIndexError> {
        self.validate_hint(guid, hint)?;
        let matched = self.resolve(guid, hint)?;
        if matched.recovered_by_path {
            if let Some(found) = matched.source.guid {
                return Err(invalid(format!("Prefab AssetGuid mismatch at {}: requested {guid:?}, found {found}", matched.source.relative)));
            }
            return Err(PrefabIndexError::Missing);
        }
        Ok(matched.source)
    }

    fn validate_hint(&self, guid: Option<AssetGuid>, hint: &str) -> Result<(), PrefabIndexError> {
        if guid.is_some_and(|guid| guid.is_zero()) || (!hint.is_empty() || guid.is_none()) && normalized_relative(hint, self.flat).is_none() {
            return Err(invalid(format!("invalid project Prefab reference: {guid:?}, {hint:?}")));
        }
        Ok(())
    }

    /// Locate a scanned payload for type diagnostics even if its sidecar is invalid.
    pub fn indexed_payload_at_hint(&self, hint: &str) -> Option<PathBuf> {
        let relative = normalized_relative(hint, self.flat)?;
        self.paths.contains_key(&relative).then(|| self.project.join(relative))
    }

    fn location(&self, relative: &str) -> Result<&PrefabAssetLocation, PrefabIndexError> {
        self.paths.get(relative).ok_or(PrefabIndexError::Missing)?.as_ref().map_err(Clone::clone)
    }
}

/// Create an authoring pair with a fresh GUID. A retry cannot replace an existing source.
#[cfg(feature = "ron-format")]
pub fn create_prefab_asset(project: &Path, relative: &str, contents: &[u8]) -> Result<PrefabAssetLocation, PrefabIndexError> {
    let flat = me_project::asset_mount(project) == project;
    let relative = normalized_relative(relative, flat).ok_or_else(|| invalid(format!("invalid project Prefab path: {relative:?}")))?;
    let path = project.join(&relative);
    let mut folder = project.to_path_buf();
    for part in Path::new(&relative).parent().into_iter().flat_map(Path::components) {
        folder.push(part);
        match std::fs::create_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(invalid(format!("{}: {error}", folder.display()))),
        }
        let metadata = std::fs::symlink_metadata(&folder).map_err(|error| invalid(error.to_string()))?;
        if !metadata.is_dir() || file::is_link(&metadata) {
            return Err(invalid(format!("{}: expected a regular asset directory", folder.display())));
        }
    }
    let mut meta = AssetMeta::for_path(&relative, ImporterKind::Prefab);
    meta.guid = AssetGuid::from_hash(file::unique_name().as_bytes());
    let text = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).map_err(|err| invalid(err.to_string()))?;
    file::publish_pair(&path, contents, &AssetMeta::sidecar_path(&path), text.as_bytes())
        .map_err(|error| invalid(format!("{relative}: {error}")))?;
    Ok(PrefabAssetLocation { guid: Some(meta.guid), relative, path })
}

fn read_guid(path: &Path, relative: &str) -> Result<(Option<AssetGuid>, ImporterKind), PrefabIndexError> {
    match std::fs::symlink_metadata(AssetMeta::sidecar_path(path)) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok((None, ImporterKind::Raw)),
        Ok(meta) if meta.is_file() && !file::is_link(&meta) => {}
        _ => return Err(invalid(format!("{relative}: unreadable Prefab sidecar"))),
    }
    let meta = AssetMeta::read(path, relative, ImporterKind::Prefab).map_err(|err| invalid(format!("{relative}: {err}")))?;
    if meta.guid.is_zero() { return Err(invalid(format!("{relative}: zero Prefab AssetGuid"))); }
    Ok((Some(meta.guid), meta.importer))
}

pub(crate) fn is_prefab_path(relative: &str) -> bool { relative.ends_with(".prefab.ron") }

fn normalized_relative(relative: &str, flat: bool) -> Option<String> {
    let path = me_project::relative_path(Path::new(relative)).ok()?;
    let relative = path.to_str()?.replace('\\', "/");
    let first = relative.split('/').next()?;
    if !is_prefab_path(&relative) || relative.split('/').any(|part| part.starts_with('.')) { return None; }
    if if flat { first.eq_ignore_ascii_case("Library") || matches!(first, "tmp" | "target") } else { first != "assets" } { return None; }
    Some(relative)
}

fn invalid(reason: String) -> PrefabIndexError { PrefabIndexError::Invalid(reason) }
fn duplicate(guid: AssetGuid) -> PrefabIndexError { invalid(format!("Duplicate Prefab AssetGuid {guid}")) }

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn prefab_index_resolves_guid_before_path_and_detects_collisions() {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-35910b64")
            .join(format!("prefab-index-{}", file::unique_name()));
        fs::create_dir_all(&project).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(project.clone());
        let old = "assets/Original.prefab.ron";
        let renamed = "assets/Moved.prefab.ron";
        let source = create_prefab_asset(&project, old, b"first").unwrap();
        let sidecar = AssetMeta::sidecar_path(&source.path);
        let moved = project.join(renamed);
        let moved_sidecar = AssetMeta::sidecar_path(&moved);
        fs::rename(&source.path, &moved).unwrap();
        fs::rename(&sidecar, &moved_sidecar).unwrap();
        let replacement = create_prefab_asset(&project, old, b"replacement").unwrap();
        assert_ne!(source.guid, replacement.guid);
        let index = PrefabAssetIndex::scan(&project).unwrap();
        assert_eq!(index.resolve(source.guid, old).unwrap().source.relative, renamed);
        assert_eq!(index.resolve(None, old).unwrap().source.guid, replacement.guid);
        assert_eq!(index.resolve(source.guid, "../escape.prefab.ron").unwrap().source.relative, renamed);
        assert_eq!(index.resolve(None, "assets/../Moved.prefab.ron"), Err(PrefabIndexError::Missing));
        assert!(create_prefab_asset(&project, old, b"retry").is_err());
        assert_eq!(fs::read(&replacement.path).unwrap(), b"replacement");

        AssetMeta { guid: source.guid.unwrap(), ..AssetMeta::for_path(old, ImporterKind::Raw) }.write(&replacement.path).unwrap();
        let index = PrefabAssetIndex::scan(&project).unwrap();
        for guid in [source.guid, None] {
            assert!(matches!(index.resolve(guid, old), Err(PrefabIndexError::Invalid(reason)) if reason.starts_with("Duplicate Prefab AssetGuid")));
        }
        fs::remove_file(moved_sidecar).unwrap();
        let index = PrefabAssetIndex::scan(&project).unwrap();
        assert_eq!(index.resolve(source.guid, renamed).unwrap().source.relative, old);
        assert_eq!(index.resolve(None, renamed).unwrap().source.guid, None);
        let fallback = index.resolve(replacement.guid, renamed).unwrap();
        assert!(fallback.recovered_by_path);
        assert_eq!(fallback.source.relative, renamed);
        assert_eq!(index.resolve(replacement.guid, "assets/Gone.prefab.ron"), Err(PrefabIndexError::Missing));
        fs::write(AssetMeta::sidecar_path(&moved), "broken").unwrap();
        assert!(matches!(PrefabAssetIndex::scan(&project).unwrap().resolve(None, renamed), Err(PrefabIndexError::Invalid(_))));
    }
}
