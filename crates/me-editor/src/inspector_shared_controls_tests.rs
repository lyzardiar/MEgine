use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, SplitAxis, UiNode, UiRect, UiTree, WidgetKind};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

#[path = "inspector_edit_tests.rs"]
mod inspector_edits;

struct Probe {
    app: App,
    state: EditorState,
    input: EditorInputController,
    size: [f32; 2],
    entity: Entity,
}

impl Probe {
    fn new(width: f32, name: &str, scene: Option<&str>) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let mut state = EditorState::for_project(root.clone(), me_project::asset_mount(&root));
        state.auto_convert_legacy_scenes_on_load = false;
        let mut app = crate::build_editor_app(true);
        if let Some(scene) = scene { state.open_scene_document(&root.join(scene), &mut app).unwrap(); }
        state.select_by_name(&mut app, name);
        let entity = state.selected.expect(name);
        state.focus_panel = FocusPanel::Inspector;
        state.show_activity_bar = false;
        state.scene_dirty = false;
        let size = [if width == 200.0 { 873.0 } else { 1600.0 }, 900.0];
        let span = size[0] - crate::dock_host::DOCK_SPLIT_PX;
        let pane = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (span - width + 0.25) / span,
            first: pane("scene_view"), second: pane("inspector") };
        state.dock.maximized = None;
        app.tick_edit_only();
        Self { app, state, input: EditorInputController::default(), size, entity }
    }

    fn tree(&mut self) -> UiTree {
        let [w, h] = self.size;
        crate::workspace::layout_published_workspace(&mut self.app, &self.state, w, h)
    }

    fn click(&mut self, name: &str) {
        let mut tree = self.tree();
        let viewport = rect(&tree, "InspectorBody");
        let target = rect(&tree, name);
        if target.y < viewport.y || bottom(target) > bottom(viewport) {
            self.state.insp_scroll = (self.state.insp_scroll + target.y - viewport.y - 20.0).max(0.0);
            tree = self.tree();
        }
        self.click_point(&tree, center(rect(&tree, name)), name);
    }

    fn click_point(&mut self, tree: &UiTree, point: [f32; 2], expected: &str) {
        if !expected.is_empty() { assert_eq!(hover_name(tree, point[0], point[1]), expected); }
        self.input.cursor_px = point;
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn tap(&mut self, code: KeyCode) { self.key(code, ModifiersState::empty(), None); }

    fn replace_number(&mut self, draft: &str) {
        self.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
        self.key(KeyCode::Digit9, ModifiersState::empty(), Some(draft));
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn sprite(&self) -> &me_render::SpriteRenderer { self.app.world.get(self.entity).unwrap() }
    fn particle(&self) -> &me_vfx::ParticleSystem2D { self.app.world.get(self.entity).unwrap() }
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a UiNode {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing {id}"))
}

fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }
fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
fn near(a: f32, b: f32) { assert!((a - b).abs() <= 1.0, "{a} vs {b}"); }

fn label_fits(tree: &UiTree, id: &str) {
    let label = node(tree, id);
    let WidgetKind::Label { text, font_size } = &label.kind else { panic!("{id} is not text"); };
    let width = crate::kit::measure(text, *font_size, label.style.font);
    assert!(width <= label.computed_rect.width + 0.1, "{id}: {text} takes {width}px in {}px", label.computed_rect.width);
}

const CANVAS: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";

#[path = "inspector_shared_controls_tests/textures.rs"]
mod textures;

#[path = "inspector_shared_controls_tests/canvas_renderer.rs"]
mod canvas_renderer;
#[path = "inspector_shared_controls_tests/text_edit.rs"]
mod text_edit;
#[path = "inspector_shared_controls_tests/canvas_text.rs"]
mod canvas_text;
#[path = "inspector_shared_controls_tests/rect_scale.rs"]
mod rect_scale;
#[path = "inspector_shared_controls_tests/sprite_browser.rs"]
mod sprite_browser;
#[path = "inspector_shared_controls_tests/canvas_color.rs"]
mod canvas_color;
#[path = "inspector_shared_controls_tests/component_fields.rs"]
mod component_fields;
#[path = "inspector_shared_controls_tests/add_component.rs"]
mod add_component;

fn isolated_identity_sprite(p: &mut Probe) -> (me_project::StagingDir, std::path::PathBuf) {
    let scratch = p.state.project_root.join("tmp/docs-artifacts/sprite-picker-identity");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    p.state.project_root = project.path().to_owned();
    p.state.assets_root = assets.clone();
    p.state.current_dir = assets.clone();
    let path = assets.join("sprite.png");
    image::RgbaImage::new(16, 16).save(&path).unwrap();
    (project, path)
}

#[test]
fn inspector_virtual_camera_add_search_and_undo() {
    let mut p = Probe::new(320.0, "HeroSphere", None);
    assert!(crate::workspace::find_rect(&p.tree(), "VirtualCamera2D_Section").is_none());
    p.click("OpenAddCompBtn");
    assert!(crate::component_search::text(&mut p.state, "virtual camera"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some(crate::inspector_virtual_camera_2d::ADD));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::VirtualCamera2D>(p.entity).is_some());
    p.click("Virtual2D_Fold");
    assert!(crate::workspace::find_rect(&p.tree(), "VirtualCamera2D_Section").is_none());
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<me_render::VirtualCamera2D>(p.entity).is_none());
}
