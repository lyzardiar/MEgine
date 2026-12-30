use super::*;

#[test]
fn top_probe_window_layout_presets_checks_and_saved_layout_roundtrip() {
    let mut editor = Workspace::new(760.0);
    let window_menu = |editor: &mut Workspace| {
        editor.menu("Menu_Window", OpenMenu::Window);
        editor.branch("win-layouts");
    };
    let mut previous = "Layout_Default";
    for (id, layout) in [
        ("Layout_TwoByThree", EditorLayout::TwoByThree),
        ("Layout_Tall", EditorLayout::Tall),
        ("Layout_Wide", EditorLayout::Wide),
        ("Layout_CodeChat", EditorLayout::CodeChat),
        ("Layout_Default", EditorLayout::Default),
    ] {
        window_menu(&mut editor);
        assert!(checked(&editor.tree(), FLYOUT, previous));
        assert!(!checked(&editor.tree(), FLYOUT, id));
        if layout == EditorLayout::CodeChat {
            assert_eq!(row_label(&editor.tree(), FLYOUT, id), "Code + Chat");
        }
        editor.row(FLYOUT, id);
        assert_eq!(editor.state.layout, layout);
        previous = id;
    }

    window_menu(&mut editor);
    editor.row(FLYOUT, "Layout_Tall");
    let expected = ron::to_string(&editor.state.dock).unwrap();
    window_menu(&mut editor);
    editor.row(FLYOUT, "SaveCustomLayoutBtn");
    let path = editor
        .state
        .project_root
        .join("Library/EditorLayouts/custom.ron");
    assert!(path.is_file());
    assert_eq!(editor.state.layout, EditorLayout::Custom);
    window_menu(&mut editor);
    editor.row(FLYOUT, "Layout_Wide");
    assert_ne!(ron::to_string(&editor.state.dock).unwrap(), expected);
    window_menu(&mut editor);
    editor.row(FLYOUT, "LoadCustomLayoutBtn");
    assert_eq!(editor.state.layout, EditorLayout::Custom);
    assert_eq!(ron::to_string(&editor.state.dock).unwrap(), expected);
}

#[test]
fn top_probe_window_every_panel_and_toggle_is_reachable_at_narrow_width() {
    use crate::state::input_actions_editor;
    let mut editor = Workspace::new(760.0);
    let window_menu = |editor: &mut Workspace, branch| {
        editor.menu("Menu_Window", OpenMenu::Window);
        if let Some(branch) = branch {
            editor.branch(branch);
        }
    };
    let windows = [
        (Some("win-panels"), "Win_Game", "game_view"),
        (Some("win-panels"), "Win_Scene", "scene_view"),
        (Some("win-panels"), "Win_Hierarchy", "hierarchy"),
        (Some("win-panels"), "Win_Project", "project"),
        (
            Some("win-panels"),
            "Win_TilePalette",
            crate::tile_palette::ID,
        ),
        (
            Some("win-panels"),
            "Win_InputActions",
            input_actions_editor::ID,
        ),
        (Some("win-panels"), "Win_Inspector", "inspector"),
        (Some("win-panels"), "Win_Console", "console"),
        (Some("win-rendering"), "Win_Lighting", "lighting"),
        (Some("win-ai"), "Win_Navigation", "ai_navigation"),
        (Some("win-audio"), "Win_AudioMixer", "audio_mixer"),
        (Some("win-analysis"), "Win_Profiler", "profiler"),
        (Some("win-analysis"), "Win_FrameDebugger", "frame_debugger"),
        (Some("win-sequencing"), "Win_Timeline", "timeline"),
        (Some("win-sequencing"), "Win_Animator", "animator"),
        (None, "Win_Chat", "copilot"),
    ];
    for (branch, command, panel) in windows {
        window_menu(&mut editor, branch);
        let card = if branch.is_some() { FLYOUT } else { PRIMARY };
        editor.row(card, command);
        assert!(
            editor.state.dock.is_tab_active(panel),
            "{panel} was not displayed"
        );
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        window_menu(&mut editor, branch);
        assert!(
            checked(&editor.tree(), card, command),
            "{panel} was not checked"
        );
        if branch.is_some() {
            editor.key(KeyCode::ArrowLeft, NO_MODS);
        }
        editor.key(KeyCode::Escape, NO_MODS);
    }

    for (command, body) in [
        ("ToggleActivityBarBtn", "ActivityBar"),
        ("ToggleSidebarAssetsBtn", "AssetsSection"),
    ] {
        let was_visible = crate::workspace::find_rect(&editor.tree(), body).is_some();
        window_menu(&mut editor, Some("win-panels"));
        assert_eq!(checked(&editor.tree(), FLYOUT, command), was_visible);
        editor.row(FLYOUT, command);
        assert_eq!(
            crate::workspace::find_rect(&editor.tree(), body).is_some(),
            !was_visible
        );
        window_menu(&mut editor, Some("win-panels"));
        editor.row(FLYOUT, command);
        assert_eq!(
            crate::workspace::find_rect(&editor.tree(), body).is_some(),
            was_visible
        );
    }
}

