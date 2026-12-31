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
fn frame_pacing_and_android_permissions_load_from_verified_apk_settings() {
    let (mount, mut index) = fixture();
    let android = b"(schema_version:1,version_code:1,permissions:[\"android.permission.CAMERA\"])";
    mount.insert(ANDROID_SETTINGS, android.to_vec()).unwrap();
    let settings = index.files.iter_mut().find(|entry| entry.vfs_path == ANDROID_SETTINGS).unwrap();
    *settings = AndroidAssetEntry { vfs_path: ANDROID_SETTINGS.into(), bytes: android.len() as u64, blake3: blake3::hash(android).to_hex().to_string() };
    let frame_pacing = b"(target_frame_rate:Some(30),vsync:false)";
    mount.insert(FRAME_PACING_PATH, frame_pacing.to_vec()).unwrap();
    publish(&mount, &index);
    assert_eq!(BootAssets::load(mount.clone()).unwrap().frame_pacing, ProjectFramePacing::default());
    index.files.push(AndroidAssetEntry { vfs_path: FRAME_PACING_PATH.into(), bytes: frame_pacing.len() as u64, blake3: blake3::hash(frame_pacing).to_hex().to_string() });
    publish(&mount, &index);
    let boot = BootAssets::load(mount).unwrap();
    assert_eq!(boot.permissions, ["android.permission.CAMERA"]);
    assert_eq!(boot.frame_pacing, ProjectFramePacing { target_frame_rate: Some(30), vsync: false, ..Default::default() });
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
fn accepts_multi_material_headers_only_for_static_models() {
    let model = format!("{}/model.mcook", me_project::web_bundle::STATIC_MESH_DIR);
    let bytes = b"MEBIN01\0GLTFMAT2data";
    let (mount, mut index) = fixture();
    mount.insert(&model, bytes.to_vec()).unwrap();
    index.files.push(AndroidAssetEntry { vfs_path: model.clone(), bytes: bytes.len() as u64, blake3: blake3::hash(bytes).to_hex().to_string() });
    publish(&mount, &index);
    BootAssets::load(mount.clone()).unwrap();
    mount.insert(&model, b"MEBIN01\0GLTFMAT2edit".to_vec()).unwrap();
    assert!(failure(mount.clone(), ErrorCode::AssetIntegrityMismatch, &model).message.contains("BLAKE3"));
    let invalid = b"MEBIN01\0BADMAGICdata";
    mount.insert(&model, invalid.to_vec()).unwrap();
    index.files.last_mut().unwrap().blake3 = blake3::hash(invalid).to_hex().to_string();
    publish(&mount, &index);
    assert!(failure(mount.clone(), ErrorCode::AssetIntegrityMismatch, &model).message.contains("GLTFMAT2"));
    index.files.pop();
    mount.insert(COOKED, bytes.to_vec()).unwrap();
    let entry = index.files.iter_mut().find(|entry| entry.vfs_path == COOKED).unwrap();
    entry.bytes = bytes.len() as u64;
    entry.blake3 = blake3::hash(bytes).to_hex().to_string();
    publish(&mount, &index);
    assert!(failure(mount, ErrorCode::AssetIntegrityMismatch, COOKED).message.contains("MECOOK2R"));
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

fn texture_catalog(duplicate: bool) -> (MeshTextureIndex, AssetGuid) {
    let (mount, mut index) = fixture();
    let path = "assets/moved.png";
    let meta = me_asset::AssetMeta::for_path(path, me_asset::ImporterKind::TextureColor);
    let bytes = ron::to_string(&meta).unwrap();
    let mut add = |name: &str, data: &[u8]| {
        mount.insert(name, data.to_vec()).unwrap();
        index.files.push(AndroidAssetEntry {
            vfs_path: name.into(), bytes: data.len() as u64, blake3: blake3::hash(data).to_hex().to_string(),
        });
    };
    add(path, b"packaged image");
    add("assets/moved.png.meta", bytes.as_bytes());
    if duplicate { add("assets/conflict.png.meta", bytes.as_bytes()); }
    mount.insert("assets/unlisted.png", b"unlisted".to_vec()).unwrap();
    publish(&mount, &index);
    let boot = BootAssets::load(mount).unwrap();
    let paths = boot.index.files.into_iter().map(|file| file.vfs_path).collect();
    (MeshTextureIndex::Pending(Arc::new(boot.vfs), paths), meta.guid)
}

fn add_textured_renderer(world: &mut me_ecs::World, guid: AssetGuid) -> me_ecs::Entity {
    use me_scene::{CanvasComponentEdit, MeshTextureRef, MeshTextureRefs, SceneOp, TransactionBatch, TransactionLog};
    let entity = world.spawn(me_ecs::LocalTransform::IDENTITY).id();
    let refs = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: Some(guid), path: "assets/old.png".into() }),
        normal: Some(MeshTextureRef { guid: None, path: "assets/moved.png".into() }),
        ..Default::default()
    };
    let edit = CanvasComponentEdit::MeshRenderer(Some(Default::default()), None, Some(refs));
    TransactionLog::new(16).apply(world, TransactionBatch {
        label: "Spawn textured mesh".into(),
        ops: vec![SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(edit) }],
    }).unwrap();
    entity
}

#[test]
fn apk_mesh_textures_are_lazy_and_support_late_renderers_and_scene_replacement() {
    let (mut catalog, guid) = texture_catalog(false);
    let mut world = me_ecs::World::new();
    assert!(catalog.for_world(&world).unwrap().is_none());
    assert!(matches!(&catalog, MeshTextureIndex::Pending(..)));
    let entity = add_textured_renderer(&mut world, guid);
    let index = catalog.for_world(&world).unwrap().unwrap();
    let refs = world.get::<me_scene::MeshTextureRefs>(entity).unwrap();
    for normal in [false, true] {
        let reference = refs.get(normal).unwrap();
        let source = index.resolve(reference.guid, &reference.path).unwrap();
        assert_eq!(source.path, "assets/moved.png");
        assert_eq!(source.bytes, b"packaged image");
    }
    assert!(index.resolve(None, "assets/unlisted.png").is_err());
    let missing = AssetGuid::from_hash(b"missing");
    assert!(index.resolve(Some(missing), "assets/moved.png").unwrap_err().contains("Missing mesh texture GUID"));
    let mut replacement = me_ecs::World::new();
    assert!(catalog.for_world(&replacement).unwrap().is_none());
    add_textured_renderer(&mut replacement, guid);
    assert!(catalog.for_world(&replacement).unwrap().is_some());
}

#[test]
fn apk_decal_only_scene_loads_the_mounted_texture_index() {
    let (mut catalog, _) = texture_catalog(false);
    let mut world = me_ecs::World::new();
    let entity = world.spawn(me_scene::DecalProjector::default()).id();
    assert!(catalog.for_world(&world).unwrap().is_none());

    world.get_mut::<me_scene::DecalProjector>(entity).unwrap().albedo_path = "assets/moved.png".into();
    let index = catalog.for_world(&world).unwrap().unwrap();
    assert_eq!(index.resolve(None, "assets/moved.png").unwrap().bytes, b"packaged image");
}

#[test]
fn apk_mesh_textures_reject_ambiguous_guid_even_for_exact_path() {
    let (mut catalog, guid) = texture_catalog(true);
    let mut world = me_ecs::World::new();
    add_textured_renderer(&mut world, guid);
    let index = catalog.for_world(&world).unwrap().unwrap();
    for id in [Some(guid), None] {
        assert!(index.resolve(id, "assets/moved.png").unwrap_err().contains("Duplicate mesh texture GUID"));
    }
}
