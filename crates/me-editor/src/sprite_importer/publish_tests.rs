use super::{SpriteImportDraft, apply_draft};
use crate::inspector_panel::tile_inspector_actions as tiles;
use crate::sprite_draft_leave::{command, reveal_asset};
use crate::state::{ActiveModal, EditorState, FocusPanel};
use me_asset::{AssetMeta, ImporterKind, SpriteKey, TileAsset};
use me_base::AssetGuid;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture() -> (me_project::StagingDir, EditorState) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/spriteguard-test");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.focus_panel = FocusPanel::Project;
    (stage, state)
}

fn tile(state: &EditorState, file: &str) -> PathBuf {
    let path = state.assets_root.join(file);
    let key = SpriteKey {
        guid: AssetGuid::from_hash(b"sheet"),
        slice_id: 0,
    };
    let sheet = state.assets_root.join("Sheet.png");
    if !sheet.exists() {
        image::RgbaImage::new(12, 8).save(&sheet).unwrap();
        let mut image = AssetMeta::for_path("assets/Sheet.png", ImporterKind::Sprite);
        image.guid = key.guid;
        image.write(&sheet).unwrap();
    }
    me_project::atomic_ron(&path, &TileAsset::new(key, "assets/Sheet.png"), false).unwrap();
    AssetMeta::for_path(file, ImporterKind::Tile)
        .write(&path)
        .unwrap();
    path
}

#[test]
fn sprite_guard_tile_conflict_defers_navigation_and_restores_draft_on_retry() {
    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let first = tile(&state, "A.tile.ron");
    let second = tile(&state, "B.tile.ron");
    state.refresh_assets();
    crate::control_actions::inspect_asset(&mut state, first.clone());
    let sidecar = AssetMeta::sidecar_path(&first);
    let original = fs::read(&first).unwrap();
    let meta = fs::read(&sidecar).unwrap();
    assert!(tiles::input::slider("Slider_TileNormalScale", 0.75, &mut state));
    assert!(tiles::has_dirty(&state));
    reveal_asset(&mut state, second.clone());
    assert!(state.active_modal == ActiveModal::SpriteDraftLeave);
    fs::write(&sidecar, b"external").unwrap();
    state.refresh_assets();
    assert!(command("SpriteDraftApply", &mut state, &mut app, None));
    assert!(state.active_modal == ActiveModal::SpriteDraftLeave);
    let pending = tiles::draft(&state).unwrap();
    assert!(pending.dirty() && pending.error.as_deref().unwrap().contains("changed on disk"));
    assert_eq!(state.selected_asset.as_ref(), Some(&first));
    assert_eq!(fs::read(&sidecar).unwrap(), b"external");
    assert_eq!(fs::read(&first).unwrap(), original);
    fs::write(&sidecar, &meta).unwrap();
    fs::write(&first, b"other").unwrap();
    assert!(command("SpriteDraftApply", &mut state, &mut app, None));
    assert_eq!(fs::read(&first).unwrap(), b"other");
    assert!(command("SpriteDraftStay", &mut state, &mut app, None));
    assert!(tiles::draft(&state).unwrap().dirty());
    fs::write(&first, &original).unwrap();
    reveal_asset(&mut state, second.clone());
    assert!(command("SpriteDraftApply", &mut state, &mut app, None));
    assert!(state.active_modal == ActiveModal::None);
    assert_eq!(state.selected_asset.as_ref(), Some(&second));
    assert_eq!(
        ron::from_str::<TileAsset>(&fs::read_to_string(&first).unwrap())
            .unwrap()
            .normal_scale,
        1.5
    );
    assert_eq!(fs::read(sidecar).unwrap(), meta);
    assert!(tiles::input::slider("Slider_TileNormalScale", 0.125, &mut state));
    assert!(tiles::draft(&state).unwrap().dirty());
    reveal_asset(&mut state, first.clone());
    assert!(command("SpriteDraftDiscard", &mut state, &mut app, None));
    assert!(!tiles::has_dirty(&state));
    assert_eq!(state.selected_asset.as_ref(), Some(&first));
    assert_eq!(
        ron::from_str::<TileAsset>(&fs::read_to_string(second).unwrap())
            .unwrap()
            .normal_scale,
        1.0
    );
}

