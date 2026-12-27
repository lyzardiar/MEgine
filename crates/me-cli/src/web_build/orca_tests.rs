use super::*;
use crate::toolchain_check::{BINDINGS_JS, BINDINGS_WASM};
use me_asset::{AssetMeta, ImporterKind};
use me_project::{PROJECT_FILE, StagingDir};

const SCENE: &str = "scenes/Main.mscene";
const ALT: &str = "scenes/Alternate.mscene";
const SOURCE: &str = r#"{"version":2,"name":"Main","world":{"entities":[
    {"entity":1,"name":"View","components":{"Camera3D":{"fov_y_degrees":52}}},
    {"entity":2,"name":"Sky","components":{"EnvironmentLight":{"ambient_intensity":0.25}}}
]}}"#;

fn project() -> (StagingDir, PathBuf) {
    let work = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = work.path().join("project");
    fs::create_dir_all(root.join("scenes")).unwrap();
    fs::write(root.join(PROJECT_FILE), r#"(name:"Orca",engine_version:"2.0.0-alpha.0",startup_scene:"scenes/Main.mscene")"#).unwrap();
    for name in [SCENE, ALT] {
        let file = root.join(name);
        fs::write(&file, SOURCE).unwrap();
        AssetMeta::for_path(name, ImporterKind::Scene).write(&file).unwrap();
    }
    (work, root.canonicalize().unwrap())
}

#[test]
fn orca_scene_archive_and_environment_follow_the_web_startup_override() {
    let (work, root) = project();
    let output = work.path().join("output");
    let args = [root.to_str().unwrap(), "--target", "web-wasm", "--out", output.to_str().unwrap(), "--scene", ALT, "--debug"].map(String::from);
    run_with_bindings(&args, |_| Ok(|stage: &Path| {
        fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_WASM), b"\0asm\x01\0\0\0").map_err(WebBuildError::io)
    })).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(output.join("mengine-web-manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["startup_scene"], format!("{ALT}.bin"));
    assert_eq!(manifest["scenes"][0]["bundle_path"], format!("{SCENE}.bin"));
    for path in [SCENE, ALT] {
        assert_eq!(fs::read_to_string(output.join(path)).unwrap(), SOURCE);
        let bytes = fs::read(output.join(format!("{path}.bin.environment.json"))).unwrap();
        let env: me_render::SceneEnvironment = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(env.ambient_intensity, 0.25);
        for suffix in ["", ".meta", ".bin", ".bin.meta", ".bin.environment.json"] {
            let file = format!("{path}{suffix}");
            let entry = manifest["files"].as_array().unwrap().iter().find(|item| item["path"] == file).unwrap();
            assert_eq!(entry["vfs"], true);
            assert_eq!(entry["required"], path == ALT && suffix.starts_with(".bin"), "{file}");
        }
    }
}

#[test]
fn orca_web_validation_rejects_unsupported_components_and_android_keeps_its_archive_contract() {
    let (_work, root) = project();
    assert_eq!(ScenePlan::read_android(&root, None).err().unwrap().code, "SceneCorruptOrUnsupported");
    fs::write(root.join(SCENE), SOURCE.replace("Camera3D", "UnsupportedCamera")).unwrap();
    let error = ScenePlan::read(&root, None).err().unwrap();
    assert_eq!(error.code, "SceneCorruptOrUnsupported");
    assert!(error.message.contains("UnsupportedCamera") && error.message.contains("View"), "{error}");
}
