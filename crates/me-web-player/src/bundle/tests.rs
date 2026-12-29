use super::*;
use me_platform::Vfs;

const STARTUP: &str = "assets/scenes/Main.mscene.bin";
const DEFERRED: &str = "assets/scenes/Second.mscene.bin";
const FONT: &str = "assets/Fonts/FA-中文.ttf";
const SIDECAR: &str = "assets/Fonts/FA-中文.ttf.meta";
const SETTINGS: &str = "ProjectSettings/FontSettings.ron";
const WASM_MODULE: &str = "pkg/me_web_player_bg.wasm";
const DATA: &[(&str, &[u8], bool, bool)] = &[
    (SETTINGS, b"font settings", true, true), (FONT, b"font bytes", true, true), (SIDECAR, b"font metadata", true, true),
    (STARTUP, b"main scene", true, true), (DEFERRED, b"next scene", false, true), (WASM_MODULE, b"wasm runtime", true, false),
];

fn manifest() -> WebManifest {
    let files: Vec<_> = DATA.iter().map(|&(path, bytes, required, vfs)| WebFileEntry {
        path: path.into(), bytes: bytes.len() as u64, blake3: blake3::hash(bytes).to_hex().to_string(), required, vfs,
    }).collect();
    let scenes = [(STARTUP, "Main", "11111111-1111-4111-8111-111111111111"), (DEFERRED, "Second", "22222222-2222-4222-8222-222222222222")]
        .into_iter().enumerate().map(|(index, (path, name, guid))| {
            let file = files.iter().find(|file| file.path == path).unwrap();
            WebSceneEntry { build_index: index as u32, guid: guid.into(), short_name: name.into(),
                source_path: format!("assets/scenes/{name}.mscene.ron"), bundle_path: path.into(), bytes: file.bytes, blake3: file.blake3.clone(), preload: Vec::new() }
        }).collect();
    WebManifest {
        schema_version: 1, project_name: "Font Acceptance".into(), engine_version: "2.0.0-alpha.0".into(),
        build_id: "web-wasm-debug-aabbccddeeff0011".into(), target: "web-wasm".into(), graphics_api: "webgpu".into(),
        startup_scene: STARTUP.into(), startup_build_index: Some(0), script_entry: None, total_bytes: files.iter().map(|file| file.bytes).sum(),
        required_bytes: files.iter().filter(|file| file.required).map(|file| file.bytes).sum(), scenes, files, font_payload: Default::default(), sprite_payload: Default::default(),
    }
}

#[test]
fn sprite_payload_requires_mounted_source_sidecar_and_cache() {
    let mut value = manifest();
    let parse = |value: &WebManifest| WebBundleBuilder::new(&serde_json::to_string(value).unwrap());
    assert!(parse(&value).is_ok());
    const SPRITE: &str = "assets/dot.png";
    const CACHE: &str = "Library/Cache/01/dot.ktx2";
    value.sprite_payload.insert(SPRITE.into(), CACHE.into());
    for path in [SPRITE, CACHE, "assets/dot.png.meta"] {
        assert!(parse(&value).is_err());
        value.files.push(WebFileEntry { path: path.into(), bytes: 1, blake3: "0".repeat(64), required: true, vfs: true });
        value.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        value.total_bytes += 1;
        value.required_bytes += 1;
    }
    assert!(parse(&value).is_ok());
    for path in [WASM_MODULE, "../path.ktx2", STARTUP] {
        value.sprite_payload.insert(SPRITE.into(), path.into());
        assert!(parse(&value).is_err());
    }
}

#[test]
fn font_payload_requires_a_matching_startup_file() {
    let mut value = manifest();
    let hash = value.file(STARTUP).unwrap().blake3.clone();
    value.font_payload.insert(STARTUP.into(), hash.clone());
    assert!(WebBundleBuilder::new(&serde_json::to_string(&value).unwrap()).is_ok());
    for name in ["fonts/missing.ttf", DEFERRED, STARTUP] {
        value.font_payload.clear();
        value.font_payload.insert(name.into(), if name == STARTUP { "0".repeat(64) } else { hash.clone() });
        assert!(WebBundleBuilder::new(&serde_json::to_string(&value).unwrap()).is_err(), "{name}");
    }
}