#[test]
fn sprite_guard_first_apply_and_missing_sidecar_never_replace_another_revision() {
    let (_stage, mut state) = fixture();
    let path = state.assets_root.join("Sheet.png");
    image::RgbaImage::new(12, 8).save(&path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    let mut draft = SpriteImportDraft::load(&path);
    draft.settings.pixels_per_unit = 203.0;
    state.selected_asset = Some(path.clone());
    state.sprite_import = Some(draft);
    AssetMeta::for_path("Other.png", ImporterKind::Sprite)
        .write(&path)
        .unwrap();
    let other = fs::read(&sidecar).unwrap();
    assert!(!apply_draft(&mut state, &path));
    assert_eq!(fs::read(&sidecar).unwrap(), other);
    assert!(state.sprite_import.as_ref().unwrap().dirty());
    fs::remove_file(&sidecar).unwrap();
    assert!(apply_draft(&mut state, &path));
    let saved = fs::read(&sidecar).unwrap();
    let meta = AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap();
    assert_eq!(meta.sprite.pixels_per_unit, 203.0);
    state
        .sprite_import
        .as_mut()
        .unwrap()
        .settings
        .pixels_per_unit = 303.0;
    fs::remove_file(&sidecar).unwrap();
    assert!(!apply_draft(&mut state, &path));
    assert!(!sidecar.exists());
    fs::write(&sidecar, &saved).unwrap();
    assert!(apply_draft(&mut state, &path));
    let after = AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap();
    assert_eq!(after.guid, meta.guid);
    assert_eq!(after.sprite.pixels_per_unit, 303.0);
}

#[test]
fn sprite_guard_rechecks_after_serialization_before_publishing() {
    // Arrange the race without timers or depending on a particular Windows file lock.
    struct ExternalWrite<'a>(&'a Path);
    impl serde::Serialize for ExternalWrite<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            fs::write(self.0, b"next").unwrap();
            serializer.serialize_str("stale")
        }
    }
    let (_stage, state) = fixture();
    let sidecar = state.assets_root.join("Sheet.png.meta");
    fs::write(&sidecar, b"base").unwrap();
    let original = Some(fs::read(&sidecar).unwrap());
    let result = crate::sprite_draft_feedback::publish_draft(
        &sidecar,
        &ExternalWrite(&sidecar),
        true,
        || crate::sprite_draft_feedback::check_bytes(&sidecar, "Sprite sidecar", &original),
    );
    assert!(result.unwrap_err().contains("changed on disk"));
    assert_eq!(fs::read(&sidecar).unwrap(), b"next");
}

#[test]
fn sprite_importer_controls_share_history_and_preserve_redo_on_noop() {
    use super::{commit_field, handle_command, normal_map};
    use me_asset::{SpriteFilterMode, SpriteMode};

    let (_stage, mut state) = fixture();
    let mut app = crate::build_editor_app(true);
    let source = state.assets_root.join("Sprite.png");
    let normal = state.assets_root.join("Normal.png");
    for path in [&source, &normal] {
        image::RgbaImage::new(8, 8).save(path).unwrap();
    }
    state.selected_asset = Some(source.clone());
    state.native_sprite_preview.enabled = false;
    assert!(normal_map::bind(&mut state, &source, &normal));
    assert!(normal_map::history(&mut state, false));
    let initial = state.sprite_import.as_ref().unwrap().settings.clone();
    let (same_filter, other_filter, expected_filter) = match initial.filter_mode {
        SpriteFilterMode::Linear => ("SpriteImportPick_SpriteFilterPickBtn_0", "SpriteImportPick_SpriteFilterPickBtn_1", SpriteFilterMode::Nearest),
        SpriteFilterMode::Nearest => ("SpriteImportPick_SpriteFilterPickBtn_1", "SpriteImportPick_SpriteFilterPickBtn_0", SpriteFilterMode::Linear),
    };
    assert!(handle_command(same_filter, &mut state, &mut app));
    assert_eq!(state.sprite_import.as_ref().unwrap().redo.len(), 1);
    assert!(handle_command(other_filter, &mut state, &mut app));
    assert!(state.sprite_import.as_ref().unwrap().redo.is_empty());
    assert!(normal_map::history(&mut state, true));
    let edit = state.sprite_import.as_ref().unwrap();
    assert_eq!(edit.settings.filter_mode, expected_filter);
    assert!(edit.settings.normal_map_guid.is_none());

    for action in [
        "SpriteImportPick_SpriteModePickBtn_1",
        "SpriteImportPick_SpritePivotPickBtn_8",
        "SpriteSrgbToggle",
        "SpriteImportPick_SpriteTexTypePickBtn_2",
    ] {
        assert!(handle_command(action, &mut state, &mut app));
    }
    for (field, value) in [("ImportPpu", "77"), ("ImportPivotX", "0.3"), ("ImportPivotY", "0.4")] {
        state.numeric_draft = value.into();
        assert!(commit_field(&mut state, field));
        let count = state.sprite_import.as_ref().unwrap().undo.len();
        assert!(commit_field(&mut state, field));
        assert_eq!(state.sprite_import.as_ref().unwrap().undo.len(), count);
    }
    let edit = state.sprite_import.as_ref().unwrap();
    assert_eq!(edit.importer, ImporterKind::TextureNormal);
    assert_eq!(edit.settings.mode, SpriteMode::Multiple);
    assert_eq!(edit.settings.pivot, [0.3, 0.4]);
    assert_eq!(edit.settings.srgb, !initial.srgb);
    assert_eq!(edit.settings.pixels_per_unit, 77.0);
    assert_eq!(edit.undo.len(), 8);
    let expected = edit.settings.clone();
    for _ in 0..8 { assert!(normal_map::history(&mut state, false)); }
    let edit = state.sprite_import.as_ref().unwrap();
    assert_eq!(edit.settings, initial);
    assert_eq!(edit.importer, ImporterKind::Sprite);
    for _ in 0..8 { assert!(normal_map::history(&mut state, true)); }
    let edit = state.sprite_import.as_ref().unwrap();
    assert_eq!(edit.settings, expected);
    assert_eq!(edit.importer, ImporterKind::TextureNormal);
}
