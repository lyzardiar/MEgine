use crate::{
    controls::EditorInputController,
    controls_ctx::hover_name,
    keyboard::EditorKeyInput,
    state::{EditorState, FocusPanel, FocusedInput, OpenMenu},
    workspace::{build_editor_ui_tree, find_rect},
};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SiblingIndex, WorldTransform};
use me_project::StagingDir;
use me_render::{Camera3D, CameraProjection, DirectionalLight, MeshRenderer, PointLight, SpotLight, SpriteRenderer};
use me_scene::{PrefabInstanceNode, SceneActive, SceneName, TransactionLog, TransientSceneEntity};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::{
    event::{ElementState, MouseButton},
    keyboard::{KeyCode, ModifiersState as Mods},
};

const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = 1080.0;

struct Editor {
    input: EditorInputController,
    app: App,
    state: EditorState,
    _project: StagingDir,
}

impl Editor {
    fn new() -> Self {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/last/hier");
        fs::create_dir_all(&scratch).unwrap();
        let project = StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
        let root = project.path().to_owned();
        let assets = root.join("assets");
        fs::create_dir(&assets).unwrap();
        let mut state = EditorState::for_project(root, assets);
        state.focus_panel = FocusPanel::Hierarchy;
        Self {
            input: EditorInputController::default(),
            app: crate::build_editor_shell_app(true),
            state,
            _project: project,
        }
    }

    fn node(&mut self, name: &str, parent: Option<Entity>, order: u32) -> Entity {
        let mut node = self.app.world.spawn((
            SceneName(name.into()),
            SceneActive(true),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            SiblingIndex(order),
        ));
        if let Some(parent) = parent {
            node.insert(ParentEntity(parent));
        }
        node.id()
    }

    fn named(&mut self, name: &str) -> Option<Entity> {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, value)| (value.0 == name).then_some(entity))
    }

    fn selected(&self) -> Entity {
        self.state.selected.expect("selection")
    }

    fn select(&mut self, entity: Option<Entity>) {
        self.state.select_entity(entity, &self.app);
        self.state.focus_panel = FocusPanel::Hierarchy;
    }

    fn parent(&self, child: Entity) -> Option<Entity> {
        self.app.world.get::<ParentEntity>(child).map(|parent| parent.0)
    }

    fn children(&self, parent: Entity) -> Vec<Entity> {
        crate::canvas_ops::siblings(&self.app.world, Some(parent))
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(
            &crate::theme_ext::build_ide_theme(),
            &mut self.app,
            &self.state,
            WIDTH,
            HEIGHT,
        )
    }

    fn mouse(&mut self, tree: &UiTree, at: [f32; 2], button: MouseButton) {
        self.input.cursor_px = at;
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, tree: &UiTree, id: &str, button: MouseButton) {
        let at = center(find_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}")));
        assert_eq!(hover_name(tree, at[0], at[1]), id);
        self.mouse(tree, at, button);
    }

    fn top(&mut self, menu: OpenMenu, id: &str) -> UiTree {
        self.state.close_menus();
        let tree = self.tree();
        self.click(&tree, id, MouseButton::Left);
        assert_eq!(self.state.open_menu, menu);
        self.tree()
    }

    fn hierarchy(&mut self, entity: Entity) -> UiTree {
        self.state.close_menus();
        let tree = self.tree();
        self.click(&tree, &format!("EntityRow_{}", entity.to_bits()), MouseButton::Right);
        assert_eq!(self.state.open_menu, OpenMenu::HierContext);
        assert_eq!(self.state.focus_panel, FocusPanel::Hierarchy);
        self.tree()
    }

    fn branch(&mut self, tree: &UiTree, id: &str) -> UiTree {
        self.click(tree, &format!("MenuSub_{id}"), MouseButton::Left);
        assert_eq!(self.state.submenu_id.as_deref(), Some(id));
        self.tree()
    }

    fn game_object(&mut self, id: &str) {
        let menu = self.top(OpenMenu::GameObject, "Menu_GameObject");
        self.click(&menu, id, MouseButton::Left);
    }

    fn key(&mut self, code: KeyCode, mods: Mods) {
        self.input.modifiers = mods;
        for pressed in [true, false] {
            self.input.route_key(
                EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state,
                &mut self.app,
                None,
            );
        }
        self.input.modifiers = Mods::empty();
    }

    fn history(&self) -> usize {
        self.app.world.resource::<TransactionLog>().undo_len()
    }

    fn undo(&mut self) {
        let previous = self.history();
        self.key(KeyCode::KeyZ, Mods::CONTROL);
        assert_eq!(self.history() + 1, previous);
    }
}

fn center(rect: UiRect) -> [f32; 2] {
    [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0]
}

fn has(tree: &UiTree, id: &str) -> bool {
    find_rect(tree, id).is_some()
}

fn has_text(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label == text))
}

fn near(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 0.0002), "{actual:?} != {expected:?}");
}

#[path = "hierarchy_entry_tests/selection.rs"]
mod selection;
#[path = "hierarchy_entry_tests/operations.rs"]
mod operations;
#[path = "hierarchy_entry_tests/creation.rs"]
mod creation;
#[path = "hierarchy_entry_tests/rigidbody_3d.rs"]
mod rigidbody_3d;
#[path = "hierarchy_entry_tests/prefab.rs"]
mod prefab;
#[path = "hierarchy_entry_tests/terminal.rs"]
mod terminal;
#[path = "hierarchy_entry_tests/navigation.rs"]
mod navigation;