#[test]
fn scene_preload_names_unique_optional_vfs_cache_files() {
    const ENV: &str = "Library/Cache/web_project.environment.rgba16f";
    const MESH: &str = "Library/Cache/web_mesh/assets/Tree.mscene.mcook";
    const EMPTY_KEY: &str = "Library/Cache/web_mesh/.albedo";
    let mut value = manifest();
    let old = serde_json::to_string(&value).unwrap();
    assert!(!old.contains("\"preload\""));
    assert!(WebBundleBuilder::new(&old).is_ok());
    for path in [ENV, MESH, EMPTY_KEY] {
        value.files.push(WebFileEntry { path: path.into(), bytes: 1, blake3: "0".repeat(64), required: false, vfs: true });
        value.total_bytes += 1;
    }
    value.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    value.scenes[1].preload = vec![MESH.into(), ENV.into()];
    assert!(WebBundleBuilder::new(&serde_json::to_string(&value).unwrap()).is_ok());

    let valid = serde_json::to_value(&value).unwrap();
    for preload in [
        serde_json::json!([ENV, MESH]), serde_json::json!([MESH, MESH]), serde_json::json!([DEFERRED]),
        serde_json::json!(["Library/Cache/web_mesh/missing.albedo"]), serde_json::json!([EMPTY_KEY]),
        serde_json::json!([WASM_MODULE]), serde_json::json!(null), serde_json::json!(MESH),
    ] {
        let mut document = valid.clone();
        document["scenes"][1]["preload"] = preload;
        assert!(WebBundleBuilder::new(&document.to_string()).is_err(), "{document}");
    }

    value.scenes[0].preload = vec![MESH.into()];
    assert!(WebBundleBuilder::new(&serde_json::to_string(&value).unwrap()).is_err());
    value.scenes[0].preload.clear();
    value.files.iter_mut().find(|file| file.path == MESH).unwrap().required = true;
    value.required_bytes += 1;
    assert!(WebBundleBuilder::new(&serde_json::to_string(&value).unwrap()).is_err());
}

fn builder() -> WebBundleBuilder { WebBundleBuilder::new(&serde_json::to_string(&manifest()).unwrap()).unwrap() }

fn asset(path: &str) -> &'static [u8] { DATA.iter().find(|item| item.0 == path).unwrap().1 }

fn stage(builder: &mut WebBundleBuilder, path: &str) -> Result<(), BundleError> {
    let bytes = asset(path);
    builder.stage_file(path, bytes.to_vec(), bytes.len() as u64, blake3::hash(bytes).to_hex().as_str())
}

fn required_except(builder: &mut WebBundleBuilder, missing: &str) {
    for &(path, _, required, vfs) in DATA {
        if required && vfs && path != missing { stage(builder, path).unwrap(); }
    }
}

fn assert_error(error: &BundleError, code: &str, path: Option<&str>) {
    assert_eq!(error.error_code, code);
    assert_eq!(error.failed_asset.as_deref(), path);
    assert_eq!(error.error_detail.asset_path.as_deref(), path);
}

#[test]
fn missing_required_font_sidecar_and_settings_never_publish_partial_mount() {
    for path in [FONT, SIDECAR, SETTINGS] {
        let mut builder = builder();
        required_except(&mut builder, path);
        assert!(builder.mount.exists(STARTUP));
        assert!(!builder.mount.exists(path));
        let error = builder.finish().err().expect("a partial mount escaped");
        assert_error(&error, "AssetMissing", Some(path));
        println!("withheld {path}: {}", error.error_code);
    }
}

#[test]
fn unchanged_length_tampering_cannot_be_authorized_by_host_arguments() {
    let mut builder = builder();
    required_except(&mut builder, FONT);
    let original = asset(FONT);
    let mut tampered = original.to_vec();
    tampered[0] ^= 1;
    let forged = blake3::hash(&tampered).to_hex();
    let failure = builder.stage_file(FONT, tampered, original.len() as u64, forged.as_str()).unwrap_err();
    assert_error(&failure, "AssetIntegrityMismatch", Some(FONT));
    assert_eq!(failure.error_detail.expected_hash.as_deref(), Some(blake3::hash(original).to_hex().as_str()));
    assert_eq!(failure.error_detail.actual_hash.as_deref(), Some(forged.as_str()));
    assert_eq!(failure.error_detail.expected_bytes, failure.error_detail.actual_bytes);
    assert!(!builder.mount.exists(FONT));
    assert!(!builder.mount.exists(STARTUP));
    assert_eq!(stage(&mut builder, FONT).unwrap_err(), failure);
    assert_eq!(builder.finish().err(), Some(failure));
}

