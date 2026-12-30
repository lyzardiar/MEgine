use super::*;
use crate::{controls::EditorInputController, controls_ctx::{find_named_rect, hover_name}, game_input::GameViewportMetrics, state::OpenMenu};
use me_audio::{AudioBus, AudioEngine};
use me_ui::{DockTab, UiRect, UiStyle, UiTree, WidgetKind};
use me_project::StagingDir;
use winit::event::{ElementState, MouseButton};

pub(super) fn tempdir() -> me_project::Result<StagingDir> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/game-layout");
    std::fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base.canonicalize().unwrap())
}

pub(super) fn editor(root: &Path) -> EditorState {
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    EditorState::for_project(root.to_owned(), assets)
}

pub(super) fn run_command(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
}

pub(super) fn click(input: &mut EditorInputController, app: &mut App, state: &mut EditorState, tree: &UiTree, name: &str) {
    let rect = find_named_rect(tree, name).unwrap();
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), name);
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

pub(super) fn layout_menu(state: &EditorState, app: &mut App) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("LayoutFixture", WidgetKind::Panel, UiStyle { width: Some(640.0), height: Some(420.0), ..Default::default() });
    let anchor = crate::kit::text_btn(&mut tree, state, "LayoutMenuBtn", None, "Layout", true, 22.0, true, false, crate::theme_ext::pk::TEXT);
    tree.add_child(root, anchor);
    tree.set_root(root);
    tree.compute_layout(640.0, 420.0);
    crate::menus::attach_active_popover(&mut tree, root, app, state, 640.0, 420.0);
    tree.compute_layout(640.0, 420.0);
    tree
}

pub(super) fn audio_muted(app: &App) -> bool { app.world.get_non_send::<AudioEngine>().unwrap().editor_mute() }

#[test]
fn detached_layout_keeps_desktop_origin_and_redocks_after_reload() {
    let project = tempdir().unwrap();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_app(true);
    let (path, index) = state.dock.tab_location("project").unwrap();
    let wid = state.dock.float_existing_tab(&path, index, [-400., 100.], [400., 260.]).unwrap().0;
    state.dock.floating[0].desktop_position = Some([-1460, 225]);
    state.save_custom_layout();
    let mut reopened = editor(project.path());
    assert_eq!(reopened.dock.floating[0].desktop_position, Some([-1460, 225]));
    assert_eq!(reopened.dock.floating[0].size, [400., 260.]);
    let mut duplicate = reopened.dock.clone();
    duplicate.floating.push(duplicate.floating[0].clone());
    assert!(!has_finite_geometry(&duplicate));

    reopened.native_docks.test_region(wid, UiRect { x: 32768., y: 0., width: 400., height: 260. });
    reopened.context_dock_target = reopened.dock.tab_location("project");
    let id = format!("FloatRedock_{wid}");
    let entries = crate::context_menus::build_dock_tab_context_menu(&reopened);
    assert!(entries.iter().any(|item| matches!(item, crate::menu_engine::MenuEntry::Item { id: action, enabled: true, .. } if action == &id)));
    run_command(&id, &mut reopened, &mut app);
    assert!(reopened.dock.floating.is_empty());
    assert_eq!(reopened.dock.tab_location("project"), Some((path, index)));
}

