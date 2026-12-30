//! Opt-in Windows replay. Feed this the output of me-editor --verify-material-graph.
#![cfg(windows)]

use image::{Rgba, RgbaImage};
use me_asset::{AssetMeta, ImporterKind};
use me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH as ENVIRONMENT;
use me_scene::{MeshSurfaceShaderRef, MeshTextureRef, MeshTextureRefs, SCENE_SCHEMA_VERSION, SceneAsset};
use std::{collections::BTreeMap, fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};

const SHADER: &str = "assets/MaterialGraph.wgsl";
const SCENE: &str = "assets/Main.mscene.ron";

#[derive(serde::Deserialize)]
struct Manifest {
    player_binary: String,
    startup_scene: String,
    player_payload: BTreeMap<String, String>,
    mesh_texture_payload: BTreeMap<String, String>,
    #[serde(default)]
    native_asset_payload: BTreeMap<String, String>,
}

fn input(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).unwrap_or_else(|| panic!("Set {key}"))).canonicalize().unwrap()
}

fn run(cwd: &Path, command: &mut Command) {
    let output = command.current_dir(cwd).creation_flags(0x08000000).output().unwrap();
    println!("{command:?} -> {}", output.status);
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

fn digest(path: &Path) -> String {
    let hash = blake3::Hasher::new().update_reader(fs::File::open(path).unwrap()).unwrap().finalize().to_hex().to_string();
    println!("{hash}  {}", path.display());
    hash
}

fn texture(root: &Path, name: &str, kind: ImporterKind, srgb: bool, edge: [u8; 3], middle: [u8; 3]) -> MeshTextureRef {
    let path = format!("assets/{name}.png");
    let file = root.join(&path);
    // Time samples the red seam at startup and the green middle after half a second.
    RgbaImage::from_fn(64, 16, |x, _| {
        let [r, g, b] = if (16..56).contains(&x) { middle } else { edge };
        Rgba([r, g, b, 255])
    }).save(&file).unwrap();
    let mut meta = AssetMeta::for_path(&path, kind);
    meta.texture.srgb = srgb;
    meta.texture.generate_mips = false;
    meta.write(&file).unwrap();
    MeshTextureRef { guid: Some(meta.guid), path }
}

fn project(root: &Path, source: &Path, bind: bool) -> SceneAsset {
    fs::create_dir_all(root.join("assets")).unwrap();
    // Isolate the material change from the post-process glow on the background.
    let environment = root.join(ENVIRONMENT);
    fs::create_dir_all(environment.parent().unwrap()).unwrap();
    fs::write(&environment, "(bloom_enabled: false)").unwrap();
    AssetMeta::for_path(ENVIRONMENT, ImporterKind::Raw).write(&environment).unwrap();
    let shader = root.join(SHADER);
    fs::copy(source, &shader).unwrap();
    fs::copy(AssetMeta::sidecar_path(source), AssetMeta::sidecar_path(&shader)).unwrap();
    let meta = AssetMeta::read(&shader, SHADER, ImporterKind::Shader).unwrap();
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version:{SCENE_SCHEMA_VERSION},name:"Material Graph",entities:[
        (stable_id:1,name:"Camera",tag:"MainCamera",parent_id:None,translation:(0.0,0.0,3.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
            camera:Some((projection:Orthographic,orthographic_size:1.0,clear_flags:SolidColor,fov_y_degrees:60.0,near:0.1,far:20.0,clear_color:(0.02,0.02,0.02,1.0),active:true))),
        (stable_id:2,name:"Probe",tag:"",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.75,1.4,1.0),
            mesh:Some((mesh_id:5,base_color:(1.0,1.0,1.0,1.0),metallic:1.0,roughness:1.0,emissive:(1.0,1.0,1.0),shading_model:0,cast_shadows:0,
                receive_shadows:false,dynamic_occlusion:false,uv_tiling:(0.2,1.0),uv_offset:(0.02,0.0)))),
        (stable_id:3,name:"Key",tag:"",parent_id:None,translation:(0.0,0.0,3.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),
            dir_light:Some((color:(1.0,1.0,1.0),intensity:1.0,cast_shadows:false))),
    ])"#)).unwrap();
    let mesh = &mut scene.entities[1];
    mesh.mesh_textures = Some(MeshTextureRefs {
        base: Some(texture(root, "Albedo", ImporterKind::TextureColor, true, [224, 3, 2], [2, 224, 3])),
        normal: Some(texture(root, "Normal", ImporterKind::TextureNormal, false, [128, 128, 255], [139, 122, 255])),
        orm: Some(texture(root, "Orm", ImporterKind::TextureColor, false, [255, 180, 8], [232, 150, 18])),
        emission: Some(texture(root, "Emissive", ImporterKind::TextureColor, true, [234, 2, 1], [1, 234, 2])),
    });
    mesh.mesh_surface_shader = bind.then(|| MeshSurfaceShaderRef { guid: Some(meta.guid), path: SHADER.into() });
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    let scene_meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
    scene_meta.write(&root.join(SCENE)).unwrap();
    let manifest = me_project::ProjectManifest {
        schema_version: 1, name: scene.name.clone(), engine_version: env!("CARGO_PKG_VERSION").into(), engine_build: None, template: None,
        startup_scene: SCENE.into(), script_entry: String::new(),
        scenes: Some(vec![me_project::ProjectSceneEntry { guid: scene_meta.guid, path: SCENE.into(), enabled: true }]),
    };
    me_project::atomic_ron(&root.join(me_project::PROJECT_FILE), &manifest, false).unwrap();
    scene
}