#[test]
fn byte_count_and_host_hints_are_both_checked_against_manifest() {
    for (deliver, hint) in [(b"different size".as_slice(), b"different size".as_slice()), (asset(FONT), b"host changed length".as_slice())] {
        let mut builder = builder();
        let failure = builder.stage_file(FONT, deliver.to_vec(), hint.len() as u64, blake3::hash(hint).to_hex().as_str()).unwrap_err();
        assert_error(&failure, "AssetIntegrityMismatch", Some(FONT));
        assert_eq!(failure.error_detail.expected_bytes, Some(asset(FONT).len() as u64));
        assert_eq!(failure.error_detail.actual_bytes, Some(deliver.len() as u64));
        assert!(builder.finish().is_err());
    }
}

#[test]
fn complete_bundle_and_deferred_assets_use_same_mount_without_host_modules() {
    let mut builder = builder();
    required_except(&mut builder, "");
    let wasm = asset(WASM_MODULE);
    verify_raw_blake3(wasm, blake3::hash(wasm).to_hex().as_str()).unwrap();
    let bundle = builder.finish().unwrap();
    let shared = Arc::clone(bundle.mount());
    let mut vfs = Vfs::new();
    vfs.mount(0, shared.clone());
    for path in [FONT, SIDECAR, SETTINGS, STARTUP] { assert_eq!(vfs.read_bytes(path).unwrap(), asset(path)); }
    assert!(!vfs.exists(WASM_MODULE));
    assert!(!vfs.exists(DEFERRED));

    let deferred = asset(DEFERRED);
    let hash = blake3::hash(deferred).to_hex();
    let bad = bundle.verify_and_mount_deferred_file(DEFERRED, vec![0; deferred.len()], deferred.len() as u64, hash.as_str()).unwrap_err();
    assert_error(&bad, "AssetIntegrityMismatch", Some(DEFERRED));
    assert!(!vfs.exists(DEFERRED));
    bundle.verify_and_mount_deferred_file(DEFERRED, deferred.to_vec(), deferred.len() as u64, hash.as_str()).unwrap();
    assert!(Arc::ptr_eq(&shared, bundle.mount()));
    assert_eq!(vfs.read_bytes(DEFERRED).unwrap(), deferred);
    let required = asset(STARTUP);
    assert!(bundle.verify_and_mount_deferred_file(STARTUP, required.to_vec(), required.len() as u64, blake3::hash(required).to_hex().as_str()).is_err());
    assert_eq!(vfs.read_bytes(STARTUP).unwrap(), required);
}

#[test]
fn preallocated_payload_is_mounted_without_copy_and_failed_replacement_keeps_it() {
    let mut builder = builder();
    required_except(&mut builder, STARTUP);
    let startup: Arc<[u8]> = asset(STARTUP).into();
    let hash = blake3::hash(&startup).to_hex();
    builder.stage_bytes(STARTUP, |file| verify_and_share(file, startup.clone(), Some(startup.len() as u64), hash.as_str())).unwrap();
    let bundle = builder.finish().unwrap();
    assert!(Arc::ptr_eq(&startup, &bundle.mount().read_shared_bytes(STARTUP).unwrap()));

    let deferred: Arc<[u8]> = asset(DEFERRED).into();
    let hash = blake3::hash(&deferred).to_hex();
    let len = Some(deferred.len() as u64);
    bundle.mount_deferred_bytes(DEFERRED, |file| verify_and_share(file, deferred.clone(), len, hash.as_str())).unwrap();
    let stamp = bundle.mount().stamp(DEFERRED).unwrap();
    let bad: Arc<[u8]> = vec![0; deferred.len()].into();
    let error = bundle.mount_deferred_bytes(DEFERRED, |file| verify_and_share(file, bad, len, hash.as_str())).unwrap_err();
    assert_error(&error, "AssetIntegrityMismatch", Some(DEFERRED));
    assert!(Arc::ptr_eq(&deferred, &bundle.mount().read_shared_bytes(DEFERRED).unwrap()));
    assert_eq!(stamp, bundle.mount().stamp(DEFERRED).unwrap());
}

