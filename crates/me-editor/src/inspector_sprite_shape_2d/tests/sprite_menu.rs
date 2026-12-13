use super::*;
use crate::menu_engine::MenuEntry;
use me_asset::{AssetMeta, ImporterKind};
use winit::keyboard::KeyCode;

#[test]
fn sprite_shape_picker_pages_search_and_clear_bind_only_the_visible_slot() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/sprite-shape-picker")
        .join(me_project::unique_id().unwrap());
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    for index in 0..14 {
        let relative = format!("assets/frame-{index:02}.png");
        let path = root.join(&relative);
        image::RgbaImage::from_pixel(1, 1, image::Rgba([index, 0, 0, 255])).save(&path).unwrap();
        AssetMeta::for_path(&relative, ImporterKind::Sprite).write(&path).unwrap();
    }
    let root = root.canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.refresh_assets();
    let mut app = crate::build_editor_app(true);
    let owner = create(&mut state, &mut app);
    let anchor = "ShapeFillSpritePickBtn";
    let has = |state: &EditorState, app: &App, name: &str| {
        actions::picker_entries(state, app, anchor).unwrap().iter().any(|row| matches!(row,
            MenuEntry::Item { id, enabled: true, .. } if id == name))
    };
    command(&mut state, &mut app, anchor);
    assert!(has(&state, &app, "ShapePick_0") && !has(&state, &app, "ShapePick_13"));
    command(&mut state, &mut app, "CanvasPickerNext");
    assert!(!has(&state, &app, "ShapePick_0") && has(&state, &app, "ShapePick_13"));
    command(&mut state, &mut app, "CanvasPickerPrevious");
    assert_eq!(state.canvas_picker_page, 0);
    command(&mut state, &mut app, "CanvasPickerNext");
    command(&mut state, &mut app, sprites::SEARCH);
    assert!(sprites::picker_key(&mut state, None, Some("frame-13"), false, false));
    assert_eq!(state.canvas_picker_page, 0);
    assert!(has(&state, &app, "ShapePick_13") && !has(&state, &app, "ShapePick_0"));
    let before = history(&app);
    command(&mut state, &mut app, "ShapePick_0");
    assert_eq!(history(&app), before);
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert!(sprites::picker_key(&mut state, Some(KeyCode::Backspace), None, false, false));
    assert!(has(&state, &app, "ShapePick_12"));
    assert!(sprites::picker_key(&mut state, Some(KeyCode::KeyA), None, true, false));
    assert!(has(&state, &app, "ShapePick_0"));
    assert!(sprites::picker_text(&mut state, "frame-13"));
    command(&mut state, &mut app, "ShapePick_13");
    let shape = app.world.get::<SpriteShape2D>(owner).unwrap();
    assert_eq!(shape.fill_sprite_path, "assets/frame-13.png");
    assert_eq!(shape.fill_sprite_guid, Some(AssetMeta::for_path("assets/frame-13.png", ImporterKind::Sprite).guid));
    assert!(shape.edge_sprite_path.is_empty());
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, "ShapePick_none");
    assert_eq!(history(&app), before + 1);
    command(&mut state, &mut app, anchor);
    command(&mut state, &mut app, "ShapePick_none");
    assert!(app.world.get::<SpriteShape2D>(owner).unwrap().fill_sprite_guid.is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<SpriteShape2D>(owner).unwrap().fill_sprite_path, "assets/frame-13.png");
}
