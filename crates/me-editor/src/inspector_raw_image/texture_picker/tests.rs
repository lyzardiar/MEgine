use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_ui::{UiStyle, WidgetKind};
use std::path::Path;

#[test]
fn raw_texture_picker_bounded_pages_keep_identity_and_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/raw-texture-picker")
        .join(format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    for i in 0..24 {
        let rel = format!("assets/long-shared-folder-for-raw-image-picker-{i:02}/icon.png");
        let file = root.join(&rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([i, 0, 0, 255])).save(&file).unwrap();
        AssetMeta::for_path(&rel, ImporterKind::TextureColor).write(&file).unwrap();
    }
    let root = root.canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.refresh_assets();
    let mut app = crate::build_editor_app(true);
    let mut spawn = |name: &str| app.world.spawn((me_scene::SceneName(name.into()), me_ecs::LocalTransform::IDENTITY,
        me_scene::RectTransform::default(), UiRawImage::default())).id();
    let a = spawn("A");
    let b = spawn("B");
    state.select_entity(Some(a), &app);
    assert!(super::super::command(PICK, &mut state, &mut app));
    size(&state, [240.0, 188.0]);
    let mut seen = std::collections::HashSet::new();
    let mut final_id = String::new();
    for page in 0..8 {
        let entries = entries(&state);
        assert!(entries.len() <= 6);
        let mut tree = UiTree::new();
        let frame = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(240.0), height: Some(188.0), ..Default::default() });
        tree.set_root(frame);
        crate::menu_engine::menu_popover(&mut tree, &state, frame, [220.0, 95.0, 20.0, 22.0], [240.0, 188.0], entries, None);
        tree.compute_layout(240.0, 188.0);
        let card = crate::workspace::find_rect(&tree, "ActivePopoverMenu").unwrap();
        assert!(card.x >= 0.0 && card.x + card.width <= 240.5 && card.y >= 0.0 && card.y + card.height <= 188.5);
        for (_, node) in tree.iter().filter(|(_, n)| n.name.starts_with(PREFIX) || matches!(n.name.as_str(), "CanvasPickerNext" | "CanvasPickerPrevious")) {
            let r = node.computed_rect;
            assert_eq!(crate::controls_ctx::hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), node.name);
            if let Some((id, path)) = choice_tip(&state, &node.name) {
                assert!(seen.insert(path));
                final_id = id.to_owned();
            }
        }
        if page < 7 { assert!(crate::inspector_2d_actions::handle_command("CanvasPickerNext", &mut state, &mut app)); }
    }
    assert_eq!(seen.len(), 24);
    let chosen = choice_tip(&state, &final_id).unwrap().1;
    assert!(crate::control_actions::handle_unity_command("CanvasPickerPrevious", &mut state, &mut app, None));
    let earlier = entries(&state);
    assert!(earlier.iter().any(|row| matches!(row, MenuEntry::Item { id, .. } if id == "CanvasPickerNext")));
    assert!(choice_tip(&state, &final_id).is_none());
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert!(crate::control_actions::handle_unity_command("CanvasPickerNext", &mut state, &mut app, None));
    let _ = entries(&state);
    assert_eq!(choice_tip(&state, &final_id).unwrap().1, chosen);
    let old_index: usize = final_id.strip_prefix(PREFIX).unwrap().parse().unwrap();
    let other = state.asset_index.iter().position(|entry| !entry.is_dir && entry.path != root.join(&chosen)).unwrap();
    state.asset_index.swap(old_index, other);
    assert!(super::super::command(&final_id, &mut state, &mut app));
    let texture = &app.world.get::<UiRawImage>(a).unwrap().texture;
    assert_eq!(texture.path, chosen);
    assert_eq!(texture.guid, Some(AssetMeta::for_path(&chosen, ImporterKind::TextureColor).guid));
    let depth = app.world.resource::<me_scene::TransactionLog>().undo_len();
    assert_eq!(depth, 1);
    assert!(crate::control_actions::handle_unity_command(PICK, &mut state, &mut app, None));
    assert!(entries(&state).iter().any(|row| matches!(row, MenuEntry::Item { id, label, enabled: true, .. } if id == NONE && label == "None")));
    assert!(crate::control_actions::handle_unity_command(NONE, &mut state, &mut app, None));
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(app.world.get::<UiRawImage>(a).unwrap().texture.is_empty());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Clear Raw Image Texture"));
    assert_eq!(app.world.get::<UiRawImage>(a).unwrap().texture.path, chosen);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<UiRawImage>(a).unwrap().texture.is_empty());

    state.select_entity(Some(a), &app);
    super::super::command("CanvasEdit_RawUvW", &mut state, &mut app);
    crate::keyboard::push_text(&mut state, "-1");
    super::super::finish(&mut state, &mut app);
    super::super::command(PICK, &mut state, &mut app);
    let id = entries(&state).into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, .. } if id.starts_with(PREFIX) => Some(id), _ => None,
    }).unwrap();
    state.locked_entities.insert(a.to_bits());
    super::super::command(&id, &mut state, &mut app);
    state.locked_entities.remove(&a.to_bits());
    state.is_playing = true;
    super::super::command(&id, &mut state, &mut app);
    state.is_playing = false;
    assert!(app.world.get::<UiRawImage>(a).unwrap().texture.is_empty());
    assert!(state.raw_image_draft.as_ref().is_some_and(|draft| draft.invalid));
    fn render(state: &EditorState, app: &mut App) -> UiTree {
        let mut tree = UiTree::new();
        let frame = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(480.0), height: Some(400.0), ..Default::default() });
        tree.set_root(frame);
        let anchor = tree.spawn(PICK, WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(24.0), ..Default::default() });
        tree.add_child(frame, anchor);
        tree.compute_layout(480.0, 400.0);
        crate::menus::attach_active_popover(&mut tree, frame, app, state, 480.0, 400.0);
        tree.compute_layout(480.0, 400.0);
        tree
    }
    let old_tree = render(&state, &mut app);
    let point = crate::workspace::find_rect(&old_tree, &id).unwrap();
    state.select_entity(Some(b), &app);
    super::super::command(&id, &mut state, &mut app);
    assert!(app.world.get::<UiRawImage>(b).unwrap().texture.is_empty());
    super::super::command(PICK, &mut state, &mut app);
    let fresh = render(&state, &mut app);
    assert!(crate::workspace::find_rect(&fresh, &id).is_some());
    let mut input = crate::controls::EditorInputController::default();
    input.cursor_px = [point.x + point.width * 0.5, point.y + point.height * 0.5];
    use winit::event::{ElementState, MouseButton};
    for event in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, event, &old_tree, &mut state, &mut app, None);
    }
    assert!(app.world.get::<UiRawImage>(b).unwrap().texture.is_empty());
    assert!(active(&state));
    assert!(!stale_tree(&state, &fresh));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().redo_len(), 2);
}
