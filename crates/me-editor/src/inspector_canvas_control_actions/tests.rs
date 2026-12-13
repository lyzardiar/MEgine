use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::{CanvasEntityBinding, UiCanvas, UiImage};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

#[path = "tests/event_trigger_owner.rs"]
mod event_trigger_owner;

mod softness;
mod menu_owner;
mod input_style_roundtrip;

#[path = "tests/control_commands.rs"]
mod control_commands;
#[path = "tests/picker_commands.rs"]
mod picker_commands;
#[path = "tests/sorting_commands.rs"]
mod sorting_commands;

struct Editor { app: App, state: EditorState, ctrl: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, ctrl: EditorInputController::default() }
    }

    fn tree(&mut self) -> UiTree { build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 900.0) }

    fn mouse(&mut self, name: &str, button: MouseButton) {
        let mut tree = self.tree();
        let mut rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        if let Some(body) = find_rect(&tree, "InspectorBody") {
            let y = rect.y + rect.height * 0.5;
            let in_inspector = rect.x >= body.x && rect.x + rect.width <= body.x + body.width && self.state.open_menu == OpenMenu::None;
            if in_inspector && y > body.y + body.height - 4.0 {
                self.state.insp_scroll += y - body.y - body.height * 0.5;
                tree = self.tree();
                rect = find_rect(&tree, name).unwrap();
            }
        }
        let [x, y] = center(rect);
        assert_eq!(hover_name(&tree, x, y), name, "center of {name}");
        self.ctrl.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.ctrl.handle_mouse_button(button, action, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, name: &str) { self.mouse(name, MouseButton::Left); }
    fn select(&mut self, e: Entity) { self.state.select_entity(Some(e), &self.app); }
    fn command(&mut self, name: &str) { assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}"); }
    fn entity(&mut self, name: &str) -> Entity { self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, n)| n.0 == name).unwrap().0 }
    fn field(&mut self, name: &str, text: &str) {
        self.click(name);
        self.ctrl.handle_ime_commit(text, &mut self.state);
        self.key(KeyCode::Enter, ModifiersState::empty());
    }
    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.ctrl.modifiers = modifiers;
        self.ctrl.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        self.ctrl.modifiers = ModifiersState::empty();
    }
}

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

#[test]
fn standard_inspector_scrollbar_pointer_pick_clear_and_keyboard_cancel() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiScrollbar");
    let owner = editor.state.selected.unwrap();
    let slot = Slot::ScrollbarHandle;
    let handle = slot.resolve(&editor.app.world, owner).unwrap();
    let key = "Slot_ScrollbarHandle";
    editor.click("Btn_ScrollbarHandleClear");
    assert_eq!(slot.resolve(&editor.app.world, owner), Err(CanvasBindingError::Unassigned));
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(key));
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(key));
    editor.click(key);
    editor.click(&format!("StandardCanvasPick_{key}_{}", handle.to_bits()));
    assert_eq!(slot.resolve(&editor.app.world, owner), Ok(handle));
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(key));
}

