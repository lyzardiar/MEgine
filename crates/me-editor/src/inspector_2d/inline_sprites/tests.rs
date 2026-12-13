use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{SceneName, TransactionLog, UiCanvas};
use me_ui::{UiTree, WidgetKind};
use std::path::Path;
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::KeyCode};

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new(text: UiText) -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.project_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-text-inline-sprites").canonicalize().unwrap();
        state.assets_root = state.project_root.join("assets");
        state.open_folder(state.assets_root.clone());
        state.refresh_assets();
        let canvas = app.world.spawn((SceneName("Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
        let owner = app.world.spawn((SceneName("Inline Text".into()), LocalTransform::IDENTITY, ParentEntity(canvas), text)).id();
        state.select_entity(Some(owner), &app);
        state.focus_panel = FocusPanel::Inspector;
        Self { app, state, input: EditorInputController::default() }
    }

    fn text(&self) -> &UiText { self.app.world.get::<UiText>(self.state.inspected_entity().unwrap()).unwrap() }
    fn count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn command(&mut self, id: &str) { assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn edit(&mut self, id: &str, draft: &str, key: KeyCode) {
        self.command(id);
        self.state.numeric_draft = draft.into();
        self.key(key);
    }

    fn form(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, 200.0, 1500.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 1500.0);
        crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, 600.0, 1500.0);
        tree.compute_layout(200.0, 1500.0);
        let body = find_rect(&tree, "InspectorBody").unwrap();
        let content = find_rect(&tree, "InspectorContent").unwrap();
        crate::panels::set_scroll_max(&self.state, 3, content.height - body.height + 16.0);
        tree
    }

    fn reveal(&mut self, id: &str) -> UiTree {
        let tree = self.form();
        let control = find_rect(&tree, id).unwrap();
        let body = find_rect(&tree, "InspectorBody").unwrap();
        let bottom = body.y + body.height;
        let delta = if control.y + control.height > bottom {
            control.y + control.height - bottom + 8.0
        } else if control.y < body.y {
            control.y - body.y - 8.0
        } else { return tree; };
        self.input.handle_cursor_moved(body.x + body.width * 0.5, body.y + 20.0, Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -delta / 66.0), Some(&tree), &mut self.state, &mut self.app);
        self.form()
    }

    fn click(&mut self, id: &str) {
        // Additional text and gradient settings can push the binding below
        // the fold. Scroll its Inspector first, except for the floating picker.
        let tree = if self.state.open_menu == OpenMenu::CanvasPicker { self.form() } else { self.reveal(id) };
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let (x, y) = (rect.x + rect.width.min(140.0) * 0.5, rect.y + rect.height * 0.5);
        assert_eq!(hover_name(&tree, x, y), id, "{id} {rect:?} body {:?}", find_rect(&tree, "InspectorBody"));
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for phase in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn choice(&self, name: &str) -> String {
        crate::inspector_2d_actions::picker_entries(&self.state, &self.app).into_iter().find_map(|entry| match entry {
            MenuEntry::Item { id, label, .. } if label.contains(name) => Some(id),
            _ => None,
        }).unwrap_or_else(|| panic!("missing picker choice {name}"))
    }
}