#[test]
fn top_probe_profiler_menu_and_rolling_history_follow_pointer_input() {
    use crate::{
        gpu_profiler_ui::Frame, tool_state::{CpuStageTimes, MAX_PROFILER_FRAMES, ProfilerFrameSample, frame_debugger_actions::Target},
    };
    use winit::event::MouseScrollDelta;

    let mut editor = Workspace::new(1280.0);
    editor.state.dock.set_split_ratio("r01", 0.52);
    assert!(editor.state.dock.is_tab_active("project"));
    assert!(!editor.state.profiler_needs_redraw());
    let open = |editor: &mut Workspace| {
        editor.menu("Menu_Window", OpenMenu::Window);
        editor.branch("win-analysis");
        editor.row(FLYOUT, "Win_Profiler");
        assert_eq!(editor.state.open_menu, OpenMenu::None);
        assert!(editor.state.dock.is_tab_active("profiler"));
        assert_eq!(editor.state.focus_panel, FocusPanel::Profiler);
    };
    open(&mut editor);
    assert!(editor.state.profiler_needs_redraw());

    let total = MAX_PROFILER_FRAMES + 6;
    let frame = |index| 10_000 + 2 * index as u64;
    let latest = frame(total - 1);
    let wheel_frame = frame(total - 4);
    let tools = &mut editor.state.tools;
    for index in 0..total {
        let no = frame(index);
        if index == 0 || no == wheel_frame {
            tools.gpu_profiler.record(no, Target::Scene, Frame::Pending);
        }
        tools.push_profiler_frame(ProfilerFrameSample::new(no, CpuStageTimes::first_stage(1.0), Default::default()));
    }
    assert_eq!(tools.prof_frames.len(), MAX_PROFILER_FRAMES);
    assert_eq!(tools.prof_frames.front().unwrap().frame_no, frame(6));
    assert_eq!(tools.prof_frames.back().unwrap().frame_no, latest);
    let gpu = &mut tools.gpu_profiler;
    assert!(gpu.frame(frame(0)).is_none(), "CPU eviction must prune sparse GPU history");
    assert_eq!(gpu.frame_target(wheel_frame), Some(Target::Scene));
    assert!(!gpu.complete(gpu.epoch, frame(0), Frame::Ready(Default::default())));
    assert!(gpu.complete(gpu.epoch, wheel_frame, Frame::Ready(Default::default())));

    let click_frame = frame(total - 7);
    editor.click(&format!("ProfCpuBar_{click_frame}"));
    assert_eq!(editor.state.tools.prof_selected_frame_no, Some(click_frame));
    assert!(!editor.state.frame_timing.profiler_recording && !editor.state.profiler_needs_redraw());
    editor.click("ProfCurrentBtn");
    assert_eq!(editor.state.tools.prof_selected_frame_no, None);
    assert!(editor.state.profiler_needs_redraw());

    let tree = editor.tree();
    let bar = format!("ProfGpuBar_{wheel_frame}");
    let bounds = crate::workspace::find_rect(&tree, &bar).expect("retained GPU timeline bar");
    let [x, y] = editor.point(&tree, bounds, &bar, Some("ProfGpuChartPlot"));
    editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.input.handle_wheel(MouseScrollDelta::LineDelta(3.0, 0.0), Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.tools.prof_selected_frame_no, Some(wheel_frame));
    assert!(!editor.state.frame_timing.profiler_recording && !editor.state.profiler_needs_redraw());
    editor.click("ProfRecordBtn");
    assert_eq!(editor.state.tools.prof_selected_frame_no, None);
    assert!(editor.state.profiler_needs_redraw());

    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-panels");
    editor.row(FLYOUT, "Win_Project");
    assert!(editor.state.dock.is_tab_active("project"));
    assert!(editor.state.frame_timing.profiler_recording && !editor.state.profiler_needs_redraw());
    open(&mut editor);
    assert!(editor.state.profiler_needs_redraw());
}