#[test]
fn custom_layout_game_preview_roundtrip_menu_updates_render_and_audio() {
    let project = tempdir().unwrap();
    let other = tempdir().unwrap();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_app(true);
    let size = [901, 577];
    state.apply_layout(EditorLayout::TwoByThree);
    state.game_aspect = GameAspect::Fixed(size);
    state.game_resolution = resolution::Draft::from_saved_custom(Some(size));
    for id in ["GameStatsBtn", "GameGizmosBtn", "GameMuteBtn", "GameMaxOnPlayBtn"] {
        run_command(id, &mut state, &mut app);
    }
    let mode = ron::to_string(&state.dock).unwrap();
    state.play_restore.pre_play_maximized = Some(None);
    state.dock.maximized = Some(DockTab::new("game_view", "Game", true));
    run_command("SaveCustomLayoutBtn", &mut state, &mut app);
    let disk = std::fs::read(project.path().join(FILE)).unwrap();

    let mut fresh = editor(project.path());
    let mut reopened = crate::build_editor_app(true);
    fresh.sync_game_layout(&mut reopened);
    assert_eq!(fresh.layout, EditorLayout::Custom);
    assert_eq!(ron::to_string(&fresh.dock).unwrap(), mode);
    assert!(!fresh.is_playing && fresh.selected.is_none());
    assert_eq!(fresh.game_aspect, GameAspect::Fixed(size));
    assert_eq!(fresh.game_resolution.last_custom(), Some(size));
    assert!(fresh.game_show_stats && fresh.game_show_gizmos && fresh.game_mute_audio && fresh.game_maximize_on_play);
    assert!(audio_muted(&reopened));
    assert_eq!(reopened.world.get_non_send::<AudioEngine>().unwrap().bus_telemetry(AudioBus::Master).effective_gain, 0.0);

    fresh.apply_layout(EditorLayout::Tall);
    assert_eq!(fresh.game_aspect, GameAspect::Fixed(size));
    run_command("Aspect_Free", &mut fresh, &mut reopened);
    run_command("GameMuteBtn", &mut fresh, &mut reopened);
    assert!(!audio_muted(&reopened));
    let mut input = EditorInputController::default();
    let tree = layout_menu(&fresh, &mut reopened);
    click(&mut input, &mut reopened, &mut fresh, &tree, "LayoutMenuBtn");
    assert_eq!(fresh.open_menu, OpenMenu::Layout);
    let tree = layout_menu(&fresh, &mut reopened);
    click(&mut input, &mut reopened, &mut fresh, &tree, "LoadCustomLayoutBtn");
    assert_eq!(fresh.layout, EditorLayout::Custom);
    assert_eq!(reopened.world.get_resource::<GameAspect>(), Some(&GameAspect::Fixed(size)));
    assert!(audio_muted(&reopened) && fresh.game_mute_audio);
    fresh.sync_game_slot(&mut reopened, UiRect { width: 450.0, height: 290.0, ..Default::default() });
    assert_eq!(reopened.world.resource::<me_ui_bridge::CanvasRuntime>().frame().view().unwrap().viewport.target_size, size);
    assert_eq!(std::fs::read(project.path().join(FILE)).unwrap(), disk);

    let other_state = editor(other.path());
    assert_eq!(other_state.layout, EditorLayout::Default);
    assert_eq!(other_state.game_aspect, GameAspect::Free);
    assert!(!other_state.game_mute_audio && !other.path().join(FILE).exists());
}

#[test]
fn custom_layout_game_preview_reads_old_dock_and_recovers_corrupt_preferences() {
    let project = tempdir().unwrap();
    let root = project.path();
    let original = DockWorkspace::unity_wide_layout();
    let old_ron = ron::to_string(&original).unwrap();
    layout_file::write(root, FILE, &old_ron).unwrap();
    let mut state = editor(root);
    let mut app = crate::build_editor_shell_app(true);
    assert_eq!(state.layout, EditorLayout::Custom);
    assert_eq!(ron::to_string(&state.dock).unwrap(), old_ron);
    assert_eq!(state.game_aspect, GameAspect::Free);
    run_command("Aspect_16x10", &mut state, &mut app);
    state.apply_layout(EditorLayout::Tall);
    run_command("LoadCustomLayoutBtn", &mut state, &mut app);
    assert_eq!(state.game_aspect, GameAspect::Ratio16x10);
    assert_eq!(ron::to_string(&state.dock).unwrap(), old_ron);

    layout_file::write(root, FILE, "(bad RON").unwrap();
    state.apply_layout(EditorLayout::Tall);
    run_command("LoadCustomLayoutBtn", &mut state, &mut app);
    assert_eq!(state.layout, EditorLayout::Tall);
    assert_eq!(state.game_aspect, GameAspect::Ratio16x10);
    let fallback = editor(root);
    assert_eq!(fallback.layout, EditorLayout::Default);
    assert_eq!(fallback.game_aspect, GameAspect::Free);

    let wrong_size = CustomLayout { version: VERSION, dock: original, game: Some(GamePreview {
        aspect: GameAspect::Fixed([0, 9000]), last_custom: Some([491, 373]), stats: true, ..Default::default()
    }) };
    layout_file::write(root, FILE, &ron::to_string(&wrong_size).unwrap()).unwrap();
    let restored = editor(root);
    assert_eq!(restored.layout, EditorLayout::Custom);
    assert_eq!(restored.game_aspect, GameAspect::Free);
    assert_eq!(restored.game_resolution.last_custom(), Some([491, 373]));
    assert!(restored.game_show_stats);
}

