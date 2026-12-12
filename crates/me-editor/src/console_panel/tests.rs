use super::*;
use crate::{
    context_menus::build_console_context_menu,
    controls::EditorInputController,
    controls_ctx::hover_name,
    keyboard::EditorKeyInput,
    menu_engine::MenuEntry,
    state::{FocusPanel, OpenMenu},
    workspace::find_rect,
};
use me_script::{ScriptLogOrigin, SourceLocation};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{KeyCode, ModifiersState},
};

fn console() -> EditorState {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-audit/console-fixture");
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.clear_console();
    state.open_dock_panel("console", "Console", &["project"]);
    state.focus_panel = FocusPanel::Console;
    state
}

fn enabled(state: &EditorState, name: &str) -> bool {
    build_console_context_menu(state)
        .iter()
        .any(|item| matches!(item, MenuEntry::Item { id, enabled: true, .. } if id == name))
}

fn tree(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_console_body(&mut tree, &App::new(), state, width, 240.0);
    tree.set_root(root);
    tree.compute_layout(width, 240.0);
    tree
}

fn paused(state: &mut EditorState) {
    state.script_debug.paused = Some(script_debug_ui::PausedSite {
        location: SourceLocation { script_path: "assets/Test.ts".into(), line: 1, col: 1 },
        function: "onStart".into(),
        reason: "Breakpoint",
        entity: None,
    });
}

#[test]
fn copy_targets_filtered_detail_and_preserves_clipboard_on_empty_or_failure() {
    let mut state = console();
    state.log("INFO", "hidden selection");
    state.log("WARN", "可见 🧊\nsecond line");
    state.log("INFO", "hidden tail");
    state.console_logs[1].time = "00:00:02.003".into();
    assert!(select_row(&mut state, 0));
    assert!(view_command(&mut state, "ConsoleFilter_Info"));
    assert_eq!(state.console_selected, Some(0));
    for id in ["ConsoleCopyMsgBtn", "ConsoleDetailCopyBtn"] {
        input::copy_with(&mut state, id, |value| {
            assert_eq!(value, "可见 🧊\nsecond line");
            true
        });
        assert_eq!(state.clipboard_text, "可见 🧊\nsecond line");
    }
    assert!(!enabled(&state, "ConsoleCopyStackBtn"));
    assert!(view_command(&mut state, "ConsoleTimestampBtn"));
    let full = "[00:00:02.003] WARN: 可见 🧊\nsecond line";
    input::copy_with(&mut state, "ConsoleCopyFullBtn", |value| {
        assert_eq!(value, full);
        true
    });
    assert_eq!(state.clipboard_text, full);
    input::copy_with(&mut state, "ConsoleCopyMsgBtn", |_| false);
    assert_eq!(state.status_message, "System clipboard unavailable");
    assert_eq!(state.clipboard_text, full);
    assert!(view_command(&mut state, "ConsoleFilter_Warn"));
    for id in ["ConsoleCopyMsgBtn", "ConsoleCopyFullBtn", "ConsoleCopyStackBtn"] {
        assert!(!enabled(&state, id));
        input::copy_with(&mut state, id, |_| panic!("filtered-out record copied"));
    }
    assert_eq!(state.clipboard_text, full);
    assert!(enabled(&state, "ConsoleClearBtn"));
    assert!(view_command(&mut state, "ConsoleFilter_Info"));
    assert_eq!(detail_entry(&state).unwrap().message, "hidden selection");
}

#[test]
fn collapsed_stack_keeps_source_identity_and_mapped_location() {
    let mut state = console();
    let origin = ScriptLogOrigin {
        script_path: "assets/out.js".into(),
        line: Some(99),
        col: Some(4),
        entity_bits: Some(1),
        entity_name: Some("Hero".into()),
        slot_id: Some(7),
        hook: "onUpdate".into(),
        stack_trace: "at move (assets/Other.ts:4:1)".into(),
        source_location: Some(SourceLocation { script_path: "assets/Über.ts".into(), line: 20, col: 3 }),
        ..Default::default()
    };
    for (frame, entity_bits) in [(5, 1), (6, 2), (7, 1)] {
        state.push_console(
            "ERR",
            "Boom".into(),
            Some(ScriptLogOrigin { frame, entity_bits: Some(entity_bits), ..origin.clone() }),
            false,
        );
    }
    assert!(select_row(&mut state, 0));
    assert!(view_command(&mut state, "ConsoleCollapseBtn"));
    for search in ["ÜBER.TS", "hero", "other.ts", "onupdate"] {
        state.console_search = search.into();
        let rows = display_rows(&state);
        assert_eq!((rows.len(), rows[0].index, rows[0].count, rows[1].index), (2, 0, 2, 1));
    }
    assert!(enabled(&state, "ConsoleCopyStackBtn"));
    assert!(detail_text(detail_entry(&state).unwrap()).contains("assets/Über.ts:20:3"));
    input::copy_with(&mut state, "ConsoleCopyStackBtn", |value| {
        assert!(value.contains("Hero · slot 7 · onUpdate · frame 5\nassets/Über.ts:20:3\nat move"));
        assert!(!value.contains(":99:4"));
        true
    });
    assert!(select_row(&mut state, 1));
    assert_eq!(state.console_selected, Some(1));
    assert_eq!(display_rows(&state)[0].index, 2);
}

