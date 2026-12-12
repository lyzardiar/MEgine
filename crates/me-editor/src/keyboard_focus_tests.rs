#[test]
fn rect_tool_button_and_shortcut_respect_the_scene_view_mode() {
    let mut editor = Editor::edit();
    let mesh = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_render::MeshRenderer::default())).id();
    editor.state.select_entity(Some(mesh), &editor.app);
    editor.state.focus_panel = FocusPanel::Scene;
    editor.state.scene_is_2d = false;
    editor.state.scene_is_iso = true;
    editor.state.rect_tool = false;
    editor.state.gizmo_mode = GizmoMode::Scale;
    editor.state.scene_dirty = false;
    let orbit = (editor.state.cam_yaw, editor.state.cam_pitch, editor.state.cam_target, editor.state.cam_distance);
    let count = editor.app.world.resource::<me_scene::TransactionLog>().undo_len();
    let button = |editor: &mut Editor| {
        let mut tree = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut tree, &mut editor.app, &editor.state, 1100.0, 720.0);
        tree.set_root(root);
        tree.compute_layout(1100.0, 720.0);
        let (_, node) = tree.iter().find(|(_, n)| n.name == "GizmoRectBtn").unwrap();
        matches!(node.kind, WidgetKind::Button { .. })
    };
    let command = |editor: &mut Editor, id: &str| {
        assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None));
    };
    assert!(!button(&mut editor));
    command(&mut editor, "GizmoRectBtn");
    editor.tap(KeyCode::KeyT, ModifiersState::empty());
    assert!(!editor.state.scene_is_2d && !editor.state.rect_tool && editor.state.scene_is_iso);
    assert_eq!(editor.state.gizmo_mode, GizmoMode::Scale);
    assert_eq!(orbit, (editor.state.cam_yaw, editor.state.cam_pitch, editor.state.cam_target, editor.state.cam_distance));
    assert_eq!(editor.state.selected, Some(mesh));

    command(&mut editor, "Scene2DBtn");
    assert!(button(&mut editor));
    command(&mut editor, "GizmoRectBtn");
    assert!(editor.state.rect_tool);
    command(&mut editor, "CamPreset_Iso");
    assert!(!editor.state.scene_is_2d && !editor.state.rect_tool);
    command(&mut editor, "Scene2DBtn");
    editor.tap(KeyCode::KeyT, ModifiersState::empty());
    assert!(editor.state.scene_is_2d && editor.state.rect_tool);
    editor.state.set_camera_preset(None, &mut editor.app);
    assert!(!editor.state.scene_is_2d && !editor.state.rect_tool);
    assert_eq!(editor.app.world.resource::<me_scene::TransactionLog>().undo_len(), count);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn uncaptured_game_and_empty_project_do_not_apply_scene_shortcuts() {
    let mut editor = Editor::edit();
    let owner = editor.app.world.spawn((me_ecs::LocalTransform::IDENTITY, me_scene::SceneName("Focus test".into()))).id();
    editor.state.select_entity(Some(owner), &editor.app);
    editor.state.gizmo_mode = GizmoMode::Scale;
    let history = |editor: &Editor| editor.app.world.resource::<me_scene::TransactionLog>().undo_len();
    let before = history(&editor);
    for (tab, panel) in [(KeyCode::Digit2, FocusPanel::Game), (KeyCode::Digit5, FocusPanel::Project)] {
        editor.tap(tab, ModifiersState::CONTROL);
        assert_eq!(editor.state.focus_panel, panel);
        assert!(!editor.state.game_input.captured && editor.state.selected_asset.is_none());
        for (code, modifiers) in [
            (KeyCode::KeyW, ModifiersState::empty()), (KeyCode::F2, ModifiersState::empty()),
            (KeyCode::KeyD, ModifiersState::CONTROL), (KeyCode::KeyX, ModifiersState::CONTROL),
            (KeyCode::KeyV, ModifiersState::CONTROL), (KeyCode::Delete, ModifiersState::empty()),
        ] {
            editor.tap(code, modifiers);
            assert_eq!(editor.state.selected, Some(owner), "{panel:?} {code:?}");
            assert!(editor.app.world.get_entity(owner).is_ok());
            assert_eq!(history(&editor), before);
            assert_eq!(editor.state.focused_input, FocusedInput::None);
            assert_eq!(editor.state.gizmo_mode, GizmoMode::Scale);
        }
    }

    editor.tap(KeyCode::Digit1, ModifiersState::CONTROL);
    editor.tap(KeyCode::KeyW, ModifiersState::empty());
    assert_eq!(editor.state.gizmo_mode, GizmoMode::Translate);
    editor.tap(KeyCode::KeyD, ModifiersState::CONTROL);
    assert_ne!(editor.state.selected, Some(owner));
    assert_eq!(history(&editor), before + 1);
    editor.tap(KeyCode::Digit4, ModifiersState::CONTROL);
    editor.tap(KeyCode::Delete, ModifiersState::empty());
    assert_eq!(history(&editor), before + 2);
    assert!(editor.app.world.get_entity(owner).is_ok());
}

