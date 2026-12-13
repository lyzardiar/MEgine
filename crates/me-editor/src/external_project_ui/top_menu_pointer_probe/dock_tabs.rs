use super::*;

#[test]
fn top_probe_dock_add_tab_creates_each_advertised_tab_in_its_context_group() {
    let mut editor = Workspace::new(760.0);
    for (id, label) in [
        ("scene_view", "Scene"),
        ("game_view", "Game"),
        ("hierarchy", "Hierarchy"),
        ("project", "Project"),
        ("console", "Console"),
        ("inspector", "Inspector"),
        ("lighting", "Lighting"),
        ("profiler", "Profiler"),
        ("audio_mixer", "Audio Mixer"),
        ("timeline", "Timeline"),
        ("animator", "Animator"),
        ("copilot", "AI Chat"),
    ] {
        let anchor = if id == "project" {
            DockTab::new("hierarchy", "Hierarchy", true)
        } else {
            DockTab::new("project", "Project", true)
        };
        editor.state.dock.main = DockNode::Tabs {
            tabs: vec![anchor],
            active: 0,
        };
        editor.right_tab("r", 0);
        editor.branch("add-tab");
        let command = format!("DockAdd_{id}");
        assert_eq!(row_label(&editor.tree(), FLYOUT, &command), label);
        editor.row(FLYOUT, &command);
        let tab = editor.state.dock.get_tab("r", 1).unwrap();
        assert_eq!((tab.id.as_str(), tab.title.as_str()), (id, label));
        assert!(editor.state.dock.is_tab_active(id));
        assert_eq!(editor.state.open_menu, OpenMenu::None);
    }
}

#[test]
fn top_probe_dock_context_close_respects_protected_tabs_and_ctrl_w_targets() {
    let mut editor = Workspace::new(760.0);
    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("project", "Project", true),
            DockTab::new("console", "Console", true),
        ],
        active: 0,
    };
    editor.right_tab("r", 0);
    let tree = editor.tree();
    let disabled = disabled_row(&tree, PRIMARY, "Close Tab");
    let point = editor.point(&tree, disabled.computed_rect, &disabled.name, Some(PRIMARY));
    editor.press(&tree, point, MouseButton::Left);
    assert_eq!(editor.state.dock.total_main_tabs(), 3);
    assert!(editor.state.dock.is_tab_present("scene_view"));

    editor.right_tab("r", 2);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "DockCtx_Close"),
        "Close Tab"
    );
    editor.row(PRIMARY, "DockCtx_Close");
    assert!(!editor.state.dock.is_tab_present("console"));
    assert!(editor.state.dock.is_tab_present("project"));
    editor.right_tab("r", 1);
    editor.key(KeyCode::KeyW, CTRL);
    assert!(!editor.state.dock.is_tab_present("project"));
    assert_eq!(editor.state.dock.total_main_tabs(), 1);
    assert!(editor.state.dock.is_tab_present("scene_view"));
}

#[test]
fn top_probe_dock_context_float_maximize_lock_save_and_factory_reset() {
    let mut editor = Workspace::new(760.0);
    let default = ron::to_string(&editor.state.dock).unwrap();
    editor.state.apply_layout(EditorLayout::Tall);
    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("project", "Project", true),
        ],
        active: 0,
    };

    editor.right_tab("r", 1);
    editor.row(PRIMARY, "DockCtx_Maximize");
    assert_eq!(
        editor
            .state
            .dock
            .maximized
            .as_ref()
            .map(|tab| tab.id.as_str()),
        Some("project")
    );
    editor.right_tab("r", 0);
    let tree = editor.tree();
    assert!(checked(&tree, PRIMARY, "DockCtx_Maximize"));
    disabled_row(&tree, PRIMARY, "Float Window");
    editor.row(PRIMARY, "DockCtx_Maximize");
    assert!(editor.state.dock.maximized.is_none());

    editor.right_tab("r", 1);
    editor.row(PRIMARY, "DockCtx_Float");
    assert_eq!(editor.state.dock.total_main_tabs(), 1);
    let wid = editor.state.dock.floating[0].window_id;
    let float_path = format!("f{wid}_r");
    assert_eq!(
        editor.state.dock.get_tab(&float_path, 0).unwrap().id,
        "project"
    );

    let selected = editor.spawn();
    editor.right_tab("r", 0);
    editor.row(PRIMARY, "InspLockBtn");
    assert!(editor.state.inspector_locked);
    assert_eq!(editor.state.inspected_entity(), Some(selected));
    editor.right_tab("r", 0);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "InspLockBtn"),
        "Unlock Inspector"
    );
    editor.row(PRIMARY, "InspLockBtn");
    assert!(!editor.state.inspector_locked);
    editor.right_tab("r", 0);
    editor.row(PRIMARY, "SaveCustomLayoutBtn");
    assert_eq!(editor.state.layout, EditorLayout::Custom);
    let saved = ron::to_string(&editor.state.dock).unwrap();
    let disk = fs::read(
        editor
            .state
            .project_root
            .join("Library/EditorLayouts/custom.ron"),
    )
    .unwrap();
    editor.click(&format!("FloatRedock_{wid}"));
    assert!(editor.state.dock.floating.is_empty());
    editor.right_tab("r0", 0);
    editor.row(PRIMARY, "LoadCustomLayoutBtn");
    assert_eq!(ron::to_string(&editor.state.dock).unwrap(), saved);
    editor.right_tab("r", 0);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "Layout_Default"),
        "Reset Factory Layout"
    );
    editor.row(PRIMARY, "Layout_Default");
    assert_eq!(editor.state.layout, EditorLayout::Default);
    assert_eq!(ron::to_string(&editor.state.dock).unwrap(), default);
    assert_eq!(
        fs::read(
            editor
                .state
                .project_root
                .join("Library/EditorLayouts/custom.ron")
        )
        .unwrap(),
        disk
    );
}

