use super::*;

#[test]
fn top_probe_help_pointer_routes_about_and_shortcuts_to_console() {
    let mut editor = Workspace::new(760.0);
    for (id, marker) in [
        (
            "HelpAboutBtn",
            concat!("MEngine v", env!("CARGO_PKG_VERSION")),
        ),
        ("HelpShortcutsBtn", "Ctrl+P Play"),
    ] {
        editor.menu("Menu_Help", OpenMenu::Help);
        let previous = editor.state.console_logs.len();
        editor.row(PRIMARY, id);
        assert_eq!(editor.state.console_logs.len(), previous + 1);
        assert!(
            editor
                .state
                .console_logs
                .back()
                .unwrap()
                .message
                .contains(marker)
        );
        assert_eq!(editor.state.open_menu, OpenMenu::None);
    }
}

#[test]
fn top_probe_flat_help_and_toolbar_layout_support_key_navigation_and_activation() {
    let mut editor = Workspace::new(760.0);
    for (key, id, marker) in [
        (KeyCode::Home, "HelpAboutBtn", "MEngine v"),
        (KeyCode::End, "HelpShortcutsBtn", "Ctrl+P Play"),
    ] {
        editor.menu("Menu_Help", OpenMenu::Help);
        editor.key(key, NO_MODS);
        assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some(id));
        let previous = editor.state.console_logs.len();
        editor.key(KeyCode::Enter, NO_MODS);
        assert_eq!(editor.state.console_logs.len(), previous + 1);
        assert!(
            editor
                .state
                .console_logs
                .back()
                .unwrap()
                .message
                .contains(marker)
        );
        assert_eq!(editor.state.open_menu, OpenMenu::None);
    }

    editor.menu("LayoutMenuBtn", OpenMenu::Layout);
    editor.key(KeyCode::Home, NO_MODS);
    assert_eq!(
        editor.state.menu_navigation.focus.as_deref(),
        Some("Layout_Default")
    );
    editor.key(KeyCode::ArrowDown, NO_MODS);
    assert_eq!(
        editor.state.menu_navigation.focus.as_deref(),
        Some("Layout_TwoByThree")
    );
    editor.key(KeyCode::Enter, NO_MODS);
    assert_eq!(editor.state.layout, EditorLayout::TwoByThree);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
}

#[test]
fn top_probe_narrow_title_controls_have_unobscured_centers() {
    let mut editor = Workspace::new(640.0);
    for width in [320.0, 359.0, 360.0, 480.0, 560.0, 600.0, 640.0, 700.0, 719.0, 720.0, 760.0, 880.0, 1024.0] {
        editor.size[0] = width;
        let tree = editor.tree();
        for id in [
            "Menu_File",
            "Menu_Edit",
            "Menu_Assets",
            "Menu_GameObject",
            "Menu_Component",
            "Menu_Window",
            "Menu_Help",
            "PlayButton",
            "PauseButton",
            "StepButton",
            "WinMinBtn",
            "WinMaxBtn",
            "WinCloseBtn",
        ] {
            let rect = crate::workspace::find_rect(&tree, id)
                .unwrap_or_else(|| panic!("{id} missing at {width}"));
            let center = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
            assert!(rect.x >= 0.0 && rect.width >= 22.0 && rect.x + rect.width <= width, "{id} exceeded {width}px: {rect:?}");
            assert_eq!(
                crate::controls_ctx::hover_name(&tree, center[0], center[1]),
                id,
                "at {width}px"
            );
        }
    }

    editor.size[0] = 360.0;
    let tree = editor.tree();
    let window = crate::workspace::find_rect(&tree, "Menu_Window").unwrap();
    let [x, y] = editor.point(&tree, window, "Menu_Window", None);
    let hovered = crate::controls_ctx::hover_name(&tree, x, y);
    editor.input.handle_cursor_moved_with_hover(x, y, Some(&tree), Some(&hovered), &mut editor.state, &mut editor.app);
    editor.state.flush_game_pointer(&mut editor.app);
    editor.state.hovered = hovered;
    assert_eq!(named_label(&editor.tree(), "CompactMenuHint"), "Window");
    editor.menu("Menu_Window", OpenMenu::Window);
    assert!(crate::workspace::find_rect(&editor.tree(), "CompactMenuHint").is_none());
    editor.key(KeyCode::Escape, NO_MODS);
    editor.size[0] = 640.0;
    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    editor.click("PauseButton");
    assert!(editor.state.is_paused);
    let steps = editor.state.play_step_count;
    editor.click("StepButton");
    assert_eq!(editor.state.play_step_count, steps + 1);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-layouts");
    editor.row(FLYOUT, "Layout_Tall");
    assert_eq!(editor.state.layout, EditorLayout::Tall);
}

