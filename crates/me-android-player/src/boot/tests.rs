use super::*;
use me_platform::MemoryMount;

const SCENE: &str = "assets/scenes/Main.mscene.bin";
const SCENE_BYTES: &[u8] = b"test scene bytes";
const COOKED: &str = "Library/Cache/fa/test.mcook";

fn fixture() -> (Arc<MemoryMount>, AndroidAssetIndex) {
    let mount = Arc::new(MemoryMount::new());
    let project = format!("(schema_version:1,name:\"APK\",engine_version:\"2.0.0-alpha.0\",startup_scene:\"{SCENE}\")");
    let guid = ron::to_string(&AssetGuid::from_hash(SCENE.as_bytes())).unwrap();
    let build = format!("(schema_version:1,target:\"android-apk\",build_id:\"test\",startup_scene:\"{SCENE}\",scenes:[(build_index:0,guid:{guid},short_name:\"Main\",source_path:\"assets/scenes/Main.mscene.ron\",bundle_path:\"{SCENE}\")])");
    let payload = [(PROJECT_FILE, project.as_bytes()), (BUILD_MANIFEST, build.as_bytes()),
        (ANDROID_SETTINGS, b"(schema_version:1,version_code:1)"), (FALLBACK_FONT, b"test font"),
        (SCENE, SCENE_BYTES), (COOKED, b"MECOOK2Rtest")];
    let files = payload.into_iter().map(|(path, bytes)| {
        mount.insert(path, bytes.to_vec()).unwrap();
        AndroidAssetEntry { vfs_path: path.into(), bytes: bytes.len() as u64, blake3: blake3::hash(bytes).to_hex().to_string() }
    }).collect();
    (mount, AndroidAssetIndex { schema_version: 1, startup_scene: SCENE.into(), files })
}

fn publish(mount: &MemoryMount, index: &AndroidAssetIndex) {
    mount.insert(ASSET_INDEX, ron::to_string(index).unwrap().into_bytes()).unwrap();
}

fn failure(mount: Arc<MemoryMount>, code: ErrorCode, path: &str) -> BootError {
    let Err(fault) = BootAssets::load(mount) else { panic!("expected boot failure at {path}"); };
    assert_eq!(fault.code, code);
    assert_eq!(fault.asset.as_deref(), Some(path));
    fault
}

#[test]
fn loads_index_and_exposes_only_verified_paths() {
    let (mount, index) = fixture();
    publish(&mount, &index);
    mount.insert("scripts/unlisted.js", b"unverified".to_vec()).unwrap();
    let boot = BootAssets::load(mount).unwrap();
    assert_eq!(boot.project.name, "APK");
    assert_eq!(boot.build_id, "test");
    assert_eq!(boot.vfs.read_bytes(SCENE).unwrap(), SCENE_BYTES);
    assert!(!boot.vfs.exists("scripts/unlisted.js"));
    assert_eq!(boot.vfs.list_paths().unwrap().len(), index.files.len());
}

#[test]
fn rejects_missing_malformed_and_duplicate_index() {
    let (mount, mut index) = fixture();
    failure(mount.clone(), ErrorCode::VfsMountFailed, ASSET_INDEX);
    mount.insert(ASSET_INDEX, b"(schema_version:".to_vec()).unwrap();
    failure(mount.clone(), ErrorCode::VfsMountFailed, ASSET_INDEX);
    index.files.push(AndroidAssetEntry { vfs_path: SCENE.into(), bytes: 0, blake3: "00".repeat(32) });
    publish(&mount, &index);
    assert!(failure(mount, ErrorCode::VfsMountFailed, ASSET_INDEX).message.contains("duplicate"));
}

#[test]
fn rejects_missing_payload_and_invalid_or_unindexed_startup() {
    let (mount, mut index) = fixture();
    index.startup_scene = "assets/scenes/None.mscene.bin".into();
    publish(&mount, &index);
    failure(mount.clone(), ErrorCode::AssetMissing, &index.startup_scene);
    index.files.push(AndroidAssetEntry { vfs_path: index.startup_scene.clone(), bytes: 0, blake3: "00".repeat(32) });
    publish(&mount, &index);
    failure(mount.clone(), ErrorCode::AssetMissing, &index.startup_scene);
    index.startup_scene = "../Main.mscene.bin".into();
    publish(&mount, &index);
    failure(mount, ErrorCode::VfsMountFailed, ASSET_INDEX);
}

#[test]
fn rejects_size_hash_and_cook_magic_tampering() {
    let (mount, mut index) = fixture();
    publish(&mount, &index);
    mount.insert(SCENE, b"short".to_vec()).unwrap();
    assert!(failure(mount.clone(), ErrorCode::AssetIntegrityMismatch, SCENE).message.contains("bytes"));
    let mut changed = SCENE_BYTES.to_vec();
    changed[0] ^= 1;
    mount.insert(SCENE, changed).unwrap();
    assert!(failure(mount.clone(), ErrorCode::AssetIntegrityMismatch, SCENE).message.contains("BLAKE3"));
    mount.insert(SCENE, SCENE_BYTES.to_vec()).unwrap();
    let data = b"MECOOK02test";
    let cooked = index.files.iter_mut().find(|entry| entry.vfs_path == COOKED).unwrap();
    cooked.blake3 = blake3::hash(data).to_hex().to_string();
    mount.insert(COOKED, data.to_vec()).unwrap();
    publish(&mount, &index);
    assert!(failure(mount, ErrorCode::AssetIntegrityMismatch, COOKED).message.contains("MECOOK2R"));
}