#[test]
fn status_counts_reveal_latest_error_or_warning_without_resetting_compatible_filters() {
    let mut state = console();
    let mut app = crate::build_editor_app(true);
    state.console_page_rows.set(1);
    state.console_collapse = true;
    state.console_show_err = false;
    state.console_show_info = false;
    state.console_search = "hidden".into();
    state.log("ERR", "Denied");
    state.log("WARN", "warning");
    state.log("ERR", "Denied");
    state.log("WARN", "newer warning");
    assert!(crate::control_actions::handle_unity_command("Win_Console", &mut state, &mut app, None));
    assert!(!state.console_show_err && state.console_search == "hidden");
    assert!(crate::control_actions::handle_unity_command("StatusProblemsBtn", &mut state, &mut app, None));
    assert!(state.console_show_err && !state.console_show_info && state.console_search.is_empty());
    assert_eq!(state.console_selected, Some(2));
    assert_eq!(detail_entry(&state).unwrap().message, "Denied");
    assert_eq!(display_rows(&state)[0].count, 2);
    assert_eq!(state.console_scroll, 2.0);

    state.clear_console();
    state.log("WARN", "first");
    state.log("WARN", "last warning");
    state.console_search = "LAST".into();
    state.console_show_warn = false;
    paused(&mut state);
    script_debug_ui::paused_click(&mut state, "StatusProblemsBtn", false);
    assert_eq!(state.console_selected, Some(1));
    assert_eq!(state.console_search, "LAST");
    assert!(state.console_show_warn && !state.console_show_info);
    assert_eq!(detail_entry(&state).unwrap().message, "last warning");
    assert!(state.script_debug.action.is_none());
}

#[test]
fn filtered_navigation_and_scroll_stay_inside_rendered_page() {
    let mut state = console();
    for i in 0..24 {
        state.log(if i % 2 == 0 { "INFO" } else { "WARN" }, format!("message {i}"));
    }
    view_command(&mut state, "ConsoleFilter_Info");
    state.console_page_rows.set(3);
    scroll_list(&mut state, 99.0);
    assert_eq!(state.console_scroll, 9.0);
    scroll_list(&mut state, -1.0);
    assert_eq!(state.console_scroll, 6.0);
    for (code, record, scroll) in [
        (KeyCode::Home, 1, 9.0),
        (KeyCode::ArrowDown, 3, 9.0),
        (KeyCode::PageDown, 9, 7.0),
        (KeyCode::End, 23, 0.0),
        (KeyCode::ArrowUp, 21, 0.0),
        (KeyCode::PageUp, 15, 2.0),
    ] {
        state.script_ui.console_detail_scroll = 10;
        assert!(key(&mut state, code, false, false, false, false));
        assert_eq!(state.console_selected, Some(record));
        assert_eq!(state.console_scroll, scroll);
        assert_eq!(state.script_ui.console_detail_scroll, 0);
    }
    state.clear_console();
    assert_eq!((state.console_scroll, state.console_selected), (0.0, None));
    assert!(!enabled(&state, "ConsoleClearBtn"));
}

