use super::{OPEN_EXTERNAL, OPEN_NATIVE, PREFERENCES, Registry, State};
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::{ActiveModal, EditorLayout, EditorState, FocusPanel, OpenMenu, WindowAction};
use me_app::App;
use me_project::StagingDir;
use me_scene::{SceneName, TransactionLog};
use me_ui::{DockNode, DockTab, UiNode, UiRect, UiTree, WidgetKind, icons::lucide as ic};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

const PRIMARY: &str = "ActivePopoverMenu";
const FLYOUT: &str = "ActiveSubPopoverMenu";
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const ALT: ModifiersState = ModifiersState::ALT;
const NO_MODS: ModifiersState = ModifiersState::empty();

struct Workspace {
    state: EditorState,
    app: App,
    input: EditorInputController,
    size: [f32; 2],
    _project: StagingDir,
}

impl Workspace {
    fn new(width: f32) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/top-menu-probes");
        fs::create_dir_all(&base).unwrap();
        let project = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
        let root = project.path();
        let assets = root.join("assets");
        fs::create_dir_all(assets.join("scenes")).unwrap();
        fs::write(
            root.join(me_project::PROJECT_FILE),
            r#"(schema_version:1,name:"Menu probe",engine_version:"2.0.0",startup_scene:"assets/scenes/NewScene2D.mscene.ron")"#,
        )
        .unwrap();
        let mut state = EditorState::for_project(root.into(), assets);
        state.external_projects = State::with_registry(Registry::memory());
        let mut app = crate::build_editor_shell_app(true);
        state.new_2d_scene(&mut app);
        Self {
            state,
            app,
            input: EditorInputController::default(),
            size: [width, 650.0],
            _project: project,
        }
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(
            &crate::theme_ext::build_ide_theme(),
            &mut self.app,
            &self.state,
            self.size[0],
            self.size[1],
        )
    }

    fn point(&self, tree: &UiTree, bounds: UiRect, id: &str, card: Option<&str>) -> [f32; 2] {
        let y = bounds.y + bounds.height * 0.5;
        for ratio in [0.5, 0.25, 0.75, 0.1, 0.9] {
            let x = bounds.x + bounds.width * ratio;
            if x >= 0.0
                && x < self.size[0]
                && y >= 0.0
                && y < self.size[1]
                && crate::controls_ctx::hover_name(tree, x, y) == id
                && card.is_none_or(|card| {
                    crate::controls_ctx::region_at(tree, x, y, &[card]).as_deref() == Some(card)
                })
            {
                return [x, y];
            }
        }
        panic!(
            "Expected a reachable {id} in {card:?} at {:?}, found {} at the center of {bounds:?}",
            self.size,
            crate::controls_ctx::hover_name(tree, bounds.x + bounds.width * 0.5, y)
        );
    }

    fn press(&mut self, tree: &UiTree, [x, y]: [f32; 2], mouse: MouseButton) {
        self.input
            .handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input
                .handle_mouse_button(mouse, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let bounds =
            crate::workspace::find_rect(&tree, id).unwrap_or_else(|| panic!("{id} missing"));
        let point = self.point(&tree, bounds, id, None);
        self.press(&tree, point, MouseButton::Left);
    }

    fn menu(&mut self, id: &str, expected: OpenMenu) {
        self.click(id);
        assert_eq!(self.state.open_menu, expected);
    }

    fn row(&mut self, card: &str, id: &str) {
        let tree = self.tree();
        let bounds = menu_row(&tree, card, id).computed_rect;
        let point = self.point(&tree, bounds, id, Some(card));
        self.press(&tree, point, MouseButton::Left);
    }

    fn hover_row(&mut self, card: &str, id: &str) {
        let tree = self.tree();
        let bounds = menu_row(&tree, card, id).computed_rect;
        let [x, y] = self.point(&tree, bounds, id, Some(card));
        self.input
            .handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn branch(&mut self, id: &str) {
        self.hover_row(PRIMARY, &format!("MenuSub_{id}"));
        assert_eq!(self.state.submenu_id.as_deref(), Some(id));
        let tree = self.tree();
        let card = crate::workspace::find_rect(&tree, FLYOUT).expect("submenu must be rendered");
        assert!(
            card.x >= 0.0 && card.x + card.width <= self.size[0] + 1.0,
            "{card:?}"
        );
        assert!(
            card.y >= 0.0 && card.y + card.height <= self.size[1] + 1.0,
            "{card:?}"
        );
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        // The native application routes keys against the most recently published menu tree.
        let _tree = self.tree();
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput {
                    code: Some(code),
                    pressed,
                    repeat: false,
                    text: None,
                },
                &mut self.state,
                &mut self.app,
                None,
            );
        }
        self.input.modifiers = NO_MODS;
    }

    fn modal(&mut self, expected: ActiveModal, title: &str) {
        assert!(self.state.active_modal == expected, "expected {title}");
        assert_eq!(named_label(&self.tree(), "ModalHeader::title"), title);
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn spawn(&mut self) -> me_ecs::Entity {
        self.state.spawn_gameobject("empty", None, &mut self.app);
        self.state.selected.unwrap()
    }

    fn right_tab(&mut self, path: &str, index: usize) {
        let id = format!("DockTab_{path}_{index}");
        let tree = self.tree();
        let bounds = crate::workspace::find_rect(&tree, &id).unwrap();
        let point = self.point(&tree, bounds, &id, None);
        self.press(&tree, point, MouseButton::Right);
        assert_eq!(self.state.open_menu, OpenMenu::DockTabContext);
        assert_eq!(
            self.state.context_dock_target.as_ref(),
            Some(&(path.to_owned(), index))
        );
    }

    fn drag(&mut self, id: &str, destination: impl FnOnce([f32; 2]) -> [f32; 2]) {
        let tree = self.tree();
        let bounds = crate::workspace::find_rect(&tree, id).expect("drag source must be rendered");
        let start = self.point(&tree, bounds, id, None);
        self.input.handle_cursor_moved(
            start[0],
            start[1],
            Some(&tree),
            &mut self.state,
            &mut self.app,
        );
        self.input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Pressed,
            &tree,
            &mut self.state,
            &mut self.app,
            None,
        );
        let [x, y] = destination(start);
        self.input
            .handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            &tree,
            &mut self.state,
            &mut self.app,
            None,
        );
    }
}

