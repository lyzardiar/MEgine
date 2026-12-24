use crate::{
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    state::{EditorState, FocusedInput},
    theme_ext::build_ide_theme,
    workspace::{build_editor_ui_tree, find_rect},
};
use me_app::App;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_scene::{SceneActive, SceneLayer, SceneName, SceneStatic, SceneTag, TransactionLog};
use me_ui::UiTree;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{KeyCode, ModifiersState},
};

struct Inspector {
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Inspector {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn spawn(&mut self, name: &str, scale: [f32; 3]) -> Entity {
        self.app.world.spawn((
            SceneName(name.into()),
            LocalTransform { scale, ..LocalTransform::default() },
            WorldTransform::IDENTITY,
        )).id()
    }

    fn select(&mut self, entity: Entity) {
        self.state.select_entity(Some(entity), &self.app);
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn move_to(&mut self, tree: &UiTree, x: f32, y: f32) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, edge: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) { self.drag(id, 0.0); }

    fn drag(&mut self, id: &str, delta: f32) {
        let tree = self.tree();
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        self.move_to(&tree, x, y);
        self.button(&tree, ElementState::Pressed);
        if delta != 0.0 { self.move_to(&tree, x + delta, y); }
        self.button(&tree, ElementState::Released);
    }

    fn key(&mut self, code: KeyCode, mods: ModifiersState) {
        self.input.modifiers = mods;
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state,
                &mut self.app,
                None,
            );
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn history(&mut self, redo: bool) {
        self.key(if redo { KeyCode::KeyY } else { KeyCode::KeyZ }, ModifiersState::CONTROL);
    }

    fn count(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }

    fn number(&mut self, field: &str, value: &str) {
        self.click(field);
        assert_eq!(self.state.focused_input, FocusedInput::InspectorNumber);
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.input.handle_ime_commit(value, &mut self.state);
        self.key(KeyCode::Enter, ModifiersState::empty());
    }

    fn scale(&self, entity: Entity) -> [f32; 3] {
        self.app.world.get::<LocalTransform>(entity).unwrap().scale
    }
}

#[test]
fn inspector_header_ordinary_history_follows_locked_inspector() {
    let mut editor = Inspector::new();
    let changed = editor.spawn("A", [1.0; 3]);
    let other = editor.spawn("Other", [1.0; 3]);
    editor.select(changed);
    editor.click("InspLockBtn");
    editor.select(other);
    assert_eq!(editor.state.inspected_entity(), Some(changed));
    let start = editor.count();

    editor.click("InspEntityName");
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorName);
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    let display_name = "\u{706f}\u{5854}";
    editor.input.handle_ime_commit(display_name, &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());

    editor.click("InspActiveToggle");
    editor.click("InspStaticToggle");
    editor.state.scene_dirty = false;
    editor.click("InspTagPick");
    editor.click("SetTag_2");
    editor.click("InspLayerPick");
    editor.click("SetLayer_4");
    assert_eq!(editor.count(), start + 5);
    assert!(editor.state.scene_dirty);

    editor.state.scene_dirty = false;
    editor.click("InspTagPick");
    editor.click("SetTag_2");
    editor.click("InspLayerPick");
    editor.click("SetLayer_4");
    assert_eq!(editor.count(), start + 5);
    assert!(!editor.state.scene_dirty);

    for _ in 0..5 { editor.history(false); }
    assert_eq!(editor.count(), start);
    assert_eq!(editor.app.world.get::<SceneName>(changed).unwrap().0, "A");
    assert!(editor.app.world.get::<SceneActive>(changed).is_none());
    assert!(editor.app.world.get::<SceneStatic>(changed).is_none());
    assert!(editor.app.world.get::<SceneTag>(changed).is_none());
    assert!(editor.app.world.get::<SceneLayer>(changed).is_none());

    for _ in 0..5 { editor.history(true); }
    assert_eq!(editor.count(), start + 5);
    assert_eq!(editor.app.world.get::<SceneName>(changed).unwrap().0, display_name);
    assert!(!editor.app.world.get::<SceneActive>(changed).unwrap().0);
    assert!(editor.app.world.get::<SceneStatic>(changed).unwrap().0);
    assert_eq!(editor.app.world.get::<SceneTag>(changed).unwrap().0, "Player");
    assert_eq!(editor.app.world.get::<SceneLayer>(changed).unwrap().0, 5);
    assert_eq!(editor.app.world.get::<SceneName>(other).unwrap().0, "Other");
    assert!(editor.app.world.get::<SceneActive>(other).is_none());
    assert!(editor.app.world.get::<SceneStatic>(other).is_none());
    assert!(editor.app.world.get::<SceneTag>(other).is_none());
    assert!(editor.app.world.get::<SceneLayer>(other).is_none());
}