#[test]
fn insert_rebind_clear_and_restore_are_atomic() {
    let mut editor = Editor::new(UiText { text: "A<SPRITE=sprite_1>中\\".into(), ..Default::default() });
    editor.click("Fold_UiTextExtra");
    editor.click(TOGGLE);
    assert!(editor.text().inline_sprites_enabled);
    editor.click(INSERT);
    let cancelled = editor.choice("Coin #1");
    editor.key(KeyCode::Escape);
    editor.command(&cancelled);
    let before = editor.text().clone();
    assert_eq!(editor.count(), 1);
    editor.click(INSERT);
    let choice = editor.choice("Coin #1");
    editor.command(&cancelled);
    assert_eq!(editor.count(), 1);
    editor.click(&choice);
    assert_eq!(editor.count(), 2);
    let inserted = editor.text().clone();
    let binding = &inserted.inline_sprite_bindings[0];
    assert_eq!(binding.key, "sprite_2");
    assert_eq!(inserted.text, "A<SPRITE=sprite_1>中\\\\<sprite=sprite_2>");
    assert_eq!((binding.sprite.slice_id, binding.width_em, binding.height_em, binding.alt.as_str()), (1, 1.0, 1.0, ""));
    assert!(binding.sprite.guid.is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(*editor.text(), before);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(*editor.text(), inserted);

    editor.click("InlineSpriteLocate_0");
    assert_eq!(editor.state.project_sprite_slice, 1);
    assert_eq!(editor.count(), 2);
    editor.state.selected_asset = None;
    editor.click("InlineSpriteRebind_0");
    editor.click(&editor.choice("Coin #1"));
    assert_eq!(editor.count(), 2);
    editor.edit("CanvasEdit_InlineSpriteWidth_0", "1.25", KeyCode::Enter);
    editor.edit("CanvasEdit_InlineSpriteAlt_0", "金币", KeyCode::Enter);
    let before_rebind = editor.text().clone();
    editor.click("InlineSpriteRebind_0");
    editor.click(&editor.choice("UnusedNeighbor #2"));
    let mut rebound = before_rebind;
    rebound.inline_sprite_bindings[0].sprite.slice_id = 2;
    assert_eq!(*editor.text(), rebound);
    assert_eq!(editor.count(), 5);
    editor.click("InlineSpriteClear_0");
    let mut cleared = rebound.clone();
    cleared.inline_sprite_bindings[0].sprite = InlineSpriteRef::default();
    assert_eq!(*editor.text(), cleared);
    assert_eq!(editor.count(), 6);
    editor.command("InlineSpriteClear_0");
    assert_eq!(editor.count(), 6);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(*editor.text(), rebound);
}

fn with_long_missing_binding() -> UiText {
    UiText { text: "<sprite=missing>".into(), inline_sprites_enabled: true, inline_sprite_bindings: vec![InlineSpriteBinding {
        key: "missing".into(), sprite: InlineSpriteRef { path: format!("assets/{}.png", "LongSourceName".repeat(16)), slice_id: 9, ..Default::default() }, ..Default::default()
    }], ..Default::default() }
}

#[test]
fn narrow_binding_controls_wrap_and_bad_drafts_never_commit() {
    let mut editor = Editor::new(with_long_missing_binding());
    let tree = editor.form();
    let mut previous = 0.0;
    for id in [TOGGLE, INSERT, "CanvasEdit_InlineSpriteWidth_0", "CanvasEdit_InlineSpriteHeight_0", "CanvasEdit_InlineSpriteAlt_0", "InlineSpriteLocate_0", "InlineSpriteRebind_0", "InlineSpriteClear_0"] {
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.y >= previous && rect.x + rect.width <= 200.0 && rect.height >= 24.0);
        previous = rect.y + rect.height;
        let visible = editor.reveal(id);
        let rect = find_rect(&visible, id).unwrap();
        assert_eq!(hover_name(&visible, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
    }
    assert!(find_rect(&tree, "InlineSpriteName_0").unwrap().height > 32.0);
    editor.click("InlineSpriteLocate_0");
    let notice = format!("InlineSpriteNotice_{}", editor.state.inspected_entity().unwrap().to_bits());
    assert!(find_rect(&editor.form(), &notice).unwrap().height > 32.0);

    let before = editor.text().clone();
    for draft in ["NaN", "inf", "0.249", "4.01", "oops", "1.00"] {
        editor.edit("CanvasEdit_InlineSpriteWidth_0", draft, KeyCode::Enter);
    }
    editor.edit("CanvasEdit_InlineSpriteHeight_0", "2", KeyCode::Escape);
    for draft in ["金\n币".to_owned(), "金\u{001e}币".to_owned(), "硬".repeat(86)] {
        editor.edit("CanvasEdit_InlineSpriteAlt_0", &draft, KeyCode::Enter);
    }
    assert_eq!(editor.count(), 0);
    assert_eq!(*editor.text(), before);
    editor.edit("CanvasEdit_InlineSpriteHeight_0", "4", KeyCode::Enter);
    editor.edit("CanvasEdit_InlineSpriteAlt_0", "金币", KeyCode::Enter);
    editor.edit("CanvasEdit_InlineSpriteAlt_0", "金币", KeyCode::Enter);
    assert_eq!(editor.count(), 2);
    assert_eq!((editor.text().inline_sprite_bindings[0].height_em, editor.text().inline_sprite_bindings[0].alt.as_str()), (4.0, "金币"));
}

#[test]
fn play_and_pause_are_read_only_and_stop_restores_authored_bindings() {
    let authored = with_long_missing_binding();
    let mut editor = Editor::new(authored.clone());
    editor.command("InlineSpriteRebind_0");
    let pending = editor.choice("Coin #1");
    editor.command("PlayButton");
    assert!(editor.state.is_playing);
    for phase in 0..2 {
        if phase == 1 { editor.command("PauseButton"); assert!(editor.state.is_paused); }
        let tree = editor.form();
        for id in [TOGGLE, INSERT, "CanvasEdit_UiText", "CanvasEdit_InlineSpriteWidth_0", "CanvasEdit_InlineSpriteHeight_0", "CanvasEdit_InlineSpriteAlt_0", "InlineSpriteLocate_0", "InlineSpriteRebind_0", "InlineSpriteClear_0"] {
            let node = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
            assert!(matches!(node.kind, WidgetKind::Panel) && node.style.hit_test_transparent, "{id}");
            editor.command(id);
        }
        editor.command(&pending);
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert_eq!(editor.count(), 0);
        assert_eq!(*editor.text(), authored);
    }
    let owner = editor.state.inspected_entity().unwrap();
    editor.app.world.get_mut::<UiText>(owner).unwrap().inline_sprite_bindings[0].alt = "runtime edit".into();
    editor.command("PlayButton");
    assert!(!editor.state.is_playing);
    assert_eq!(*editor.text(), authored);
    editor.edit("CanvasEdit_InlineSpriteAlt_0", "after stop", KeyCode::Enter);
    assert_eq!(editor.count(), 1);
}
