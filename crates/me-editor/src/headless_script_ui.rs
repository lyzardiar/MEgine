//! Replay the script lifecycle and Inspector contracts using the Editor's real command and input routes.

use crate::control_actions::handle_unity_command;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, EditorState, GameAspect};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, UiText};
use me_ui::{UiRect, UiTree};
use std::fs;
use std::path::{Path, PathBuf};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

mod lifecycle;
mod snapshots;

const PACK: &str = "assets/script-lifecycle-mvp";
const MAIN: &str = "assets/script-lifecycle-mvp/scenes/Main.mscene.ron";
const MOVER: &str = "Mover_Actor";
const SCRIPT_TEXT: &str = "Script_StatusText";
const FAULT_TEXT: &str = "Fault_StatusText";
const LEGACY_TEXT: &str = "Legacy_StatusText";
const LEGACY_BIN: &str = "assets/script-lifecycle-mvp/scenes/LegacyCanvasV8.mscene.bin";
const CANVAS_SAMPLE: &str = crate::scene_document::CANVAS_SAMPLE;
const WIDE: [u32; 2] = [1600, 900];

type VerifyResult = Result<(), Box<dyn std::error::Error>>;

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some((index, flag)) = args.iter().enumerate().find(|(_, arg)| matches!(arg.as_str(), "--verify-script-lifecycle" | "--verify-script-ui")) else { return false };
    let path = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).unwrap_or_else(|| panic!("{flag} requires an output directory"));
    let output = Path::new(path);
    let result = if flag == "--verify-script-lifecycle" {
        assert!(args.iter().any(|arg| arg == "--nographics"), "{flag} requires --nographics");
        lifecycle::verify(output)
    } else { snapshots::verify(output) };
    result.unwrap_or_else(|err| panic!("{flag}: {err}"));
    true
}

fn prepare_project(output: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let source = std::env::current_dir()?;
    fs::create_dir_all(output)?;
    let project = output.canonicalize()?.join("project");
    for pack in [PACK, "assets/canvas-2d-mvp"] {
        copy_fixture(&source.join(pack), &project.join(pack))?;
    }
    fs::copy(source.join(PACK).join("meproject.ron"), project.join("meproject.ron"))?;
    Ok(project)
}

fn copy_fixture(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() { copy_fixture(&entry.path(), &target)?; }
        else { fs::copy(entry.path(), target)?; }
    }
    Ok(())
}

struct Replay {
    app: App,
    state: EditorState,
    input: EditorInputController,
    size: [u32; 2],
}

impl Replay {
    fn open(project: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut state = EditorState::default();
        state.project_root = project.to_owned();
        state.open_project_assets_dir(project.join("assets"));
        state.apply_layout(EditorLayout::TwoByThree);
        state.game_aspect = GameAspect::Ratio16x9;
        state.game_maximize_on_play = false;
        state.console_auto_clear.play = true;
        let mut app = crate::build_editor_app(true);
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        state.open_scene_document(Path::new(MAIN), &mut app)?;
        state.select_by_name(&mut app, MOVER);
        Ok(Self { app, state, input: EditorInputController::default(), size: WIDE })
    }

    fn tree(&mut self) -> UiTree {
        let [width, height] = self.size;
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, width as f32, height as f32)
    }

    fn command(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "unhandled Editor command {id}");
        crate::script_ui::consume_diagnostics(&mut self.state, &mut self.app);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn click(&mut self, id: &str) {
        let mut tree = self.tree();
        let (node_id, node) = tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing UI node {id}"));
        let rect = node.computed_rect;
        if descendant(&tree, node_id, "InspectorBody") {
            let body = find_named_rect(&tree, "InspectorBody").expect("Inspector viewport");
            let delta = if rect.y < body.y { rect.y - body.y - 4.0 } else { (rect.y + rect.height + 4.0 - body.y - body.height).max(0.0) };
            if delta != 0.0 {
                let [x, y] = center(body);
                self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
                self.input.handle_wheel(MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -f64::from(delta))), Some(&tree), &mut self.state, &mut self.app);
                tree = self.tree();
            }
        }
        let [x, y] = center(find_named_rect(&tree, id).unwrap_or_else(|| panic!("unlaid UI node {id}")));
        assert_eq!(hover_name(&tree, x, y), id, "UI command {id} is blocked");
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            let tree = self.tree();
            self.input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, None);
        }
        self.state.flush_game_input(&mut self.app);
    }

    fn enter(&mut self, id: &str, value: &str) {
        self.click(id);
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.input.handle_ime_commit(value, &mut self.state);
        self.key(KeyCode::Enter, ModifiersState::empty());
    }

    fn entity(&mut self, name: &str) -> Entity {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find(|(_, label)| label.0 == name).unwrap_or_else(|| panic!("missing entity {name}")).0
    }

    fn text(&mut self, name: &str) -> String {
        let entity = self.entity(name);
        self.app.world.get::<UiText>(entity).unwrap_or_else(|| panic!("missing UiText on {name}")).text.clone()
    }

    fn mover_position(&mut self, expected: f32) {
        let entity = self.entity(MOVER);
        let [x, y, z] = self.app.world.get::<LocalTransform>(entity).expect("Mover transform").translation;
        assert!((x - expected).abs() <= 0.0001 && y == 0.0 && z == 0.0, "Mover position ({x}, {y}, {z}), expected ({expected}, 0, 0)");
    }
}

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

fn descendant(tree: &UiTree, mut id: me_ui::UiNodeId, ancestor: &str) -> bool {
    while let Some(parent) = tree.get(id).and_then(|node| node.parent) {
        let Some(node) = tree.get(parent) else { return false };
        if node.name == ancestor { return true; }
        id = parent;
    }
    false
}