fn menu_row<'a>(tree: &'a UiTree, card: &str, id: &str) -> &'a UiNode {
    tree.iter()
        .map(|(_, node)| node)
        .find(|node| {
            node.name == id
                && node
                    .parent
                    .and_then(|parent| tree.get(parent))
                    .is_some_and(|parent| parent.name == card)
        })
        .unwrap_or_else(|| panic!("{id} missing in {card}"))
}

fn text(node: &UiNode) -> &str {
    match &node.kind {
        WidgetKind::Label { text, .. } => text,
        WidgetKind::Button { label, .. } => label,
        _ => panic!("{} is not a text node", node.name),
    }
}

fn named_label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    let node = tree
        .iter()
        .find_map(|(_, node)| (node.name == id).then_some(node))
        .unwrap();
    text(node)
}

fn row_label<'a>(tree: &'a UiTree, card: &str, id: &str) -> &'a str {
    let node = menu_row(tree, card, id)
        .children
        .iter()
        .filter_map(|child| tree.get(*child))
        .find(|child| child.name.ends_with("::lbl"))
        .unwrap();
    text(node)
}

fn checked(tree: &UiTree, card: &str, id: &str) -> bool {
    menu_row(tree, card, id)
        .children
        .iter()
        .filter_map(|child| tree.get(*child))
        .any(|child| {
            matches!(
                child.kind,
                WidgetKind::Icon {
                    glyph: ic::CHECK,
                    ..
                }
            )
        })
}

fn disabled_row<'a>(tree: &'a UiTree, card: &str, label: &str) -> &'a UiNode {
    tree.iter()
        .map(|(_, node)| node)
        .filter(|node| node.name.starts_with(&format!("{card}_Disabled_")))
        .find(|node| {
            node.children
                .iter()
                .filter_map(|child| tree.get(*child))
                .any(|child| matches!(&child.kind, WidgetKind::Label { text, .. } if text == label))
        })
        .unwrap_or_else(|| panic!("{label:?} is not disabled in {card}"))
}

