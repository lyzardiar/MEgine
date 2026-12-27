use super::*;
use crate::{toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_build::{WebBuildError, run_with_bindings}};
use base64::{Engine, engine::general_purpose::STANDARD};
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, skinning_3d::{SerializedSkinnedMesh3D, StaticMesh3D}};
use serde_json::json;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const SKIN: &str = "assets/Models/Character.GLB";
const STATIC: &str = "assets/Models/Crate.glb";

struct Fixture {
    work: StagingDir,
    root: PathBuf,
    scene: SceneAsset,
}

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/web-skinned-cli-tests");
        fs::create_dir_all(&base).unwrap();
        let work = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = work.path().join("project");
        fs::create_dir_all(root.join("assets/Models")).unwrap();
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        let (model, bin) = model();
        fs::write(root.join(SKIN), glb(&model, &bin)).unwrap();
        let skin_meta = AssetMeta::for_path(SKIN, ImporterKind::GltfMesh);
        skin_meta.write(&root.join(SKIN)).unwrap();
        let mut scene: SceneAsset = ron::from_str(r#"(schema_version:57,name:"Models",entities:[(
            stable_id:1,name:"Character",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)
        )])"#).unwrap();
        scene.schema_version = SCENE_SCHEMA_VERSION;
        scene.entities[0].skinned_mesh_3d = Some(SerializedSkinnedMesh3D {
            enabled: true, model_guid: Some(skin_meta.guid), model_path: "assets/Models/old.glb".into(), clip_name: "Bend".into(),
            ..Default::default()
        });
        Self { work, root, scene }
    }

    fn collect(&self) -> Result<SkinnedMeshes, String> {
        SkinnedMeshes::collect(&self.root, [(Path::new(SCENE), &self.scene)])
    }

    fn args(&self, output: &Path) -> Vec<String> {
        vec![self.root.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--single-js".into(),
            "--debug".into(), "--out".into(), output.to_string_lossy().into_owned()]
    }

    fn save(&self) {
        me_scene::save_scene_ron(&self.root.join(SCENE), &self.scene).unwrap();
        AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&self.root.join(SCENE)).unwrap();
    }
}

fn model() -> (Value, Vec<u8>) {
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut push = |bytes: &[u8]| {
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
        bin.extend(bytes);
        bin.resize(bin.len().next_multiple_of(4), 0);
    };
    let floats = |values: &[f32]| values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>();
    push(&floats(&[0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0,0.0]));
    push(&[0,0,0,0,0,0,0,0,0,0,0,0]);
    push(&floats(&[1.0,0.0,0.0,0.0].repeat(3)));
    push(&[0,1,2]);
    push(&floats(&[0.0,1.0]));
    push(&floats(&[0.0,0.0,0.0,0.0,1.0,0.0]));
    push(&floats(&[0.0,0.0,1.0,0.0,0.0,1.0]));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255])))
        .write_to(&mut png, image::ImageFormat::Png).unwrap();
    push(png.get_ref());
    let document = json!({
        "asset": {"version":"2.0"},
        "buffers": [{"byteLength":bin.len()}], "bufferViews":views,
        "accessors": [
            {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
            {"bufferView":3,"componentType":5121,"count":3,"type":"SCALAR"},
            {"bufferView":4,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":5,"componentType":5126,"count":2,"type":"VEC3"},
            {"bufferView":6,"componentType":5126,"count":3,"type":"VEC2"}
        ],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2,"TEXCOORD_0":6},"indices":3,"material":0}]}],
        "nodes":[{"mesh":0,"skin":0},{"name":"Bone"}],
        "skins":[{"joints":[1],"skeleton":1}],
        "animations":[{"name":"Bend","samplers":[{"input":4,"output":5,"interpolation":"LINEAR"}],
            "channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}],
        "images":[{"bufferView":7,"mimeType":"image/png"}], "textures":[{"source":0}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
        "scenes":[{"nodes":[0,1]}], "scene":0
    });
    (document, bin)
}