#[test]
fn canvas_control_editor_creation_entry_points_and_binding_undo() {
    let mut editor = Editor::new();
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiScrollView");
    let scroll = editor.state.selected.unwrap();
    let view = Slot::ScrollViewport.resolve(&editor.app.world, scroll).unwrap();
    let content = Slot::ScrollContent.resolve(&editor.app.world, scroll).unwrap();
    assert_eq!(editor.app.world.get::<RectTransform>(scroll).unwrap().size_delta, [240.0, 180.0]);
    assert_eq!(editor.app.world.get::<UiImage>(scroll).unwrap().color, crate::canvas_ops::rgba(0x1B1F27D9));
    assert_eq!(editor.app.world.get::<RectTransform>(content).unwrap().pivot, [0.5, 1.0]);
    assert!(!editor.state.collapsed_nodes.contains(&view.to_bits()));
    let event = editor.entity("EventSystem");
    let canvas = canvas_ancestor(&editor.app.world, scroll).unwrap();
    assert!(editor.app.world.get::<UiCanvas>(canvas).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    for e in [scroll, view, content, event, canvas] { assert!(editor.app.world.get_entity(e).is_err()); }
    assert!(editor.state.redo(&mut editor.app).is_some());
    let scroll = editor.entity("Scroll View");
    let content = Slot::ScrollContent.resolve(&editor.app.world, scroll).unwrap();
    editor.select(content);
    editor.state.delete_selected(&mut editor.app);
    assert!(matches!(Slot::ScrollContent.binding(&editor.app.world, scroll).unwrap().status(&editor.app.world), CanvasEntityBinding::Missing(_)));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(Slot::ScrollContent.resolve(&editor.app.world, scroll).is_ok());

    editor.click("Hier_Create");
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    let e = Slot::InputText.resolve(&editor.app.world, input).unwrap();
    let placeholder = Slot::InputPlaceholder.resolve(&editor.app.world, input).unwrap();
    let area = editor.app.world.get::<ParentEntity>(e).unwrap().0;
    assert_eq!(editor.app.world.get::<RectTransform>(area).unwrap().size_delta, [-20.0, -12.0]);
    assert_eq!(editor.app.world.get::<UiText>(e).unwrap().color, crate::canvas_ops::rgba(0xF4F7FBFF));
    assert_eq!(editor.app.world.get::<UiText>(placeholder).unwrap().color, crate::canvas_ops::rgba(0xCBD5E1FF));
    assert_eq!(editor.app.world.get::<UiImage>(input).unwrap().corner_radius, 4.0);
    assert_eq!(editor.app.world.get::<UiImage>(input).unwrap().color, [1.0; 4]);
    let field = editor.app.world.get::<UiInputField>(input).unwrap();
    assert_eq!(field.normal_color, crate::canvas_ops::rgba(0x111720FF));
    assert_eq!(field.focused_color, crate::canvas_ops::rgba(0x1F3148FF));
    assert_eq!(field.disabled_color, crate::canvas_ops::rgba(0x14171CD9));
    for child in [e, placeholder] {
        let text = editor.app.world.get::<UiText>(child).unwrap();
        assert_eq!(text.font_size, 18.0);
        assert!(!text.wrap && !text.raycast_target);
    }
    editor.mouse(&format!("EntityRow_{}", input.to_bits()), MouseButton::Right);
    editor.click("MenuSub_go-ui");
    editor.click("Menu_CreateUiInputField");
    assert_ne!(editor.state.selected, Some(input));

    editor.state.spawn_gameobject("Empty", None, &mut editor.app);
    let plain = editor.state.selected.unwrap();
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-ui");
    editor.click("AddComp_RectMask2D");
    assert_eq!(editor.app.world.get::<RectTransform>(plain).unwrap().size_delta, [100.0; 2]);
    editor.command("AddComp_RectMask2D");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<RectMask2D>(plain).is_none() && editor.app.world.get::<RectTransform>(plain).is_none());
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<RectMask2D>(plain).is_some());
}


#[test]
fn end_edit_inspector_binds_independently_warns_on_duplicate_and_undoes() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let owner = editor.state.selected.unwrap();
    let field = |editor: &Editor| editor.app.world.get::<UiInputField>(owner).unwrap().clone();
    let original = field(&editor);
    let child = Slot::InputText.resolve(&editor.app.world, owner).unwrap();
    editor.app.world.get_mut::<UiText>(child).unwrap().text = "unrelated".into();
    let issue = "List_InputOnEndEdit::TargetIssue";
    editor.click("List_InputOnEndEdit");
    editor.click("CanvasControlPick_List_InputOnEndEdit_1");
    assert!(find_rect(&editor.tree(), issue).is_some());
    editor.field("Input_InputEventEndEdit_Target", "Echo");
    editor.field("Input_InputEventEndEdit_Prefix", "done");
    let sync = field(&editor);
    assert_eq!(sync.on_end_edit, InputTextBinding::SyncText { target_name: "Echo".into(), prefix: "done".into() });
    assert_eq!(editor.app.world.get::<UiText>(child).unwrap().text, "unrelated");
    assert_eq!(sync.on_submit, original.on_submit);
    assert_eq!(sync.on_value_changed, original.on_value_changed);
    editor.app.world.spawn((SceneName("Echo".into()), UiText::default()));
    assert!(find_rect(&editor.tree(), issue).is_none());
    editor.app.world.spawn((SceneName("Echo".into()), UiText::default()));
    assert!(find_rect(&editor.tree(), issue).is_some());
    editor.command("CanvasControlPick_List_InputOnEndEdit_2");
    editor.field("Input_InputEventEndEdit_Function", "finish");
    assert_eq!(field(&editor).on_end_edit, InputTextBinding::ScriptCallback { fn_name: "finish".into() });
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(field(&editor), sync);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(field(&editor).on_end_edit, InputTextBinding::ScriptCallback { fn_name: "finish".into() });
    editor.state.locked_entities.insert(owner.to_bits());
    assert!(edit_field(&mut editor.state, &mut editor.app, owner, "Input_InputEventEndEdit_Function", "wrong"));
    assert_eq!(field(&editor).on_end_edit, InputTextBinding::ScriptCallback { fn_name: "finish".into() });
}