#[test]
fn dock_close_shortcut_uses_context_then_focus_and_respects_mixer_cancel() {
    use me_ui::{DockNode, DockTab};
    let mut editor = Editor::edit();
    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("scene_view", "Scene", false),
            DockTab::new("profiler", "Profiler", true),
            DockTab::new("project", "Project", true),
            DockTab::new("audio_mixer", "Audio Mixer", true),
        ],
        active: 1,
    };
    editor.state.focus_panel = FocusPanel::Profiler;
    editor.state.context_dock_target = Some(("r".into(), 2));
    editor.state.open_menu = OpenMenu::DockTabContext;
    editor.tap(KeyCode::KeyW, ModifiersState::CONTROL);
    assert!(!editor.state.dock.is_tab_present("project"));
    assert!(editor.state.dock.is_tab_active("profiler"));
    editor.tap(KeyCode::KeyW, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(editor.state.dock.is_tab_active("profiler"));
    editor.tap(KeyCode::KeyW, ModifiersState::CONTROL);
    assert!(!editor.state.dock.is_tab_present("profiler"));
    editor.state.focus_panel = FocusPanel::AudioMixer;
    editor.state.dock.activate_tab("r", 1);
    editor.state.mixer.asset.groups[0].name.push_str(" draft");
    editor.tap(KeyCode::KeyW, ModifiersState::CONTROL);
    assert!(editor.state.active_modal == ActiveModal::AudioMixerLeave);
    assert!(crate::control_actions::handle_unity_command("MixerLeaveCancel", &mut editor.state, &mut editor.app, None));
    assert!(editor.state.mixer.dirty() && editor.state.dock.is_tab_present("audio_mixer"));
}

fn fly_view() -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() },
        UiStyle { width: Some(400.0), height: Some(280.0), ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(400.0, 280.0);
    tree
}

fn rmb(editor: &mut Editor, view: &UiTree, edge: ElementState) {
    editor.controls.cursor_px = [120.0, 90.0];
    editor.controls.handle_mouse_button(MouseButton::Right, edge, view, &mut editor.state, &mut editor.app, None);
}

#[test]
fn camera_fly_opposite_keys_and_modified_releases_follow_the_physical_keys() {
    let mut editor = Editor::edit();
    let scene = fly_view();
    editor.state.scene_is_2d = false;
    rmb(&mut editor, &scene, ElementState::Pressed);
    assert!(matches!(editor.controls.active_drag, Some(ActiveDrag::SceneRmbFly { .. })));
    let step = |editor: &mut Editor| editor.controls.apply_camera_fly(&mut editor.state, &mut editor.app, 0.1);
    for (first, opposite, modifier) in [
        (KeyCode::KeyW, KeyCode::KeyS, ModifiersState::CONTROL),
        (KeyCode::KeyA, KeyCode::KeyD, ModifiersState::ALT),
        (KeyCode::KeyQ, KeyCode::KeyE, ModifiersState::CONTROL),
    ] {
        editor.key(first, true, false);
        editor.key(opposite, true, false);
        let at = editor.state.cam_target;
        step(&mut editor);
        assert_eq!(editor.state.cam_target, at);
        editor.controls.modifiers = modifier;
        editor.key(first, false, false);
        editor.controls.modifiers = ModifiersState::empty();
        step(&mut editor);
        let moved = editor.state.cam_target;
        assert_ne!(moved, at);
        editor.controls.modifiers = modifier;
        editor.key(opposite, false, false);
        editor.controls.modifiers = ModifiersState::empty();
        step(&mut editor);
        assert_eq!(editor.state.cam_target, moved);
    }

    editor.key(KeyCode::KeyW, true, false);
    editor.tap(KeyCode::Digit2, ModifiersState::CONTROL);
    assert!(editor.controls.active_drag.is_none() && editor.controls.fly_keys.is_empty());
    editor.tap(KeyCode::Digit1, ModifiersState::CONTROL);
    rmb(&mut editor, &scene, ElementState::Pressed);
    editor.key(KeyCode::KeyW, true, false);
    editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    assert!(editor.controls.active_drag.is_none() && editor.controls.fly_keys.is_empty());
    let at = editor.state.cam_target;
    rmb(&mut editor, &scene, ElementState::Pressed);
    step(&mut editor);
    assert_eq!(editor.state.cam_target, at);
    let speed = editor.controls.fly_speed;
    editor.controls.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, 1.0), Some(&scene), &mut editor.state, &mut editor.app);
    assert!(editor.controls.fly_speed > speed);
    rmb(&mut editor, &scene, ElementState::Released);
    assert_ne!(editor.state.open_menu, OpenMenu::SceneContext);
}

