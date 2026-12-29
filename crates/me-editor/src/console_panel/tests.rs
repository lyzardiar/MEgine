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
    state.code.debugger.paused = Some(script_debug_ui::PausedSite {
        pause_id: 1,
        location: SourceLocation { script_path: "assets/Test.ts".into(), line: 1, col: 1 },
        function: "onStart".into(),
        reason: "Breakpoint",
        entity: None,
    });
}

mod source_routes;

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
    state.log("ERROR", "Denied");
    state.log("WARNING", "newer warning");
    assert_eq!((state.console_logs[2].level, state.console_logs[3].level), ("ERR", "WARN"));
    assert!(crate::control_actions::handle_unity_command("Win_Console", &mut state, &mut app, None));
    assert!(!state.console_show_err && state.console_search == "hidden");
    assert!(crate::control_actions::handle_unity_command("StatusProblemsBtn", &mut state, &mut app, None));
    assert!(!state.console_show_err && !state.console_show_info && state.console_search == "hidden");
    assert_eq!(state.console_selected, Some(2));
    assert_eq!(detail_entry(&state).unwrap().message, "Denied");
    assert_eq!(display_rows(&state)[0].count, 2);
    assert_eq!(state.console_scroll, 0.0);
    assert!(key(&mut state, KeyCode::Escape, false, false, false, false));
    assert!(state.console_lookup.is_none() && detail_entry(&state).is_none());
    assert_eq!(state.console_search, "hidden");

    state.clear_console();
    state.log("WARN", "first");
    state.log("WARN", "last warning");
    state.console_search = "LAST".into();
    state.console_show_warn = false;
    paused(&mut state);
    script_debug_ui::paused_click(&mut state, "StatusProblemsBtn", false);
    assert_eq!(state.console_selected, Some(1));
    assert_eq!(state.console_search, "LAST");
    assert!(!state.console_show_warn && !state.console_show_info);
    assert_eq!(detail_entry(&state).unwrap().message, "last warning");
    assert!(state.code.debugger.action.is_none());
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
            auto_clear::PLAY,
            auto_clear::BUILD,
            auto_clear::RELOAD,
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
    for id in ["ConsoleClearBtn", "ConsoleErrorPauseBtn", auto_clear::PLAY, auto_clear::BUILD, auto_clear::RELOAD] {
        if id != "ConsoleErrorPauseBtn" { assert!(!enabled(&state, id)); }
        script_debug_ui::paused_click(&mut state, id, false);
    }
    assert_eq!(state.console_logs.len(), 2);
    assert!(!state.console_error_pause && !state.console_auto_clear.play);
    assert!(!state.console_auto_clear.build && !state.console_auto_clear.reload);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::KeyF), None, true, false, false, false);
    assert_eq!(state.focused_input, FocusedInput::ConsoleSearch);
    script_debug_ui::paused_key(&mut state, None, Some("无结果"), false, false, false, false);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::Enter), None, false, false, false, false);
    script_debug_ui::paused_key(&mut state, Some(KeyCode::KeyC), None, true, false, false, false);
    assert_eq!(state.status_message, "No visible console message to copy");
    script_debug_ui::paused_key(&mut state, Some(KeyCode::Escape), None, false, false, false, false);
    assert_eq!(detail_entry(&state).unwrap().message, "visible");
    assert!(state.code.debugger.action.is_none());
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