#[test]
fn top_probe_file_save_menu_and_ctrl_s_write_stage_scene_and_block_play_write() {
    let mut editor = Workspace::new(760.0);
    editor.spawn();
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    let path = editor
        .state
        .active_scene_path
        .clone()
        .expect("File > Save Scene must set a path");
    assert!(path.starts_with(&editor.state.assets_root));
    assert!(!editor.state.scene_dirty);
    let first = fs::read(&path).unwrap();
    let entity = editor.spawn();
    editor.state.edit_selected_transform(
        &mut editor.app,
        |transform| transform.translation = [8.0, 4.0, 0.0],
        "Menu probe transform",
    );
    editor.key(KeyCode::KeyS, CTRL);
    let saved = fs::read(&path).unwrap();
    assert_ne!(saved, first);
    assert!(!editor.state.scene_dirty);
    assert!(editor.app.world.get::<SceneName>(entity).is_some());

    editor.key(KeyCode::KeyP, CTRL);
    assert!(editor.state.is_playing);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    assert_eq!(fs::read(path).unwrap(), saved);
    assert!(
        editor
            .state
            .status_message
            .contains("Cannot save scene during Play Mode")
    );
    editor.key(KeyCode::KeyP, CTRL);
    assert!(!editor.state.is_playing);
}

#[test]
fn top_probe_file_open_project_folder_and_adapter_paths_cancel_without_leaving() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    let root = editor.state.project_root.clone();
    let history = editor.history();
    editor.menu("Menu_File", OpenMenu::File);
    editor.branch("file-open-project");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, OPEN_NATIVE),
        "Open MEgine Project…"
    );
    editor.row(FLYOUT, OPEN_NATIVE);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Select MEgine Project Folder"
    );
    editor.key(KeyCode::Escape, NO_MODS);
    assert!(!editor.state.external_projects.routed());

    editor.menu("Menu_File", OpenMenu::File);
    editor.branch("file-open-project");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, OPEN_EXTERNAL),
        "Enable External Project Adapters…"
    );
    editor.row(FLYOUT, OPEN_EXTERNAL);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Preferences · External Project Adapters"
    );
    editor.click("ExternalAdapter_0");
    assert!(editor.state.external_projects.enabled());
    editor.click("ExternalCancel");
    assert!(!editor.state.external_projects.routed());

    editor.menu("Menu_File", OpenMenu::File);
    editor.branch("file-open-project");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, OPEN_EXTERNAL),
        "Open External Project…"
    );
    editor.row(FLYOUT, OPEN_EXTERNAL);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Select External Project Folder"
    );
    editor.click("ExternalCancel");
    assert!(!editor.state.external_projects.routed());
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.state.project_root, root);
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.selected, Some(entity));
}

#[test]
fn top_probe_file_build_menu_and_ctrl_shift_b_open_dismissible_settings() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "OpenBuildSettingsBtn");
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
    editor.key(KeyCode::KeyB, CTRL | SHIFT);
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
}

#[test]
fn top_probe_file_exit_pointer_requests_close_and_cancel_preserves_dirty_scene() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    let history = editor.history();
    editor.menu("Menu_File", OpenMenu::File);
    // The title-bar close icon shares this ID. Use the File popover hit.
    editor.row(PRIMARY, "WinCloseBtn");
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::Close));
    crate::scene_leave::request(
        crate::scene_leave::Action::Exit,
        &mut editor.state,
        &mut editor.app,
        None,
    );
    assert!(editor.state.active_modal == ActiveModal::SceneLeave);
    editor.click("SceneLeaveCancel");
    assert!(editor.state.active_modal == ActiveModal::None);
    assert!(editor.state.window_action.is_none() && editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.selected, Some(entity));
}

#[test]
fn top_probe_edit_history_dispatches_and_skips_disabled_rows() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    let tree = editor.tree();
    disabled_row(&tree, PRIMARY, "Undo");
    disabled_row(&tree, PRIMARY, "Redo");
    editor.key(KeyCode::Home, NO_MODS);
    assert_eq!(
        editor.state.menu_navigation.focus.as_deref(),
        Some("OpenUndoHistoryBtn")
    );
    editor.key(KeyCode::Enter, NO_MODS);
    editor.modal(ActiveModal::UndoHistory, "Undo History");
    editor.click("CloseModalBtn");

    editor.spawn();
    let history = editor.history();
    let edit = editor
        .app
        .world
        .resource::<TransactionLog>()
        .last_undo_label()
        .unwrap()
        .to_owned();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "UndoButton"),
        format!("Undo {edit}")
    );
    editor.row(PRIMARY, "UndoButton");
    assert_eq!(editor.history(), (history.0 - 1, history.1 + 1));
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "RedoButton"),
        format!("Redo {edit}")
    );
    editor.row(PRIMARY, "RedoButton");
    assert_eq!(editor.history(), history);

    editor.key(KeyCode::KeyP, CTRL);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    let tree = editor.tree();
    // Play owns a fresh TransactionLog. The edit label must stay in the saved Edit session.
    assert!(editor.state.is_playing);
    assert_eq!(editor.history(), (0, 0));
    let disabled = disabled_row(&tree, PRIMARY, "Undo");
    let point = editor.point(&tree, disabled.computed_rect, &disabled.name, Some(PRIMARY));
    let play_history = editor.history();
    editor.press(&tree, point, MouseButton::Left);
    assert_eq!(editor.history(), play_history);
    assert!(editor.state.is_playing);
    editor.key(KeyCode::Escape, NO_MODS);
    editor.key(KeyCode::KeyP, CTRL);
    assert!(!editor.state.is_playing);
    assert_eq!(editor.history(), history);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(row_label(&editor.tree(), PRIMARY, "UndoButton"), format!("Undo {edit}"));
}

