//! GUID lookup for 2D motion assets with identity-bearing sidecars.

use crate::sprite_index::{normalize_asset_path, project_asset_files, regular_file};
use crate::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_platform::vfs::{Vfs, normalize_virtual_path};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

pub struct AnimationAssetIndex {
    flat: bool,
    sources: BTreeMap<AssetGuid, Vec<AnimationSource>>,
}

struct AnimationSource {
    path: PathBuf,
    relative: String,
    importer: ImporterKind,
}

impl AnimationAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, String> {
        let (flat, files) = project_asset_files(project).map_err(|error| error.to_string())?;
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for (relative, path) in files {
            let Some(importer) = motion_importer(&relative) else { continue };
            if !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            match AssetMeta::read(&path, &relative, importer) {
                Ok(meta) => sources.entry(meta.guid).or_default().push(AnimationSource { path, relative, importer: meta.importer }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid 2D motion sidecar"),
            }
        }
        Ok(Self { flat, sources })
    }

    /// Index the mounted motion list without filesystem access or sidecar creation.
    pub fn from_vfs(vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        let mut paths = BTreeSet::new();
        for path in mounted_paths.iter().filter(|path| motion_importer(path).is_some()) {
            paths.insert(normalize_virtual_path(path).map_err(|error| error.to_string())?);
        }
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for relative in paths {
            let Some(importer) = motion_importer(&relative) else { continue };
            let sidecar = format!("{relative}.meta");
            let meta = vfs.read_shared_bytes(&sidecar).map_err(|error| error.to_string())
                .and_then(|bytes| {
                    let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
                    AssetMeta::parse(text, &relative, importer).map_err(|error| error.to_string())
                });
            match meta {
                Ok(meta) => sources.entry(meta.guid).or_default().push(AnimationSource { path: PathBuf::from(&relative), relative, importer: meta.importer }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid or missing VFS 2D motion sidecar"),
            }
        }
        Ok(Self { flat: true, sources })
    }

    /// Resolve identity to a native path or a mounted virtual path, depending on the index source.
    pub fn resolve(&self, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Result<&Path, String> {
        let normalized = if hint.is_empty() { String::new() } else if self.flat {
            me_project::relative_path(Path::new(hint)).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/")
        } else { normalize_asset_path(hint).map_err(|error| error.to_string())? };
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) if source.importer == importer => {
                if motion_importer(&source.relative) != Some(importer) { return Err(format!("2D motion {guid} has an unexpected file suffix: {}", source.relative)); }
                if !normalized.is_empty() && normalized != source.relative {
                    tracing::debug!(%guid, old_path = hint, new_path = %source.relative, "2D motion path hint is stale");
                }
                Ok(&source.path)
            }
            Some([source]) => Err(format!("2D motion {guid} has importer {:?}, expected {importer:?}: {}", source.importer, source.relative)),
            Some(paths) => Err(format!("duplicate 2D motion GUID {guid}: {}", paths.iter().map(|source| source.relative.as_str()).collect::<Vec<_>>().join(", "))),
            None => {
                if !normalized.is_empty() && let Some((other, _)) = self.sources.iter().find(|(_, sources)| sources.iter().any(|source| source.relative == normalized)) {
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