#[test]
fn raw_modules_are_hash_checked_but_not_mountable() {
    let mut builder = builder();
    let raw = asset(WASM_MODULE);
    let hash = blake3::hash(raw).to_hex();
    let raw_error = verify_raw_blake3(b"wasm corrupt", hash.as_str()).unwrap_err();
    assert_error(&raw_error, "AssetIntegrityMismatch", None);
    assert_ne!(raw_error.error_detail.actual_hash, raw_error.error_detail.expected_hash);
    let stage_error = stage(&mut builder, WASM_MODULE).unwrap_err();
    assert_error(&stage_error, "AssetIntegrityMismatch", Some(WASM_MODULE));
    assert!(!builder.mount.exists(WASM_MODULE));
}

#[test]
fn manifest_rejects_path_aliases_on_any_platform() {
    for path in ["/asset", "C:/asset", "x/../asset", "./asset", "a//asset", "a\\asset", "a/asset/", "a/\x00.asset"] {
        let mut manifest = manifest();
        manifest.files[0].path = path.into();
        let error = WebBundleBuilder::new(&serde_json::to_string(&manifest).unwrap()).err().unwrap();
        assert_error(&error, "ManifestFetchFailed", Some(path));
    }
    let mut builder = builder();
    let path = "assets/Fonts//FA-中文.ttf";
    let error = builder.stage_file(path, Vec::new(), 0, "").unwrap_err();
    assert_error(&error, "AssetIntegrityMismatch", Some(path));
}

#[test]
fn manifest_rejects_unsorted_duplicate_invalid_hash_and_inconsistent_scene_entries() {
    let changes: [fn(&mut WebManifest); 9] = [
        |m: &mut WebManifest| m.files.swap(0, 1),
        |m: &mut WebManifest| m.files.insert(1, m.files[0].clone()),
        |m: &mut WebManifest| m.files[0].blake3.make_ascii_uppercase(),
        |m: &mut WebManifest| m.required_bytes += 1,
        |m: &mut WebManifest| m.files[0].bytes = u64::MAX,
        |m: &mut WebManifest| m.scenes[0].bytes += 1,
        |m: &mut WebManifest| m.scenes[1].build_index = 3,
        |m: &mut WebManifest| m.startup_build_index = None,
        |m: &mut WebManifest| m.schema_version = 2,
    ];
    for change in changes {
        let mut manifest = manifest();
        change(&mut manifest);
        let error = WebBundleBuilder::new(&serde_json::to_string(&manifest).unwrap()).err().unwrap();
        assert_eq!(error.error_code, "ManifestFetchFailed");
    }
}

#[test]
fn explicit_startup_override_can_be_outside_catalog() {
    let mut manifest = manifest();
    manifest.scenes.remove(0);
    manifest.scenes[0].build_index = 0;
    manifest.startup_build_index = None;
    let mut builder = WebBundleBuilder::new(&serde_json::to_string(&manifest).unwrap()).unwrap();
    required_except(&mut builder, "");
    assert_eq!(builder.finish().unwrap().manifest().startup_scene, STARTUP);
}

#[test]
fn a_stage_failure_cannot_be_hidden_by_finishing_a_complete_bundle() {
    let mut complete = builder();
    required_except(&mut complete, "");
    let unexpected = "assets/extra.ttf";
    let failure = complete.stage_file(unexpected, vec![1], 1, "").unwrap_err();
    assert_error(&failure, "AssetMissing", Some(unexpected));
    assert_eq!(complete.finish().err(), Some(failure));

    let mut builder = builder();
    required_except(&mut builder, "");
    let failure = stage(&mut builder, FONT).unwrap_err();
    assert_error(&failure, "AssetIntegrityMismatch", Some(FONT));
    assert_eq!(builder.finish().err(), Some(failure));
}

#[test]
fn invalid_host_count_discards_staging_and_preserves_failure() {
    let mut builder = builder();
    required_except(&mut builder, FONT);
    let bytes = asset(FONT);
    let error = builder.stage(FONT, bytes.to_vec(), None, blake3::hash(bytes).to_hex().as_str()).unwrap_err();
    assert_error(&error, "AssetIntegrityMismatch", Some(FONT));
    assert!(!builder.mount.exists(STARTUP));
    assert_eq!(stage(&mut builder, FONT).unwrap_err(), error);
    assert_eq!(builder.finish().err(), Some(error));
}
