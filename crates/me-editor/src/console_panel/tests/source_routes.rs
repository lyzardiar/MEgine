use super::*;
use crate::script_debug_ui::{jump_command_with, open_source_with};
use me_ecs::Entity;
use std::fs;

const SELECT_ORIGIN: &str = "ConsoleSelectOriginBtn";
const LOCATE_SCRIPT: &str = "ConsoleLocateScriptBtn";

fn fixture(files: &[&str]) -> (me_project::StagingDir, EditorState, App) {
    let project = auto_clear_project();
    let root = project.path().canonicalize().unwrap();
    for path in files {
        fs::write(root.join(path), "export default {}").unwrap();
    }
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.clear_console();
    state.open_dock_panel("console", "Console", &["project"]);
    state.focus_panel = FocusPanel::Console;
    (project, state, crate::build_editor_app(true))
}

fn source(entity: Entity, path: &str) -> ScriptLogOrigin {
    ScriptLogOrigin {
        entity_bits: Some(entity.to_bits()), script_path: path.into(), line: Some(3),
        ..Default::default()
    }
}

fn layout(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_console_body(&mut tree, app, state, 820.0, 440.0);
    tree.set_root(root);
    tree.compute_layout(820.0, 440.0);
    tree
}

fn click(input: &mut EditorInputController, tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App) {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    assert_eq!(hover_name(tree, x, y), id);
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

#[test]
fn audit_route_deleted_entity_buttons_preserve_selection_and_locate_mapped_file() {
    use me_script::{ScriptComponents, ScriptSlot};
    let mapped = "assets/源.ts";
    let (_project, mut state, mut app) = fixture(&["assets/Main.js", mapped]);
    let slot = ScriptSlot { slot_id: 4, script_path: "assets/Main.js".into(), ..Default::default() };
    let owner = app.world.spawn((me_scene::SceneName("Owner".into()), ScriptComponents::from_slots(vec![slot], 5))).id();
    let origin = ScriptLogOrigin {
        slot_id: Some(4),
        source_location: Some(SourceLocation { script_path: mapped.into(), line: 7, col: 2 }),
        ..source(owner, "assets/Main.js")
    };
    state.push_console("ERR", "source".into(), Some(origin), false);
    let painted = layout(&state, &app);
    let mut input = EditorInputController::default();
    click(&mut input, &painted, SELECT_ORIGIN, &mut state, &mut app);
    assert_eq!((state.selected, state.focus_panel), (Some(owner), FocusPanel::Inspector));
    assert_eq!(state.script_ui.reveal.get(), Some((owner, 4)));
    app.world.get_mut::<ScriptComponents>(owner).unwrap().slots[0].script_path = "assets/Replaced.js".into();
    click(&mut input, &painted, SELECT_ORIGIN, &mut state, &mut app);
    assert_eq!((state.selected, state.focus_panel), (Some(owner), FocusPanel::Hierarchy));
    assert!(state.script_ui.reveal.get().is_none());
    state.select_entity(None, &app);
    app.world.despawn(owner);
    let replacement = app.world.spawn(me_scene::SceneName("Owner".into())).id();
    assert_ne!(owner, replacement);
    state.focus_panel = FocusPanel::Console;
    click(&mut input, &painted, SELECT_ORIGIN, &mut state, &mut app);
    assert_eq!((state.selected, state.focus_panel), (None, FocusPanel::Console));
    assert!(state.selected_asset.is_none());
    click(&mut input, &painted, LOCATE_SCRIPT, &mut state, &mut app);
    assert_eq!(state.selected_asset, Some(state.project_root.join(mapped)));
    assert_eq!(state.focus_panel, FocusPanel::Project);
}

#[test]
fn audit_route_evicted_detail_buttons_ignore_old_layout_and_follow_repaint() {
    let old = "assets/Old.js";
    let new = "assets/New.js";
    let (_project, mut state, mut app) = fixture(&[old, new]);
    let first = app.world.spawn_empty().id();
    let last = app.world.spawn_empty().id();
    state.push_console("ERR", "first".into(), Some(source(first, old)), false);
    for _ in 1..256 { state.log("INFO", "filler"); }
    assert!(select_row(&mut state, 0));
    let painted = layout(&state, &app);
    state.push_console("ERR", "replacement tail".into(), Some(source(last, new)), false);
    assert!(state.console_selected.is_none());
    assert_eq!(detail_entry(&state).unwrap().message, "replacement tail");
    let mut input = EditorInputController::default();
    for id in [SELECT_ORIGIN, LOCATE_SCRIPT, "ConsoleRow_255"] {
        click(&mut input, &painted, id, &mut state, &mut app);
        assert_eq!((state.selected, state.focus_panel), (None, FocusPanel::Console), "{id}");
        assert!(state.selected_asset.is_none(), "{id}");
        assert!(state.console_selected.is_none(), "{id}");
    }
    let fresh = layout(&state, &app);
    click(&mut input, &fresh, SELECT_ORIGIN, &mut state, &mut app);
    assert_eq!(state.selected, Some(last));
    click(&mut input, &fresh, LOCATE_SCRIPT, &mut state, &mut app);
    assert_eq!(state.selected_asset, Some(state.project_root.join(new)));
}

#[test]
fn audit_route_alt_double_click_and_stack_frame_recheck_missing_sources() {
    let (_project, mut state, mut app) = fixture(&[]);
    let entity = app.world.spawn_empty().id();
    let origin = ScriptLogOrigin {
        stack_trace: "at first (assets/Deleted.ts:9:2)\nat second (assets/Absent.ts:31:8)".into(),
        ..source(entity, "assets/Missing.js")
    };
    state.push_console("ERR", "failure".into(), Some(origin), false);
    state.clipboard_text = "keep".into();
    let painted = layout(&state, &app);
    let mut input = EditorInputController::default();
    input.modifiers = ModifiersState::ALT;
    click(&mut input, &painted, "ConsoleRow_0", &mut state, &mut app);
    assert_eq!(state.console_selected, Some(0));
    assert_eq!(state.status_message, "failure");
    click(&mut input, &painted, "ConsoleRow_0", &mut state, &mut app);
    assert_eq!(state.status_message, "Source file missing or outside project assets (assets/Deleted.ts)");
    assert!(state.selected.is_none());
    input.modifiers = ModifiersState::empty();
    let fresh = layout(&state, &app);
    click(&mut input, &fresh, "ConsoleStackRow_1", &mut state, &mut app);
    assert_eq!(state.status_message, "Source file missing or outside project assets (assets/Absent.ts)");
    assert_eq!(state.clipboard_text, "keep");
}

#[test]
fn audit_route_alt_row_opens_filtered_record_and_stack_uses_its_own_frame() {
    let (_project, mut state, _app) = fixture(&["assets/源.ts", "assets/Helper.ts"]);
    let origin = ScriptLogOrigin {
        stack_trace: "at first (assets/源.ts:9:2)\nat second (assets/Helper.ts:31:8)".into(),
        ..Default::default()
    };
    state.log("INFO", "hidden");
    state.push_console("ERR", "target".into(), Some(origin), false);
    state.log("WARN", "other visible detail");
    assert!(view_command(&mut state, "ConsoleFilter_Info"));
    assert!(select_row(&mut state, 1));
    assert_eq!(state.console_selected, Some(2));
    for (id, alt_double, path, line, col) in [
        ("ConsoleRow_0", true, "assets/源.ts", 9, 2),
        ("ConsoleStackRow_1", false, "assets/Helper.ts", 31, 8),
    ] {
        let mut launches = 0;
        assert!(jump_command_with(&mut state, id, alt_double, |state, location| {
            assert_eq!((location.script_path.as_str(), location.line, location.col), (path, line, col));
            open_source_with(state, location, |args| {
                assert_eq!(args.len(), 3);
                assert_eq!(args[0], std::ffi::OsStr::new("--reuse-window"));
                assert_eq!(args[1], std::ffi::OsStr::new("--goto"));
                assert!(args[2].to_string_lossy().replace('\\', "/").ends_with(&format!("{path}:{line}:{col}")));
                launches += 1;
                Ok(())
            }, |_| panic!("unexpected association"), |_| panic!("unexpected clipboard write"));
        }));
        assert_eq!(launches, 1);
        assert_eq!(state.console_selected, Some(1));
    }
}