#[test]
fn console_jump_script_slot_ignores_other_owners_slots_and_stack_sources() {
    use crate::inspector_panel::script_input;
    use me_script::{ScriptComponents, ScriptSlot};
    let mut state = console();
    let mut app = crate::build_editor_app(true);
    let module = "assets/Shared.js";
    let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 4, script_path: module.into(), ..Default::default() }], 5);
    let owner = app.world.spawn((me_scene::SceneName("Same".into()), slots.clone())).id();
    let other = app.world.spawn((me_scene::SceneName("Same".into()), slots)).id();
    let origin = ScriptLogOrigin { script_path: module.into(), ..Default::default() };
    let exact = ScriptLogOrigin { entity_bits: Some(owner.to_bits()), slot_id: Some(4), ..origin.clone() };
    state.select_entity(Some(owner), &mut app);
    state.script_ui.focus_order.borrow_mut().push("ScriptJumpConsole_4".into());
    let jump = |state: &mut EditorState, app: &mut App| {
        assert!(script_input::press(state, app, "ScriptJumpConsole_4", [0.0; 2], false));
        assert_eq!(state.focus_panel, FocusPanel::Console);
    };
    state.log("INFO", "previous");
    assert!(select_row(&mut state, 0));
    let previous = state.console_selected;
    state.console_search = "previous".into();
    state.console_show_err = false;
    state.console_collapse = true;
    for _ in 0..2 { state.push_console("ERR", "exact".into(), Some(exact.clone()), false); }
    state.push_console("ERR", "module".into(), Some(origin.clone()), false);
    state.push_console("ERR", "other owner".into(), Some(ScriptLogOrigin { entity_bits: Some(other.to_bits()), ..exact.clone() }), false);
    state.push_console("ERR", "other slot".into(), Some(ScriptLogOrigin { slot_id: Some(9), ..exact.clone() }), false);
    state.push_console("ERR", "old script".into(), Some(ScriptLogOrigin { script_path: "assets/Old.js".into(), ..exact.clone() }), false);
    state.push_console("ERR", "stale identity".into(), Some(ScriptLogOrigin { entity_stable_id: Some(owner.to_bits() ^ 1), ..exact.clone() }), false);
    jump(&mut state, &mut app);
    assert_eq!(detail_entry(&state).unwrap().message, "exact");
    assert_eq!(state.console_selected, Some(2));
    assert_eq!(display_rows(&state).last().unwrap().count, 2);
    assert!(find_rect(&tree(&state, 419.0), "ConsoleBackBtn").is_some());
    assert!(view_command(&mut state, "ConsoleBackBtn"));
    assert_eq!(state.console_selected, previous);
    assert_eq!(detail_entry(&state).unwrap().message, "previous");
    assert!(!state.console_show_err && state.console_search == "previous");
    state.clear_console();
    state.push_console("ERR", "module".into(), Some(origin.clone()), false);
    state.push_console("ERR", "mapped helper".into(), Some(ScriptLogOrigin { script_path: "assets/Other.js".into(),
        source_location: Some(SourceLocation { script_path: module.into(), line: 1, col: 1 }), ..origin.clone() }), false);
    jump(&mut state, &mut app);
    assert_eq!(detail_entry(&state).unwrap().message, "module");
    state.clear_console();
    state.push_console("ERR", "other owner".into(), Some(ScriptLogOrigin { entity_bits: Some(other.to_bits()), ..exact }), false);
    state.log("INFO", "previous");
    jump(&mut state, &mut app);
    assert!(detail_entry(&state).is_none() && display_rows(&state).is_empty());
    assert!(!enabled(&state, "ConsoleCopyFullBtn"));
    assert!(key(&mut state, KeyCode::Escape, false, false, false, false));
    assert_eq!(detail_entry(&state).unwrap().message, "previous");
}

#[test]
fn console_jump_missing_problem_and_eviction_never_use_unrelated_tail() {
    let mut state = console();
    let mut app = crate::build_editor_app(true);
    state.log("INFO", "retained");
    assert!(crate::control_actions::handle_unity_command("StatusProblemsBtn", &mut state, &mut app, None));
    assert!(detail_entry(&state).is_none());
    state.log("ERR", "locate me");
    assert!(crate::control_actions::handle_unity_command("StatusProblemsBtn", &mut state, &mut app, None));
    for _ in 0..256 { state.log("INFO", "new record"); }
    assert!(detail_entry(&state).is_none() && state.console_selected.is_none());
    paused(&mut state);
    script_debug_ui::paused_click(&mut state, "ConsoleBackBtn", false);
    assert_eq!(detail_entry(&state).unwrap().message, "new record");
    assert!(state.code.debugger.action.is_none());
}

