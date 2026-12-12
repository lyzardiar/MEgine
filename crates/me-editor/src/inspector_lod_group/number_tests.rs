use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::LocalTransform;
use me_scene::TransactionLog;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const THRESHOLD: &str = "LodGroup_Threshold_0";
const DIAMETER: &str = "LodGroup_Diameter";
const X: &str = "LodGroup_Center_0";
const Y: &str = "LodGroup_Center_1";

struct Editor {
    input: EditorInputController,
    state: EditorState,
    app: App,
    owner: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let owner = app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
        let mut state = EditorState::default();
        state.select_entity(Some(owner), &app);
        Self { input: EditorInputController::default(), state, app, owner }
    }

    fn tree(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
            width: Some(240.0), height: Some(1600.0), direction: FlexDir::Column, ..Default::default()
        });
        tree.set_root(root);
        self.state.lod_inspector.clear_layout();
        build(&mut tree, &self.app, &self.state, root, self.state.inspected_entity().unwrap(), 240.0);
        let other = kit::search_box(&mut tree, "OtherInspectorField", "", "", false, "");
        tree.set_style(other, UiStyle { width: Some(240.0), height: Some(24.0), ..Default::default() });
        tree.add_child(root, other);
        tree.compute_layout(240.0, 1600.0);
        tree
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let r = find_rect(&tree, id).unwrap();
        self.input.cursor_px = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        let [x, y] = self.input.cursor_px;
        assert_eq!(hover_name(&tree, x, y), id);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn type_text(&mut self, text: &str) {
        self.input.handle_ime_commit(text, &mut self.state);
        assert_eq!(self.state.lod_inspector.draft.as_ref().unwrap().text, text);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), text: None, pressed, repeat: false }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn undo_count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn group(&self) -> &LodGroup { self.app.world.get(self.owner).unwrap() }
}

#[test]
fn lod_number_click_switch_commits_once_then_undo_redo_uses_the_real_history() {
    let mut e = Editor::new();
    e.click(THRESHOLD);
    e.type_text("60");
    e.click(THRESHOLD);
    assert_eq!(e.undo_count(), 0);
    e.click(DIAMETER);
    assert_eq!(e.group().levels[0].min_screen_height, 0.6);
    assert_eq!(e.undo_count(), 1);
    assert!(e.state.scene_dirty);
    e.type_text("3");
    e.click(X);
    assert_eq!(e.group().local_diameter, 3.0);
    assert_eq!(e.undo_count(), 2);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 1.0);
    assert_eq!(e.group().levels[0].min_screen_height, 0.6);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().local_diameter, 3.0);
    e.click(X);
    e.type_text("-2.5");
    e.click("OtherInspectorField");
    assert_eq!(e.group().local_center[0], -2.5);
    assert_eq!(e.undo_count(), 3);
}

#[test]
fn lod_number_tab_escape_and_confirmation_preserve_the_expected_axis() {
    let mut e = Editor::new();
    e.click(X);
    e.type_text("2");
    e.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(e.state.lod_inspector.focus.as_deref(), Some(Y));
    e.type_text("-1");
    e.key(KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(e.state.lod_inspector.focus.as_deref(), Some(X));
    e.type_text("8");
    e.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(e.group().local_center, [2.0, -1.0, 0.0]);
    assert_eq!(e.undo_count(), 2);
    for code in [KeyCode::Enter, KeyCode::NumpadEnter] {
        e.click(DIAMETER);
        e.type_text("4");
        e.key(code, ModifiersState::empty());
        assert_eq!(e.group().local_diameter, 4.0);
        assert_eq!(e.undo_count(), 3);
    }
}

#[test]
fn lod_number_invalid_blur_reverts_only_the_field_and_keeps_feedback() {
    let mut e = Editor::new();
    e.click(THRESHOLD);
    e.type_text("20");
    e.click(DIAMETER);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, THRESHOLD);
    assert!(e.tree().iter().any(|(_, node)| node.name.starts_with("LodGroup_Threshold_0::error")));
    e.type_text("0");
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, DIAMETER);
    assert!(e.state.lod_inspector.draft.is_none());
    assert_eq!(e.group(), &LodGroup::default());
    assert!(!e.state.scene_dirty && e.undo_count() == 0);
    e.click(DIAMETER);
    e.type_text("NaN");
    e.click(ADD_LEVEL);
    assert_eq!(e.group(), &LodGroup::default());
    assert_eq!(e.undo_count(), 0, "invalid blur must not also add a level");
    e.click(DIAMETER);
    e.type_text("2");
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.group().local_diameter, 2.0);
    assert_eq!(e.undo_count(), 1);
}

#[test]
fn lod_number_locks_the_owner_and_rejects_stale_or_read_only_drafts() {
    let mut e = Editor::new();
    let other = e.app.world.spawn((LocalTransform::IDENTITY, LodGroup::default())).id();
    e.state.inspector_locked = true;
    e.state.locked_entity = Some(e.owner);
    e.click(DIAMETER);
    e.type_text("3");
    e.state.select_entity(Some(other), &e.app);
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().local_diameter, 3.0);
    assert_eq!(e.app.world.get::<LodGroup>(other).unwrap(), &LodGroup::default());
    e.click(DIAMETER);
    e.type_text("7");
    e.app.world.get_mut::<LodGroup>(e.owner).unwrap().local_diameter = 5.0;
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().local_diameter, 5.0);
    e.click(X);
    e.type_text("1");
    e.state.locked_entities.insert(e.owner.to_bits());
    e.input.handle_window_focus_lost(&mut e.state, &mut e.app);
    assert_eq!(e.group().local_center, [0.0; 3]);
    e.state.locked_entities.clear();
    e.click(X);
    e.type_text("2");
    e.state.inspector_locked = false;
    e.click(DIAMETER);
    assert_eq!(e.group().local_center, [0.0; 3]);
    assert_eq!(e.app.world.get::<LodGroup>(other).unwrap(), &LodGroup::default());
    assert_eq!(e.undo_count(), 1);
}
