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

#[path = "top_menu_pointer_probe/file_edit_menus.rs"]
mod file_edit_menus;
#[path = "top_menu_pointer_probe/preferences.rs"]
mod preferences;
#[path = "top_menu_pointer_probe/window_menu.rs"]
mod window_menu;
#[path = "top_menu_pointer_probe/extensions.rs"]
mod extensions;
#[path = "top_menu_pointer_probe/help_toolbar.rs"]
mod help_toolbar;
#[path = "top_menu_pointer_probe/dock_tabs.rs"]
mod dock_tabs;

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
        "Preferences"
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
        "Preferences"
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