#[test]
fn console_jump_double_click_reveals_live_slot_or_remaining_script() {
    use crate::inspector_panel::script_console;
    use me_script::{ScriptComponents, ScriptSlot};
    use std::{fs, path::Path};
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/console-jump-tests");
    fs::create_dir_all(&base).unwrap();
    let tmp = me_project::StagingDir::new(&base).unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fs::create_dir(root.join("assets")).unwrap();
    let module = "assets/Shared.js";
    fs::write(root.join(module), "export default {}").unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_app(true);
    let slot = ScriptSlot { slot_id: 4, script_path: module.into(), ..Default::default() };
    let owner = app.world.spawn((me_scene::SceneName("Owner".into()), ScriptComponents::from_slots(vec![slot], 5))).id();
    let origin = ScriptLogOrigin { entity_bits: Some(owner.to_bits()), slot_id: Some(4), script_path: module.into(),
        source_location: Some(SourceLocation { script_path: "assets/Absent.ts".into(), line: 7, col: 1 }), ..Default::default() };
    state.clear_console();
    state.push_console("ERR", "source".into(), Some(origin), false);
    let double = |state: &mut EditorState, app: &mut App| assert!(script_console::command(state, app, "ConsoleRow_0", true));
    double(&mut state, &mut app);
    assert_eq!((state.selected, state.focus_panel), (Some(owner), FocusPanel::Inspector));
    assert_eq!(state.script_ui.reveal.get(), Some((owner, 4)));
    app.world.get_mut::<ScriptComponents>(owner).unwrap().slots[0].script_path = "assets/Replacement.js".into();
    double(&mut state, &mut app);
    assert_eq!(state.focus_panel, FocusPanel::Hierarchy);
    assert_eq!(state.script_ui.reveal.get(), None);
    app.world.despawn(owner);
    assert!(!script_console::can_select(&app, &state.console_logs[0]));
    double(&mut state, &mut app);
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert_eq!(state.selected_asset, Some(root.join(module)));
    state.selected_asset = None;
    paused(&mut state);
    assert!(script_console::command(&mut state, &mut app, "ConsoleLocateScriptBtn", false));
    assert!(state.selected_asset.is_none());
}

fn auto_clear_project() -> me_project::StagingDir {
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    std::fs::create_dir(project.path().join("assets")).unwrap();
    project
}

#[test]
fn console_auto_clear_preferences_round_trip_independently_from_narrow_toolbar() {
    let project = auto_clear_project();
    let root = project.path();
    let mut state = EditorState::for_project(root.into(), root.join("assets"));
    state.open_dock_panel("console", "Console", &["project"]);
    assert!(!state.console_auto_clear.play && !state.console_auto_clear.build && !state.console_auto_clear.reload);
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let mut click = |state: &mut EditorState, id| {
        let tree = tree(state, 180.0);
        let r = find_rect(&tree, id).unwrap();
        let (x, y) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
        assert_eq!(hover_name(&tree, x, y), id);
        input.handle_cursor_moved(x, y, Some(&tree), state, &mut app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, edge, &tree, state, &mut app, None);
        }
    };
    click(&mut state, auto_clear::PLAY);
    click(&mut state, auto_clear::BUILD);
    click(&mut state, auto_clear::RELOAD);
    click(&mut state, auto_clear::BUILD);
    let mut reopened = EditorState::for_project(root.into(), root.join("assets"));
    assert!(reopened.console_auto_clear.play && reopened.console_auto_clear.reload);
    assert!(!reopened.console_auto_clear.build && !reopened.console_error_pause);
    let entries = build_console_context_menu(&reopened);
    for (name, on) in [(auto_clear::PLAY, true), (auto_clear::BUILD, false), (auto_clear::RELOAD, true)] {
        assert!(entries.iter().any(|item| matches!(item, MenuEntry::Item { id, enabled: true, checked, .. } if id == name && *checked == on)));
    }
    let other = auto_clear_project();
    reopened = EditorState::for_project(other.path().into(), other.path().join("assets"));
    assert!(!reopened.console_auto_clear.play && !reopened.console_auto_clear.build && !reopened.console_auto_clear.reload);
    std::fs::write(root.join("Library/EditorLayouts/console.ron"), vec![b' '; 257]).unwrap();
    reopened = EditorState::for_project(root.into(), root.join("assets"));
    assert!(!reopened.console_auto_clear.play && !reopened.console_auto_clear.build && !reopened.console_auto_clear.reload);
}

