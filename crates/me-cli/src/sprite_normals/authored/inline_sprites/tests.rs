use super::*;
use crate::{package_scenes::PackageScenes, sprite_normals::{Collection, SpritePayload}};
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteMode};
use me_base::AssetGuid;
use me_scene::{PrefabAsset, SCENE_SCHEMA_VERSION, SceneAsset, save_scene_ron};
use std::fs;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const DISABLED: &str = "assets/scenes/Disabled.mscene.ron";
const PREFAB: &str = "assets/Badge.prefab.ron";
const ATLAS: &str = "assets/Inline.spriteatlas.ron";
const COIN: &str = "assets/Coin.png";
const OLD_COIN: &str = "assets/OldCoin.png";
const BADGE: &str = "assets/Badge.png";

fn stage() -> me_project::StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_52b0e6d7");
    fs::create_dir_all(&root).unwrap();
    me_project::StagingDir::new(&root.canonicalize().unwrap()).unwrap()
}

fn write_sprite(root: &Path, path: &str) -> SpriteKey {
    let path_on_disk = root.join(path);
    fs::create_dir_all(path_on_disk.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([0, 224, 255, 255])).save(&path_on_disk).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice_id = meta.sprite.add_slice("Icon".into(), [1, 0, 2, 2]).unwrap();
    meta.write(&path_on_disk).unwrap();
    SpriteKey { guid: meta.guid, slice_id }
}

fn binding(key: &str, guid: Option<AssetGuid>, path: &str, slice_id: u32) -> me_scene::InlineSpriteBinding {
    me_scene::InlineSpriteBinding { key: key.into(), sprite: me_scene::InlineSpriteRef { guid, path: path.into(), slice_id }, ..Default::default() }
}

fn document(id: u64, name: &str, bindings: Vec<me_scene::InlineSpriteBinding>) -> SceneAsset {
    let mut scene: SceneAsset = ron::from_str(&format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "Inline", entities: [(
        stable_id: {id}, name: {name:?}, tag: "", parent_id: None, active: false,
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
    )])"#)).unwrap();
    scene.entities[0].ui_text = Some(me_scene::UiText { text: "A future translation uses icons".into(), inline_sprites_enabled: true, inline_sprite_bindings: bindings, ..Default::default() });
    scene
}

fn write_scene(root: &Path, path: &str, scene: &SceneAsset) -> AssetGuid {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    save_scene_ron(&file, scene).unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::Scene);
    meta.write(&file).unwrap();
    meta.guid
}

#[test]
fn canvas_sprite_swap_cook_includes_dormant_source_slices() {
    use me_scene::{CanvasSpriteRef, SelectableTransition, UiButton};
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_3036e1d3");
    fs::create_dir_all(&artifacts).unwrap();
    let temp = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let project = temp.path().join("project");
    let output = temp.path().join("package");
    let button = write_sprite(&project, COIN);
    let off = write_sprite(&project, OLD_COIN);
    let on = write_sprite(&project, BADGE);
    let mut scene = document(1, "InactiveControl", Vec::new());
    let row = &mut scene.entities[0];
    row.ui_text = None;
    row.ui_button = Some(UiButton::default());
    let control = row.ui_button.as_mut().unwrap();
    assert_eq!(control.transition, SelectableTransition::ColorTint);
    control.sprites.pressed = Some(CanvasSpriteRef { guid: Some(button.guid), path: OLD_COIN.into(), slice_id: button.slice_id });
    let toggle = row.ui_toggle.insert(Default::default());
    toggle.transition = SelectableTransition::SpriteSwap;
    toggle.sprites.disabled = Some(CanvasSpriteRef { guid: None, path: OLD_COIN.into(), slice_id: off.slice_id });
    toggle.on_sprites.focused = Some(CanvasSpriteRef { guid: Some(on.guid), path: String::new(), slice_id: on.slice_id });
    toggle.on_sprites.pressed = Some(CanvasSpriteRef { guid: Some(on.guid), path: BADGE.into(), slice_id: 999 });
    write_scene(&project, SCENE, &scene);
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(name: "SpriteSwap", engine_version: "2.0.0-alpha.0", startup_scene: {SCENE:?})"#)).unwrap();

    let atlas = SpriteAtlas { entries: [button, off, on].into_iter().zip([COIN, OLD_COIN, BADGE]).map(|(key, path)| SpriteAtlasEntry::Sprite {
        guid: key.guid, path: path.into(), slice_id: key.slice_id,
    }).collect(), ..Default::default() };
    atlas.write(&project.join(ATLAS)).unwrap();
    AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas).write(&project.join(ATLAS)).unwrap();
    let scenes = PackageScenes::read(&project, true).unwrap();
    let (summary, payload) = SpritePayload::cook_for_windows(&project, &scenes).unwrap();
    assert_eq!(payload.authored.keys, [button, off, on].into_iter().collect());
    payload.stage(&project, &output, &summary).unwrap();
    let index = SpriteAssetIndex::scan(&output).unwrap();
    let catalog = SpriteAtlasCatalog::open(&output, &index).unwrap();
    for key in [button, off, on] {
        let (manifest, entry) = catalog.lookup(key).unwrap();
        assert_eq!(entry.source_size_px, [2, 2]);
        assert!(catalog.load_page(manifest, entry.page_index).is_ok());
        assert!(index.resolve(Some(key.guid), "").is_ok());
    }
}