#[test]
fn top_probe_edit_hierarchy_clipboard_delete_and_console_focus_choose_correct_rows() {
    let mut editor = Workspace::new(760.0);
    let original = editor.spawn();
    let title = editor
        .app
        .world
        .get::<SceneName>(original)
        .unwrap()
        .0
        .clone();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Paste");
    editor.row(PRIMARY, "HierCopyBtn");
    assert!(editor.state.copied_entity.is_some());
    assert!(editor.app.world.get_entity(original).is_ok());

    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierPasteBtn");
    let pasted = editor.state.selected.unwrap();
    assert_ne!(pasted, original);
    assert_eq!(
        editor.app.world.get::<SceneName>(pasted).unwrap().0,
        format!("{title}_Paste")
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierDupBtn");
    let duplicate = editor.state.selected.unwrap();
    assert_ne!(duplicate, pasted);
    let duplicate_name = format!("{title}_Paste_Copy");
    assert_eq!(
        editor.app.world.get::<SceneName>(duplicate).unwrap().0,
        duplicate_name
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierDelBtn");
    assert!(editor.app.world.get_entity(duplicate).is_err());
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "UndoButton");
    assert!(
        editor
            .app
            .world
            .query::<&SceneName>()
            .iter(&editor.app.world)
            .any(|name| name.0 == duplicate_name)
    );

    editor.state.select_entity(Some(original), &editor.app);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierCutBtn");
    assert!(editor.app.world.get_entity(original).is_err());
    assert!(editor.state.copied_entity.is_some());

    editor.key(KeyCode::KeyC, CTRL | SHIFT);
    assert_eq!(editor.state.focus_panel, FocusPanel::Console);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "ConsoleCopyMsgBtn"),
        "Copy Message"
    );
    editor.key(KeyCode::Escape, NO_MODS);
    editor.state.clear_console();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Copy Message");
}

#[test]
fn top_probe_edit_frame_selected_handles_missing_selection_and_f_shortcut() {
    let mut editor = Workspace::new(760.0);
    editor.state.select_entity(None, &editor.app);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Frame Selected");
    editor.key(KeyCode::Escape, NO_MODS);
    editor.spawn();
    editor.state.edit_selected_transform(
        &mut editor.app,
        |transform| transform.translation = [6.0, -3.0, 0.0],
        "Menu probe frame target",
    );
    let expected = me_base::Vec3::new(6.0, -3.0, 0.0);
    assert_ne!(editor.state.cam_target, expected);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "InspFocusBtn");
    assert_eq!(editor.state.cam_target, expected);
    editor.state.cam_target = me_base::Vec3::ZERO;
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, NO_MODS);
    assert_eq!(editor.state.cam_target, expected);
}

