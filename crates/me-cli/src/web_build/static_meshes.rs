//! Cook static GLB dependencies before assembling the browser package.

use crate::font_pack::{regular_source, reparse};
use me_asset::{AssetMeta, ModelAssetIndex, ModelSource, cook_glb_mesh, encode_cooked_mesh_bytes};
use me_base::AssetGuid;
use me_scene::SceneAsset;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};

const CACHE: &str = "Library/Cache/web_mesh";

#[derive(Default)]
pub(super) struct StaticMeshes {
    bindings: BTreeMap<String, Binding>,
    models: BTreeMap<String, Model>,
}

struct Binding {
    source: String,
    guids: BTreeSet<Option<AssetGuid>>,
}

struct Model {
    fingerprint: Fingerprint,
    cooked: Vec<u8>,
}

#[derive(PartialEq, Eq)]
struct Fingerprint {
    guid: Option<AssetGuid>,
    model: blake3::Hash,
    sidecar: Option<blake3::Hash>,
}

impl StaticMeshes {
    pub(super) fn collect<'a>(root: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, String> {
        let mut meshes = Self::default();
        let mut project = None;
        for (scene_path, scene) in scenes {
            for row in &scene.entities {
                let Some(reference) = &row.static_mesh_3d else { continue };
                let guid = reference.model_guid.filter(|guid| !guid.is_zero());
                let context = |detail: String| format!("{}: entity {} ({}) static model {:?}: {detail}",
                    scene_path.display(), row.stable_id, row.name, reference.model_path);
                let Some(key) = me_project::web_bundle::static_mesh_key(&reference.model_path, guid).map_err(|error| context(error.to_string()))? else { continue };
                if meshes.bindings.get(&key).is_some_and(|binding| binding.guids.contains(&guid)) { continue; }

                if project.is_none() {
                    let root = checked_directory(root).map_err(&context)?;
                    let flat = me_project::asset_mount(&root) == root;
                    let index = ModelAssetIndex::scan(&root).map_err(|error| context(error.to_string()))?;
                    project = Some((root, flat, index));
                }
                let (root, flat, index) = project.as_ref().expect("model index initialized");
                let source = index.resolve(guid, model_hint(&key, *flat)).map_err(&context)?;
                if meshes.bindings.get(&key).is_some_and(|binding| binding.source != source.relative) {
                    return Err(context("conflicting models share a Web mesh cache path".into()));
                }
                if !meshes.models.contains_key(&source.relative) {
                    let (bytes, fingerprint) = read_model(root, source).map_err(&context)?;
                    let mesh = cook_glb_mesh(&bytes).map_err(|error| context(error.to_string()))?;
                    let cooked = encode_cooked_mesh_bytes(&mesh).map_err(|error| context(error.to_string()))?;
                    meshes.models.insert(source.relative.clone(), Model { fingerprint, cooked });
                }
                let binding = meshes.bindings.entry(key).or_insert_with(|| Binding { source: source.relative.clone(), guids: BTreeSet::new() });
                binding.guids.insert(guid);
            }
        }
        Ok(meshes)
    }

    pub(super) fn stage(&self, root: &Path, stage: &Path) -> Result<(), String> {
        if self.bindings.is_empty() { return Ok(()); }
        let root = checked_directory(root)?;
        let stage = checked_directory(stage)?;
        let flat = me_project::asset_mount(&root) == root;
        let index = ModelAssetIndex::scan(&root).map_err(|error| error.to_string())?;
        for (key, binding) in &self.bindings {
            for &guid in &binding.guids {
                let source = index.resolve(guid, model_hint(key, flat))
                    .map_err(|error| format!("Static model changed after preflight: {key}: {error}"))?;
                if source.relative != binding.source { return Err(format!("Static model moved after preflight: {key}")); }
            }
        }
        for (path, model) in &self.models {
            let source = index.resolve(None, path).map_err(|error| format!("Static model changed after preflight: {path}: {error}"))?;
            let (_, fingerprint) = read_model(&root, source)?;
            if fingerprint != model.fingerprint { return Err(format!("Static model changed after preflight: {path}")); }
        }
        for (key, binding) in &self.bindings {
            let relative = Path::new(CACHE).join(format!("{key}.mcook"));
            let cooked = &self.models[&binding.source].cooked;
            if let Some(path) = checked_file(&stage, &relative)? {
                if read_plain(&path)? != *cooked { return Err(format!("Conflicting staged static mesh: {}", relative.display())); }
                continue;
            }
            let target = stage.join(&relative);
            let parent = target.parent().expect("Web mesh cache file has a parent");
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
            // Recheck the parents before writing, and never replace a path from another payload.
            if regular_source(&stage, &relative)?.is_some() { return Err(format!("Conflicting staged static mesh: {}", relative.display())); }
            let parent = parent.canonicalize().map_err(|error| format!("{}: {error}", parent.display()))?;
            if !parent.starts_with(&stage) { return Err(format!("Staged static mesh parent escapes the package: {}", relative.display())); }
            let target = parent.join(target.file_name().expect("Web mesh cache file has a name"));
            fs::File::create_new(&target).and_then(|mut output| output.write_all(cooked))
                .map_err(|error| format!("{}: {error}", target.display()))?;
        }
        Ok(())
    }
}

