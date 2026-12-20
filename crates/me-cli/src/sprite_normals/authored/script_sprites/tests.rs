use super::*;
use crate::{package_scenes::PackageScenes, sprite_normals::SpritePayload};
use me_asset::{AssetMeta, ImporterKind, SpriteKey, SpriteMode};
use serde_json::json;
use std::fs;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const ICON: &str = "assets/textures/雪.png";

fn stage() -> me_project::StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E541");
    fs::create_dir_all(&root).unwrap();
    me_project::StagingDir::new(&root.canonicalize().unwrap()).unwrap()
}

fn sprite(root: &Path, relative: &str) -> SpriteKey {
    let file = root.join(relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 100, 0, 255])).save(&file).unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice_id = meta.sprite.add_slice("Icon".into(), [0, 0, 2, 2]).unwrap();
    meta.write(&file).unwrap();
    SpriteKey { guid: meta.guid, slice_id }
}

#[test]
fn windows_payload_cooks_script_sprites_without_scene_references() {
    let temp = stage();
    let root = temp.path().join("project");
    let output = temp.path().join("package");
    let key = sprite(&root, ICON);
    sprite(&root, "assets/unused.png");
    let scene: me_scene::SceneAsset = ron::from_str(&format!(r#"(schema_version: {}, name: "Main", entities: [])"#,
        me_scene::SCENE_SCHEMA_VERSION)).unwrap();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&root.join(SCENE)).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE), format!(r#"(name: "ScriptSprites", engine_version: "2.0.0-alpha.0", startup_scene: {SCENE:?})"#)).unwrap();
    let entry = json!({"spritePath": ICON, "spriteGuid": key.guid.to_string(), "spriteSliceId": key.slice_id});
    fs::create_dir_all(root.join("ProjectSettings")).unwrap();
    fs::write(root.join(SETTINGS), json!({"schemaVersion":1,"sprites":[entry,entry]}).to_string()).unwrap();
    let scenes = PackageScenes::read(&root, true).unwrap();
    let (summary, payload) = SpritePayload::cook_for_windows(&root, &scenes).unwrap();
    assert_eq!(payload.authored.keys, std::collections::BTreeSet::from([key]));
    payload.stage(&root, &output, &summary).unwrap();
    let index = SpriteAssetIndex::scan(&output).unwrap();
    let packed = index.resolve(Some(key.guid), ICON).unwrap();
    assert_eq!(packed.meta.sprite.region(packed.dimensions().unwrap(), key.slice_id).unwrap().rect_px, [0, 0, 2, 2]);
    assert!(!output.join(SETTINGS).exists());
    assert!(!output.join("assets/unused.png").exists());
}

#[test]
fn optional_script_sprites_reject_unsafe_conflicting_missing_and_oversized_inputs() {
    let temp = stage();
    let root = temp.path();
    let key = sprite(root, ICON);
    let other = sprite(root, "assets/other.png");
    let index = SpriteAssetIndex::scan(root).unwrap();
    let check = || collect(root, &index, &mut AuthoredSprites::default());
    check().unwrap();
    fs::create_dir_all(root.join("ProjectSettings")).unwrap();
    for (path, guid, slice) in [
        ("assets/../textures/雪.png", key.guid, key.slice_id),
        ("assets/missing.png", key.guid, key.slice_id),
        (ICON, other.guid, key.slice_id),
        (ICON, key.guid, 99999),
    ] {
        fs::write(root.join(SETTINGS), json!({"schemaVersion":1,"sprites":[{
            "spritePath":path, "spriteGuid":guid.to_string(), "spriteSliceId":slice
        }]}).to_string()).unwrap();
        let error = check().unwrap_err();
        assert!(error.contains("sprites[0]"), "{error}");
    }
    fs::write(root.join(SETTINGS), r#"{"schemaVersion":2,"sprites":[]}"#).unwrap();
    assert!(check().unwrap_err().contains("schemaVersion"));
    File::create(root.join(SETTINGS)).unwrap().set_len(MAX_BYTES + 1).unwrap();
    assert!(check().unwrap_err().contains("exceeds"));
}

#[cfg(any(windows, unix))]
#[test]
fn script_sprites_reject_linked_settings() {
    let temp = stage();
    let root = temp.path();
    fs::create_dir_all(root.join("ProjectSettings")).unwrap();
    let alternate = root.join("other.json");
    fs::write(&alternate, r#"{"schemaVersion":1,"sprites":[]}"#).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&alternate, root.join(SETTINGS)) {
        if error.raw_os_error() == Some(1314) { return; } // Windows may require symlink privileges.
        panic!("{error}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&alternate, root.join(SETTINGS)).unwrap();
    let error = collect(root, &SpriteAssetIndex::default(), &mut AuthoredSprites::default()).unwrap_err();
    assert!(error.contains("InvalidPath"), "{error}");
}
