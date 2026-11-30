//! GUID lookup for 2D motion assets with identity-bearing sidecars.

use crate::sprite_index::{normalize_asset_path, project_asset_files, regular_file};
use crate::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::{collections::BTreeMap, path::{Path, PathBuf}};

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
            let importer = if relative.ends_with(".anim2d.ron") { ImporterKind::Animation2DClip }
                else if relative.ends_with(".controller.ron") { ImporterKind::AnimatorController }
                else { continue };
            if !regular_file(&AssetMeta::sidecar_path(&path)) { continue; }
            match AssetMeta::read(&path, &relative, importer) {
                Ok(meta) => sources.entry(meta.guid).or_default().push(AnimationSource { path, relative, importer: meta.importer }),
                Err(error) => tracing::debug!(%relative, %error, "Invalid 2D motion sidecar"),
            }
        }
        Ok(Self { flat, sources })
    }

    pub fn resolve(&self, guid: AssetGuid, hint: &str, importer: ImporterKind) -> Result<&Path, String> {
        let normalized = if hint.is_empty() { String::new() } else if self.flat {
            me_project::relative_path(Path::new(hint)).map_err(|error| error.to_string())?.to_string_lossy().replace('\\', "/")
        } else { normalize_asset_path(hint).map_err(|error| error.to_string())? };
        match self.sources.get(&guid).map(Vec::as_slice) {
            Some([source]) if source.importer == importer => {
                let has_expected_suffix = match importer {
                    ImporterKind::Animation2DClip => source.relative.ends_with(".anim2d.ron"),
                    ImporterKind::AnimatorController => source.relative.ends_with(".controller.ron"),
                    _ => false,
                };
                if !has_expected_suffix { return Err(format!("2D motion {guid} has an unexpected file suffix: {}", source.relative)); }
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