#[test]
fn top_probe_compact_toolbar_code_chat_layout_roundtrip() {
    use crate::state::FocusedInput;
    let mut editor = Workspace::new(480.0);
    editor.menu("LayoutMenuBtn", OpenMenu::Layout);
    assert_eq!(row_label(&editor.tree(), PRIMARY, "Layout_CodeChat"), "Code + Chat");
    assert!(!checked(&editor.tree(), PRIMARY, "Layout_CodeChat"));
    editor.row(PRIMARY, "Layout_CodeChat");
    assert_eq!(editor.state.layout, EditorLayout::CodeChat);
    assert_eq!(editor.state.focus_panel, FocusPanel::CodeEditor);
    assert_eq!(editor.state.open_menu, OpenMenu::None);

    let tree = editor.tree();
    let [code, chat] = ["code_editor", "copilot"].map(|id| {
        assert!(editor.state.dock.is_tab_active(id));
        let (path, _) = editor.state.dock.tab_location(id).unwrap();
        crate::workspace::find_rect(&tree, &format!("DockPane_{path}")).unwrap()
    });
    assert!(code.width > 0.0 && code.height > 0.0 && chat.width > 0.0 && chat.height > 0.0);
    assert!(code.x + code.width <= chat.x + 1.0 && chat.x + chat.width <= editor.size[0] + 1.0);
    for id in ["scene_view", "game_view"] {
        assert!(editor.state.dock.is_tab_present(id));
        assert!(!editor.state.dock.is_tab_active(id));
    }

    editor.click("AgentPromptInput");
    assert_eq!(editor.state.focused_input, FocusedInput::AgentPrompt);
    editor.menu("LayoutMenuBtn", OpenMenu::Layout);
    assert!(checked(&editor.tree(), PRIMARY, "Layout_CodeChat"));
    editor.row(PRIMARY, "Layout_Default");
    assert_eq!(editor.state.layout, EditorLayout::Default);
    assert_ne!(editor.state.focus_panel, FocusPanel::CodeEditor);
    assert!(!matches!(editor.state.focused_input, FocusedInput::CodeEditor | FocusedInput::AgentPrompt));
    assert!(editor.state.dock.is_tab_active("scene_view"));
    let scene = crate::workspace::find_rect(&editor.tree(), "scene_view").unwrap();
    assert!(scene.width > 0.0 && scene.height > 0.0);
}

#[test]
fn top_probe_compact_toolbar_code_chat_readable_tabs_and_close_targets() {
    for width in [480.0, 640.0, 800.0, 880.0, 1024.0, 1440.0] {
        let mut editor = Workspace::new(width);
        editor.state.apply_layout(EditorLayout::CodeChat);
        for (target, name) in [("inspector", "Inspector"), ("copilot", "AI Chat")] {
            let (path, index) = editor.state.dock.tab_location(target).unwrap();
            let tab = format!("DockTab_{path}_{index}");
            let close = format!("DockClose_{path}_{index}");
            editor.state.hovered.clear();
            let tree = editor.tree();
            let button = tree.iter().find(|(_, n)| n.name == tab).unwrap().1;
            let rect = button.computed_rect;
            let title = format!("{tab}::lbl");
            if let Some((_, label)) = tree.iter().find(|(_, n)| n.name == title) {
                assert_eq!(text(label), name);
                assert!(label.computed_rect.width + 0.5 >= crate::kit::measure(name, 11.5, label.style.font), "{width} {name}");
            } else {
                assert!(width < 800.0, "{width} {name} reduced to icon in {rect:?}");
                assert_eq!(button.accessible_label.as_deref(), Some(name));
                let icon = crate::workspace::find_rect(&tree, &format!("{tab}::ic")).unwrap();
                assert!(icon.x >= rect.x && icon.x + icon.width <= rect.x + rect.width);
            }
            editor.state.hovered = tab.clone();
            let hovered = editor.tree();
            assert_eq!(crate::controls_ctx::hover_name(&hovered, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), tab);
            if rect.width >= 40.0 {
                let x = crate::workspace::find_rect(&hovered, &close).unwrap();
                editor.point(&hovered, x, &close, None);
                assert!(x.x + x.width <= rect.x + rect.width + 0.5);
            }
            editor.click(&tab);
            assert!(editor.state.dock.is_tab_active(target));
        }
    }
}