fn verify_package(root: &Path, package: &Path, authored: &SceneAsset, source: &Path) {
    let manifest: Manifest = ron::from_str(&fs::read_to_string(package.join("build-manifest.ron")).unwrap()).unwrap();
    assert_eq!(manifest.player_binary, "me-player.exe");
    assert_eq!(manifest.startup_scene, "assets/Main.mscene.bin");
    assert_eq!(manifest.mesh_texture_payload.len(), 8);
    for (path, hash) in &manifest.player_payload {
        assert_eq!(&digest(&package.join(path)), hash);
    }
    assert!(manifest.player_payload.contains_key(&manifest.player_binary));
    for item in [ENVIRONMENT.to_owned(), format!("{ENVIRONMENT}.meta")] {
        let hash = &manifest.native_asset_payload[&item];
        assert_eq!(&digest(&root.join(&item)), hash);
        assert_eq!(&digest(&package.join(&item)), hash);
    }
    assert!(!me_project::ProjectEnvironmentSettings::load(package).unwrap().bloom_enabled);
    let scene_file = package.join(&manifest.startup_scene);
    let scene = me_scene::load_scene_bin(&scene_file).unwrap();
    let mesh = scene.entities.iter().find(|row| row.stable_id == 2).unwrap();
    assert_eq!(mesh.mesh_textures, authored.entities[1].mesh_textures);
    assert_eq!(mesh.mesh_surface_shader, authored.entities[1].mesh_surface_shader);
    digest(&scene_file);
    let maps = mesh.mesh_textures.as_ref().unwrap();
    for map in [&maps.base, &maps.normal, &maps.orm, &maps.emission] {
        let path = &map.as_ref().unwrap().path;
        for item in [path.clone(), format!("{path}.meta")] {
            let hash = &manifest.mesh_texture_payload[&item];
            assert_eq!(&digest(&root.join(&item)), hash);
            assert_eq!(&digest(&package.join(&item)), hash);
        }
    }
    let shader = package.join(SHADER);
    let sidecar = AssetMeta::sidecar_path(&shader);
    if mesh.mesh_surface_shader.is_some() {
        let meta = AssetMeta::read(source, SHADER, ImporterKind::Shader).unwrap();
        assert_eq!(manifest.native_asset_payload[SHADER], digest(source));
        assert_eq!(manifest.native_asset_payload[SHADER], digest(&shader));
        assert_eq!(fs::read(&sidecar).unwrap(), meta.encode_bin().unwrap());
        assert_eq!(manifest.native_asset_payload[&format!("{SHADER}.meta")], digest(&sidecar));
    } else {
        assert!(!manifest.native_asset_payload.contains_key(SHADER));
        assert!(!manifest.native_asset_payload.contains_key(&format!("{SHADER}.meta")));
        assert!(!shader.try_exists().unwrap() && !sidecar.try_exists().unwrap());
    }
}

