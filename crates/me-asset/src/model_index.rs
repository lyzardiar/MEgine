use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind};
use me_base::AssetGuid;
use std::{collections::HashMap, path::{Path, PathBuf}};

#[derive(Clone, Debug)]
pub struct ModelSource {
    pub guid: Option<AssetGuid>,
    pub relative: String,
    pub path: PathBuf,
}

impl ModelSource {
    pub fn from_file(project: &Path, path: &Path) -> Result<Self, String> {
        let root = project.canonicalize().map_err(|error| error.to_string())?;
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        let relative = path.strip_prefix(&root).map_err(|_| format!("model is outside {}: {}", root.display(), path.display()))?;
        if !is_model(&path) || !path.is_file() { return Err(format!("expected a glTF model: {}", path.display())); }
        Ok(Self::read(relative.to_string_lossy().replace('\\', "/"), path))
    }

    fn read(relative: String, path: PathBuf) -> Self {
        let guid = regular_file(&AssetMeta::sidecar_path(&path))
            .then(|| AssetMeta::read(&path, &relative, ImporterKind::GltfMesh).ok().map(|meta| meta.guid)).flatten();
        Self { guid, relative, path }
    }
}

pub struct ModelAssetIndex {
    paths: HashMap<String, ModelSource>,
    guids: HashMap<AssetGuid, Vec<String>>,
}

impl ModelAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let project = project.canonicalize()?;
        let (_, files) = project_asset_files(&project)?;
        let mut index = Self { paths: HashMap::new(), guids: HashMap::new() };
        for (relative, path) in files.into_iter().filter(|(_, path)| is_model(path)) {
            let source = ModelSource::read(relative, path);
            if let Some(guid) = source.guid { index.guids.entry(guid).or_default().push(source.relative.clone()); }
            index.paths.insert(source.relative.clone(), source);
        }
        Ok(index)
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<&ModelSource, String> {
        if let Some(paths) = guid.and_then(|guid| self.guids.get(&guid)) {
            return match paths.as_slice() {
                [path] if self.paths[path].path.is_file() => Ok(&self.paths[path]),
                [_] => Err(format!("missing model {guid:?} ({hint})")),
                _ => Err(format!("duplicate model {guid:?}: {}", paths.join(", "))),
            };
        }
        let relative = me_project::relative_path(Path::new(hint)).map_err(|error| error.to_string())?;
        let hint = relative.to_string_lossy().replace('\\', "/");
        self.paths.get(hint.as_str()).filter(|source| {
            source.path.is_file() && (guid.is_none() || source.guid.is_none() || source.guid == guid)
        }).ok_or_else(|| format!("cannot resolve model {guid:?} ({hint})"))
    }
}

fn is_model(path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()).is_some_and(|value| value.eq_ignore_ascii_case("glb") || value.eq_ignore_ascii_case("gltf"))
}
