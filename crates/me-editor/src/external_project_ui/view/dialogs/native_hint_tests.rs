use super::*;
use crate::controls::EditorInputController;
use me_project::StagingDir;
use me_ui::UiRect;
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};

const HINT: &str = "ExternalNativeFolderHint";
const FILL: &str = "ExternalUseNativeFolderHint";

fn editor(root: &Path) -> (EditorState, App) {
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    state.external_projects = State::with_registry(Registry::memory());
    (state, crate::build_editor_shell_app(true))
}

fn layout(state: &EditorState, app: &mut App, [width, height]: [f32; 2]) -> UiTree {
    crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, width, height)
}

fn rect(tree: &UiTree, id: &str) -> UiRect {
    crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}"))
}

fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap();
    let WidgetKind::Button { label, .. } = &node.kind else { panic!("{id} is not a button"); };
    label
}

fn click(state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str) {
    let bounds = rect(tree, id);
    let [x, y] = [bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5];
    assert_eq!(crate::controls_ctx::hover_name(tree, x, y), id);
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

fn enter_missing_path(state: &mut EditorState, app: &mut App, path: &str, size: [f32; 2]) {
    assert!(crate::external_project_ui::command(OPEN_NATIVE, state, app));
    assert!(crate::external_project_ui::text(state, path));
    let tree = layout(state, app, size);
    click(state, app, &tree, "ExternalSubmit");
}

#[test]
fn native_hint_hit_fills_the_path_without_opening_the_project() {
    let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
    let suggestion = fixture.path().join("godot-tps-demo");
    fs::create_dir(&suggestion).unwrap();
    let manifest = format!(r#"(name: "TPS Demo", engine_version: {:?}, startup_scene: "assets/scenes/Main.mscene.ron")"#, me_project::ENGINE_VERSION);
    fs::write(suggestion.join(me_project::PROJECT_FILE), manifest).unwrap();
    let missing = me_project::cache_paths::display(&fixture.path().join("godot-tps-demo3"));
    let (mut state, mut app) = editor(fixture.path());

    let current_project = state.project_root.clone();
    for size in [[622.0, 420.0], [320.0, 300.0], [320.0, 245.0], [320.0, 222.0]] {
        enter_missing_path(&mut state, &mut app, &missing, size);
        let tree = layout(&state, &mut app, size);
        assert_eq!(label(&tree, "ExternalDialogError"), "Project folder does not exist");
        assert!(state.external_projects.copy_values.borrow().get("ExternalDialogError_Copy").unwrap().contains("ProjectMissing"));
        assert!(label(&tree, HINT).ends_with("godot-tps-demo"));
        assert_eq!(label(&tree, FILL), "Fill path");
        let reason = rect(&tree, "ExternalDialogError");
        let hint = rect(&tree, HINT);
        let fill = rect(&tree, FILL);
        let submit = rect(&tree, "ExternalSubmit");
        assert!(reason.y + reason.height <= hint.y + 0.5);
        assert!(hint.y + hint.height <= fill.y + 0.5 || hint.x + hint.width <= fill.x + 0.5);
        assert!(hint.y + hint.height <= submit.y + 0.5 && fill.y + fill.height <= submit.y + 0.5);
        assert_eq!(state.external_projects.path, missing);

        click(&mut state, &mut app, &tree, FILL);
        let ui = &state.external_projects;
        assert_eq!(ui.path, me_project::cache_paths::display(&suggestion));
        assert!(ui.path_focused() && ui.error.is_none() && ui.effect.is_none());
        assert_eq!(state.project_root, current_project);
        let tree = layout(&state, &mut app, size);
        assert!(crate::workspace::find_rect(&tree, HINT).is_none());
        assert!(crate::workspace::find_rect(&tree, FILL).is_none());
        assert_eq!(rect(&tree, "ExternalDialog").height, 184.0);
    }
}

#[test]
fn native_folder_without_a_candidate_keeps_the_original_dialog_height() {
    let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
    let missing = me_project::cache_paths::display(&fixture.path().join("missing3"));
    let (mut state, mut app) = editor(fixture.path());
    let size = [320.0, 300.0];
    enter_missing_path(&mut state, &mut app, &missing, size);
    let tree = layout(&state, &mut app, size);

    assert_eq!(rect(&tree, "ExternalDialog").height, 184.0);
    assert_eq!(label(&tree, "ExternalDialogError"), "Project folder does not exist");
    assert!(crate::workspace::find_rect(&tree, HINT).is_none());
    assert!(crate::workspace::find_rect(&tree, FILL).is_none());
    assert!(state.external_projects.path_focused());
    assert_eq!(state.external_projects.path, missing);
}

#[test]
fn native_dialog_wraps_creator_error_without_clipping_at_360_and_wide_windows() {
    let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
    let creator = fixture.path().join("creator-demo");
    fs::create_dir_all(creator.join("assets")).unwrap();
    fs::write(creator.join("package.json"), r#"{"name":"creator-demo","creator":{"version":"3.8.5"}}"#).unwrap();
    let file = fixture.path().join("not-a-dir.txt");
    fs::write(&file, "x").unwrap();
    let (mut state, mut app) = editor(fixture.path());

    for (path, expected_full) in [
        (&creator, "Cocos Creator project. Use Open External Project."),
        (&file, "Path is not a folder"),
    ] {
        let display = me_project::cache_paths::display(path);
        for size in [[360.0, 320.0], [1280.0, 720.0]] {
            enter_missing_path(&mut state, &mut app, &display, size);
            let tree = layout(&state, &mut app, size);
            let dialog = rect(&tree, "ExternalDialog");
            let submit = rect(&tree, "ExternalSubmit");
            let prompt = tree.iter().find_map(|(_, node)| (node.name == "ExternalFolderPrompt").then_some(node)).unwrap();
            let WidgetKind::Label { text: prompt_text, font_size } = &prompt.kind else { panic!("prompt is not label"); };
            assert!(crate::kit::measure(prompt_text, *font_size, FontKind::Sans) <= prompt.computed_rect.width + 0.5,
                "prompt clipped at {size:?}: {prompt_text}");

            let mut joined = vec![label(&tree, "ExternalDialogError").to_owned()];
            let first = rect(&tree, "ExternalDialogError");
            assert!(crate::kit::measure(&joined[0], 12.0, FontKind::Sans) <= first.width - 16.0 + 0.5,
                "first error line clipped at {size:?}: {}", joined[0]);
            let mut last_bottom = first.y + first.height;
            for index in 1..4 {
                let id = format!("ExternalDialogErrorLine_{index}");
                let Some(node) = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)) else { break; };
                let WidgetKind::Label { text, font_size } = &node.kind else { panic!("{id} is not label"); };
                assert!(crate::kit::measure(text, *font_size, FontKind::Sans) <= node.computed_rect.width + 0.5,
                    "wrapped error line clipped at {size:?}: {text}");
                last_bottom = node.computed_rect.y + node.computed_rect.height;
                joined.push(text.clone());
            }
            assert_eq!(joined.join(" "), expected_full);
            assert!(last_bottom <= submit.y + 0.5, "error overlapped submit at {size:?}");
            assert!(dialog.x >= 0.0 && dialog.y >= 0.0 && dialog.x + dialog.width <= size[0] + 0.5 && dialog.y + dialog.height <= size[1] + 0.5);
            assert_eq!(state.external_projects.path, display);
        }
    }
}
