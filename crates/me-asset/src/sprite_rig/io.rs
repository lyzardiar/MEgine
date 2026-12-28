//! GUID resolution and authoring file IO. Indexing reads identities only.

use super::{SpriteRig2DAsset, SpriteRigError, invalid};
use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct SpriteRigAssetSource {
    pub path: PathBuf,
    pub relative: String,
    pub meta: AssetMeta,
}

#[derive(Default)]
pub struct SpriteRigAssetIndex {
    sources: BTreeMap<AssetGuid, Vec<SpriteRigAssetSource>>,
}

impl SpriteRigAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, SpriteRigError> {
        let (_, files) = project_asset_files(project).map_err(|error| file_error(project, error))?;
        let mut index = Self::default();
        for (relative, path) in files {
            if !SpriteRig2DAsset::is_asset_path(&path) || !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            if let Ok(meta) = AssetMeta::read(&path, &relative, ImporterKind::SpriteRig2D)
                && !meta.guid.is_zero()
            {
                index.sources.entry(meta.guid).or_default().push(SpriteRigAssetSource { path, relative, meta });
            }
        }
        Ok(index)
    }

    /// Resolve a unique sidecar GUID. The caller's path hint is used only in diagnostics.
    pub fn resolve(&self, guid: AssetGuid, hint: &str) -> Result<&SpriteRigAssetSource, SpriteRigError> {
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) => {
                let meta = read_identity(&source.path, &source.relative, Some(guid), hint)?;
                if meta.guid != guid {
                    return Err(missing(Some(guid), hint));
                }
                Ok(source)
            }
            Some(sources) => Err(invalid(None, None, format!("duplicate rig GUID {guid}: {}", sources.iter().map(|source| source.relative.as_str()).collect::<Vec<_>>().join(", ")))),
            None => Err(missing(Some(guid), hint)),
        }
    }

    /// Read and validate the requested authoring file without reporting unrelated broken rigs.
    #[cfg(feature = "ron-format")]
    pub fn load(&self, guid: AssetGuid, hint: &str) -> Result<SpriteRig2DAsset, SpriteRigError> {
        let source = self.resolve(guid, hint)?;
        SpriteRig2DAsset::load(&source.path).map_err(|error| match error {
            SpriteRigError::RigMissing { .. } => missing(Some(guid), hint),
            other => other,
        })
    }
}

impl SpriteRig2DAsset {
    /// Decode an explicitly selected authoring file, including invalid drafts for Inspector repair.
    #[cfg(feature = "ron-format")]
    pub fn read_draft(path: &Path) -> Result<Self, SpriteRigError> {
        Self::read_draft_snapshot(path).map(|(asset, _)| asset)
    }

    #[cfg(feature = "ron-format")]
    pub fn read_draft_snapshot(path: &Path) -> Result<(Self, String), SpriteRigError> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            if error.kind() == ErrorKind::NotFound { missing(None, &path.to_string_lossy()) } else { file_error(path, error) }
        })?;
        let asset = ron::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| file_error(path, error))?;
        Ok((asset, text))
    }

    pub fn check_draft_snapshot(path: &Path, expected: &str) -> Result<(), SpriteRigError> {
        let actual = std::fs::read_to_string(path).map_err(|error| file_error(path, error))?;
        check_snapshot(&actual, expected).map_err(|error| file_error(path, error))
    }

    /// Load a resolved path, accepting only legal rounding drift and canonicalizing empty slots in memory.
    #[cfg(feature = "ron-format")]
    pub fn load(path: &Path) -> Result<Self, SpriteRigError> {
        let mut asset = Self::read_draft(path)?;
        asset.validate_structure()?;
        let sums = asset.mesh.checked_weight_sums(&asset.skeleton, true, true)?;
        asset.mesh.apply_weight_sums(sums);
        Ok(asset)
    }

    /// Create a new RON/sidecar pair inside the project asset mount, with a fresh GUID.
    #[cfg(feature = "ron-format")]
    pub fn create(&self, project: &Path, relative: &str) -> Result<SpriteRigAssetSource, SpriteRigError> {
        self.validate()?;
        let (relative, path) = asset_path(project, relative)?;
        let sidecar = AssetMeta::sidecar_path(&path);
        for dest in [&path, &sidecar] {
            match std::fs::symlink_metadata(dest) {
                Ok(_) => return Err(file_error(dest, "destination already exists")),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(file_error(dest, error)),
            }
        }
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::SpriteRig2D);
        meta.guid = AssetGuid::from_hash(crate::file::unique_name().as_bytes());
        let asset_text = pretty(self, &path)?;
        let sidecar_text = pretty(&meta, &sidecar)?;
        crate::file::publish_pair(&path, asset_text.as_bytes(), &sidecar, sidecar_text.as_bytes()).map_err(|error| file_error(&path, error))?;
        Ok(SpriteRigAssetSource { path, relative, meta })
    }

    /// Save by identity, retaining every sidecar byte and the joint ID allocation history.
    #[cfg(feature = "ron-format")]
    pub fn update(&self, project: &Path, hint: &str, guid: AssetGuid) -> Result<SpriteRigAssetSource, SpriteRigError> {
        self.update_snapshot(project, hint, guid, None).map(|(source, _)| source)
    }

    #[cfg(feature = "ron-format")]
    pub fn update_checked(&self, project: &Path, hint: &str, guid: AssetGuid, expected: &str) -> Result<String, SpriteRigError> {
        self.update_snapshot(project, hint, guid, Some(expected)).map(|(_, text)| text)
    }

    #[cfg(feature = "ron-format")]
    fn update_snapshot(&self, project: &Path, hint: &str, guid: AssetGuid, expected: Option<&str>) -> Result<(SpriteRigAssetSource, String), SpriteRigError> {
        // The baseline and allocation checks share the update lock with the atomic replacement.
        static UPDATES: parking_lot::Mutex<()> = parking_lot::const_mutex(());
        self.validate()?;
        let _update = UPDATES.lock();
        let index = SpriteRigAssetIndex::scan(project)?;
        let source = index.resolve(guid, hint)?;
        let (_, path) = asset_path(project, &source.relative)?;
        if let Some(expected) = expected { Self::check_draft_snapshot(&path, expected)?; }
        let previous = Self::read_draft(&path)?;
        if self.skeleton.next_joint_id < previous.skeleton.next_joint_id {
            return Err(invalid(None, None, format!("next_joint_id cannot decrease from {}", previous.skeleton.next_joint_id)));
        }
        let old_ids = previous.skeleton.joints.iter().map(|joint| joint.id).collect::<BTreeSet<_>>();
        if let Some(joint) = self.skeleton.joints.iter().find(|joint| joint.id < previous.skeleton.next_joint_id && !old_ids.contains(&joint.id)) {
            return Err(invalid(Some(joint.id), None, "joint ID has already been allocated"));
        }
        let text = pretty(self, &path)?;
        crate::file::atomic_replace(&path, text.as_bytes(), || {
            if let Some(expected) = expected {
                read_identity(&path, &source.relative, Some(guid), hint).map_err(io::Error::other)
                    .and_then(|meta| if meta.guid == guid { Ok(()) } else { Err(snapshot_conflict()) })?;
                check_snapshot(&std::fs::read_to_string(&path)?, expected)?;
            }
            Ok(())
        }).map_err(|error| file_error(&path, error))?;
        Ok((source.clone(), text))
    }
}