#[test]
fn inspector_header_scale_text_and_scrub_preserve_signed_ratios() {
    let mut editor = Inspector::new();
    let initial = [2.0, -3.0, 0.0];
    let entity = editor.spawn("Scale", initial);
    editor.select(entity);
    editor.state.uniform_scale_lock = false;
    editor.click("InspUniformScaleBtn");
    assert!(editor.state.uniform_scale_lock);
    let start = editor.count();

    editor.number("Scrub_Scale_Y", "-6");
    assert_eq!(editor.scale(entity), [4.0, -6.0, 0.0]);
    assert_eq!(editor.count(), start + 1);
    editor.history(false);
    assert_eq!(editor.scale(entity), initial);
    editor.history(true);
    assert_eq!(editor.scale(entity), [4.0, -6.0, 0.0]);

    editor.number("Scrub_Scale_Z", "5");
    assert_eq!(editor.scale(entity), [4.0, -6.0, 0.0]);
    assert_eq!(editor.count(), start + 1);
    editor.number("Scrub_Scale_X", "0");
    assert_eq!(editor.scale(entity), [4.0, -6.0, 0.0]);
    assert_eq!(editor.count(), start + 1);

    editor.drag("Scrub_Scale_X", 100.0);
    assert_eq!(editor.scale(entity), [6.0, -9.0, 0.0]);
    assert_eq!(editor.count(), start + 2);
    editor.history(false);
    assert_eq!(editor.scale(entity), [4.0, -6.0, 0.0]);
    editor.history(true);
    assert_eq!(editor.scale(entity), [6.0, -9.0, 0.0]);

    editor.click("InspUniformScaleBtn");
    editor.number("Scrub_Scale_Z", "-1");
    assert_eq!(editor.scale(entity), [6.0, -9.0, -1.0]);
}

#[test]
fn inspector_linked_scale_rejects_partial_edits_and_restores_all_zero_axes() {
    let mut editor = Inspector::new();
    let a = editor.spawn("A", [1.0; 3]);
    let b = editor.spawn("B", [0.0, -2.0, 3.0]);
    editor.state.select_entities(crate::selection::Selection::group(vec![a, b]), &editor.app);
    editor.click("InspUniformScaleBtn");
    let start = editor.count();
    editor.number("Scrub_Scale_X", "2");
    assert_eq!(editor.scale(a), [1.0; 3]);
    assert_eq!(editor.scale(b), [0.0, -2.0, 3.0]);
    editor.drag("Scrub_Scale_X", 50.0);
    assert_eq!(editor.scale(a), [1.0; 3]);
    assert_eq!(editor.scale(b), [0.0, -2.0, 3.0]);
    assert_eq!(editor.count(), start);
    let c = editor.spawn("C", [0.0; 3]);
    editor.select(c);
    editor.number("Scrub_Scale_X", "-2");
    assert_eq!(editor.scale(c), [-2.0; 3]);
    assert_eq!(editor.count(), start + 1);
    editor.history(false);
    assert_eq!(editor.scale(c), [0.0; 3]);
}

#[test]
fn inspector_header_physics_layer_uses_its_native_history() {
    let mut editor = Inspector::new();
    let entity = editor.spawn("Collider", [1.0; 3]);
    let collider = me_physics::Collider3D { collision_mask: 0x107, ..Default::default() };
    editor.app.world.entity_mut(entity).insert(collider);
    editor.select(entity);
    let start = editor.count();

    editor.click("InspLayerBtn");
    editor.click("Layer3dRow_3");
    assert_eq!(editor.app.world.get::<SceneLayer>(entity).unwrap().0, 3);
    assert_eq!(editor.count(), start + 1);
    editor.history(false);
    assert!(editor.app.world.get::<SceneLayer>(entity).is_none());
    editor.history(true);
    assert_eq!(editor.app.world.get::<SceneLayer>(entity).unwrap().0, 3);
    assert_eq!(editor.app.world.get::<me_physics::Collider3D>(entity).unwrap().collision_mask, collider.collision_mask);
}

#[cfg(test)]
#[path = "tag_layer_picker.rs"]
mod tag_layer_picker;
