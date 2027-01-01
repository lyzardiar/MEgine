//! Cook static GLB dependencies before assembling the browser package.

use crate::font_pack::{regular_source, reparse};
use me_asset::{AssetMeta, MeshCompression, MeshPlatformTarget, ModelAssetIndex, ModelSource, cook_glb_static_model, encode_cooked_mesh_bytes, encode_cooked_mesh_bytes_with_compression, gltf_skin::PrecompiledGltfModel};
use me_base::AssetGuid;
use me_project::web_bundle::STATIC_MESH_DIR as CACHE;
use me_scene::SceneAsset;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};

#[derive(Default)]
pub(crate) struct StaticMeshes {
    bindings: BTreeMap<String, Binding>,
    models: BTreeMap<String, Model>,
}

struct Binding {
    source: String,
    guids: BTreeSet<Option<AssetGuid>>,
    wants_albedo: bool,
}

struct Model {
    fingerprint: Fingerprint,
    cooked: Vec<u8>,
    albedo: Option<Vec<u8>>,
}

#[derive(PartialEq, Eq)]
struct Fingerprint {
    guid: Option<AssetGuid>,
    model: blake3::Hash,
    sidecar: Option<blake3::Hash>,
}

impl StaticMeshes {
    pub(crate) fn collect<'a>(root: &Path, scenes: impl IntoIterator<Item = (&'a Path, &'a SceneAsset)>) -> Result<Self, String> {
        let mut meshes = Self::default();
        let mut project = None;
        let mut sources = BTreeMap::new();
        for (scene_path, scene) in scenes {
            for (row, guid, hint, wants_albedo) in scene.entities.iter().flat_map(|row| {
                let model = row.static_mesh_3d.as_ref().map(|reference| (row, reference.model_guid, reference.model_path.as_str(),
                    row.mesh.as_ref().is_some_and(|mesh| mesh.albedo_tex == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO)));
                let particle = row.particle_system_3d.as_ref().and(row.particle_modules_3d.as_ref())
                    .map(|reference| (row, reference.mesh_guid, reference.mesh_path.as_str(), false));
                [model, particle].into_iter().flatten()
            }) {
                let guid = guid.filter(|guid| !guid.is_zero());
                let context = |detail: String| format!("{}: entity {} ({}) static model {hint:?}: {detail}", scene_path.display(), row.stable_id, row.name);
                let Some(key) = me_project::web_bundle::static_mesh_key(hint, guid).map_err(|error| context(error.to_string()))? else { continue };
                if let Some(binding) = meshes.bindings.get_mut(&key) && binding.guids.contains(&guid) {
                    binding.wants_albedo |= wants_albedo;
                    continue;
                }

                if project.is_none() {
                    let root = checked_directory(root).map_err(&context)?;
                    let flat = me_project::asset_mount(&root) == root;
                    let index = ModelAssetIndex::scan(&root).map_err(|error| context(error.to_string()))?;
                    project = Some((root, flat, index));
                }
                let (_, flat, index) = project.as_ref().expect("model index initialized");
                let source = index.resolve(guid, model_hint(&key, *flat)).map_err(&context)?;
                if meshes.bindings.get(&key).is_some_and(|binding| binding.source != source.relative) {
                    return Err(context("conflicting models share a Web mesh cache path".into()));
                }
                sources.entry(source.relative.clone()).or_insert_with(|| (source.clone(), context(String::new())));
                let binding = meshes.bindings.entry(key).or_insert_with(|| Binding { source: source.relative.clone(), guids: BTreeSet::new(), wants_albedo: false });
                binding.guids.insert(guid);
                binding.wants_albedo |= wants_albedo;
            }
        }
        let Some((root, _, _)) = project else { return Ok(meshes); };
        let albedo_sources: BTreeSet<_> = meshes.bindings.values().filter(|binding| binding.wants_albedo).map(|binding| binding.source.as_str()).collect();
        for (path, (source, context)) in sources {
            let (bytes, fingerprint, compression) = read_model(&root, &source).map_err(|error| format!("{context}{error}"))?;
            let model = cook_glb_static_model(&bytes).map_err(|error| format!("{context}{error}"))?;
            let (cooked, albedo) = if model.sections.is_empty() {
                let albedo = model.material.albedo.filter(|albedo| albedo_sources.contains(path.as_str()) && albedo.decode().is_ok())
                    .map(|albedo| albedo.encoded_bytes().to_vec());
                let encoded = if compression == MeshCompression::Off {
                    encode_cooked_mesh_bytes(&model.mesh)
                } else {
                    encode_cooked_mesh_bytes_with_compression(&model.mesh, compression)
                };
                (encoded, albedo)
            } else {
                (PrecompiledGltfModel::encode_bin(model), None)
            };
            let cooked = cooked.map_err(|error| format!("{context}{error}"))?;
            meshes.models.insert(path, Model { fingerprint, cooked, albedo });
        }
        Ok(meshes)
    }

    pub(crate) fn stage(&self, root: &Path, stage: &Path) -> Result<(), String> {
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
            let (_, fingerprint, _) = read_model(&root, source)?;
            if fingerprint != model.fingerprint { return Err(format!("Static model changed after preflight: {path}")); }
        }
        for (key, binding) in &self.bindings {
            let model = &self.models[&binding.source];
            stage_payload(&stage, &Path::new(CACHE).join(format!("{key}.mcook")), &model.cooked)?;
            if binding.wants_albedo && let Some(albedo) = &model.albedo {
                stage_payload(&stage, &Path::new(CACHE).join(format!("{key}.albedo")), albedo)?;
            }
        }
        Ok(())
    }
}