fn glb(model: &Value, bin: &[u8]) -> Vec<u8> {
    let mut json = serde_json::to_vec(model).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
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

fn embedded(module: &str, path: &str) -> Vec<u8> {
    let marker = format!("[{},[", serde_json::to_string(path).unwrap());
    let line = module.lines().find(|line| line.starts_with(&marker)).unwrap();
    let row: Value = serde_json::from_str(line.strip_suffix(',').unwrap()).unwrap();
    let bytes = STANDARD.decode(row[1][1].as_str().unwrap()).unwrap();
    if !row[1][0].as_bool().unwrap() { return bytes; }
    let mut result = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_end(&mut result).unwrap();
    result
}

#[test]
fn embeds_mounted_skin_clip_and_texture_once_without_disabling_static_mesh_cache() {
    let mut fixture = Fixture::new();
    let mut duplicate = fixture.scene.entities[0].clone();
    duplicate.stable_id = 2;
    let reference = duplicate.skinned_mesh_3d.as_mut().unwrap();
    reference.model_guid = None;
    reference.model_path = SKIN.into();
    reference.enabled = false;
    fixture.scene.entities.push(duplicate);
    let mut static_row = fixture.scene.entities[0].clone();
    static_row.stable_id = 3;
    static_row.skinned_mesh_3d = None;
    static_row.static_mesh_3d = Some(StaticMesh3D { model_path: STATIC.into(), ..Default::default() });
    fixture.scene.entities.push(static_row);
    let (mut doc, bin) = model();
    doc["nodes"][0].as_object_mut().unwrap().remove("skin");
    doc["skins"] = json!([]);
    fs::write(fixture.root.join(STATIC), glb(&doc, &bin)).unwrap();
    fixture.save();

    let output = fixture.work.path().join("play.mjs");
    run_with_bindings(&fixture.args(&output), |_| Ok(|stage: &Path| {
        fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
    })).unwrap();
    let header = me_project::web_bundle::inspect(&output).unwrap();
    let manifest_text: String = serde_json::from_str(&header.manifest_literal).unwrap();
    let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
    let module = fs::read_to_string(output).unwrap();
    let sidecar = format!("{SKIN}.meta");
    let files = manifest["files"].as_array().unwrap();
    let mount = std::sync::Arc::new(me_platform::MemoryMount::new());
    for path in [SKIN, sidecar.as_str()] {
        let rows: Vec<_> = files.iter().filter(|row| row["path"] == path).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["required"], true);
        assert_eq!(rows[0]["vfs"], true);
        let encoded = embedded(&module, path);
        assert_eq!(encoded, fs::read(fixture.root.join(path)).unwrap());
        mount.insert(path, encoded).unwrap();
    }
    assert!(!files.iter().any(|row| row["path"] == STATIC));
    let cache = embedded(&module, &format!("Library/Cache/web_mesh/{STATIC}.mcook"));
    assert!(me_asset::decode_cooked_mesh_bytes(&cache).is_ok());
    let mut vfs = me_platform::Vfs::new();
    vfs.mount(0, mount);
    let index = ModelAssetIndex::from_vfs(&vfs, &vfs.list_paths().unwrap()).unwrap();
    let reference = fixture.scene.entities[0].skinned_mesh_3d.as_ref().unwrap();
    let source = index.resolve(reference.model_guid, &reference.model_path).unwrap();
    let cooked = cook_glb_model_bytes(&vfs.read_shared_bytes(&source.relative).unwrap(), 0).unwrap();
    assert_eq!(cooked.skin.unwrap().unwrap().clips[0].name, "Bend");
    assert_eq!(cooked.material.albedo.unwrap().decode().unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
}

#[test]
fn rejects_external_resources_unsupported_features_and_missing_skin_or_clip_before_compiling() {
    let mut fixture = Fixture::new();
    let (document, bin) = model();
    let output = fixture.work.path().join("play.mjs");
    let external_buffer = |doc: &mut Value| doc["buffers"][0]["uri"] = json!("model.bin");
    let external_image = |doc: &mut Value| doc["images"][0] = json!({"uri":"albedo.png"});
    let required_extension = |doc: &mut Value| doc["extensionsRequired"] = json!(["KHR_texture_transform"]);
    let morph = |doc: &mut Value| doc["meshes"][0]["primitives"][0]["targets"] = json!([{"POSITION":0}]);
    let cases: [(fn(&mut Value), &str); 4] = [
        (external_buffer, "external buffer URI"), (external_image, "external image URI"),
        (required_extension, "unsupported required glTF extension"), (morph, "morph targets"),
    ];
    fixture.save();
    for (change, diagnostic) in cases {
        let mut doc = document.clone();
        change(&mut doc);
        fs::write(fixture.root.join(SKIN), glb(&doc, &bin)).unwrap();
        let error = run_with_bindings::<fn(&Path) -> Result<(), WebBuildError>>(&fixture.args(&output), |_| panic!("compiled invalid model"))
            .unwrap_err();
        assert_eq!(error.code, "SkinnedMeshPreflightFailed");
        assert!(error.to_string().contains(diagnostic), "{error}");
        assert!(error.to_string().contains("entity 1 (Character)"), "{error}");
        assert!(!output.exists());
    }
    fs::write(fixture.root.join(SKIN), glb(&document, &bin)).unwrap();
    let reference = fixture.scene.entities[0].skinned_mesh_3d.as_mut().unwrap();
    reference.skin_index = 1;
    assert!(fixture.collect().err().unwrap().contains("skin index does not exist"));
    let reference = fixture.scene.entities[0].skinned_mesh_3d.as_mut().unwrap();
    reference.skin_index = 0;
    reference.clip_name = "Absent".into();
    assert!(fixture.collect().err().unwrap().contains("missing clip"));
}

#[test]
fn accepts_path_only_without_meta_and_detects_changed_sidecar() {
    let mut fixture = Fixture::new();
    let pack = fixture.collect().unwrap();
    let stage = fixture.work.path().join("stage");
    fs::create_dir(&stage).unwrap();
    let sidecar = AssetMeta::sidecar_path(&fixture.root.join(SKIN));
    fs::remove_file(sidecar).unwrap();
    assert!(pack.stage(&fixture.root, &stage).unwrap_err().contains("changed after preflight"));
    assert!(fixture.collect().is_err());
    let reference = fixture.scene.entities[0].skinned_mesh_3d.as_mut().unwrap();
    reference.model_guid = None;
    reference.model_path = SKIN.into();
    fixture.collect().unwrap().stage(&fixture.root, &stage).unwrap();
    assert!(stage.join(SKIN).is_file());
    assert!(!stage.join(format!("{SKIN}.meta")).exists());
}