#[test]
fn top_probe_edit_play_pause_step_pointer_and_shortcuts_route_once() {
    let mut editor = Workspace::new(760.0);
    for via_menu in [true, false] {
        let action = |editor: &mut Workspace, button, modifiers| {
            if via_menu {
                editor.menu("Menu_Edit", OpenMenu::Edit);
                editor.row(PRIMARY, button);
            } else {
                editor.key(KeyCode::KeyP, modifiers);
            }
        };
        action(&mut editor, "PlayButton", CTRL);
        assert!(editor.state.is_playing && !editor.state.is_paused);
        action(&mut editor, "PauseButton", CTRL | SHIFT);
        assert!(editor.state.is_playing && editor.state.is_paused);
        let steps = editor.state.play_step_count;
        action(&mut editor, "StepButton", CTRL | ALT);
        assert_eq!(editor.state.play_step_count, steps + 1);
        assert!(editor.state.is_playing && editor.state.is_paused);
        editor.menu("Menu_Edit", OpenMenu::Edit);
        let tree = editor.tree();
        assert_eq!(row_label(&tree, PRIMARY, "PlayButton"), "Stop Play Mode");
        assert!(checked(&tree, PRIMARY, "PauseButton"));
        editor.key(KeyCode::Escape, NO_MODS);
        action(&mut editor, "PlayButton", CTRL);
        assert!(!editor.state.is_playing && !editor.state.is_paused);
    }
}

#[test]
fn top_probe_edit_debugger_opens_session_settings_and_generates_project_launch_json() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, "DbgToggleServiceBtn"),
        "Enable Server"
    );
    editor.row(FLYOUT, "DbgOpenPopoverBtn");
    assert_eq!(editor.state.open_menu, OpenMenu::ScriptDebugPopover);
    editor.key(KeyCode::Escape, NO_MODS);
    assert_eq!(editor.state.open_menu, OpenMenu::None);

    // Request an OS-selected local port so parallel test processes need no fixed port.
    let root = editor.state.project_root.clone();
    editor.state.script_debug.enable(&root, 0).unwrap();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, "DbgToggleServiceBtn"),
        "Disable Server"
    );
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    assert!(editor.state.script_debug.port().is_none());
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    let port = editor
        .state
        .script_debug
        .port()
        .expect("enable server via Edit");
    assert_ne!(port, 0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgWriteLaunchJsonBtn");
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".vscode/launch.json")).unwrap()).unwrap();
    assert_eq!(
        config["configurations"][0]["debugServer"].as_u64(),
        Some(u64::from(port))
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    assert!(editor.state.script_debug.port().is_none());
}

#[test]
fn top_probe_edit_project_settings_and_preferences_keep_distinct_modal_routes() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "OpenProjectSettingsBtn");
    editor.modal(ActiveModal::ProjectSettings, "Project Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, PREFERENCES);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Preferences · External Project Adapters"
    );
    editor.click("ExternalCancel");
    assert!(!editor.state.external_projects.routed());
}

