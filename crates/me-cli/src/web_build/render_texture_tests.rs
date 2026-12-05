use super::*;
use crate::{android_payload::AndroidPayload, build_cmd::{BuildError, build_project}, render_texture_pkg::validate_metadata, toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_cook};
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{CameraTargetTexture, SceneAsset, UiImage, save_scene_ron};
use std::path::Path;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const DISABLED: &str = "assets/scenes/Disabled.mscene.ron";
const SOURCE: &str = "assets/scenes/View.rendertexture.ron";
const DEAD: &str = "assets/scenes/Unused.rendertexture.ron";
const BODY: &str = "// preserve original formatting\n(schema_version: 1, name: \"View\", width: 16, height: 32)\n";

#[test]
fn render_texture_reachable_sidecars_and_hashes_are_shared_by_three_targets() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_b42ec80f");
    fs::create_dir_all(&base).unwrap();
    let fixture = me_project::StagingDir::new(&base).unwrap();
    let root = fixture.path().join("project");
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let root = root.canonicalize().unwrap();
    let write = |relative: &str, text: &str, importer| {
        let path = root.join(relative);
        fs::write(&path, text).unwrap();
        let meta = AssetMeta::for_path(relative, importer);
        meta.write(&path).unwrap();
        meta.guid
    };
    let guid = write(SOURCE, BODY, ImporterKind::RenderTexture);
    write(DEAD, &BODY.replace("\"View\"", "\"Unused\""), ImporterKind::RenderTexture);
    validate_metadata(&root).unwrap();
    assert!(!root.join("Library").exists());
    let sidecar = format!("{SOURCE}.meta");
    let meta_bytes = fs::read(root.join(&sidecar)).unwrap();

    let mut scene: SceneAsset = ron::from_str(r#"(schema_version:57, name:"RT pack", entities:[(
        stable_id:1, name:"RT", tag:"", parent_id:None, translation:(0.0,0.0,0.0), rotation:(0.0,0.0,0.0,1.0), scale:(1.0,1.0,1.0)
    )])"#).unwrap();
    scene.entities[0].camera_target_texture = Some(CameraTargetTexture { target_guid: Some(guid), target_path: "assets/Old.rendertexture.ron".into() });
    scene.entities[0].ui_image = Some(UiImage { render_texture_path: SOURCE.into(), ..Default::default() });
    save_scene_ron(&root.join(SCENE), &scene).unwrap();
    let active = AssetMeta::for_path(SCENE, ImporterKind::Scene);
    active.write(&root.join(SCENE)).unwrap();
    let disabled = write(DISABLED, "invalid disabled scene", ImporterKind::Scene);
    fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name:"RT",engine_version:"2.0.0-alpha.0",startup_scene:"{SCENE}",
        scenes:Some([(guid:{},path:"{SCENE}"),(guid:{},path:"{DISABLED}",enabled:false)]))"#,
        ron::to_string(&active.guid).unwrap(), ron::to_string(&disabled).unwrap())).unwrap();

    let desktop = fixture.path().join("windows");
    build_project(&root, &desktop, AudioMixerPack::preflight(&root).unwrap()).unwrap();
    let web = fixture.path().join("web");
    let args = vec![root.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--debug".into(), "--out".into(), web.to_string_lossy().into_owned()];
    run_with_bindings(&args, |_| Ok(|stage: &Path| {
        fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
    })).unwrap();
    let android = fixture.path().join("android/assets/mengine");
    fs::create_dir_all(&android).unwrap();
    let cache = web_cook::raw_cache_root(&root, "AndroidCache").unwrap();
    AndroidPayload::preflight(&root, None, None).unwrap().stage(&root, &android, cache).unwrap();

    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(web.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let index = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    for (relative, bytes) in [(SOURCE, BODY.as_bytes()), (sidecar.as_str(), meta_bytes.as_slice())] {
        let hash = blake3::hash(bytes).to_hex().to_string();
        for root in [&desktop, &web, &android] {
            assert_eq!(fs::read(root.join(relative)).unwrap(), bytes);
            assert!(!root.join(DEAD).exists());
            assert!(!root.join(format!("{DEAD}.meta")).exists());
        }
        let item = manifest["files"].as_array().unwrap().iter().find(|file| file["path"] == relative).unwrap();
        assert_eq!(item["blake3"], hash);
        assert_eq!(item["required"], true);
        assert_eq!(item["vfs"], true);
        assert!(index.contains(relative) && index.contains(&hash));
    }

    fs::write(root.join(SOURCE), BODY.replace("width: 16", "width: 0")).unwrap();
    assert_eq!(validate_metadata(&root).unwrap_err().code, "RenderTexturePreflightFailed");
    assert!(matches!(build_project(&root, &desktop, AudioMixerPack::preflight(&root).unwrap()),
        Err(BuildError::ScenePreflight(error)) if error.code == "RenderTexturePreflightFailed"));
    let error = run_with_bindings(&args, |_| -> Result<fn(&Path) -> Result<(), WebBuildError>, _> { panic!("preflight before compiling") }).unwrap_err();
    assert_eq!(error.exit, 3);
    let Err(error) = AndroidPayload::preflight(&root, None, None) else { panic!("Android accepted a broken reference"); };
    assert_eq!(error.exit, 3);
}