#[test]
fn top_probe_compact_toolbar_code_chat_shares_title_space_and_closes_on_hover() {
    // Force the wider title past half of the 118 px tab strip even on narrower system fonts.
    let wide = (1..=16).map(|n| "W".repeat(n)).find(|s| crate::kit::measure(s, 11.5, me_ui::FontKind::Sans) > 51.0).unwrap();
    for reverse in [false, true] {
        let mut editor = Workspace::new(800.0);
        editor.state.apply_layout(EditorLayout::CodeChat);
        let DockNode::Split { second, .. } = &mut editor.state.dock.main else { unreachable!() };
        let DockNode::Tabs { tabs, active } = second.as_mut() else { unreachable!() };
        tabs[0].title = "AI".into();
        tabs[1].title = wide.clone();
        if reverse {
            tabs.reverse();
            *active = 1;
        }
        let tree = editor.tree();
        let (path, index) = editor.state.dock.tab_location("inspector").unwrap();
        let tab = format!("DockTab_{path}_{index}");
        let close = format!("DockClose_{path}_{index}");
        for i in 0..2 {
            let id = format!("DockTab_{path}_{i}::lbl");
            let label = tree.iter().find(|(_, n)| n.name == id).unwrap().1;
            assert!(label.computed_rect.width + 0.5 >= crate::kit::measure(text(label), 11.5, label.style.font));
        }
        for id in [&tab, &close] {
            let tree = editor.tree();
            let rect = crate::workspace::find_rect(&tree, id).unwrap();
            let [x, y] = editor.point(&tree, rect, id, None);
            editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        }
        editor.click(&close);
        assert!(!editor.state.dock.is_tab_present("inspector"));
        assert!(editor.state.dock.is_tab_active("copilot"));
    }
}

#[test]
fn top_probe_terminal_toolbar_layout_buttons_restore_each_preset_and_clear_floating() {
    use me_ui::DockWorkspace;
    let mut editor = Workspace::new(880.0);
    let entity = editor.spawn();
    let history = editor.history();
    let game_size = crate::state::GameAspect::Fixed([900, 580]);
    editor.state.game_aspect = game_size;
    for (command, label, layout, expected) in [
        (
            "Layout_TwoByThree",
            "2 by 3 (Scene + Game)",
            EditorLayout::TwoByThree,
            DockWorkspace::unity_two_by_three_layout(),
        ),
        (
            "Layout_Tall",
            "Tall",
            EditorLayout::Tall,
            DockWorkspace::unity_tall_layout(),
        ),
        (
            "Layout_Wide",
            "Wide",
            EditorLayout::Wide,
            DockWorkspace::unity_wide_layout(),
        ),
        (
            "Layout_Default",
            "Default",
            EditorLayout::Default,
            DockWorkspace::default_editor_layout(),
        ),
    ] {
        let mut dock = DockWorkspace::default_editor_layout();
        assert!(
            dock.float_existing_tab("r011", 0, [270.0, 110.0], [360.0, 250.0])
                .is_some()
        );
        dock.maximized = Some(DockTab::new("scene_view", "Scene", false));
        editor.state.dock = dock;
        editor.menu("LayoutMenuBtn", OpenMenu::Layout);
        assert_eq!(row_label(&editor.tree(), PRIMARY, command), label);
        assert!(!checked(&editor.tree(), PRIMARY, command));
        editor.row(PRIMARY, command);
        assert_eq!(editor.state.layout, layout);
        assert_eq!(
            ron::to_string(&editor.state.dock).unwrap(),
            ron::to_string(&expected).unwrap()
        );
        assert!(editor.state.dock.floating.is_empty() && editor.state.dock.maximized.is_none());
        assert_eq!(editor.state.game_aspect, game_size);
        assert_eq!(editor.state.selected, Some(entity));
        assert_eq!(editor.history(), history);
        editor.menu("LayoutMenuBtn", OpenMenu::Layout);
        assert!(checked(&editor.tree(), PRIMARY, command));
        editor.key(KeyCode::Escape, NO_MODS);

        editor.size[0] = 760.0;
        let tree = editor.tree();
        let scene = crate::workspace::find_rect(&tree, "scene_view").unwrap();
        assert!(scene.width > 0.0 && scene.height > 0.0);
        if layout == EditorLayout::TwoByThree {
            let game = crate::workspace::find_rect(&tree, "game_view").unwrap();
            assert!(game.width > 0.0 && game.height > 0.0);
            assert!(scene.y + scene.height <= game.y + 1.0);
        }
        editor.size[0] = 880.0;
    }
}