#[test]
fn input_field_edit_style_inspector_validates_edits_and_restores_undo() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    let style = |editor: &Editor| editor.app.world.get::<UiInputField>(input).unwrap().effective_edit_style();
    let before = style(&editor);
    editor.click("Input_FieldBlinkInterval");
    assert!(editor.state.canvas_replace_draft, "typing replaces the existing interval");
    editor.ctrl.handle_ime_commit("120", &mut editor.state);
    assert_eq!(editor.state.numeric_draft, "120");
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(style(&editor).caret_blink_interval_ms, 120);
    for invalid in ["NaN", "-1", "5001"] {
        assert!(!super::valid_draft("Input_FieldBlinkInterval", invalid));
    }
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(style(&editor), before);
    for (trigger, selection) in [("Color_InputCaret", false), ("Color_InputSelection", true)] {
        editor.click(trigger);
        editor.click("ColorSwatch_4");
        let after = style(&editor);
        if selection {
            assert_ne!(after.selection_color, before.selection_color);
            assert_eq!(after.caret_color, before.caret_color);
        } else {
            assert_ne!(after.caret_color, before.caret_color);
            assert_eq!(after.selection_color, before.selection_color);
        }
        assert!(editor.state.undo(&mut editor.app).is_some());
        assert_eq!(style(&editor), before);
        editor.state.close_menus();
    }
    editor.field("Input_FieldBlinkInterval", "0");
    let custom = style(&editor);
    assert_eq!(custom.caret_blink_interval_ms, 0);
    editor.state.duplicate_selected(&mut editor.app);
    let duplicate = editor.state.selected.unwrap();
    assert_ne!(duplicate, input);
    assert_eq!(editor.app.world.get::<UiInputField>(duplicate).unwrap().effective_edit_style(), custom);
    assert_ne!(Slot::InputText.resolve(&editor.app.world, duplicate).unwrap(),
        Slot::InputText.resolve(&editor.app.world, input).unwrap());
}