fn model_hint(path: &str, flat: bool) -> &str {
    match path.split_once('/') {
        Some((asset_mount, relative)) if flat && asset_mount.eq_ignore_ascii_case("assets") => relative,
        _ => path,
    }
}

fn checked_directory(path: &Path) -> Result<PathBuf, String> {
    let error = |error| format!("{}: {error}", path.display());
    let meta = fs::symlink_metadata(path).map_err(error)?;
    if !meta.is_dir() || reparse(&meta) { return Err(format!("Expected a regular directory: {}", path.display())); }
    path.canonicalize().map_err(error)
}

fn read_model(root: &Path, source: &ModelSource) -> Result<(Vec<u8>, Fingerprint), String> {
    let path = me_project::relative_path(Path::new(&source.relative)).map_err(|error| error.to_string())?;
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
        return Err(format!("Expected a standalone .glb: {}", path.display()));
    }
    let file = checked_file(root, &path)?.ok_or_else(|| format!("Missing GLB: {}", path.display()))?;
    let bytes = read_plain(&file)?;
    let sidecar = checked_file(root, &AssetMeta::sidecar_path(&path))?
        .map(|meta| read_plain(&meta).map(|bytes| blake3::hash(&bytes))).transpose()?;
    let fingerprint = Fingerprint { guid: source.guid, model: blake3::hash(&bytes), sidecar };
    Ok((bytes, fingerprint))
}

fn checked_file(root: &Path, relative: &Path) -> Result<Option<PathBuf>, String> {
    if regular_source(root, relative)?.is_none() { return Ok(None); }
    me_project::contained_file(root, relative, "StaticMeshFileMissing").map(Some).map_err(|error| error.to_string())
}

