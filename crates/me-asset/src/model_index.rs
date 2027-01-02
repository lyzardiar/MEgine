use crate::sprite_index::{project_asset_files, regular_file};
use crate::{AssetError, AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_platform::{Vfs, VfsError, vfs::normalize_virtual_path};
use std::{collections::{BTreeSet, HashMap}, path::{Path, PathBuf}};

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

#[derive(Default)]
pub struct ModelAssetIndex {
    paths: HashMap<String, ModelSource>,
    guids: HashMap<AssetGuid, Vec<String>>,
    mounted: bool,
    flat: bool,
}

impl ModelAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let project = project.canonicalize()?;
        let (_, files) = project_asset_files(&project)?;
        let mut index = Self::default();
        for (relative, path) in files.into_iter().filter(|(_, path)| is_model(path)) {
            index.insert(ModelSource::read(relative, path));
        }
        Ok(index)
    }

    /// Build a model index from a reusable [`crate::ProjectFileSnapshot`] without re-walking disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_snapshot(snapshot: &crate::ProjectFileSnapshot) -> Result<Self, AssetError> {
        let project = snapshot.root().canonicalize()?;
        let mut index = Self::default();
        for (relative, _) in snapshot.files() {
            let path = project.join(relative);
            if is_model(&path) {
                index.insert(ModelSource::read(relative.clone(), path));
            }
        }
        Ok(index)
    }

    /// Index verified, pre-mounted GLB files and their optional adjacent metadata.
    pub fn from_vfs(vfs: &Vfs, paths: &[String]) -> Result<Self, AssetError> {
        let mut index = Self { mounted: true, flat: true, ..Default::default() };
        let mut models = BTreeSet::new();
        for path in paths {
            if Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
                models.insert(normalize_virtual_path(path)?);
            }
        }
        for relative in models {
            if !vfs.exists(&relative) { return Err(VfsError::NotFound(relative).into()); }
            let sidecar = format!("{relative}.meta");
            let guid = match vfs.read_shared_bytes(&sidecar) {
                Ok(bytes) => AssetMeta::parse_bytes(&bytes).ok().map(|meta| meta.guid),
                Err(VfsError::NotFound(_)) => None,
                Err(error) => return Err(error.into()),
            }.filter(|guid| !guid.is_zero());
            index.flat &= !relative.split_once('/').is_some_and(|(mount, _)| mount.eq_ignore_ascii_case("assets"));
            index.insert(ModelSource { guid, path: PathBuf::from(relative.as_str()), relative });
        }
        Ok(index)
    }

    fn insert(&mut self, source: ModelSource) {
        if let Some(guid) = source.guid { self.guids.entry(guid).or_default().push(source.relative.clone()); }
        self.paths.insert(source.relative.clone(), source);
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Result<&ModelSource, String> {
        let guid = guid.filter(|guid| !self.mounted || !guid.is_zero());
        if let Some(paths) = guid.and_then(|guid| self.guids.get(&guid)) {
            return match paths.as_slice() {
                [path] if self.mounted || self.paths[path].path.is_file() => Ok(&self.paths[path]),
                [_] => Err(format!("missing model {guid:?} ({hint})")),
                _ => Err(format!("duplicate model {guid:?}: {}", paths.join(", "))),
            };
        }
        if hint.is_empty() && let Some(guid) = guid { return Err(format!("cannot resolve model GUID {guid}")); }
        let hint = if self.mounted {
            normalize_virtual_path(hint).map_err(|error| error.to_string())?
        } else {
            let relative = me_project::relative_path(Path::new(hint)).map_err(|error| error.to_string())?;
            relative.to_string_lossy().replace('\\', "/")
        };
        let path = match hint.split_once('/') {
            Some((mount, tail)) if self.flat && mount.eq_ignore_ascii_case("assets") => tail,
            _ => &hint,
        };
        self.paths.get(path).filter(|source| {
            (self.mounted || source.path.is_file()) && (guid.is_none() || source.guid.is_none() || source.guid == guid)
        }).ok_or_else(|| format!("cannot resolve model {guid:?} ({hint})"))
    }
}

fn is_model(path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()).is_some_and(|value| {
        value.eq_ignore_ascii_case("glb")
            || value.eq_ignore_ascii_case("gltf")
            || value.eq_ignore_ascii_case("obj")
            || value.eq_ignore_ascii_case("fbx")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_platform::MemoryMount;
    use std::sync::Arc;

    #[test]
    fn mounted_models_resolve_guid_before_flat_path_and_report_duplicates() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let guid: AssetGuid = "12345678-1234-1234-1234-123456789abc".parse().unwrap();
        let mut meta = AssetMeta::for_path("Models/Hero.GLB", ImporterKind::GltfMesh);
        meta.guid = guid;
        let sidecar = ron::to_string(&meta).unwrap().into_bytes();
        mount.insert("Models/Hero.GLB", vec![1]).unwrap();
        mount.insert("Models/Hero.GLB.meta", sidecar.clone()).unwrap();
        let mut paths = vec!["Models/Hero.GLB".into(), "Models/Hero.GLB.meta".into()];
        let index = ModelAssetIndex::from_vfs(&vfs, &paths).unwrap();
        assert_eq!(index.resolve(Some(guid), "").unwrap().relative, "Models/Hero.GLB");
        assert_eq!(index.resolve(Some(guid), "old.glb").unwrap().relative, "Models/Hero.GLB");
        assert_eq!(index.resolve(None, r"assets\Models\Hero.GLB").unwrap().guid, Some(guid));
        let missing = AssetGuid::from_bytes([1; 16]);
        assert!(index.resolve(Some(missing), "Models/Hero.GLB").is_err());
        assert_eq!(index.resolve(Some(missing), "").unwrap_err(), format!("cannot resolve model GUID {missing}"));
        mount.insert("Models/Other.glb", vec![2]).unwrap();
        mount.insert("Models/Other.glb.meta", sidecar).unwrap();
        paths.push("Models/Other.glb".into());
        let duplicate = ModelAssetIndex::from_vfs(&vfs, &paths).unwrap().resolve(Some(guid), "").unwrap_err();
        assert!(duplicate.contains("duplicate model"));
    }

    #[test]
    fn is_model_recognizes_gltf_obj_and_fbx_case_insensitively() {
        for ext in ["glb", "GLB", "gltf", "GLTF", "obj", "OBJ", "fbx", "FBX"] {
            assert!(is_model(Path::new(&format!("models/asset.{ext}"))), "{ext}");
        }
        for ext in ["mtl", "png", "txt", "bin"] {
            assert!(!is_model(Path::new(&format!("models/asset.{ext}"))), "{ext}");
        }
    }
}
