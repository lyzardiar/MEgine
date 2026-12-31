//! Stage only shader sources and transitive subgraphs referenced by materialized MeshRenderers.
use me_asset::surface_shader::{Index, Source, SubGraphDependency, graph::ResolvedSubGraph};
use me_base::AssetGuid;
use me_project::ProjectError;
use me_scene::SceneAsset;
use std::{collections::{BTreeMap, HashSet}, fs, io::Write, path::Path};

#[derive(Debug, PartialEq)]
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

impl From<&SubGraphDependency> for Fingerprint {
    fn from(dep: &SubGraphDependency) -> Self {
        Self { guid: dep.guid, source: blake3::hash(&dep.bytes), metadata: dep.meta.as_deref().map(blake3::hash) }
    }
}

impl From<&ResolvedSubGraph> for Fingerprint {
    fn from(dep: &ResolvedSubGraph) -> Self {
        Self { guid: dep.guid, source: blake3::hash(&dep.bytes), metadata: dep.meta.as_deref().map(blake3::hash) }
    }
}

#[derive(Debug, Default)]
pub(crate) struct SurfaceShaderPack {
    shaders: BTreeMap<String, Fingerprint>,
    subgraphs: BTreeMap<String, Fingerprint>,
}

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
                record(&mut pack.shaders, &source.path, Fingerprint::from(&source), "shader").map_err(&context)?;
                for dep in &source.dependencies {
                    record(&mut pack.subgraphs, &dep.path, Fingerprint::from(dep), "subgraph").map_err(&context)?;
                }
            }
        }
        Ok(pack)
    }

    pub(crate) fn stage(&self, root: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
        let mut hashes = BTreeMap::new();
        if self.shaders.is_empty() && self.subgraphs.is_empty() { return Ok(hashes); }
        let index = Index::scan(root)?;
        for (path, expected) in &self.shaders {
            let source = index.resolve(expected.guid, path)?;
            if source.path != *path || Fingerprint::from(&source) != *expected {
                return Err(format!("Surface shader changed after preflight: {path}"));
            }
            write(stage, path, &source.bytes, &mut hashes)?;
            if let Some(bytes) = source.binary_metadata()? {
                write(stage, &format!("{path}.meta"), &bytes, &mut hashes)?;
            }
        }
        for (path, expected) in &self.subgraphs {
            let dep = index.resolve_subgraph(expected.guid, path)?;
            if dep.path != *path || Fingerprint::from(&dep) != *expected {
                return Err(format!("Surface subgraph changed after preflight: {path}"));
            }
            write(stage, path, &dep.bytes, &mut hashes)?;
            let meta_source = SubGraphDependency { path: dep.path, bytes: Vec::new(), meta: dep.meta, guid: dep.guid };
            if let Some(bytes) = meta_source.binary_metadata()? {
                write(stage, &format!("{path}.meta"), &bytes, &mut hashes)?;
            }
        }
        Ok(hashes)
    }
}

pub(crate) fn is_file(path: &Path) -> bool {
    path.to_str().is_some_and(|name| me_asset::surface_shader::is_surface_asset(name.strip_suffix(".meta").unwrap_or(name)))
}

fn record(target: &mut BTreeMap<String, Fingerprint>, path: &str, expected: Fingerprint, label: &str) -> Result<(), String> {
    if let Some(before) = target.get(path) {
        if *before != expected { return Err(format!("{label} changed during preflight")); }
    } else {
        target.insert(path.to_owned(), expected);
    }
    Ok(())
}

fn write(stage: &Path, path: &str, bytes: &[u8], hashes: &mut BTreeMap<String, String>) -> Result<(), String> {
    let destination = stage.join(path);
    let error = |error: std::io::Error| format!("{path}: {error}");
    fs::create_dir_all(destination.parent().expect("shader payload parent")).map_err(error)?;
    fs::File::create_new(destination).and_then(|mut file| file.write_all(bytes)).map_err(error)?;
    hashes.insert(path.into(), blake3::hash(bytes).to_hex().to_string());
    Ok(())
}