fn read_plain(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    me_project::open_plain_file(path, false, false).and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{ImporterKind, decode_cooked_mesh_bytes};
    use me_project::StagingDir;
    use me_scene::skinning_3d::StaticMesh3D;
    use serde_json::json;

    const SCENE: &str = "scenes/Main.mscene.ron";
    const FLAT: &str = "Models/Tree.GLB";
    const MOUNTED: &str = "assets/Models/Tree.GLB";

    struct Fixture {
        _work: StagingDir,
        root: PathBuf,
        stage: PathBuf,
    }

    impl Fixture {
        fn new(flat: bool) -> Self {
            let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/perf-web/static-mesh-tests");
            fs::create_dir_all(&base).unwrap();
            let work = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
            let root = work.path().join("project");
            let stage = work.path().join("stage");
            let source = root.join(if flat { FLAT } else { MOUNTED });
            fs::create_dir_all(source.parent().unwrap()).unwrap();
            fs::create_dir_all(root.join(if flat { "scenes" } else { "assets/scenes" })).unwrap();
            fs::create_dir(&stage).unwrap();
            fs::write(source, triangle([0, 1, 2], None, None)).unwrap();
            Self { _work: work, root, stage }
        }

        fn collect(&self, scene: &SceneAsset) -> Result<StaticMeshes, String> {
            StaticMeshes::collect(&self.root, [(Path::new(SCENE), scene)])
        }

        fn cache(&self, relative: &str) -> PathBuf { self.stage.join(CACHE).join(format!("{relative}.mcook")) }
    }

    fn scene() -> SceneAsset {
        ron::from_str(r#"(schema_version:57,name:"Meshes",entities:[(
            stable_id:1,name:"Model",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)
        )])"#).unwrap()
    }

    fn triangle(indices: [u16; 3], buffer_uri: Option<&str>, image_uri: Option<&str>) -> Vec<u8> {
        let mut model = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": 42 }],
            "bufferViews": [{ "buffer": 0, "byteLength": 36 }, { "buffer": 0, "byteOffset": 36, "byteLength": 6 }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
        });
        if let Some(uri) = buffer_uri { model["buffers"][0]["uri"] = json!(uri); }
        if let Some(uri) = image_uri { model["images"] = json!([{ "uri": uri }]); }
        let mut json = serde_json::to_vec(&model).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bin = Vec::new();
        for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bin.extend(value.to_le_bytes()); }
        for index in indices { bin.extend(index.to_le_bytes()); }
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(((28 + json.len() + bin.len()) as u32).to_le_bytes());
        bytes.extend((json.len() as u32).to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(json);
        bytes.extend((bin.len() as u32).to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes.extend(bin);
        bytes
    }

    #[test]
    fn resolves_guid_aliases_and_deduplicates_the_geometry() {
        let fixture = Fixture::new(false);
        let meta = AssetMeta::for_path(MOUNTED, ImporterKind::GltfMesh);
        meta.write(&fixture.root.join(MOUNTED)).unwrap();
        let alias = "assets/Models/Renamed.glb";
        let mut scene = scene();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: Some(meta.guid), model_path: alias.into() });
        let mut second = scene.entities[0].clone();
        second.stable_id = 2;
        second.static_mesh_3d.as_mut().unwrap().model_path = MOUNTED.into();
        scene.entities.push(second);
        let mut guid_only = scene.entities[0].clone();
        guid_only.stable_id = 3;
        guid_only.static_mesh_3d.as_mut().unwrap().model_path.clear();
        scene.entities.push(guid_only);
        let pack = fixture.collect(&scene).unwrap();
        assert_eq!(pack.models.len(), 1);
        assert_eq!(pack.bindings.len(), 3);
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        let bytes = fs::read(fixture.cache(alias)).unwrap();
        assert_eq!(bytes, fs::read(fixture.cache(MOUNTED)).unwrap());
        assert_eq!(bytes, fs::read(fixture.cache(&format!("by-guid/{}", meta.guid))).unwrap());
        let mesh = decode_cooked_mesh_bytes(&bytes).unwrap();
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.indices, [0, 1, 2]);
    }

    #[test]
    fn flat_legacy_assets_accept_an_asset_prefix_and_keep_the_record_key() {
        let fixture = Fixture::new(true);
        let mut scene = scene();
        let key = "Assets/Models/Tree.GLB";
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: key.into() });
        let pack = fixture.collect(&scene).unwrap();
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        assert!(fixture.cache(key).is_file());
        assert!(!fixture.cache(FLAT).is_file());
        scene.entities[0].static_mesh_3d.as_mut().unwrap().model_path = "Assets/Models/tree.glb".into();
        assert!(fixture.collect(&scene).is_err());
    }

    #[test]
    fn rejects_external_resources_and_bad_geometry() {
        let buffer = triangle([0, 1, 2], Some("../outside.bin"), None);
        assert!(cook_glb_mesh(&buffer).err().unwrap().to_string().contains("external buffer URI"));
        let image = triangle([0, 1, 2], None, Some("../outside.png"));
        assert!(cook_glb_mesh(&image).err().unwrap().to_string().contains("external image URI"));
        let embedded_image = triangle([0, 1, 2], None, Some("data:image/png;base64,AA=="));
        assert!(cook_glb_mesh(&embedded_image).is_ok());
        let invalid_index = triangle([0, 1, 3], None, None);
        assert!(cook_glb_mesh(&invalid_index).err().unwrap().to_string().contains("index exceeds"));
    }

    #[test]
    fn rejects_changed_sources_and_staging_conflicts() {
        let fixture = Fixture::new(false);
        let mut scene = scene();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: MOUNTED.into() });
        let pack = fixture.collect(&scene).unwrap();
        let target = fixture.cache(MOUNTED);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"other payload").unwrap();
        assert!(pack.stage(&fixture.root, &fixture.stage).unwrap_err().contains("Conflicting staged static mesh"));
        assert_eq!(fs::read(&target).unwrap(), b"other payload");
        fs::write(fixture.root.join(MOUNTED), triangle([0, 2, 1], None, None)).unwrap();
        assert!(pack.stage(&fixture.root, &fixture.stage).unwrap_err().contains("changed after preflight"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_cache_directories() {
        let fixture = Fixture::new(false);
        let mut scene = scene();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: MOUNTED.into() });
        let pack = fixture.collect(&scene).unwrap();
        let outside = fixture._work.path().join("outside");
        fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, fixture.stage.join("Library")).unwrap();
        assert!(pack.stage(&fixture.root, &fixture.stage).is_err());
        assert!(fs::read_dir(&outside).unwrap().next().is_none());
    }

    #[test]
    fn ignores_primitives_without_a_model_and_rejects_unsafe_cache_keys() {
        let fixture = Fixture::new(false);
        let mut scene = scene();
        scene.entities[0].mesh = Some(me_scene::format::SerializedMeshRenderer::from(&me_render::MeshRenderer::default()));
        let pack = fixture.collect(&scene).unwrap();
        assert!(pack.models.is_empty());
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        assert!(!fixture.stage.join(CACHE).exists());

        let meta = AssetMeta::for_path(MOUNTED, ImporterKind::GltfMesh);
        meta.write(&fixture.root.join(MOUNTED)).unwrap();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: Some(meta.guid), model_path: "../escape.glb".into() });
        assert!(fixture.collect(&scene).err().unwrap().contains("InvalidRelativePath"));
    }
}
