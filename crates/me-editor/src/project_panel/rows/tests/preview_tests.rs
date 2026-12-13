use super::*;
use crate::{
    controls::EditorInputController, keyboard::EditorKeyInput, project_panel::selection,
    state::{ActiveModal, FocusPanel, FocusedInput, OpenMenu},
};
use std::fs;
use winit::event::{ElementState, MouseButton};

fn fixture() -> (me_project::StagingDir, EditorState, me_app::App, [PathBuf; 3]) {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let paths = ["a.png", "b.png", "c.png"].map(|file| root.join(file));
    for path in &paths { image::RgbaImage::new(16, 16).save(path).unwrap(); }
    let mut state = EditorState::for_project(dir.path().into(), root);
    state.project_two_column = false;
    state.project_zoom = ZOOM_MIN;
    state.focus_panel = FocusPanel::Project;
    let _ = panel(&state, 700.0, 260.0);
    (dir, state, crate::build_editor_app(true), paths)
}

fn assert_preview(state: &EditorState, path: &Path) {
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(state.focused_input, FocusedInput::None);
    assert_eq!(state.selected_asset.as_deref(), Some(path));
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(path.into())));
    assert_eq!(selection::count(state), 1);
    assert!(!selection::has_foreign_target(state));
    assert_eq!(state.sprite_import.as_ref().unwrap().path(), path);
}

fn down(state: &mut EditorState, app: &mut me_app::App, pressed: bool, repeat: bool) {
    EditorInputController::default().route_key(
        EditorKeyInput { code: Some(KeyCode::ArrowDown), pressed, repeat, text: None },
        state, app, None,
    );
}

#[test]
fn project_preview_follows_keys_coalesces_repeats_and_respects_search_focus() {
    let (_dir, mut state, mut app, [a, b, c]) = fixture();
    project_key(&mut state, &mut app, KeyCode::Home);
    assert_preview(&state, &a);
    down(&mut state, &mut app, true, false);
    assert_preview(&state, &b);
    down(&mut state, &mut app, true, true);
    assert_eq!(state.selected_asset.as_ref(), Some(&b));
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(c.clone())));
    assert!(selection::has_foreign_target(&state));
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::None);
    down(&mut state, &mut app, false, false);
    assert_preview(&state, &c);
    project_key(&mut state, &mut app, KeyCode::Home);
    down(&mut state, &mut app, true, true);
    state.focused_input = FocusedInput::ProjectSearch;
    down(&mut state, &mut app, false, false);
    assert_eq!(state.selected_asset.as_ref(), Some(&a));
    assert_eq!(state.focused_input, FocusedInput::ProjectSearch);
}

fn ctrl_click(state: &mut EditorState, app: &mut me_app::App, index: usize) {
    let tree = panel(state, 700.0, 260.0);
    let row = find_rect(&tree, &format!("ProjItem_{index}")).unwrap();
    let mut input = EditorInputController::default();
    input.cursor_px = [row.x + 60.0, row.y + row.height * 0.5];
    input.modifiers = ModifiersState::CONTROL;
    for event in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, event, &tree, state, app, None);
    }
}

#[test]
fn project_preview_ctrl_deselect_queries_the_survivor_and_shift_extends_from_it() {
    let (_dir, mut state, mut app, [a, b, c]) = fixture();
    project_key(&mut state, &mut app, KeyCode::Home);
    ctrl_click(&mut state, &mut app, 2);
    assert_eq!(selection::count(&state), 2);
    assert_eq!(state.selected_asset.as_ref(), Some(&a));
    ctrl_click(&mut state, &mut app, 0);
    assert_preview(&state, &c);
    project_key_mods(&mut state, &mut app, KeyCode::ArrowUp, ModifiersState::SHIFT);
    assert_eq!(selection::ordered_paths(&state), [b, c.clone()]);
    project_key_mods(&mut state, &mut app, KeyCode::ArrowDown, ModifiersState::SHIFT);
    assert_preview(&state, &c);
    assert!(crate::control_actions::handle_unity_command("AssetFindRefsBtn", &mut state, &mut app, None));
    assert_eq!(state.hierarchy_search, format!("ref:{}", state.rel_path(&c)));
}