#[test]
fn console_auto_clear_keeps_newer_selected_stack_and_folded_count() {
    let mut state = console();
    state.console_collapse = true;
    state.console_show_info = false;
    state.console_search = "diagnostic".into();
    let origin = ScriptLogOrigin { script_path: "assets/Example.js".into(), stack_trace: "test stack".into(), ..Default::default() };
    state.push_console("ERR", "diagnostic".into(), Some(origin.clone()), false);
    let checkpoint = state.console_checkpoint();
    state.log("INFO", "while waiting");
    for _ in 0..2 {
        state.push_console("ERR", "diagnostic".into(), Some(origin.clone()), false);
    }
    assert!(select_row(&mut state, 0));
    assert_eq!(display_rows(&state)[0].count, 3);
    state.clear_console_before(checkpoint);
    assert_eq!(state.console_logs.len(), 3);
    assert_eq!(display_rows(&state)[0].count, 2);
    assert_eq!(state.console_selected, Some(2));
    assert_eq!(detail_entry(&state).unwrap().origin.as_ref().unwrap().stack_trace, "test stack");
    assert!(!state.console_show_info && state.console_search == "diagnostic");
    for _ in 0..256 { state.log("INFO", "after checkpoint"); }
    state.clear_console_before(checkpoint);
    assert_eq!(state.console_logs.len(), 256);
}

#[test]
fn console_auto_clear_play_only_clears_accepted_entry_before_startup_errors() {
    let project = auto_clear_project();
    let root = project.path();
    let mut state = EditorState::for_project(root.into(), root.join("assets"));
    state.console_auto_clear.play = true;
    state.log("INFO", "from Edit");
    let mut app = crate::build_editor_app(true);
    state.enter_play_mode_with(&mut app, |_, _, _| Err(me_script::ScriptError::Js("Play startup diagnostic".into()).into()));
    assert!(state.is_playing);
    assert!(!state.console_logs.iter().any(|row| row.message == "from Edit"));
    assert!(state.console_logs.iter().any(|row| row.level == "ERR" && row.message.contains("Play startup diagnostic")));
    state.enter_play_mode_with(&mut app, |_, _, _| panic!("already in Play"));
    assert!(state.console_logs.iter().any(|row| row.level == "ERR" && row.message.contains("Play startup diagnostic")));
    state.exit_play_mode(&mut app);
}

#[test]
fn console_audit_eviction_preserves_surviving_selection_and_resets_evicted_detail() {
    let mut state = console();
    state.log("ERROR", "first error");
    state.log("WARNING", "second warning\nnext detail line");
    for index in 2..256 {
        state.log("INFO", format!("retained info {index}"));
    }
    assert!(select_row(&mut state, 1));
    state.script_ui.console_detail_scroll = 1;
    tree(&state, 419.0);
    scroll_list(&mut state, 1000.0);
    assert!(state.console_scroll > 0.0);

    state.log("INFO", "257th record");
    assert_eq!(state.console_logs.len(), 256);
    assert_eq!(state.console_selected, Some(0));
    assert_eq!(detail_entry(&state).unwrap().level, "WARN");
    assert_eq!(state.script_ui.console_detail_scroll, 1);
    let visible = tree(&state, 419.0);
    let count = |id| visible.iter().find_map(|(_, node)| (node.name == id).then_some(node.accessible_label.as_deref()).flatten()).unwrap();
    assert_eq!(count("ConsoleFilter_Err"), "Err (0)");
    assert_eq!(count("ConsoleFilter_Warn"), "Warn (1)");
    assert_eq!(count("ConsoleFilter_Info"), "Info (255)");
    assert!(find_rect(&visible, "ConsoleRow_0").is_some());

    state.log("INFO", "258th record");
    assert_eq!(state.console_selected, None);
    assert_eq!(state.script_ui.console_detail_scroll, 0);
    assert_eq!(detail_entry(&state).unwrap().message, "258th record");
    assert!(key(&mut state, KeyCode::End, false, false, false, false));
    assert_eq!(state.console_scroll, 0.0);
    assert_eq!(state.console_selected, Some(255));
    assert!(find_rect(&tree(&state, 419.0), "ConsoleRow_255").is_some());
}

