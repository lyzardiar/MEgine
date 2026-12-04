use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpritePartsAssetIndex, SpriteSkeleton2DAsset};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Catalog {
    pub libraries: HashMap<AssetGuid, Library>,
    pub skeletons: HashMap<PathBuf, Result<SpriteSkeleton2DAsset, String>>,
}

pub(super) struct Library {
    pub path: PathBuf,
    pub skeleton_path: Option<PathBuf>,
    pub asset: Result<SpriteParts2DAsset, String>,
    pub skeleton: Result<SpriteSkeleton2DAsset, String>,
    problems: HashMap<(u32, u32), String>,
}

pub(super) fn library_path(path: &Path) -> bool { SpriteParts2DAsset::is_asset_path(path) }
pub(super) fn skeleton_path(path: &Path) -> bool { SpriteSkeleton2DAsset::is_asset_path(path) }

pub(super) fn display_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(SpriteParts2DAsset::EXTENSION).or_else(|| name.strip_suffix(SpriteSkeleton2DAsset::EXTENSION)).unwrap_or(&name).to_owned()
}

fn identity(project: &Path, path: &Path, kind: ImporterKind) -> Option<AssetMeta> {
    if !AssetMeta::sidecar_path(path).is_file() { return None; }
    AssetMeta::read(path, &path.strip_prefix(project).ok()?.to_string_lossy().replace('\\', "/"), kind).ok().filter(|meta| !meta.guid.is_zero())
}

impl Catalog {
    pub fn load<'a>(project: &Path, paths: impl Iterator<Item = &'a Path>) -> Self {
        let mut result = Self::default();
        let assets: Vec<_> = paths.filter(|path| library_path(path) || skeleton_path(path)).collect();
        if assets.is_empty() { return result; }
        let parts = SpritePartsAssetIndex::scan(project).map_err(|error| error.to_string());
        let sprites = SpriteAssetIndex::scan(project).map_err(|error| error.to_string());
        for path in assets {
            let kind = if library_path(path) { ImporterKind::SpriteParts2D } else { ImporterKind::SpriteSkeleton2D };
            let Some(meta) = identity(project, path, kind) else { continue; };
            let hint = path.strip_prefix(project).unwrap_or(path).to_string_lossy();
            if kind == ImporterKind::SpriteSkeleton2D {
                let data = parts.as_ref().map_err(Clone::clone).and_then(|index| index.load_skeleton(meta.guid, &hint).map(|(_, asset)| asset).map_err(|error| error.to_string()));
                result.skeletons.insert(path.to_owned(), data);
                continue;
            }
            let asset = parts.as_ref().map_err(Clone::clone).and_then(|index| index.load_library(meta.guid, &hint).map(|(_, asset)| asset).map_err(|error| error.to_string()));
            let resolved = asset.as_ref().map_err(Clone::clone).and_then(|lib| {
                parts.as_ref().map_err(Clone::clone)?.load_skeleton(lib.skeleton_guid, &lib.skeleton_path).map_err(|error| error.to_string())
            });
            let skeleton_path = resolved.as_ref().ok().map(|(source, _)| source.path.clone());
            let skeleton = resolved.map(|(_, skeleton)| skeleton);
            let mut problems = HashMap::new();
            if let (Ok(lib), Ok(skeleton)) = (&asset, &skeleton) {
                for cat in &lib.categories {
                    for part in &cat.parts {
                        let res = sprites.as_ref().map_err(Clone::clone).and_then(|sprites| part.validate(lib.skeleton_guid, &skeleton.skeleton, sprites).map_err(|error| error.to_string()));
                        if let Err(error) = res { problems.insert((cat.id, part.id), error); }
                    }
                }
            }
            result.libraries.insert(meta.guid, Library { path: path.to_owned(), skeleton_path, asset, skeleton, problems });
        }
        result
    }
}

impl Library {
    pub fn error(&self) -> Option<&str> {
        self.asset.as_ref().err().or_else(|| self.skeleton.as_ref().err()).map(String::as_str)
    }

    pub fn valid(&self) -> Option<&SpriteParts2DAsset> {
        self.skeleton.as_ref().ok()?;
        self.asset.as_ref().ok()
    }

    pub fn part_error(&self, category: u32, part: u32) -> Option<&str> {
        self.error().or_else(|| self.problems.get(&(category, part)).map(String::as_str))
    }
}