fn capture(package: &Path, cwd: &Path, png: &Path, frames: &str, channel: usize) -> RgbaImage {
    run(cwd, Command::new(package.join("me-player.exe")).env_remove("ME_AUDIO_UE_REPORT").arg("--project").arg(package)
        .args(["--width", "320", "--height", "180", "--frames", frames, "--headless-capture"]).arg(png));
    let image = image::open(png).unwrap().into_rgba8();
    assert_eq!(image.dimensions(), (320, 180));
    let center = image::imageops::crop_imm(&image, 144, 78, 32, 24).to_image();
    let hits = center.pixels().filter(|p| p[channel] >= 64 && p[channel].saturating_sub(p[1 - channel].max(p[2])) >= 32).count();
    assert!(hits * 10 >= 9 * 32 * 24, "{}: expected channel {channel}, got {hits}/768, center {:?}", png.display(), image.get_pixel(160, 90));
    image
}

#[test]
#[ignore = "requires an Editor material graph replay, Windows Player, CRT and GPU"]
fn saved_material_graph_drives_packaged_player() {
    let replay = input("MENGINE_QA_GRAPH_REPLAY");
    let player = input("MENGINE_QA_PLAYER");
    let runtime = input("MENGINE_QA_RUNTIME");
    let report: serde_json::Value = serde_json::from_slice(&fs::read(replay.join("summary.json")).unwrap()).unwrap();
    assert_eq!(report["passed"], true);
    let [(source, guid), (compact, compact_guid)] = [[1280, 800], [820, 520]].map(|[w, h]| {
        let window = report["windows"].as_array().unwrap().iter().find(|entry| entry["size"] == serde_json::json!([w, h])).unwrap();
        let v2 = &window["v2"];
        assert_eq!(v2["passed"], true);
        assert_eq!(v2["asset"]["path"], SHADER);
        let source = replay.join(format!("{w}x{h}/v2")).join(SHADER);
        let meta = AssetMeta::read(&source, SHADER, ImporterKind::Shader).unwrap();
        assert_eq!(meta.importer, ImporterKind::Shader);
        assert!(!meta.guid.is_zero());
        assert_eq!(v2["asset"]["guid"], meta.guid.to_string());
        (source, meta.guid)
    });
    assert_ne!(guid, compact_guid);
    assert_eq!(digest(&source), digest(&compact));
    let output = replay.join(format!("package-{}", me_project::unique_id().unwrap()));
    fs::create_dir(&output).unwrap();
    println!("Package frames: {}", output.display());
    let work = me_project::StagingDir::new(&output).unwrap();
    let cwd = work.path().join("empty");
    fs::create_dir(&cwd).unwrap();
    let cli = || Command::new(env!("CARGO_BIN_EXE_me-cli"));
    let player_hash = digest(&player);
    for (name, bind) in [("graph", true), ("builtin", false)] {
        let root = work.path().join("author");
        let package = work.path().join(name);
        let scene = project(&root, &source, bind);
        run(&cwd, cli().arg("validate").arg(&root));
        run(&cwd, cli().arg("build").arg(&root).args(["--target", "windows", "--out"]).arg(&package).arg("--player").arg(&player).arg("--runtime").arg(&runtime));
        assert_eq!(digest(&package.join("me-player.exe")), player_hash);
        fs::copy(package.join("build-manifest.ron"), output.join(format!("{name}-manifest.ron"))).unwrap();
        verify_package(&root, &package, &scene, &source);
        fs::rename(&root, work.path().join(format!("{name}-source"))).unwrap();
        let first = capture(&package, &cwd, &output.join(format!("{name}-1.png")), "1", 0);
        let last = capture(&package, &cwd, &output.join(format!("{name}-30.png")), "30", usize::from(bind));
        let mut checked = 0;
        let mut changed = 0;
        for (x, y, a) in first.enumerate_pixels() {
            if bind && (8..312).contains(&x) && (8..172).contains(&y) { continue; }
            let b = last.get_pixel(x, y);
            checked += 1;
            changed += usize::from((0..3).any(|c| a[c].abs_diff(b[c]) > 3));
        }
        assert!(changed * 200 <= checked, "{name} changed at {changed}/{checked} control pixels");
    }
    let stage = work.path().to_owned();
    drop(work);
    assert!(!stage.try_exists().unwrap(), "Package replay left a staging directory at {}", stage.display());
}