#[test]
fn window_maximize_follows_shortcut_focus_while_dock_menu_targets_its_tab() {
    use me_ui::{DockNode, DockTab};

    let mut editor = Editor::edit();
    editor.state.dock.main = DockNode::Tabs {
        tabs: vec![
            DockTab::new("hierarchy", "Hierarchy", true),
            DockTab::new("project", "Project", true),
            DockTab::new("inspector", "Inspector", true),
        ],
        active: 0,
    };
    let click = |editor: &mut Editor, button, name: &str| {
        let tree = crate::workspace::layout_published_workspace(&mut editor.app, &editor.state, 1280.0, 820.0);
        let rect = crate::workspace::find_rect(&tree, name)
            .or_else(|| tree.iter().find_map(|(_, node)| {
                matches!(&node.kind, WidgetKind::Label { text, .. } if text == name).then_some(node.computed_rect)
            }))
            .unwrap_or_else(|| panic!("missing {name}"));
        assert!(rect.width > 0.0 && rect.height > 0.0, "{name}");
        editor.controls.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        for edge in [ElementState::Pressed, ElementState::Released] {
            editor.controls.handle_mouse_button(button, edge, &tree, &mut editor.state, &mut editor.app, None);
        }
    };
    let assert_maximized = |editor: &Editor, expected: Option<&str>| {
        assert_eq!(editor.state.dock.maximized.as_ref().map(|tab| tab.id.as_str()), expected);
    };

    click(&mut editor, MouseButton::Right, "DockTab_r_1");
    assert_eq!(editor.state.open_menu, OpenMenu::DockTabContext);
    editor.tap(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::None);

    editor.tap(KeyCode::Digit3, ModifiersState::CONTROL);
    assert_eq!(editor.state.focus_panel, FocusPanel::Inspector);
    editor.tap(KeyCode::Space, ModifiersState::CONTROL);
    assert_maximized(&editor, None);
    click(&mut editor, MouseButton::Left, "Menu_Window");
    click(&mut editor, MouseButton::Left, "Maximize Active Panel");
    assert_maximized(&editor, Some("inspector"));
    editor.tap(KeyCode::Space, ModifiersState::SHIFT);
    assert_maximized(&editor, None);

    click(&mut editor, MouseButton::Right, "DockTab_r_0");
    assert_eq!(editor.state.open_menu, OpenMenu::DockTabContext);
    click(&mut editor, MouseButton::Left, "Maximize Tab");
    assert_maximized(&editor, Some("hierarchy"));

    editor.tap(KeyCode::Digit5, ModifiersState::CONTROL);
    assert_eq!(editor.state.focus_panel, FocusPanel::Project);
    assert_maximized(&editor, None);
    editor.tap(KeyCode::Space, ModifiersState::SHIFT);
    assert_maximized(&editor, Some("project"));
    click(&mut editor, MouseButton::Left, "Menu_Window");
    click(&mut editor, MouseButton::Left, "Maximize Active Panel");
    assert_maximized(&editor, None);
}
