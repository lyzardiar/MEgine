use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput,
    state::FocusPanel, workspace::{build_editor_ui_tree, find_rect}};
use me_scene::TransactionLog;
use me_ui::WidgetKind;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const OPACITY: &str = "Slider_MultiDecalOpacity";
const FADE_VALUE: &str = "Slider_MultiDecalFadeAngle_Val";

struct Editor { state: EditorState, app: App, input: EditorInputController }

impl Editor {
    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn press(&mut self, id: &str) -> (UiTree, [f32; 2]) {
        let tree = self.tree();
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), id);
        self.input.handle_cursor_moved(point[0], point[1], Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        (tree, point)
    }

    fn release(&mut self, tree: &UiTree) {
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        self.input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
    }

    fn select(&mut self, [first, second]: [Entity; 2]) {
        self.state.pick_object(&mut self.app, Some(first), FocusPanel::Hierarchy, false, false);
        self.state.pick_object(&mut self.app, Some(second), FocusPanel::Hierarchy, true, false);
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

#[test]
fn decal_multiedit_commits_common_fields_and_restores_cancelled_previews() {
    let mut editor = Editor { state: EditorState::default(), app: crate::build_editor_app(true), input: EditorInputController::default() };
    editor.state.apply_layout(crate::state::EditorLayout::Default);
    editor.state.new_2d_scene(&mut editor.app);
    let first = editor.state.selected.unwrap();
    let initial = [DecalProjector { opacity: 0.25, ..Default::default() },
        DecalProjector { enabled: false, opacity: 0.75, fade_angle: 0.5, size: [4.0, 5.0, 6.0], sort_order: 5, ..Default::default() }];
    editor.app.world.entity_mut(first).insert(initial[0].clone());
    let second = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, initial[1].clone())).id();
    let other = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY)).id();
    let read = |editor: &Editor| [first, second].map(|entity| editor.app.world.get::<DecalProjector>(entity).unwrap().clone());
    let before = editor.history();
    editor.select([first, second]);
    let tree = editor.tree();
    assert!(find_rect(&tree, "MultiDecalEnabled::mixed").is_some());
    assert!(tree.iter().any(|(_, node)| node.name == "Slider_MultiDecalOpacity_Val::v" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "—")));

    for cancel in 0..4 {
        editor.state.locked_entities.clear();
        editor.select([first, second]);
        let (tree, [x, y]) = editor.press(OPACITY);
        editor.input.handle_cursor_moved(x + 800.0, y, Some(&tree), &mut editor.state, &mut editor.app);
        assert_eq!(read(&editor).map(|value| value.opacity), [1.0; 2]);
        assert_eq!(editor.history(), before);
        match cancel {
            0 => editor.key(KeyCode::Escape),
            1 => { editor.state.locked_entities.insert(first.to_bits()); }
            2 => editor.select([other, second]),
            _ => {}
        }
        editor.release(&tree);
        if cancel == 3 {
            let changed = initial.clone().map(|value| DecalProjector { opacity: 1.0, ..value });
            assert_eq!(read(&editor), changed);
            assert_eq!(editor.history(), before + 1);
            editor.state.undo(&mut editor.app).unwrap();
            assert_eq!(read(&editor), initial);
            editor.state.redo(&mut editor.app).unwrap();
            assert_eq!(read(&editor), changed);
            editor.state.undo(&mut editor.app).unwrap();
        }
        assert_eq!(editor.history(), before);
        assert_eq!(read(&editor), initial);
    }

    let (tree, _) = editor.press(FADE_VALUE);
    editor.release(&tree);
    editor.input.handle_ime_commit("0.625", &mut editor.state);
    editor.key(KeyCode::Enter);
    let faded = initial.clone().map(|value| DecalProjector { fade_angle: 0.625, ..value });
    assert_eq!(read(&editor), faded);
    let (tree, _) = editor.press("MultiDecalEnabled");
    editor.release(&tree);
    assert_eq!(read(&editor), faded.map(|value| DecalProjector { enabled: true, ..value }));
    assert_eq!(editor.history(), before + 2);

    editor.select([other, second]);
    assert!(find_rect(&editor.tree(), FOLD).is_none());
}