#[test]
fn canvas_inline_sprite_cook_stages_atlas_metadata_and_source_closure() {
    let temp = stage();
    let project = temp.path().join("project");
    let output = temp.path().join("package");
    let coin = write_sprite(&project, COIN);
    let badge = write_sprite(&project, BADGE);
    assert_ne!(write_sprite(&project, OLD_COIN).guid, coin.guid);
    let main = document(17, "InactiveLabel", vec![binding("coin", Some(coin.guid), OLD_COIN, coin.slice_id), binding("alias", None, COIN, coin.slice_id)]);
    let main_guid = write_scene(&project, SCENE, &main);
    let disabled = document(18, "DisabledScene", vec![binding("bad", Some(coin.guid), COIN, 999)]);
    let disabled_guid = write_scene(&project, DISABLED, &disabled);
    let manifest = format!(r#"(name: "Inline", engine_version: "2.0.0-alpha.0", startup_scene: {SCENE:?}, scenes: Some([
        (guid: {}, path: {SCENE:?}, enabled: true), (guid: {}, path: {DISABLED:?}, enabled: false),
    ]))"#, ron::to_string(&main_guid).unwrap(), ron::to_string(&disabled_guid).unwrap());
    fs::write(project.join(me_project::PROJECT_FILE), manifest).unwrap();

    let prefab = document(29, "PrefabOnly", vec![binding("badge", Some(badge.guid), BADGE, badge.slice_id)]);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: prefab.name, entities: prefab.entities };
    fs::write(project.join(PREFAB), ron::to_string(&prefab).unwrap()).unwrap();
    AssetMeta::for_path(PREFAB, ImporterKind::Prefab).write(&project.join(PREFAB)).unwrap();

    let atlas = SpriteAtlas { entries: [coin, badge].into_iter().zip([COIN, BADGE]).map(|(key, path)| SpriteAtlasEntry::Sprite {
        guid: key.guid, path: path.into(), slice_id: key.slice_id,
    }).collect(), ..Default::default() };
    atlas.write(&project.join(ATLAS)).unwrap();
    let atlas_meta = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
    atlas_meta.write(&project.join(ATLAS)).unwrap();

    let scenes = PackageScenes::read(&project, true).unwrap();
    assert_eq!(scenes.iter().map(|(path, _)| path).collect::<Vec<_>>(), [Path::new(SCENE)]);
    let (summary, sprites) = SpritePayload::cook_for_windows(&project, &scenes).unwrap();
    assert_eq!(sprites.authored.keys.iter().copied().collect::<std::collections::BTreeSet<_>>(), [coin, badge].into_iter().collect());
    sprites.stage(&project, &output, &summary).unwrap();
    for path in [COIN, BADGE, ATLAS] {
        for input in [project.join(path), AssetMeta::sidecar_path(&project.join(path))] {
            assert_eq!(fs::read(output.join(input.strip_prefix(&project).unwrap())).unwrap(), fs::read(input).unwrap());
        }
    }
    assert!(!output.join(OLD_COIN).exists());
    assert!(!AssetMeta::sidecar_path(&output.join(OLD_COIN)).exists());
    let index = SpriteAssetIndex::scan(&output).unwrap();
    let catalog = SpriteAtlasCatalog::open(&output, &index).unwrap();
    for (key, path) in [(coin, OLD_COIN), (badge, BADGE)] {
        let (manifest, entry) = catalog.lookup(key).unwrap();
        assert_eq!(manifest.atlas_guid, atlas_meta.guid);
        assert_eq!(entry.source_size_px, [2, 2]);
        let page = catalog.load_page(manifest, entry.page_index).unwrap();
        let [x, y, _, _] = entry.content_rect_px;
        let offset = ((y * page.width + x) * 4) as usize;
        assert_eq!(&page.data[offset..offset + 4], &[0, 224, 255, 255]);
        let source = index.resolve(Some(key.guid), path).unwrap();
        assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), key.slice_id).unwrap().rect_px, [1, 0, 2, 2]);
        assert_eq!(image::open(&source.path).unwrap().to_rgba8().get_pixel(1, 0).0, [0, 224, 255, 255]);
    }
}

#[test]
fn canvas_inline_sprite_cook_reports_bad_slice_and_wrong_guid_at_the_author_slot() {
    let temp = stage();
    let project = temp.path();
    let coin = write_sprite(project, COIN);
    let index = SpriteAssetIndex::scan(project).unwrap();
    let path = Path::new(SCENE);
    for (guid, slice, expected) in [(coin.guid, 999, "missing slice ID 999"), (AssetGuid::from_hash(b"wrong GUID"), coin.slice_id, "identity conflict")] {
        let mut scene = document(17, "InactiveLabel", vec![binding("FutureCoin", Some(guid), COIN, slice)]);
        for target in [Collection::Legacy, Collection::Windows, Collection::Web] {
            let error = AuthoredSprites::collect(project, &index, path, [(path, &scene)], target).err().map(String::from).unwrap();
            for field in ["CanvasInlineSpriteInvalid", "entity 17 (InactiveLabel)", "key \"FutureCoin\"", &format!("slice {slice}"), expected] {
                assert!(error.contains(field), "{error}");
            }
        }
        scene.entities[0].ui_text.as_mut().unwrap().inline_sprites_enabled = false;
        assert!(AuthoredSprites::collect(project, &index, path, [(path, &scene)], Collection::Web).unwrap().keys.is_empty());
    }
}