#[test]
fn top_probe_external_active_file_and_edit_routes_preserve_native_workspace() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    let native_root = editor.state.project_root.clone();
    let history = editor.history();
    let creator = native_root.join("creator-fixture");
    fs::create_dir_all(creator.join("assets")).unwrap();
    fs::write(
        creator.join("package.json"),
        r#"{"name":"Menu probe","creator":{"version":"3.8.5"}}"#,
    )
    .unwrap();
    editor
        .state
        .external_projects
        .registry
        .set_enabled("cocos.creator", true)
        .unwrap();
    editor.menu("Menu_File", OpenMenu::File);
    editor.branch("file-open-project");
    editor.row(FLYOUT, OPEN_EXTERNAL);
    assert!(super::text(&mut editor.state, creator.to_str().unwrap()));
    editor.click("ExternalSubmit");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !editor.state.external_projects.active() {
        editor.state.external_projects.poll();
        assert!(
            std::time::Instant::now() < deadline,
            "staged Creator adapter did not open"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert!(crate::workspace::find_rect(&editor.tree(), "OpenProjectSettingsBtn").is_none());
    editor.row(PRIMARY, PREFERENCES);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Preferences · External Project Adapters"
    );
    editor.click("ExternalCancel");
    assert!(editor.state.external_projects.active());

    editor.menu("Menu_File", OpenMenu::File);
    assert!(crate::workspace::find_rect(&editor.tree(), "SaveSceneBtn").is_none());
    editor.branch("file-open-project");
    editor.row(FLYOUT, OPEN_NATIVE);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Select MEgine Project Folder"
    );
    editor.click("ExternalCancel");
    assert!(editor.state.external_projects.active());

    editor.menu("Menu_File", OpenMenu::File);
    assert_eq!(row_label(&editor.tree(), PRIMARY, "ExternalExit"), "Exit");
    editor.row(PRIMARY, "ExternalExit");
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::Close));
    assert_eq!(editor.state.project_root, native_root);
    assert_eq!(editor.state.selected, Some(entity));
    assert_eq!(editor.history(), history);
    assert!(editor.state.scene_dirty);
}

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
        ("Layout_Default", EditorLayout::Default),
    ] {
        window_menu(&mut editor);
        assert!(checked(&editor.tree(), FLYOUT, previous));
        assert!(!checked(&editor.tree(), FLYOUT, id));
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

#[test]
fn top_probe_narrow_title_controls_have_unobscured_centers() {
    let mut editor = Workspace::new(640.0);
    for width in [640.0, 700.0, 760.0, 880.0, 1024.0] {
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
            assert!(center[0] < width, "{id} exceeded {width}px");
            assert_eq!(
                crate::controls_ctx::hover_name(&tree, center[0], center[1]),
                id,
                "at {width}px"
            );
        }
    }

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

#[test]
fn top_probe_terminal_native_project_preflight_rejects_invalid_and_preserves_dirty_on_cancel() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    let before = editor.history();
    let root = editor.state.project_root.clone();
    let alternate = root.join("alternate-native");
    let assets = alternate.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::write(
        alternate.join(me_project::PROJECT_FILE),
        r#"(schema_version:1,name:"Alternate probe project",engine_version:"2.0.0",startup_scene:"assets/Example.mscene.ron")"#,
    )
    .unwrap();
    let scene = assets.join("Example.mscene.ron");
    let document = me_scene::capture_scene_document(&mut me_ecs::World::new(), "Example");
    me_scene::save_scene_ron(&scene, &document).unwrap();
    me_asset::AssetMeta::for_path("assets/Example.mscene.ron", me_asset::ImporterKind::Scene)
        .write(&scene)
        .unwrap();

    editor.menu("Menu_File", OpenMenu::File);
    editor.branch("file-open-project");
    editor.row(FLYOUT, OPEN_NATIVE);
    editor.click("ExternalPath");
    assert!(super::text(&mut editor.state, "relative/project"));
    editor.click("ExternalSubmit");
    assert_eq!(
        editor.state.external_projects.error.as_deref(),
        Some("Enter an absolute path.")
    );
    assert!(editor.state.external_projects.effect.is_none());
    editor.key(KeyCode::KeyA, CTRL);
    assert!(super::text(&mut editor.state, alternate.to_str().unwrap()));
    editor.click("ExternalSubmit");
    assert!(editor.state.active_modal == ActiveModal::SceneLeave);
    editor.click("SceneLeaveCancel");
    assert!(editor.state.active_modal == ActiveModal::None);
    assert_eq!(editor.state.selected, Some(entity));
    assert_eq!(editor.history(), before);
    assert!(editor.state.scene_dirty);
    assert!(editor.state.external_projects.effect.is_none());
    editor.click("ExternalCancel");
    assert_eq!(editor.state.project_root, root);
}

#[test]
fn top_probe_terminal_edit_and_window_settings_preserve_scene_list_draft_through_file_build() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    assert!(
        editor
            .state
            .active_scene_path
            .as_ref()
            .is_some_and(|path| path.is_file())
    );
    let manifest = editor.state.project_root.join(me_project::PROJECT_FILE);
    let before = fs::read(&manifest).unwrap();
    let history = editor.history();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "OpenProjectSettingsBtn");
    editor.modal(ActiveModal::ProjectSettings, "Project Settings");
    editor.click("SettingsCat_Scenes");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "On");
    editor.click("Chk_BuildScene_0");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
    editor.click("CloseModalBtn");

    for (menu, route) in [
        ("Menu_Edit", OpenMenu::Edit),
        ("Menu_Window", OpenMenu::Window),
    ] {
        editor.menu(menu, route);
        editor.row(PRIMARY, "OpenProjectSettingsBtn");
        editor.modal(ActiveModal::ProjectSettings, "Project Settings");
        assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
        editor.click("CloseModalBtn");
    }
    for (menu, route) in [
        ("Menu_File", OpenMenu::File),
        ("Menu_Window", OpenMenu::Window),
    ] {
        editor.menu(menu, route);
        editor.row(PRIMARY, "OpenBuildSettingsBtn");
        editor.modal(ActiveModal::BuildSettings, "Build Settings");
        assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
        editor.click("CloseModalBtn");
    }
    editor.key(KeyCode::KeyB, CTRL | SHIFT);
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
    editor.click("CloseModalBtn");
    assert_eq!(fs::read(&manifest).unwrap(), before);
    assert_eq!(editor.history(), history);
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