#[test]
fn custom_layout_rejects_duplicate_viewports_and_preserves_layouts() {
    let project = tempdir().unwrap();
    let root = project.path();
    let mut state = editor(root);
    let mut app = crate::build_editor_shell_app(true);
    run_command("SaveCustomLayoutBtn", &mut state, &mut app);
    let saved = std::fs::read_to_string(root.join(FILE)).unwrap();

    let scene_leaf = || DockNode::Tabs {
        tabs: vec![DockTab::new("scene_view", "Scene", false)],
        active: 0,
    };
    let mut duplicate_scene = DockWorkspace::unity_two_by_three_layout();
    duplicate_scene.main = DockNode::Split {
        axis: me_ui::SplitAxis::Vertical,
        ratio: 0.5,
        first: Box::new(scene_leaf()),
        second: Box::new(scene_leaf()),
    };
    let mut duplicate_game = DockWorkspace::default_editor_layout();
    duplicate_game.detach_to_floating(DockTab::new("game_view", "Game Copy", true), [120.0, 90.0], [520.0, 320.0]);

    for (title, dock, legacy) in [("Scene", duplicate_scene, false), ("Game", duplicate_game, true)] {
        layout_file::write(root, FILE, &saved).unwrap();
        state.apply_layout(EditorLayout::Tall);
        state.dock = dock.clone();
        let duplicate_workspace = ron::to_string(&state.dock).unwrap();
        run_command("SaveCustomLayoutBtn", &mut state, &mut app);
        assert_eq!(state.status_message, format!("Save layout failed: duplicate {title} viewport"));
        assert_eq!(state.layout, EditorLayout::Tall);
        assert_eq!(ron::to_string(&state.dock).unwrap(), duplicate_workspace);
        assert_eq!(std::fs::read(root.join(FILE)).unwrap(), saved.as_bytes());

        let malformed = if legacy {
            ron::to_string(&dock).unwrap()
        } else {
            let invalid = CustomLayout {
                version: VERSION,
                dock,
                game: Some(GamePreview { mute: true, ..Default::default() }),
            };
            ron::to_string(&invalid).unwrap()
        };
        layout_file::write(root, FILE, &malformed).unwrap();
        assert_eq!(load(root).err().unwrap().kind(), io::ErrorKind::InvalidData);
        state.apply_layout(EditorLayout::Tall);
        run_command("Aspect_16x10", &mut state, &mut app);
        let current = ron::to_string(&state.dock).unwrap();
        let mut input = EditorInputController::default();
        let tree = layout_menu(&state, &mut app);
        click(&mut input, &mut app, &mut state, &tree, "LayoutMenuBtn");
        let tree = layout_menu(&state, &mut app);
        click(&mut input, &mut app, &mut state, &tree, "LoadCustomLayoutBtn");
        assert_eq!(state.status_message, format!("Could not load custom layout: Duplicate {title} viewport"));
        assert_eq!(state.layout, EditorLayout::Tall);
        assert_eq!(ron::to_string(&state.dock).unwrap(), current);
        assert_eq!(state.game_aspect, GameAspect::Ratio16x10);
        assert!(!state.game_mute_audio);
        assert_eq!(std::fs::read(root.join(FILE)).unwrap(), malformed.as_bytes());
        assert_eq!(editor(root).layout, EditorLayout::Default);
    }
}

#[test]
fn custom_layout_accepts_presets_and_a_maximized_or_floating_viewport() {
    let project = tempdir().unwrap();
    let mut state = editor(project.path());
    for layout in [EditorLayout::Default, EditorLayout::TwoByThree, EditorLayout::Tall, EditorLayout::Wide, EditorLayout::CodeChat] {
        state.apply_layout(layout);
        let expected = ron::to_string(&state.dock).unwrap();
        state.save_custom_layout();
        let saved = load(project.path()).unwrap();
        assert_eq!(ron::to_string(&saved.dock).unwrap(), expected);
    }
    let reopened = editor(project.path());
    assert_eq!(reopened.layout, EditorLayout::Custom);
    assert_eq!(ron::to_string(&reopened.dock).unwrap(), ron::to_string(&DockWorkspace::code_chat_layout()).unwrap());

    state.apply_layout(EditorLayout::Default);
    assert!(state.dock.float_existing_tab("r010", 1, [120.0, 90.0], [520.0, 320.0]).is_some());
    state.dock.toggle_maximize(DockTab::new("scene_view", "Scene", false));
    let expected = ron::to_string(&state.dock).unwrap();
    state.save_custom_layout();
    let saved = load(project.path()).unwrap();
    assert_eq!(ron::to_string(&saved.dock).unwrap(), expected);
    assert_eq!(saved.dock.maximized.as_ref().unwrap().id, "scene_view");
    assert_eq!(saved.dock.floating.len(), 1);
    assert!(saved.dock.is_tab_present("game_view"));
}