#[test]
fn project_preview_dirty_sprite_stay_then_discard_replays_only_the_requested_row() {
    let (_dir, mut state, mut app, [a, b, c]) = fixture();
    project_key(&mut state, &mut app, KeyCode::Home);
    state.sprite_import.as_mut().unwrap().settings.pixels_per_unit += 1.0;
    let before = fs::read(me_asset::AssetMeta::sidecar_path(&a)).ok();
    project_key(&mut state, &mut app, KeyCode::ArrowDown);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert_eq!(state.selected_asset.as_ref(), Some(&a));
    assert!(!selection::highlighted(&state, &Cursor::Asset(b)));
    assert!(crate::control_actions::handle_unity_command("SpriteDraftStay", &mut state, &mut app, None));
    assert!(state.sprite_import.as_ref().unwrap().dirty());
    assert!(selection::highlighted(&state, &Cursor::Asset(a.clone())));
    ctrl_click(&mut state, &mut app, 2);
    assert_eq!(state.active_modal, ActiveModal::None);
    ctrl_click(&mut state, &mut app, 0);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert_eq!(state.selected_asset.as_ref(), Some(&a));
    assert!(state.sprite_import.as_ref().unwrap().dirty());
    assert!(crate::control_actions::handle_unity_command("SpriteDraftDiscard", &mut state, &mut app, None));
    assert_preview(&state, &c);
    assert_eq!(fs::read(me_asset::AssetMeta::sidecar_path(&a)).ok(), before);
}

#[test]
fn project_preview_only_enters_a_folder_on_activation_and_stale_rows_block_delete() {
    let (_dir, mut state, mut app, [_, _, c]) = fixture();
    let root = state.current_dir.clone();
    let folder = root.join("A");
    fs::create_dir(&folder).unwrap();
    state.refresh_assets();
    let _ = panel(&state, 700.0, 260.0);
    project_key(&mut state, &mut app, KeyCode::Home);
    assert_eq!(state.selected_asset.as_ref(), Some(&folder));
    assert_eq!(state.current_dir, root);
    fs::remove_file(c).unwrap();
    project_key(&mut state, &mut app, KeyCode::End);
    assert!(selection::has_foreign_target(&state));
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(state.selected_asset.as_ref(), Some(&folder));
    project_key(&mut state, &mut app, KeyCode::Home);
    project_key(&mut state, &mut app, KeyCode::Enter);
    assert_eq!(state.current_dir, folder);
    assert!(state.selected_asset.is_none() && state.project_keyboard_cursor.is_none());
}

#[test]
fn project_preview_render_texture_requires_explicit_revert_before_leaving() {
    let (_dir, mut state, mut app, [a, _, _]) = fixture();
    let command = crate::control_actions::handle_unity_command;
    assert!(command("AssetCreate_RenderTexture", &mut state, &mut app, None));
    let texture = state.selected_asset.clone().unwrap();
    let original = fs::read(&texture).unwrap();
    assert!(command("RtDepthToggle", &mut state, &mut app, None));
    let _ = panel(&state, 700.0, 260.0);
    let index = state.disk_entries.iter().position(|e| e.path == a).unwrap();
    let key = if index == 0 { KeyCode::Home } else { KeyCode::End };
    project_key(&mut state, &mut app, key);
    assert_eq!(state.selected_asset.as_ref(), Some(&texture));
    let draft = state.render_texture.draft.as_ref().unwrap();
    assert_ne!(draft.depth, draft.applied.has_depth);
    assert!(state.status_message.contains("Apply or revert"));
    assert!(command("RtRevertBtn", &mut state, &mut app, None));
    project_key(&mut state, &mut app, key);
    assert_ne!(state.selected_asset.as_ref(), Some(&texture));
    assert_eq!(fs::read(texture).unwrap(), original);
}

#[test]
fn project_preview_slice_supports_reference_lookup_and_refuses_parent_deletion() {
    let (_dir, mut state, mut app, [a, _, _]) = fixture();
    let mut sheet = me_asset::AssetMeta::for_path("a.png", me_asset::ImporterKind::Sprite);
    sheet.sprite.mode = me_asset::SpriteMode::Multiple;
    let id = sheet.sprite.add_slice("Part".into(), [0, 0, 8, 8]).unwrap();
    sheet.write(&a).unwrap();
    state.refresh_assets();
    state.expanded_project_sprites.insert(sheet.guid);
    let _ = panel(&state, 700.0, 260.0);
    project_key(&mut state, &mut app, KeyCode::Home);
    project_key(&mut state, &mut app, KeyCode::ArrowDown);
    assert_eq!(state.selected_asset.as_ref(), Some(&a));
    assert_eq!(state.project_sprite_slice, id);
    assert!(!selection::has_foreign_target(&state));
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert!(crate::control_actions::handle_unity_command("AssetFindRefsBtn", &mut state, &mut app, None));
    assert_eq!(state.hierarchy_search, format!("ref:{} #{id}", state.rel_path(&a)));
}
