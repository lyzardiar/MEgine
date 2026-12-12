use super::*;
use crate::inspector_2d_actions::{bind_asset, commit_field, edit_asset_reference, handle_command};
use crate::state::{FocusedInput, OpenMenu};
use me_app::App;
use me_asset::AssetMeta;
use me_render::SpriteRenderer;
use me_scene::{RectTransform, TransactionLog, UiImage, UiText};
use std::{fs, path::Path};

fn setup() -> (me_project::StagingDir, EditorState, App) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/canvas-lock");
    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(root, assets);
    (stage, state, crate::build_editor_shell_app(true))
}

fn history(app: &App) -> (usize, usize) {
    let log = app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

#[test]
fn hierarchy_lock_blocks_common_canvas_inputs_but_pinning_keeps_the_owner_editable() {
    let (_project, mut state, mut app) = setup();
    let root = app.world.spawn_empty().id();
    let middle = app.world.spawn(ParentEntity(root)).id();
    let owner = app.world.spawn((ParentEntity(middle), RectTransform::default(), UiImage::default(), UiText::default(), SpriteRenderer::default())).id();
    let other = app.world.spawn(UiImage::default()).id();
    state.select_entity(Some(owner), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(owner);
    state.select_entity(Some(other), &app);
    state.locked_entities.insert(other.to_bits());
    let initial = app.world.get::<UiImage>(owner).unwrap().clone();
    assert!(handle_command("UiImgRaycastToggle", &mut state, &mut app));
    assert_ne!(app.world.get::<UiImage>(owner).unwrap().raycast_target, initial.raycast_target);
    assert_eq!(app.world.get::<UiImage>(other).unwrap().raycast_target, initial.raycast_target);
    assert!(state.undo(&mut app).is_some());
    let before = history(&app);

    // Start a valid user draft while unlocked, then lock its grandparent before Return.
    assert!(handle_command("CanvasEdit_UiImageRadius", &mut state, &mut app));
    assert_eq!(state.focused_input, FocusedInput::InspectorCanvas);
    state.numeric_draft = "25".into();
    state.locked_entities.insert(root.to_bits());
    commit_field(&mut state, &mut app);
    assert_eq!(state.focused_input, FocusedInput::None);
    for lock in [root, owner] {
        state.locked_entities.insert(lock.to_bits());
        assert!(object_locked(&state, &app.world, owner));
        for id in ["UiImgRaycastToggle", "UiImgClipToggle", "SpriteFlipXToggle", "UiTextRichToggle", "RectRotStep90Btn",
            "CanvasEdit_UiFontSize", "CanvasEdit_RectWidth", "UiImgSpritePickBtn", "SpriteAssetPickBtn"] {
            assert!(handle_command(id, &mut state, &mut app), "{id}");
        }
        assert_eq!(state.focused_input, FocusedInput::None);
        assert_eq!(state.open_menu, OpenMenu::None);
        state.locked_entities.remove(&lock.to_bits());
    }
    assert_eq!(history(&app), before);
    assert_eq!(app.world.get::<UiImage>(owner), Some(&initial));
    assert_eq!(app.world.get::<RectTransform>(owner), Some(&RectTransform::default()));
    assert_eq!(app.world.get::<UiText>(owner), Some(&UiText::default()));
    assert!(!app.world.get::<SpriteRenderer>(owner).unwrap().flip_x);
    assert!(handle_command("CanvasEdit_UiImageRadius", &mut state, &mut app));
    state.numeric_draft = "25".into();
    commit_field(&mut state, &mut app);
    assert_eq!(app.world.get::<UiImage>(owner).unwrap().corner_radius, 25.0);
}

#[test]
fn locking_an_open_sprite_picker_blocks_keyboard_drop_and_implicit_import() {
    let (_project, mut state, mut app) = setup();
    let file = state.assets_root.join("unimported.png");
    image::RgbaImage::new(1, 1).save(&file).unwrap();
    state.refresh_assets();
    assert!(state.asset_index.iter().any(|entry| entry.path == file));
    let mut input = crate::controls::EditorInputController::default();
    let root = app.world.spawn_empty().id();
    let owner = app.world.spawn((ParentEntity(root), RectTransform::default(), SpriteRenderer::default(), UiImage::default())).id();
    state.select_entity(Some(owner), &app);
    let initial = history(&app);
    for picker in ["SpriteAssetPickBtn", "UiImgSpritePickBtn"] {
        assert!(handle_command(picker, &mut state, &mut app));
        assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
        assert!(crate::inspector_2d::sprite_browser::insert(&mut state, "unimported"));
        state.locked_entities.insert(root.to_bits());
        input.route_key(crate::keyboard::EditorKeyInput {
            code: Some(winit::keyboard::KeyCode::Enter), pressed: true, repeat: false, text: None,
        }, &mut state, &mut app, None);
        assert_eq!(state.open_menu, OpenMenu::None);
        bind_asset(&mut state, &mut app, picker, &file, 0);
        edit_asset_reference(&mut state, &mut app, owner, picker, (Some(me_base::AssetGuid::from_hash(b"sprite")), "assets/atlas.png".into(), 7));
        assert!(!AssetMeta::sidecar_path(&file).exists());
        state.locked_entities.remove(&root.to_bits());
    }
    assert!(app.world.get::<SpriteRenderer>(owner).unwrap().sprite_path.is_empty());
    assert!(app.world.get::<UiImage>(owner).unwrap().sprite_path.is_empty());
    assert_eq!(history(&app), initial);
    bind_asset(&mut state, &mut app, "UiImgSpritePickBtn", &file, 0);
    assert_eq!(app.world.get::<UiImage>(owner).unwrap().sprite_path, "assets/unimported.png");
    assert!(AssetMeta::sidecar_path(&file).is_file());
}

#[test]
fn hierarchy_lock_during_canvas_color_drag_restores_preview_without_an_undo_entry() {
    let (_project, mut state, mut app) = setup();
    let parent = app.world.spawn_empty().id();
    let owner = app.world.spawn((ParentEntity(parent), UiImage::default())).id();
    state.select_entity(Some(owner), &app);
    let original = app.world.get::<UiImage>(owner).unwrap().color;
    let before = history(&app);
    crate::color_picker::open_canvas_picker(&mut app, &mut state, crate::canvas_color::CanvasColor::Image);
    crate::color_picker::begin_input_color_drag(&app, &mut state);
    crate::color_picker::apply_color(&mut app, &mut state, [0.23, 0.37, 0.41, 1.0]);
    assert_ne!(app.world.get::<UiImage>(owner).unwrap().color, original);
    state.locked_entities.insert(parent.to_bits());
    assert!(crate::color_picker::finish_input_color_drag(&mut app, &mut state, true));
    assert_eq!(app.world.get::<UiImage>(owner).unwrap().color, original);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(history(&app), before);
}