#[test]
fn maximized_floating_viewport_presents_once_and_its_header_restores_the_window() {
    for (index, tab_id, slot_id) in [(0, "scene_view", 0), (1, "game_view", 2)] {
        let project = tempdir().unwrap();
        let mut state = editor(project.path());
        let mut app = crate::build_editor_app(true);
        let viewport = state.dock.float_existing_tab("r010", index, [1070.0, 44.0], [520.0, 320.0]).unwrap().0;
        let console = state.dock.float_existing_tab("r011", 1, [84.0, 550.0], [480.0, 320.0]).unwrap().0;
        let viewport_window = format!("FloatWin_{viewport}");
        let console_window = format!("FloatWin_{console}");
        let build = |app: &mut App, state: &EditorState| {
            crate::workspace::layout_published_workspace(app, state, 1600.0, 1000.0)
        };
        let slot_count = |tree: &UiTree| tree.iter().filter(|(_, node)| {
            matches!(&node.kind, WidgetKind::ViewportSlot { view_id, .. } if *view_id == slot_id)
        }).count();

        let mut input = EditorInputController::default();
        let tree = build(&mut app, &state);
        assert_eq!(slot_count(&tree), 1);
        assert!(find_named_rect(&tree, &viewport_window).is_some());
        let float_maximize = format!("DockMax_f{viewport}_r_0");
        click(&mut input, &mut app, &mut state, &tree, &float_maximize);
        assert_eq!(state.dock.maximized.as_ref().unwrap().id, tab_id);
        let tree = build(&mut app, &state);
        assert_eq!(slot_count(&tree), 1);
        assert!(find_named_rect(&tree, &viewport_window).is_none());
        assert!(find_named_rect(&tree, &console_window).is_some());
        assert_eq!(state.dock.floating.len(), 2);

        state.save_custom_layout();
        let mut reopened = editor(project.path());
        assert_eq!(reopened.dock.maximized.as_ref().unwrap().id, tab_id);
        let tree = build(&mut app, &reopened);
        assert_eq!(slot_count(&tree), 1);
        assert!(find_named_rect(&tree, &viewport_window).is_none());
        click(&mut input, &mut app, &mut reopened, &tree, "DockMax_r_0");
        assert!(reopened.dock.maximized.is_none());
        let tree = build(&mut app, &reopened);
        assert_eq!(slot_count(&tree), 1);
        assert!(find_named_rect(&tree, &viewport_window).is_some());
        assert!(find_named_rect(&tree, &console_window).is_some());
        assert!(find_named_rect(&tree, &float_maximize).is_some());
    }
}

#[test]
fn custom_layout_game_preview_keeps_the_custom_size_and_honors_device_limits() {
    let project = tempdir().unwrap();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_shell_app(true);
    let size = [1400, 700];
    state.game_aspect = GameAspect::Ratio4x3;
    state.game_resolution = resolution::Draft::from_saved_custom(Some(size));
    state.save_custom_layout();
    let mut reopened = editor(project.path());
    assert_eq!(reopened.game_aspect, GameAspect::Ratio4x3);
    assert_eq!(reopened.game_resolution.last_custom(), Some(size));

    reopened.game_aspect = GameAspect::Fixed(size);
    reopened.save_custom_layout();
    let mut limited = editor(project.path());
    app.world.insert_resource(GameViewportMetrics { texture_limit: 1024, dpi_scale: 1.0 });
    limited.sync_game_layout(&mut app);
    assert_eq!(limited.game_aspect, GameAspect::Free);
    assert_eq!(limited.game_resolution.last_custom(), None);
    assert_eq!(app.world.get_resource::<GameAspect>(), Some(&GameAspect::Free));
    assert_eq!(editor(project.path()).game_aspect, GameAspect::Fixed(size));
}