#[test]
fn canvas_control_editor_inspector_recovery_and_narrow_hits() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    editor.field("Input_FieldInitialText", "测试ab");
    let text = Slot::InputText.resolve(&editor.app.world, input).unwrap();
    assert_eq!(editor.app.world.get::<UiText>(text).unwrap().text, "测试ab");
    editor.field("Input_FieldCharLimit", "2");
    assert_eq!(editor.app.world.get::<UiInputField>(input).unwrap().text, "测试ab");
    editor.click("Btn_InputApplyLimit");
    assert_eq!(editor.app.world.get::<UiText>(text).unwrap().text, "测试");
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiText>(text).unwrap().text, "测试ab");
    let before = editor.app.world.get::<UiInputField>(input).unwrap().normal_color;
    editor.click("Color_InputNormal");
    editor.click("ColorSwatch_4");
    assert_ne!(editor.app.world.get::<UiInputField>(input).unwrap().normal_color, before);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiInputField>(input).unwrap().normal_color, before);
    editor.state.close_menus();
    editor.command("Btn_InputClearText");
    editor.command("Btn_InputAutoBindText");
    assert_eq!(Slot::InputText.resolve(&editor.app.world, input), Ok(text));

    editor.command("Menu_CreateUiScrollView");
    let scroll = editor.state.selected.unwrap();
    let view = Slot::ScrollViewport.resolve(&editor.app.world, scroll).unwrap();
    let content = Slot::ScrollContent.resolve(&editor.app.world, scroll).unwrap();
    editor.click("Btn_ScrollJumpBottom");
    assert_eq!(editor.app.world.get::<RectTransform>(content).unwrap().anchored_position[1], 120.0);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectTransform>(content).unwrap().anchored_position[1], 0.0);
    editor.command("Btn_ScrollClearContent");
    editor.command("Btn_ScrollCreateContent");
    let new = Slot::ScrollContent.resolve(&editor.app.world, scroll).unwrap();
    assert_ne!(new, content);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(editor.app.world.get_entity(new).is_err());
    assert_eq!(Slot::ScrollContent.resolve(&editor.app.world, scroll), Err(CanvasBindingError::Unassigned));
    editor.command("Btn_ScrollBindFirstChild");
    assert_eq!(Slot::ScrollContent.resolve(&editor.app.world, scroll), Ok(content));

    editor.select(view);
    editor.click(PADDING[0]);
    editor.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.numeric_field.as_deref(), Some(PADDING[1]));
    editor.ctrl.handle_ime_commit("42", &mut editor.state);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.app.world.get::<RectMask2D>(view).unwrap().padding[1], 0.0);
    editor.field(PADDING[0], "NaN");
    assert_eq!(editor.app.world.get::<RectMask2D>(view).unwrap().padding, [0.0; 4]);
    let mut tree = UiTree::new();
    let root = tree.spawn("TestInspector", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    crate::inspector_canvas_controls::build(&mut tree, &editor.app, &editor.state, root, view);
    tree.set_root(root);
    tree.compute_layout(200.0, 640.0);
    for id in PADDING {
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.width >= 84.0 && rect.x + rect.width <= 200.0, "{id} {rect:?}");
        let [x, y] = center(rect);
        assert_eq!(hover_name(&tree, x, y), id);
    }
}

#[test]
fn input_inspector_shows_effective_text_settings_and_restores_saved_overflow_on_unbind() {
    use crate::inspector_2d::text_overflow::{PICK, WRAP};
    use me_scene::UiTextOverflow;

    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let owner = editor.state.selected.unwrap();
    let text = Slot::InputText.resolve(&editor.app.world, owner).unwrap();
    let placeholder = Slot::InputPlaceholder.resolve(&editor.app.world, owner).unwrap();
    editor.app.world.entity_mut(text).insert(UiTextOverflow::Ellipsis);
    editor.app.world.get_mut::<UiInputField>(owner).unwrap().focused_color = [1.0; 4];
    editor.click(Control::Input.menu_id());
    let reset = menu::action_id(&editor.state, Control::Input, menu::Action::Reset);
    editor.click(&reset);
    assert_eq!(editor.app.world.get::<UiInputField>(owner).unwrap().focused_color, crate::canvas_ops::rgba(0x1F3148FF));
    assert_eq!(Slot::InputText.resolve(&editor.app.world, owner), Ok(text));
    assert_eq!(Slot::InputPlaceholder.resolve(&editor.app.world, owner), Ok(placeholder));
    let tree = editor.tree();
    assert!(find_rect(&tree, "UiImgInputRaycastHint").is_some());
    assert!(find_rect(&tree, "Lbl_InputStateTint").is_some());

    editor.select(placeholder);
    let tree = editor.tree();
    for id in ["CanvasEdit_UiText", WRAP, "UiTextInputOverflow"] { assert!(find_rect(&tree, id).is_some(), "{id}"); }
    assert!(find_rect(&tree, PICK).is_none());
    editor.select(text);
    let tree = editor.tree();
    for id in ["UiTextInputSource", "UiTextInputOverflow", "UiAlignVPickBtn", "OpenColor_UiText"] {
        assert!(find_rect(&tree, id).is_some(), "{id}");
    }
    for id in ["CanvasEdit_UiText", "UiAlignHPickBtn", WRAP, "UiTextRichToggle", "UiTextAutoSizeToggle", PICK] {
        assert!(find_rect(&tree, id).is_none(), "{id}");
    }
    editor.command(WRAP);
    assert!(!editor.app.world.get::<UiText>(text).unwrap().wrap);
    editor.select(owner);
    editor.command("Btn_InputClearText");
    editor.select(text);
    let tree = editor.tree();
    assert!(find_rect(&tree, PICK).is_some() && find_rect(&tree, WRAP).is_some());
    assert_eq!(editor.app.world.get::<UiTextOverflow>(text), Some(&UiTextOverflow::Ellipsis));
    assert!(editor.state.undo(&mut editor.app).is_some());
    editor.select(text);
    assert!(find_rect(&editor.tree(), "UiTextInputSource").is_some());
}

