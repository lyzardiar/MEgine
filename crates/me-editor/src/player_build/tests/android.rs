use super::*;

#[test]
fn android_requires_a_valid_package_entry_in_the_output_folder() {
    let tmp = staging();
    let row = scene("scenes/Start.mscene.ron");
    let mut manifest = json!({"target":"android-apk","cargo_profile":"release","debuggable":false,
        "startup_scene":"scenes/Start.mscene.bin","startup_build_index":0,"scenes":[{"build_index":0,
        "guid":row.guid.to_string(),"source_path":row.path,"bundle_path":"scenes/Start.mscene.bin"}],
        "apk_file":"demo-release.apk","apk_bytes":8});
    let root = tmp.path();
    let verify = |manifest: &serde_json::Value| {
        fs::write(root.join("mengine-android-manifest.json"), manifest.to_string()).unwrap();
        package::verify(root, BuildTarget::AndroidApk, false, false, std::slice::from_ref(&row), &Default::default())
    };
    assert!(verify(&manifest).unwrap_err().contains("signing profile"));
    manifest["signing_kind"] = json!("debug");
    assert!(verify(&manifest).unwrap_err().contains("signing profile"));
    manifest["signing_kind"] = json!("release");
    assert!(verify(&manifest).is_err());
    let stub = b"PK\x03\x04test";
    fs::write(root.join("demo-release.apk"), stub).unwrap();
    use sha2::{Digest, Sha256};
    manifest["abis"] = json!(["arm64-v8a"]);
    manifest["signing_schemes"] = json!(["v1", "v2"]);
    manifest["assets"] = json!(["meproject.ron", "asset-index.ron", "build-manifest.ron", "ProjectSettings/AndroidSettings.ron", "scenes/Start.mscene.bin"]
        .map(|path| json!({"vfs_path":path,"bytes":1,"blake3":"x"})));
    manifest["native_libs"] = json!([{"abi":"arm64-v8a","apk_entry":"lib/arm64-v8a/libme_android_player.so",
        "bytes":1,"blake3":"x","min_pt_load_align":16384}]);
    manifest["apk_sha256"] = "incorrect".into();
    assert!(verify(&manifest).unwrap_err().contains("SHA-256"));
    manifest["apk_sha256"] = format!("{:x}", Sha256::digest(stub)).into();
    assert!(verify(&manifest).unwrap_err().contains("Invalid signed Android Player"));
    manifest["abis"] = json!(["x86_64"]);
    assert!(verify(&manifest).unwrap_err().contains("ARM64"));
    manifest["abis"] = json!(["arm64-v8a"]);
    manifest["assets"].as_array_mut().unwrap().pop();
    assert!(verify(&manifest).unwrap_err().contains("Missing APK scene"));
    manifest["apk_file"] = "../other.apk".into();
    assert!(verify(&manifest).is_err());
}
