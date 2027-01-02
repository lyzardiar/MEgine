//! GUID lookup for 2D motion assets with identity-bearing sidecars.

use crate::sidecar_index::{GuidAssetIndex, GuidLookup, join_relatives};
use crate::sprite_index::{normalize_asset_path, project_asset_files};
use crate::ImporterKind;
use me_base::AssetGuid;
use me_platform::vfs::Vfs;
use std::path::Path;

pub struct AnimationAssetIndex {
    flat: bool,
    index: GuidAssetIndex<ImporterKind>,
}

impl AnimationAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let (flat, files) = project_asset_files(project).map_err(|error| error.to_string())?;
        Ok(Self { flat, index: GuidAssetIndex::from_files(&files, |r, _| motion_importer(r), |_| true, |_, _, m| m.importer, "2D motion") })
    }

    /// Index the mounted motion list without filesystem access or sidecar creation.
    pub fn from_vfs(vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        Ok(Self { flat: true, index: GuidAssetIndex::from_vfs(vfs, mounted_paths, |p| motion_importer(p).is_some(), |m| m.importer, "2D motion")? })
    }

    /// Resolve identity to a native path or a mounted virtual path, depending on the index source.
    pub fn resolve(&self, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Result<&Path, String> {
        let normalized = if hint.is_empty() { String::new() } else if self.flat {
            me_project::relative_path(Path::new(hint)).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/")
        } else { normalize_asset_path(hint).map_err(|error| error.to_string())? };
        match self.index.lookup(guid) {
            GuidLookup::Unique(source) if source.meta == importer => {
                if motion_importer(&source.relative) != Some(importer) { return Err(format!("2D motion {guid} has an unexpected file suffix: {}", source.relative)); }
                if !normalized.is_empty() && normalized != source.relative {
                    tracing::debug!(%guid, old_path = hint, new_path = %source.relative, "2D motion path hint is stale");
                }
                Ok(&source.path)
            }
            GuidLookup::Unique(source) => Err(format!("2D motion {guid} has importer {:?}, expected {importer:?}: {}", source.meta, source.relative)),
            GuidLookup::Duplicate(paths) => Err(format!("duplicate 2D motion GUID {guid}: {}", join_relatives(paths))),
            GuidLookup::Missing => {
                if !normalized.is_empty() && let Some((other, _)) = self.index.iter().find(|(_, sources)| sources.iter().any(|source| source.relative == normalized)) {
                    return Err(format!("2D motion identity conflict: {normalized} has GUID {other}, expected {guid}"));
                }
                Err(format!("missing 2D motion asset or sidecar: {guid} ({hint})"))
            }
        }
    }
}

fn motion_importer(relative: &str) -> Option<ImporterKind> {
    if relative.ends_with(".anim2d.ron") { Some(ImporterKind::Animation2DClip) }
    else if relative.ends_with(".controller.ron") { Some(ImporterKind::AnimatorController) }
    else { None }
}