fn snapshot_conflict() -> io::Error {
    io::Error::other("Rig changed on disk. Reload the Rig before painting or saving.")
}

fn check_snapshot(actual: &str, expected: &str) -> io::Result<()> {
    if actual == expected { Ok(()) } else { Err(snapshot_conflict()) }
}

fn asset_path(project: &Path, relative: &str) -> Result<(String, PathBuf), SpriteRigError> {
    let path = me_project::relative_path(Path::new(relative)).map_err(|error| invalid(None, None, error.to_string()))?;
    let relative = path.to_string_lossy().replace('\\', "/");
    let flat = me_project::asset_mount(project) == project;
    if !SpriteRig2DAsset::is_asset_path(&path) || (!flat && !relative.starts_with("assets/")) || relative.split('/').any(|part| part.starts_with('.')) {
        return Err(invalid(None, None, format!("expected a .spriterig.ron file in the project asset mount: {relative:?}")));
    }
    let mut folder = project.to_path_buf();
    for part in path.parent().into_iter().flat_map(Path::components) {
        folder.push(part);
        let metadata = std::fs::symlink_metadata(&folder).map_err(|error| file_error(&folder, error))?;
        if !metadata.is_dir() || crate::file::is_link(&metadata) {
            return Err(file_error(&folder, "expected a regular asset directory"));
        }
        if flat && folder.parent() == Some(project)
            && (part.as_os_str().eq_ignore_ascii_case("Library") || matches!(part.as_os_str().to_str(), Some("tmp" | "target")))
        {
            return Err(file_error(&folder, "directory is outside the project asset mount"));
        }
    }
    Ok((relative, project.join(path)))
}

fn read_identity(path: &Path, relative: &str, expected: Option<AssetGuid>, hint: &str) -> Result<AssetMeta, SpriteRigError> {
    if !regular_file(path) || !regular_file(&AssetMeta::sidecar_path(path)) {
        return Err(missing(expected, hint));
    }
    let meta = AssetMeta::read(path, relative, ImporterKind::SpriteRig2D).map_err(|error| file_error(path, error))?;
    if meta.importer != ImporterKind::SpriteRig2D {
        return Err(file_error(path, format!("expected SpriteRig2D importer, found {:?}", meta.importer)));
    }
    Ok(meta)
}

#[cfg(feature = "ron-format")]
fn pretty(value: &impl serde::Serialize, path: &Path) -> Result<String, SpriteRigError> {
    ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default()).map_err(|error| file_error(path, error))
}

fn missing(guid: Option<AssetGuid>, hint: &str) -> SpriteRigError {
    SpriteRigError::RigMissing { guid, hint: hint.into() }
}

fn file_error(path: &Path, error: impl std::fmt::Display) -> SpriteRigError {
    invalid(None, None, format!("{}: {error}", path.display()))
}
