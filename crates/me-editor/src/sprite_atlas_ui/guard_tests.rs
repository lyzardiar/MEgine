use super::*;
use std::fs;

fn project() -> (me_project::StagingDir, EditorState) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/atlasguard-tests");
    fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (stage, state)
}

#[test]
fn atlas_guard_create_skips_existing_asset_and_orphan_and_selects_fresh_pair() {
    let (_stage, mut state) = project();
    let asset = state.assets_root.join("New Sprite Atlas.spriteatlas.ron");
    let orphan = AssetMeta::sidecar_path(&state.assets_root.join("New Sprite Atlas 2.spriteatlas.ron"));
    fs::write(&asset, b"existing").unwrap();
    fs::write(&orphan, b"reserved").unwrap();
    assert!(handle_command("AssetCreate_SpriteAtlas", &mut state));
    let selected = state.selected_asset.clone().unwrap();
    assert!(selected.ends_with("New Sprite Atlas 3.spriteatlas.ron"));
    let draft = state.sprite_atlas.as_ref().unwrap();
    assert_eq!(draft.path(), selected);
    assert_eq!(draft.author, SpriteAtlas::default());
    assert!(draft.can_apply());
    let meta = AssetMeta::read(&selected, &state.rel_path(&selected), ImporterKind::SpriteAtlas).unwrap();
    assert_eq!(meta.importer, ImporterKind::SpriteAtlas);
    assert!(!meta.guid.is_zero());
    let next = create_path(&state).unwrap();
    let next_meta = AssetMeta::read(&next, &state.rel_path(&next), ImporterKind::SpriteAtlas).unwrap();
    assert_ne!(meta.guid, next_meta.guid);
    assert_eq!(fs::read(&asset).unwrap(), b"existing");
    assert!(!AssetMeta::sidecar_path(&asset).exists());
    assert_eq!(fs::read(&orphan).unwrap(), b"reserved");
}

#[test]
fn atlas_guard_apply_detects_author_and_sidecar_changes_and_retries() {
    let (_stage, mut state) = project();
    assert!(handle_command("AssetCreate_SpriteAtlas", &mut state));
    let path = state.selected_asset.clone().unwrap();
    let meta = AssetMeta::sidecar_path(&path);
    let original = fs::read(&path).unwrap();
    let original_meta = fs::read(&meta).unwrap();
    state.numeric_draft = "4".into();
    assert!(commit_field(&mut state, "AtlasPadding"));
    for (file, restored) in [(&path, &original), (&meta, &original_meta)] {
        fs::write(file, b"externally changed").unwrap();
        assert!(!save(&mut state, false));
        assert_eq!(fs::read(file).unwrap(), b"externally changed");
        let draft = state.sprite_atlas.as_ref().unwrap();
        assert!(draft.dirty());
        assert_eq!(draft.author.padding_px, 4);
        assert_eq!(draft.original.as_ref(), Some(&original));
        assert_eq!(draft.original_meta.as_ref(), Some(&original_meta));
        fs::write(file, restored).unwrap();
    }
    assert!(save(&mut state, false));
    let written = fs::read(&path).unwrap();
    assert_eq!(ron::de::from_bytes::<SpriteAtlas>(&written).unwrap().padding_px, 4);
    let draft = state.sprite_atlas.as_ref().unwrap();
    assert_eq!(draft.original.as_ref(), Some(&written));
    assert!(!draft.dirty());
    assert_eq!(fs::read(&meta).unwrap(), original_meta);
}