#[test]
fn console_audit_dock_focus_and_view_follow_maximize_switch_and_floating_close() {
    use crate::control_actions::handle_unity_command;
    use me_ui::{DockNode, DockTab};
    let mut state = console();
    let mut app = crate::build_editor_app(true);
    let command = |id: &str, state: &mut EditorState, app: &mut App| {
        assert!(handle_unity_command(id, state, app, None), "{id}");
    };
    state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("project", "Project", true), DockTab::new("console", "Console", true)],
        active: 0,
    };
    state.focus_panel = FocusPanel::Project;
    state.log("WARN", "keep this message");
    state.console_search = "keep".into();
    assert!(select_row(&mut state, 0));
    state.focus_panel = FocusPanel::Project;

    command("DockMenu_r_1", &mut state, &mut app);
    command("DockCtx_Maximize", &mut state, &mut app);
    state.close_menus();
    assert!(focused(&state));
    assert_eq!(state.dock.maximized.as_ref().unwrap().id, "console");
    let mut input = EditorInputController::default();
    input.modifiers = ModifiersState::SHIFT;
    input.route_key(EditorKeyInput { code: Some(KeyCode::Space), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(state.dock.maximized.is_none() && focused(&state));
    assert_eq!(detail_entry(&state).unwrap().message, "keep this message");

    assert!(key(&mut state, KeyCode::KeyF, true, false, false, false));
    state.ime_preedit = "候補".into();
    command("DockMax_r_0", &mut state, &mut app);
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert_eq!(state.focused_input, FocusedInput::None);
    assert!(state.ime_preedit.is_empty());
    command("Win_Console", &mut state, &mut app);
    assert!(state.dock.maximized.is_none() && focused(&state));
    command("DockMenu_r_1", &mut state, &mut app);
    command("DockCtx_Float", &mut state, &mut app);
    let window = state.dock.floating[0].window_id;
    assert!(focused(&state));
    command(&format!("FloatClose_{window}"), &mut state, &mut app);
    assert!(!state.dock.is_tab_present("console"));
    assert_eq!(state.focus_panel, FocusPanel::Project);
    command("Win_Console", &mut state, &mut app);
    assert!(focused(&state) && state.console_search == "keep");
    assert_eq!(detail_entry(&state).unwrap().message, "keep this message");
}

#[test]
fn console_audit_locates_mapped_script_and_ide_rejects_outside_assets() {
    use crate::inspector_panel::script_console;
    use crate::script_debug_ui::{jump_command_with, open_source_with};
    use std::{fs, io};

    let project = auto_clear_project();
    let root = project.path().canonicalize().unwrap();
    let module = "assets/Main.js";
    let mapped = "assets/源.ts";
    for path in [module, mapped, "Outside.ts"] {
        fs::write(root.join(path), "export default {}").unwrap();
    }
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = App::new();
    let origin = |path: &str| ScriptLogOrigin {
        script_path: module.into(),
        source_location: Some(SourceLocation { script_path: path.into(), line: 7, col: 0 }),
        ..Default::default()
    };
    state.clear_console();
    state.push_console("WARN", "mapped".into(), Some(origin(mapped)), false);
    assert!(script_console::command(&mut state, &mut app, "ConsoleLocateScriptBtn", false));
    assert_eq!(state.selected_asset, Some(root.join(mapped)));
    state.clipboard_text = "keep clipboard".into();
    assert!(jump_command_with(&mut state, "ConsoleOpenIdeBtn", false, |state, location| {
        open_source_with(state, location, |args| {
            assert!(args[2].to_string_lossy().ends_with("源.ts:7:1"));
            Err(io::ErrorKind::NotFound.into())
        }, |path| path.ends_with("源.ts"), |text| {
            assert_eq!(text, "assets/源.ts:7 (col ?)");
            false
        });
    }));
    assert_eq!(state.clipboard_text, "keep clipboard");

    for path in ["Outside.ts", "assets/../Outside.ts", "assets/Absent.ts"] {
        state.clear_console();
        state.push_console("WARN", "unavailable mapped file".into(), Some(origin(path)), false);
        assert!(script_console::command(&mut state, &mut app, "ConsoleLocateScriptBtn", false));
        assert_eq!(state.selected_asset, Some(root.join(module)));
        assert!(jump_command_with(&mut state, "ConsoleOpenIdeBtn", false, |state, location| {
            open_source_with(state, location, |_| panic!("unsafe IDE invocation"), |_| panic!("unsafe association"), |_| panic!("unsafe clipboard write"));
        }));
        assert!(state.status_message.contains("Source file missing or outside project assets"));
        assert_eq!(state.clipboard_text, "keep clipboard");
    }
}