#[test]
fn password_initial_value_stays_on_the_field_when_repairing_text_bindings() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let owner = editor.state.selected.unwrap();
    let original = Slot::InputText.resolve(&editor.app.world, owner).unwrap();
    assert!(edit_field(&mut editor.state, &mut editor.app, owner, "Input_FieldInitialText", "before"));
    assert_eq!(editor.app.world.get::<UiText>(original).unwrap().text, "before");

    editor.command("CanvasControlPick_Drop_FieldContentType_3");
    assert_eq!(editor.app.world.get::<UiInputField>(owner).unwrap().content_type, InputContentType::Password);
    assert!(editor.app.world.get::<UiText>(original).unwrap().text.is_empty());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiText>(original).unwrap().text, "before");
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<UiText>(original).unwrap().text.is_empty());

    let secret = "password-sample";
    assert!(edit_field(&mut editor.state, &mut editor.app, owner, "Input_FieldInitialText", secret));
    assert!(editor.app.world.get::<UiText>(original).unwrap().text.is_empty());
    editor.command("Btn_InputClearText");
    assert_eq!(Slot::InputText.resolve(&editor.app.world, owner), Err(CanvasBindingError::Unassigned));
    assert!(editor.app.world.get::<UiText>(original).unwrap().text.is_empty());

    editor.command("Btn_InputCreateTextSubtree");
    let repaired = Slot::InputText.resolve(&editor.app.world, owner).unwrap();
    assert_ne!(repaired, original);
    assert!(editor.app.world.get::<UiText>(repaired).unwrap().text.is_empty());
    editor.command(&format!("CanvasControlPick_Btn_InputPickText_{}", original.to_bits()));
    assert_eq!(Slot::InputText.resolve(&editor.app.world, owner), Ok(original));
    assert!(editor.app.world.get::<UiText>(original).unwrap().text.is_empty());

    let snapshot = me_scene::capture_scene_document(&mut editor.app.world, "Password");
    assert_eq!(snapshot.entities.iter().find_map(|row| row.ui_input_field.as_ref()).unwrap().text, secret);
    assert!(snapshot.entities.iter().filter_map(|row| row.ui_text.as_ref()).all(|text| !text.text.contains(secret)));
}

#[test]
fn canvas_control_editor_alt_handle_and_single_undo() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiScrollView");
    let view = Slot::ScrollViewport.resolve(&editor.app.world, editor.state.selected.unwrap()).unwrap();
    editor.select(view);
    let tree = editor.tree();
    let handle = find_rect(&tree, "scene_view::MaskPadLeft").unwrap();
    let [x, y] = center(handle);
    assert_eq!(hover_name(&tree, x, y), "scene_view");
    editor.ctrl.modifiers = ModifiersState::ALT;
    editor.ctrl.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.state.canvas_controls.mask_drag_side, Some(0));
    editor.ctrl.handle_cursor_moved(x + 8.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    let value = editor.app.world.get::<RectMask2D>(view).unwrap().padding[0];
    assert!(value > 0.0);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectMask2D>(view).unwrap().padding[0], 0.0);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectMask2D>(view).unwrap().padding[0], value);
}