#[test]
fn toolbar_copy_and_timestamp_are_reachable_at_narrow_widths() {
    let mut state = console();
    state.log("INFO", "match");
    state.console_search = "match".into();
    for width in [180.0, 256.0, 419.0, 760.0] {
        let tree = tree(&state, width);
        for id in [
            "ConsoleClearBtn",
            "ConsoleCollapseBtn",
            "ConsoleClearOnPlayBtn",
            "ConsoleErrorPauseBtn",
            "ConsoleSearchInput",
            "ConsoleClearSearchBtn",
            "ConsoleFilter_Info",
            "ConsoleFilter_Warn",
            "ConsoleFilter_Err",
            "ConsoleDetailCopyBtn",
        ] {
            let r = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
            assert!(r.x >= 0.0 && r.x + r.width <= width + 0.1, "{id} {width}: {r:?}");
            assert_eq!(hover_name(&tree, r.x + r.width / 2.0, r.y + r.height / 2.0), id);
        }
        assert!(find_rect(&tree, "ConsoleRow_0::t").is_some());
    }
    view_command(&mut state, "ConsoleTimestampBtn");
    assert!(find_rect(&tree(&state, 256.0), "ConsoleRow_0::t").is_none());
    view_command(&mut state, "ConsoleClearSearchBtn");
    assert!(state.console_search.is_empty());
}

#[test]
fn paused_console_context_search_and_copy_respect_debug_lock() {
    let mut state = console();
    paused(&mut state);
    state.log("INFO", "hidden");
    state.log("WARN", "visible");
    script_debug_ui::paused_click(&mut state, "ConsoleFilter_Info", false);
    let tree = tree(&state, 419.0);
    let row = find_rect(&tree, "ConsoleRow_0").unwrap();
    let xy = [row.x + row.width / 2.0, row.y + row.height / 2.0];
    assert!(script_debug_ui::guard_mouse(&mut state, MouseButton::Right, ElementState::Pressed, &tree, xy));
    assert_eq!(state.open_menu, OpenMenu::ConsoleContext);
    assert_eq!(state.console_selected, Some(1));
    assert!(!enabled(&state, "ConsoleClearBtn"));
    assert!(enabled(&state, "ConsoleCopyFullBtn"));
    script_debug_ui::paused_click(&mut state, "ConsoleTimestampBtn", false);
    assert!(!state.console_show_timestamp);
    assert_eq!(state.open_menu, OpenMenu::None);
    for id in ["ConsoleClearBtn", "ConsoleErrorPauseBtn", "ConsoleClearOnPlayBtn"] {
        script_debug_ui::paused_click(&mut state, id, false);
    }
    assert_eq!(state.console_logs.len(), 2);
    assert!(!state.console_error_pause && !state.console_clear_on_play);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::KeyF), None, true, false, false, false);
    assert_eq!(state.focused_input, FocusedInput::ConsoleSearch);
    script_debug_ui::paused_key(&mut state, None, Some("无结果"), false, false, false, false);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::Enter), None, false, false, false, false);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::KeyC), None, true, false, false, false);
    assert_eq!(state.status_message, "No visible console message to copy");
    script_debug_ui::paused_key(&mut state, Some(KeyCode::Escape), None, false, false, false, false);
    assert_eq!(detail_entry(&state).unwrap().message, "visible");
    assert!(state.script_debug.action.is_none());
}

#[test]
fn console_shortcuts_do_not_copy_or_delete_selected_entity() {
    let mut state = console();
    let mut app = crate::build_editor_app(true);
    state.select_by_name(&mut app, "HeroSphere");
    let selected = state.selected.unwrap();
    state.focus_panel = FocusPanel::Hierarchy;
    assert!(crate::control_actions::handle_unity_command("StatusProblemsBtn", &mut state, &mut app, None));
    assert!(focused(&state));
    state.clear_console();
    let mut controls = EditorInputController::default();
    let mut tap = |state: &mut EditorState, code: KeyCode, ctrl: bool| {
        controls.modifiers = if ctrl { ModifiersState::CONTROL } else { ModifiersState::empty() };
        for pressed in [true, false] {
            controls.route_key(
                EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                state,
                &mut app,
                None,
            );
        }
    };
    tap(&mut state, KeyCode::KeyC, true);
    assert_eq!(state.status_message, "No visible console message to copy");
    assert!(state.copied_entity.is_none());
    tap(&mut state, KeyCode::Delete, false);
    assert_eq!(state.selected, Some(selected));
    tap(&mut state, KeyCode::KeyF, true);
    state.console_scroll = 10.0;
    state.script_ui.console_detail_scroll = 2;
    crate::keyboard::push_text(&mut state, "测试\n");
    assert_eq!(state.console_search, "测试");
    assert_eq!((state.console_scroll, state.script_ui.console_detail_scroll), (0.0, 0));
    tap(&mut state, KeyCode::Escape, false);
    assert!(state.console_search.is_empty());
    assert_eq!(state.focused_input, FocusedInput::None);
    state.focus_panel = FocusPanel::Hierarchy;
    assert!(!key(&mut state, KeyCode::KeyC, true, false, false, false));
    assert!(app.world.get_entity(selected).is_ok());
}