#[test]
fn top_probe_dock_compact_tabs_remain_clickable_with_narrow_inspector_group() {
    let mut editor = Workspace::new(640.0);
    editor.state.dock.main = DockNode::Split {
        axis: me_ui::SplitAxis::Horizontal,
        ratio: 0.37,
        first: Box::new(DockNode::Tabs {
            tabs: vec![
                DockTab::new("inspector", "Inspector", true),
                DockTab::new("lighting", "Lighting", true),
                DockTab::new("copilot", "AI Chat", true),
                DockTab::new("input_actions", "Input Actions", true),
            ],
            active: 0,
        }),
        second: Box::new(DockNode::Tabs {
            tabs: vec![DockTab::new("scene_view", "Scene", false)],
            active: 0,
        }),
    };
    let tree = editor.tree();
    for (index, label) in ["Inspector", "Lighting", "AI Chat", "Input Actions"]
        .into_iter()
        .enumerate()
    {
        let id = format!("DockTab_r0_{index}");
        let node = tree
            .iter()
            .find_map(|(_, node)| (node.name == id).then_some(node))
            .unwrap();
        assert!(node.computed_rect.width > 0.0 && node.computed_rect.width < 62.0);
        assert_eq!(node.accessible_label.as_deref(), Some(label));
        editor.point(&tree, node.computed_rect, &id, None);
    }
    editor.click("DockTab_r0_3");
    assert!(editor.state.dock.is_tab_active("input_actions"));
    assert_eq!(editor.state.focus_panel, FocusPanel::InputActions);
}

#[test]
fn top_probe_dock_drag_splits_detaches_resizes_and_redocks_through_pointer() {
    let mut editor = Workspace::new(760.0);
    for (point, path, index) in [
        ([0.5, 0.55], "r1", 1),
        ([0.1, 0.55], "r10", 0),
        ([0.9, 0.55], "r11", 0),
        ([0.5, 0.2], "r10", 0),
        ([0.5, 0.9], "r11", 0),
    ] {
        editor.state.dock.main = DockNode::Split {
            axis: me_ui::SplitAxis::Horizontal,
            ratio: 0.5,
            first: Box::new(DockNode::Tabs {
                tabs: vec![
                    DockTab::new("scene_view", "Scene", false),
                    DockTab::new("project", "Project", true),
                ],
                active: 0,
            }),
            second: Box::new(DockNode::Tabs {
                tabs: vec![DockTab::new("console", "Console", true)],
                active: 0,
            }),
        };
        let _tree = editor.tree();
        let bounds = editor
            .state
            .dock_leaf_rects
            .borrow()
            .iter()
            .find_map(|(path, bounds)| (path == "r1").then_some(*bounds))
            .unwrap();
        let destination = [
            bounds.x + bounds.width * point[0],
            bounds.y + bounds.height * point[1],
        ];
        editor.state.last_click = None; // Independent drags of the same rendered header.
        editor.drag("DockTab_r0_1", |_| destination);
        assert_eq!(
            editor.state.dock.get_tab(path, index).unwrap().id,
            "project"
        );
        assert_eq!(editor.state.dock.total_main_tabs(), 3);
    }

    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("project", "Project", true),
        ],
        active: 0,
    };
    let _tree = editor.tree();
    let (_, bounds) = editor.state.dock_leaf_rects.borrow()[0].clone();
    let bottom = [
        bounds.x + bounds.width * 0.5,
        bounds.y + bounds.height * 0.9,
    ];
    editor.drag("DockTab_r_1", |_| bottom);
    assert_eq!(editor.state.dock.get_tab("r0", 0).unwrap().id, "scene_view");
    assert_eq!(editor.state.dock.get_tab("r1", 0).unwrap().id, "project");
    let split = editor.state.dock.get_split_ratio("r").unwrap();
    editor.drag("DockSplit_r", |[x, y]| [x, y + 60.0]);
    assert!(editor.state.dock.get_split_ratio("r").unwrap() > split);

    editor.drag("DockTab_r1_0", |_| [150.0, 20.0]);
    assert_eq!(editor.state.dock.total_main_tabs(), 1);
    assert_eq!(editor.state.dock.floating.len(), 1);
    let floating = &editor.state.dock.floating[0];
    let wid = floating.window_id;
    let position = floating.position;
    let size = floating.size;
    editor.drag(&format!("FloatBar_{wid}"), |[x, y]| [x + 24.0, y + 36.0]);
    assert_eq!(
        editor.state.dock.floating[0].position,
        [position[0] + 24.0, position[1] + 36.0]
    );
    editor.drag(&format!("FloatResize_{wid}"), |[x, y]| [x + 35.0, y + 45.0]);
    assert_eq!(
        editor.state.dock.floating[0].size,
        [size[0] + 35.0, size[1] + 45.0]
    );

    editor.click(&format!("FloatRedock_{wid}"));
    assert!(editor.state.dock.floating.is_empty());
    assert_eq!(editor.state.dock.total_main_tabs(), 2);
    assert!(editor.state.dock.is_tab_active("project"));

    let saved = ron::to_string(&editor.state.dock).unwrap();
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-layouts");
    editor.row(FLYOUT, "SaveCustomLayoutBtn");
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-layouts");
    editor.row(FLYOUT, "Layout_Default");
    assert_ne!(ron::to_string(&editor.state.dock).unwrap(), saved);
    editor.menu("Menu_Window", OpenMenu::Window);
    editor.branch("win-layouts");
    editor.row(FLYOUT, "LoadCustomLayoutBtn");
    assert_eq!(ron::to_string(&editor.state.dock).unwrap(), saved);
}