#[test]
fn top_probe_window_maximize_shortcut_and_three_distinct_modal_entries() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-panels");
    editor.row(FLYOUT, "Win_Game");
    assert_eq!(editor.state.focus_panel, FocusPanel::Game);
    editor.menu("Menu_Window", OpenMenu::Window);
    assert!(!checked(&editor.tree(), PRIMARY, "Win_MaximizeActivePanel"));
    editor.row(PRIMARY, "Win_MaximizeActivePanel");
    assert_eq!(
        editor
            .state
            .dock
            .maximized
            .as_ref()
            .map(|tab| tab.id.as_str()),
        Some("game_view")
    );
    editor.menu("Menu_Window", OpenMenu::Window);
    assert!(checked(&editor.tree(), PRIMARY, "Win_MaximizeActivePanel"));
    editor.key(KeyCode::Escape, NO_MODS);
    editor.key(KeyCode::Space, SHIFT);
    assert!(editor.state.dock.maximized.is_none());

    for (id, modal, title) in [
        (
            "OpenProjectSettingsBtn",
            ActiveModal::ProjectSettings,
            "Project Settings",
        ),
        (
            "OpenBuildSettingsBtn",
            ActiveModal::BuildSettings,
            "Build Settings",
        ),
        (
            "OpenUndoHistoryBtn",
            ActiveModal::UndoHistory,
            "Undo History",
        ),
    ] {
        editor.menu("Menu_Window", OpenMenu::Window);
        editor.row(PRIMARY, id);
        editor.modal(modal, title);
        editor.click("CloseModalBtn");
        assert!(editor.state.active_modal == ActiveModal::None);
    }
}

#[test]
fn top_probe_window_and_dock_selection_hand_off_focus_before_panel_shortcuts() {
    let mut editor = Workspace::new(760.0);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-panels");
    editor.row(FLYOUT, "Win_Project");
    assert!(editor.state.dock.is_tab_active("project"));
    assert_eq!(editor.state.focus_panel, FocusPanel::Project);
    editor.key(KeyCode::Space, SHIFT);
    assert_eq!(
        editor
            .state
            .dock
            .maximized
            .as_ref()
            .map(|tab| tab.id.as_str()),
        Some("project")
    );
    editor.key(KeyCode::Space, SHIFT);
    assert!(editor.state.dock.maximized.is_none());

    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("scene_view", "Scene", false)],
        active: 0,
    };
    editor.state.focus_panel = FocusPanel::Scene;
    editor.right_tab("r", 0);
    editor.branch("add-tab");
    editor.row(FLYOUT, "DockAdd_timeline");
    assert!(editor.state.dock.is_tab_active("timeline"));
    assert_eq!(editor.state.focus_panel, FocusPanel::Timeline);
    editor.key(KeyCode::KeyW, CTRL);
    assert!(!editor.state.dock.is_tab_present("timeline"));
    assert!(editor.state.dock.is_tab_present("scene_view"));
}