#[test]
fn canvas_control_editor_mask_toolbar_picking_and_scrub() {
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiScrollView");
    let scroll = editor.state.selected.unwrap();
    let viewport = Slot::ScrollViewport.resolve(&editor.app.world, scroll).unwrap();
    let content = Slot::ScrollContent.resolve(&editor.app.world, scroll).unwrap();
    editor.select(viewport);
    let tree = editor.tree();
    let [x, y] = center(find_rect(&tree, PADDING[0]).unwrap());
    editor.ctrl.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    editor.ctrl.handle_cursor_moved(x + 9.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.app.world.get::<RectMask2D>(viewport).unwrap().padding[0], 3.0);
    editor.ctrl.handle_cursor_moved(x + 15.0, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.app.world.get::<RectMask2D>(viewport).unwrap().padding[0], 5.0);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectMask2D>(viewport).unwrap().padding[0], 0.0);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<RectMask2D>(viewport).unwrap().padding[0], 5.0);

    for w in [380.0, 445.0, 550.0, 690.0, 720.0] {
        let mut tree = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut tree, &mut editor.app, &editor.state, w, 500.0);
        tree.set_root(root);
        tree.compute_layout(w, 500.0);
        let rect = find_rect(&tree, "Btn_SceneToggleMaskClip").unwrap();
        let [x, y] = center(rect);
        assert_eq!(hover_name(&tree, x, y), "Btn_SceneToggleMaskClip", "Scene width {w}");
    }

    let tree = editor.tree();
    let scene = find_rect(&tree, "scene_view").unwrap();
    let frame = crate::rect_tool::viewport_frame(&mut editor.app, scene, &editor.state);
    let point = crate::rect_tool_projection::node_point(&frame, content, [0.0, -230.0], None).unwrap().to_array();
    assert_ne!(crate::rect_tool::pick(&mut editor.app, &editor.state, point, scene), Some(content));
    editor.click("Btn_SceneToggleMaskClip");
    assert!(!editor.state.scene_mask_clip);
    assert_eq!(crate::rect_tool::pick(&mut editor.app, &editor.state, point, scene), Some(content));
}

#[test]
fn canvas_locked_input_blocks_stale_choices_rebinding_and_mirror_edits() {
    let mut ed = Editor::new();
    ed.command("Menu_CreateUiInputField");
    let owner = ed.state.selected.unwrap();
    let original = Slot::InputText.resolve(&ed.app.world, owner).unwrap();
    let replacement = ed.app.world.spawn((SceneName("Alternate".into()), me_ecs::LocalTransform::IDENTITY,
        ParentEntity(owner), RectTransform::default(), UiText::default())).id();
    assert!(validate(&ed.app.world, owner, Slot::InputText, replacement).is_ok());
    assert!(edit_field(&mut ed.state, &mut ed.app, owner, "Input_FieldInitialText", "A12"));
    let saved = ed.app.world.get::<UiInputField>(owner).unwrap().clone();
    let mirror = ed.app.world.get::<UiText>(replacement).unwrap().text.clone();
    let history = ed.app.world.resource::<me_scene::TransactionLog>().undo_len();
    ed.command("Btn_InputPickText");
    ed.state.locked_entities.insert(owner.to_bits());
    let rows = picker_entries(&ed.state, &ed.app, "Btn_InputPickText").unwrap();
    assert!(matches!(&rows[..], [MenuEntry::Item { enabled: false, .. }]));
    ed.command("CanvasControlPick_Drop_FieldContentType_1");
    ed.command(&format!("CanvasControlPick_Btn_InputPickText_{}", replacement.to_bits()));
    ed.command("Btn_InputClearText");
    ed.command("Btn_InputCreateTextSubtree");
    assert!(drop_entity(&mut ed.state, &mut ed.app, "Slot_InputTextEntity", replacement));
    assert!(edit_field(&mut ed.state, &mut ed.app, owner, "Input_FieldInitialText", "stale"));
    assert_eq!(ed.app.world.get::<UiInputField>(owner), Some(&saved));
    assert_eq!(ed.app.world.get::<UiText>(original).unwrap().text, "A12");
    assert_eq!(ed.app.world.get::<UiText>(replacement).unwrap().text, mirror);
    assert_eq!(ed.app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    ed.state.locked_entities.remove(&owner.to_bits());
    ed.command("CanvasControlPick_Drop_FieldContentType_1");
    assert_eq!(ed.app.world.get::<UiInputField>(owner).unwrap().text, "12");
    assert!(ed.state.undo(&mut ed.app).is_some());
    assert_eq!(ed.app.world.get::<UiInputField>(owner), Some(&saved));
}

#[path = "tests/terminal_commands.rs"]
mod terminal_commands;
