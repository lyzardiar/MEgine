use super::*;
use crate::controls::EditorInputController;
use crate::state::{EditorState, FocusPanel};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_ui::UiTree;
use std::{fs, path::{Path, PathBuf}};
use winit::event::{ElementState, MouseButton};

fn fixture(slices: Vec<SpriteSlice>) -> (me_project::StagingDir, EditorState, me_app::App, PathBuf, AssetMeta) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("Sheet.png");
    image::RgbaImage::new(64, 64).save(&path).unwrap();
    let mut meta = AssetMeta::for_path("assets/Sheet.png", ImporterKind::Sprite);
    if !slices.is_empty() {
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.next_slice_id = slices.iter().map(|s| s.id).max().unwrap() + 1;
        meta.sprite.slices = slices;
    }
    meta.write(&path).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.focus_panel = FocusPanel::SpriteEditor;
    state.selected_asset = Some(path.clone());
    crate::sprite_importer::inspect(&mut state, &path);
    crate::sprite_importer::open_editor(&mut state, &path, 0);
    (stage, state, crate::build_editor_app(true), path, meta)
}

fn sprite_editor_tree(state: &EditorState, app: &me_app::App) -> (UiTree, me_ui::UiRect) {
    let mut tree = UiTree::new();
    let root = build(&mut tree, app, state, 960.0, 680.0);
    tree.set_root(root);
    tree.compute_layout(960.0, 680.0);
    let canvas = crate::workspace::find_rect(&tree, "SpriteSliceCanvas").expect("Sprite Editor canvas");
    (tree, canvas)
}

#[test]
fn sprite_slice_canvas_pointer_drag_creates_and_history_restores_geometry() {
    let (_stage, mut state, mut app, _path, _) = fixture(Vec::new());
    assert!(handle_command("SpriteSliceCreateBtn", &mut state, &mut app));
    assert!(handle_command("SpriteSliceOneToOneBtn", &mut state, &mut app));
    let (tree, canvas) = sprite_editor_tree(&state, &app);
    let transform = state.sprite_import.as_ref().unwrap().preview_transform(canvas);
    let start = transform.to_canvas([10.0, 12.0]);
    let end = transform.to_canvas([23.0, 21.0]);
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    assert!(input.active_drag.is_some(), "the SpriteSliceCanvas press must capture a drag");
    input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    let draft = state.sprite_import.as_ref().unwrap();
    assert_eq!(draft.settings.slices.len(), 1);
    assert_eq!(draft.settings.slices[0].rect_px, [10, 12, 13, 9]);
    assert!(draft.dirty());
    assert!(handle_command("SpriteSliceUndoBtn", &mut state, &mut app));
    assert!(state.sprite_import.as_ref().unwrap().settings.slices.is_empty());
    assert!(handle_command("SpriteSliceRedoBtn", &mut state, &mut app));
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.slices[0].rect_px, [10, 12, 13, 9]);
}

#[test]
fn deleting_scene_used_slice_requires_confirmation_before_publishing_sidecar() {
    let slices = vec![
        SpriteSlice { id: 7, name: "Used".into(), rect_px: [0, 0, 16, 16], pivot: None, border: None },
        SpriteSlice { id: 8, name: "Keep".into(), rect_px: [16, 0, 16, 16], pivot: None, border: None },
    ];
    let (_stage, mut state, mut app, path, meta) = fixture(slices);
    let entity = app.world.spawn((
        me_scene::SceneName("Player portrait".into()),
        me_render::SpriteRenderer { sprite_guid: Some(meta.guid), sprite_path: "assets/Sheet.png".into(), sprite_slice_id: 7, ..Default::default() },
    )).id();
    crate::sprite_importer::open_editor(&mut state, &path, 7);
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    assert!(handle_command("SpriteSliceDeleteBtn", &mut state, &mut app));
    assert!(state.sprite_import.as_ref().unwrap().can_apply());
    assert!(!apply_checked(&mut state, &mut app, &path));
    let warning = state.sprite_import.as_ref().unwrap().error.as_deref().unwrap();
    assert!(warning.contains("Player portrait (#7)"), "unexpected warning: {warning}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert_eq!(app.world.get::<me_render::SpriteRenderer>(entity).unwrap().sprite_slice_id, 7);
    // New dependencies need a fresh confirmation, even for unnamed legacy
    // controls. A different GUID at the same path must not claim this sheet.
    app.world.spawn(me_scene::UiImage {
        sprite_path: "assets\\Sheet.png".into(), sprite_slice_id: 7, ..Default::default()
    });
    app.world.spawn((me_scene::SceneName("Different sheet".into()), me_scene::UiImage {
        sprite_guid: Some(me_base::AssetGuid::from_hash(b"different")), sprite_path: "assets/Sheet.png".into(),
        sprite_slice_id: 7, ..Default::default()
    }));
    assert!(!apply_checked(&mut state, &mut app, &path));
    let warning = state.sprite_import.as_ref().unwrap().error.as_deref().unwrap();
    assert!(warning.contains("UI Image (#7)") && !warning.contains("Different sheet"), "{warning}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
    assert!(apply_checked(&mut state, &mut app, &path));
    let saved = AssetMeta::read(&path, "assets/Sheet.png", ImporterKind::Sprite).unwrap();
    assert_eq!(saved.sprite.slices.iter().map(|slice| slice.id).collect::<Vec<_>>(), [8]);
    assert_eq!(app.world.get::<me_render::SpriteRenderer>(entity).unwrap().sprite_slice_id, 7);
}