#[test]
fn top_probe_terminal_window_history_opens_the_current_page_and_jumps_to_an_earlier_edit() {
    let mut editor = Workspace::new(760.0);
    let page = crate::modal_windows::UNDO_HISTORY_PAGE_SIZE;
    for _ in 0..page + 5 {
        editor.spawn();
    }
    for _ in 0..=page {
        editor.key(KeyCode::KeyZ, CTRL);
    }
    assert_eq!(editor.history(), (4, page + 1));
    editor.key(KeyCode::KeyY, CTRL);
    assert_eq!(editor.history(), (5, page));
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.row(PRIMARY, "OpenUndoHistoryBtn");
    editor.modal(ActiveModal::UndoHistory, "Undo History");
    assert_eq!(
        named_label(&editor.tree(), "UndoHistPageStatus"),
        "Page 2 / 2"
    );
    let row = editor
        .tree()
        .iter()
        .filter(|(_, node)| node.name.starts_with("UndoHistJump_undo_"))
        .map(|(_, node)| node.name.clone())
        .last()
        .expect("current page contains undo rows");
    editor.click(&row);
    assert!(editor.history().0 < 5);
    assert_eq!(editor.history().0 + editor.history().1, page + 5);
}

#[test]
fn top_probe_terminal_window_navigation_tile_input_audio_actions_set_expected_panel_state() {
    let mut editor = Workspace::new(760.0);
    for (branch, command, panel, focus) in [
        (
            "win-panels",
            "Win_TilePalette",
            crate::tile_palette::ID,
            FocusPanel::TilePalette,
        ),
        (
            "win-panels",
            "Win_InputActions",
            "input_actions",
            FocusPanel::InputActions,
        ),
        (
            "win-audio",
            "Win_AudioMixer",
            "audio_mixer",
            FocusPanel::AudioMixer,
        ),
    ] {
        editor.state.focus_panel = FocusPanel::Scene;
        editor.menu("Menu_Window", OpenMenu::Window);
        editor.branch(branch);
        editor.row(FLYOUT, command);
        assert!(editor.state.dock.is_tab_active(panel));
        assert_eq!(editor.state.focus_panel, focus);
    }
    assert!(editor.state.tile_palette.active_tool().is_none());
    editor.state.nav.mesh = false;
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-ai");
    editor.row(FLYOUT, "Win_Navigation");
    assert!(editor.state.dock.is_tab_active("ai_navigation"));
    assert!(editor.state.nav.mesh);
}

#[test]
fn top_probe_terminal_ctrl_six_seven_nine_focus_the_opened_panel() {
    let mut editor = Workspace::new(760.0);
    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("scene_view", "Scene", false)],
        active: 0,
    };
    for (key, panel, focus) in [
        (KeyCode::Digit6, "timeline", FocusPanel::Timeline),
        (KeyCode::Digit7, "profiler", FocusPanel::Profiler),
        (KeyCode::Digit9, "animator", FocusPanel::Animator),
    ] {
        editor.state.focus_panel = FocusPanel::Scene;
        assert!(!editor.state.dock.is_tab_present(panel));
        editor.key(key, CTRL);
        assert!(editor.state.dock.is_tab_active(panel));
        assert_eq!(editor.state.focus_panel, focus);
        editor.key(KeyCode::Space, SHIFT);
        assert_eq!(
            editor
                .state
                .dock
                .maximized
                .as_ref()
                .map(|tab| tab.id.as_str()),
            Some(panel)
        );
        editor.key(KeyCode::Space, SHIFT);
        assert!(editor.state.dock.maximized.is_none());
        editor.key(KeyCode::KeyW, CTRL);
        assert!(!editor.state.dock.is_tab_present(panel));
        assert!(editor.state.dock.is_tab_active("scene_view"));
    }
}