fn stage_payload(stage: &Path, relative: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(path) = checked_file(stage, relative)? {
        if read_plain(&path)?.as_slice() != bytes { return Err(format!("Conflicting staged static mesh: {}", relative.display())); }
        return Ok(());
    }
    let target = stage.join(relative);
    let parent = target.parent().expect("Web mesh cache file has a parent");
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    // Recheck the parents before writing, and never replace a path from another payload.
    if regular_source(stage, relative)?.is_some() { return Err(format!("Conflicting staged static mesh: {}", relative.display())); }
    let parent = parent.canonicalize().map_err(|error| format!("{}: {error}", parent.display()))?;
    if !parent.starts_with(stage) { return Err(format!("Staged static mesh parent escapes the package: {}", relative.display())); }
    let target = parent.join(target.file_name().expect("Web mesh cache file has a name"));
    fs::File::create_new(&target).and_then(|mut output| output.write_all(bytes))
        .map_err(|error| format!("{}: {error}", target.display()))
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

fn read_model(root: &Path, source: &ModelSource) -> Result<(Vec<u8>, Fingerprint, MeshCompression), String> {
    let path = me_project::relative_path(Path::new(&source.relative)).map_err(|error| error.to_string())?;
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
        return Err(format!("Expected a standalone .glb: {}", path.display()));
    }
    let file = checked_file(root, &path)?.ok_or_else(|| format!("Missing GLB: {}", path.display()))?;
    let bytes = read_plain(&file)?;
    let sidecar_bytes = checked_file(root, &AssetMeta::sidecar_path(&path))?
        .map(|meta| read_plain(&meta)).transpose()?;
    let compression = match sidecar_bytes.as_deref() {
        Some(raw) => AssetMeta::parse_bytes(raw)
            .ok()
            .and_then(|meta| meta.mesh)
            .map_or(MeshCompression::Off, |settings| settings.effective_compression(MeshPlatformTarget::Web)),
        None => MeshCompression::Off,
    };
    let sidecar = sidecar_bytes.as_deref().map(blake3::hash);
    let fingerprint = Fingerprint { guid: source.guid, model: blake3::hash(&bytes), sidecar };
    Ok((bytes, fingerprint, compression))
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
    use image::ImageEncoder;
    use me_asset::{ImporterKind, cook_glb_mesh, cook_glb_mesh_with_albedo, decode_cooked_mesh_bytes};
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
            let work = StagingDir::new(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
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

        fn albedo(&self, relative: &str) -> PathBuf { self.stage.join(CACHE).join(format!("{relative}.albedo")) }
    }

    fn scene() -> SceneAsset {
        ron::from_str(r#"(schema_version:57,name:"Meshes",entities:[(
            stable_id:1,name:"Model",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)
        )])"#).unwrap()
    }

    fn triangle(indices: [u16; 3], buffer_uri: Option<&str>, image_uri: Option<&str>) -> Vec<u8> {
        let (mut model, bin) = triangle_parts(indices);
        if let Some(uri) = buffer_uri { model["buffers"][0]["uri"] = json!(uri); }
        if let Some(uri) = image_uri { model["images"] = json!([{ "uri": uri }]); }
        glb(&model, bin)
    }

    fn triangle_parts(indices: [u16; 3]) -> (serde_json::Value, Vec<u8>) {
        let model = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": 42 }],
            "bufferViews": [{ "buffer": 0, "byteLength": 36 }, { "buffer": 0, "byteOffset": 36, "byteLength": 6 }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
        });
        let mut bin = Vec::new();
        for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bin.extend(value.to_le_bytes()); }
        for index in indices { bin.extend(index.to_le_bytes()); }
        (model, bin)
    }

    fn glb(model: &serde_json::Value, mut bin: Vec<u8>) -> Vec<u8> {
        let mut json = serde_json::to_vec(model).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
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

    fn png() -> Vec<u8> {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&[12, 34, 56, 255], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
        png
    }

    fn textured_triangle(encoded: &[u8], has_uv: bool) -> Vec<u8> {
        let (mut model, mut bin) = triangle_parts([0, 1, 2]);
        bin.resize(44, 0);
        for uv in [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0] { bin.extend(uv.to_le_bytes()); }
        model["bufferViews"].as_array_mut().unwrap().extend([
            json!({ "buffer": 0, "byteOffset": 44, "byteLength": 24 }),
            json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": encoded.len() }),
        ]);
        model["accessors"].as_array_mut().unwrap().push(json!({ "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" }));
        let primitive = &mut model["meshes"][0]["primitives"][0];
        if has_uv { primitive["attributes"]["TEXCOORD_0"] = json!(2); }
        primitive["material"] = json!(0);
        model["materials"] = json!([{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "baseColorFactor": [0.5, 1.0, 1.0, 1.0] } }]);
        model["textures"] = json!([{ "source": 0 }]);
        model["images"] = json!([{ "bufferView": 3, "mimeType": "image/png" }]);
        bin.extend_from_slice(encoded);
        model["buffers"][0]["byteLength"] = json!(bin.len());
        glb(&model, bin)
    }

    fn model_albedo_marker() -> me_scene::format::SerializedMeshRenderer {
        let mut mesh = me_scene::format::SerializedMeshRenderer::from(&me_render::MeshRenderer::default());
        mesh.albedo_tex = me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO;
        mesh
    }

    #[test]
    fn web_particle_mesh_stages_guid_only_geometry() {
        let fixture = Fixture::new(false);
        let source = fixture.root.join(MOUNTED);
        let model_meta = AssetMeta::for_path(MOUNTED, ImporterKind::GltfMesh);
        model_meta.write(&source).unwrap();
        let mut scene = scene();
        scene.schema_version = me_scene::SCENE_SCHEMA_VERSION;
        let row = &mut scene.entities[0];
        row.particle_system_3d = Some(Default::default());
        let modules = row.particle_modules_3d.insert(Default::default());
        modules.mesh_guid = Some(model_meta.guid);
        modules.render_mesh = true;
        let key = format!("by-guid/{}", model_meta.guid);
        let pack = fixture.collect(&scene).unwrap();
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        let bytes = fs::read(fixture.cache(&key)).unwrap();
        assert!(!fixture.albedo(&key).exists());
        let mount = std::sync::Arc::new(me_platform::MemoryMount::new());
        mount.insert(&format!("{CACHE}/{key}.mcook"), bytes).unwrap();
        let mut vfs = me_platform::Vfs::new();
        vfs.mount(0, mount);
        let mut world = me_ecs::World::new();
        me_scene::format::try_restore_scene_snapshot(&mut world, &scene).unwrap();
        me_scene::particle_modules_3d::sync_mounted(&mut world, &vfs).unwrap();
    }

    #[test]
    fn packages_only_marked_keys_and_lists_albedo_as_required_vfs() {
        use crate::{toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_build::{WebBuildError, run_with_bindings}};

        let fixture = Fixture::new(false);
        let png = png();
        let source = fixture.root.join(MOUNTED);
        fs::write(&source, textured_triangle(&png, true)).unwrap();
        let model_meta = AssetMeta::for_path(MOUNTED, ImporterKind::GltfMesh);
        model_meta.write(&source).unwrap();
        let alias = "assets/Models/Renamed.glb";
        let mut scene = scene();
        scene.schema_version = me_scene::SCENE_SCHEMA_VERSION;
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: Some(model_meta.guid), model_path: MOUNTED.into() });
        let mut marked = scene.entities[0].clone();
        marked.stable_id = 2;
        marked.mesh = Some(model_albedo_marker());
        scene.entities.push(marked.clone());
        marked.stable_id = 3;
        marked.static_mesh_3d.as_mut().unwrap().model_path.clear();
        scene.entities.push(marked);
        let mut unmarked = scene.entities[0].clone();
        unmarked.stable_id = 4;
        unmarked.static_mesh_3d.as_mut().unwrap().model_path = alias.into();
        scene.entities.push(unmarked);
        let pack = fixture.collect(&scene).unwrap();
        assert_eq!(pack.models.len(), 1);
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        pack.stage(&fixture.root, &fixture.stage).unwrap();
        let by_guid = format!("by-guid/{}", model_meta.guid);
        assert_eq!(fs::read(fixture.albedo(&by_guid)).unwrap(), png);
        assert_eq!(fs::read(fixture.albedo(MOUNTED)).unwrap(), png);
        assert!(!fixture.albedo(alias).exists());
        assert!(fixture.cache(alias).is_file());

        let scene_path = format!("assets/{SCENE}");
        let scene_file = fixture.root.join(&scene_path);
        me_scene::save_scene_ron(&scene_file, &scene).unwrap();
        AssetMeta::for_path(&scene_path, ImporterKind::Scene).write(&scene_file).unwrap();
        let output = fixture._work.path().join("web");
        let args = [fixture.root.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--out".into(), output.to_string_lossy().into_owned()];
        run_with_bindings(&args, |_| Ok(|stage: &Path| {
            fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
            fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
            fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
        })).unwrap();
        let manifest: serde_json::Value = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
        let files = manifest["files"].as_array().unwrap();
        for key in [MOUNTED, by_guid.as_str()] {
            let path = format!("{CACHE}/{key}.albedo");
            let entry = files.iter().find(|file| file["path"] == path).unwrap();
            assert_eq!(entry["required"], true);
            assert_eq!(entry["vfs"], true);
            assert_eq!(entry["bytes"], png.len() as u64);
            assert_eq!(entry["blake3"], blake3::hash(&png).to_hex().as_str());
            assert_eq!(fs::read(output.join(path)).unwrap(), png);
        }

        let target = fixture.albedo(MOUNTED);
        fs::write(&target, b"other payload").unwrap();
        assert!(pack.stage(&fixture.root, &fixture.stage).unwrap_err().contains(".albedo"));
        assert_eq!(fs::read(&target).unwrap(), b"other payload");
        let mut changed_png = png;
        let last = changed_png.last_mut().unwrap();
        *last ^= 1;
        fs::write(source, textured_triangle(&changed_png, true)).unwrap();
        assert!(pack.stage(&fixture.root, &fixture.stage).unwrap_err().contains("changed after preflight"));
    }

    #[test]
    fn stages_geometry_for_unmarked_models_and_unusable_albedo() {
        let png = png();
        for (marked, encoded, has_uv) in [(false, png.as_slice(), true), (true, png.as_slice(), false), (true, b"invalid PNG".as_slice(), true)] {
            let fixture = Fixture::new(false);
            fs::write(fixture.root.join(MOUNTED), textured_triangle(encoded, has_uv)).unwrap();
            let mut scene = scene();
            scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: MOUNTED.into() });
            if marked { scene.entities[0].mesh = Some(model_albedo_marker()); }
            let pack = fixture.collect(&scene).unwrap();
            assert!(pack.models[MOUNTED].albedo.is_none());
            pack.stage(&fixture.root, &fixture.stage).unwrap();
            assert!(fixture.cache(MOUNTED).is_file());
            assert!(!fixture.albedo(MOUNTED).exists());
        }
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
    fn stages_static_model_sections_with_source_materials() {
        let fixture = Fixture::new(false);
        let (mut model, bin) = triangle_parts([0, 1, 2]);
        let primitives = model["meshes"][0]["primitives"].as_array_mut().unwrap();
        primitives[0]["material"] = json!(0);
        let mut second = primitives[0].clone();
        second["material"] = json!(1);
        primitives.push(second);
        model["materials"] = json!([
            { "pbrMetallicRoughness": { "baseColorFactor": [1.0, 0.0, 0.0, 1.0] } },
            { "pbrMetallicRoughness": { "baseColorFactor": [0.0, 1.0, 0.0, 0.5] }, "alphaMode": "BLEND", "doubleSided": true }
        ]);
        fs::write(fixture.root.join(MOUNTED), glb(&model, bin)).unwrap();
        let mut scene = scene();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: None, model_path: MOUNTED.into() });
        fixture.collect(&scene).unwrap().stage(&fixture.root, &fixture.stage).unwrap();

        let bytes = fs::read(fixture.cache(MOUNTED)).unwrap();
        let cooked = PrecompiledGltfModel::decode_bin(&bytes).unwrap();
        assert_eq!(PrecompiledGltfModel::albedo_count(&bytes), Some(0));
        assert_eq!(cooked.mesh.indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(cooked.sections.iter().map(|section| (section.first_index, section.index_count, section.material_slot)).collect::<Vec<_>>(),
            [(0, 3, 0), (3, 3, 1)]);
        assert_eq!(cooked.materials[0].base_color, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(cooked.materials[1].base_color, [0.0, 1.0, 0.0, 0.5]);
        assert!(cooked.materials[1].blend && cooked.materials[1].double_sided);
        assert!(!fixture.albedo(MOUNTED).exists());
    }

    #[test]
    fn rejects_external_resources_and_bad_geometry() {
        let buffer = triangle([0, 1, 2], Some("../outside.bin"), None);
        assert!(cook_glb_mesh(&buffer).err().unwrap().to_string().contains("external buffer URI"));
        let image = triangle([0, 1, 2], None, Some("../outside.png"));
        assert!(cook_glb_mesh_with_albedo(&image).err().unwrap().to_string().contains("external image URI"));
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

    #[test]
    fn web_static_mesh_applies_web_platform_compression_override() {
        let fixture = Fixture::new(false);
        let mut meta = AssetMeta::for_path(MOUNTED, ImporterKind::GltfMesh);
        let mut scene = scene();
        scene.entities[0].static_mesh_3d = Some(StaticMesh3D { model_guid: Some(meta.guid), model_path: MOUNTED.into() });
        meta.write(&fixture.root.join(MOUNTED)).unwrap();
        let off_bytes = fixture.collect(&scene).unwrap().models[MOUNTED].cooked.clone();

        meta.mesh = Some(me_asset::MeshImportSettings {
            compression: MeshCompression::Off,
            platform_overrides: me_asset::MeshPlatformCompression { web: Some(MeshCompression::Medium), ..Default::default() },
        });
        meta.write(&fixture.root.join(MOUNTED)).unwrap();
        let web_bytes = fixture.collect(&scene).unwrap().models[MOUNTED].cooked.clone();
        assert!(web_bytes.len() < off_bytes.len(), "expected Web compressed ({}) < Off ({})", web_bytes.len(), off_bytes.len());
        let decoded = decode_cooked_mesh_bytes(&web_bytes).unwrap();
        assert_eq!(decoded.vertices.len(), 3);
        assert_eq!(decoded.indices, [0, 1, 2]);
    }
}
