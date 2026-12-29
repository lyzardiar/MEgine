//! Stage only shader sources referenced by materialized MeshRenderers.
use me_asset::surface_shader::{Index, Source};
use me_base::AssetGuid;
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{collections::{BTreeMap, HashSet}, fs, io::Write, path::Path};

#[derive(PartialEq)]
struct Fingerprint {
    guid: Option<AssetGuid>,
    source: blake3::Hash,
    metadata: Option<blake3::Hash>,
}

impl From<&Source> for Fingerprint {
    fn from(source: &Source) -> Self {
        Self { guid: source.guid, source: blake3::hash(&source.bytes), metadata: source.meta.as_deref().map(blake3::hash) }
    }
}

#[derive(Default)]
pub(crate) struct SurfaceShaderPack(BTreeMap<String, Fingerprint>);

impl SurfaceShaderPack {
    pub(crate) fn collect<'a>(root: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, ProjectError> {
        let mut pack = Self::default();
        let mut index = None;
        let mut seen = HashSet::new();
        for (scene_path, scene) in scenes {
            for entity in &scene.entities {
                let Some(binding) = entity.mesh.as_ref().and(entity.mesh_surface_shader.as_ref()) else { continue };
                if !seen.insert(binding) { continue; }
                let context = |detail: String| ProjectError::at("SurfaceShaderPreflightFailed", scene_path,
                    format!("entity {} ({}) custom surface shader {:?}: {detail}", entity.stable_id, entity.name, binding.path));
                let index = index.get_or_insert_with(|| Index::scan(root)).as_ref().map_err(|error| context(error.clone()))?;
                let source = index.resolve(binding.guid, &binding.path).map_err(&context)?;
                let expected = Fingerprint::from(&source);
                if let Some(before) = pack.0.get(&source.path) {
                    if *before != expected { return Err(context("shader changed during preflight".into())); }
                } else { pack.0.insert(source.path, expected); }
            }
        }
        Ok(pack)
    }

    pub(crate) fn stage(&self, root: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut hashes = BTreeMap::new();
        if self.0.is_empty() { return Ok(hashes); }
        let index = Index::scan(root)?;
        for (path, expected) in &self.0 {
            let source = index.resolve(expected.guid, path)?;
            if source.path != *path || Fingerprint::from(&source) != *expected {
                return Err(format!("Surface shader changed after preflight: {path}"));
            }
            write(stage, path, &source.bytes, &mut hashes)?;
            if let Some(bytes) = source.binary_metadata()? {
                write(stage, &format!("{path}.meta"), &bytes, &mut hashes)?;
            }
        }
        Ok(hashes)
    }
}

pub(crate) fn is_file(path: &Path) -> bool {
    path.to_str().is_some_and(|name| me_asset::surface_shader::is_shader(name.strip_suffix(".meta").unwrap_or(name)))
}

fn write(stage: &Path, path: &str, bytes: &[u8], hashes: &mut BTreeMap<String, String>) -> Result<(), String> {
    let destination = stage.join(path);
    let error = |error: std::io::Error| format!("{path}: {error}");
    fs::create_dir_all(destination.parent().expect("shader payload parent")).map_err(error)?;
    fs::File::create_new(destination).and_then(|mut file| file.write_all(bytes)).map_err(error)?;
    hashes.insert(path.into(), blake3::hash(bytes).to_hex().to_string());
    Ok(())
}
