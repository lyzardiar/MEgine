use crate::{
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    state::{EditorLayout, EditorState, FocusPanel},
};
use me_app::App;
use me_ui::{UiTree, WidgetKind};
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

#[test]
fn inspector_play_pause_notice_stays_visible_during_component_scroll() {
    fn tap(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, key: KeyCode, mods: ModifiersState) {
        input.modifiers = mods;
        for pressed in [true, false] {
            input.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: None }, state, app, None);
        }
        input.modifiers = ModifiersState::empty();
    }
    fn notice(tree: &UiTree, name: &str, expected: &str) {
        let node = tree.iter().find_map(|(_, n)| (n.name == name).then_some(n)).unwrap();
        assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected));
        let outer = crate::workspace::find_rect(tree, "InspectorOuter").unwrap();
        let body = crate::workspace::find_rect(tree, "InspectorBody").unwrap();
        let rect = node.computed_rect;
        assert!(rect.x >= outer.x && rect.x + rect.width <= outer.x + outer.width);
        assert!(rect.y >= outer.y && rect.height >= 16.0 && rect.y + rect.height <= body.y + 0.5);
    }

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.apply_layout(EditorLayout::Default);
    state.select_by_name(&mut app, "HeroSphere");
    assert!(state.selected.is_some());
    let mut input = EditorInputController::default();
    let ctrl = ModifiersState::CONTROL;
    let theme = crate::theme_ext::build_ide_theme();
    let workspace = |app: &mut App, state: &EditorState| crate::workspace::build_editor_ui_tree(&theme, app, state, 840.0, 410.0);
    tap(&mut input, &mut state, &mut app, KeyCode::Digit3, ctrl);
    assert_eq!(state.focus_panel, FocusPanel::Inspector);
    assert!(crate::workspace::find_rect(&workspace(&mut app, &state), "InspectorPlayNotice").is_none());

    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl);
    assert!(state.is_playing && !state.is_paused);
    let tree = workspace(&mut app, &state);
    notice(&tree, "InspectorPlayNotice", "Playing");
    notice(&tree, "InspectorPlayNotice::Hint", "Scene edits revert on Stop");
    let y = crate::workspace::find_rect(&tree, "InspectorPlayNotice").unwrap().y;
    let body = crate::workspace::find_rect(&tree, "InspectorBody").unwrap();
    input.handle_cursor_moved(body.x + body.width * 0.5, body.y + body.height * 0.5, Some(&tree), &mut state, &mut app);
    input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -8.0), Some(&tree), &mut state, &mut app);
    assert!(state.insp_scroll > 50.0, "scroll must move past the former notice height");
    let scrolled = workspace(&mut app, &state);
    notice(&scrolled, "InspectorPlayNotice", "Playing");
    assert_eq!(crate::workspace::find_rect(&scrolled, "InspectorPlayNotice").unwrap().y, y);
    let content = crate::workspace::find_rect(&scrolled, "InspectorContent").unwrap();
    assert!(content.y < body.y - 50.0);

    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl | ModifiersState::SHIFT);
    let paused = workspace(&mut app, &state);
    notice(&paused, "InspectorPlayNotice", "Paused (Step #0)");
    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl | ModifiersState::ALT);
    let stepped = workspace(&mut app, &state);
    notice(&stepped, "InspectorPlayNotice", "Paused (Step #1)");
    notice(&stepped, "InspectorPlayNotice::Hint", "Scene edits revert on Stop");
    assert!(state.is_paused && state.insp_scroll > 50.0);

    let mut short = UiTree::new();
    let width = 200.0;
    let chrome = crate::mesh_inspector::PreviewDrawerLayout::new(&state, width, 0.0, false).height();
    let height = chrome + 24.0;
    let root = super::build_inspector(&mut short, &app, &state, width, height);
    short.set_root(root);
    short.compute_layout(width, height);
    notice(&short, "InspectorPlayNotice", "Paused (Step #1)");
    assert!(crate::workspace::find_rect(&short, "InspectorPlayNotice::Hint").is_none());

    tap(&mut input, &mut state, &mut app, KeyCode::KeyP, ctrl);
    assert!(!state.is_playing && !state.is_paused);
    assert!(crate::workspace::find_rect(&workspace(&mut app, &state), "InspectorPlayNotice").is_none());
}
