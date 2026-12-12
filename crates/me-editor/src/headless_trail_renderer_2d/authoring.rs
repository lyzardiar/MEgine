//! TR-08 Inspector transactions and scene archive replay, without a native window or GPU.

use crate::{controls::EditorInputController, controls_ctx::hover_name, headless_physics_3d::evidence::sha256, keyboard::EditorKeyInput,
    state::EditorState, theme_ext::build_ide_theme, workspace::{build_editor_ui_tree, find_rect}};
use me_app::App;
use me_ecs::Entity;
use me_render::TrailRenderer2D;
use me_scene::{SceneAsset, TransactionLog, format::SCENE_SCHEMA_VERSION, scene_record_id, trail_evidence::EvidenceCase};
use me_ui::{UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, String>;

const CTRL: ModifiersState = ModifiersState::CONTROL;
const PLAIN: ModifiersState = ModifiersState::empty();
const SEARCH: &str = crate::component_search::INPUT;
const ADD: &str = "InspAddTrail2D";
const MENU: &str = "Menu_Trail2D";
const RESET: &str = "ResetTrail2D";
const REMOVE: &str = "RemoveTrail2D";
const TELEPORT: &str = "Trail2DTeleportDistance";
const MIN_DISTANCE: &str = "Trail2DMinSampleDistance";
const MAX_SAMPLES: &str = "Trail2DMaxSamples";
const HEAD_WIDTH: &str = "Trail2DHeadWidth";
const TELEPORT_HINT: &str = "Trail2DTeleportHint";
const EMPTY: u64 = 8101;
const AUTHORED: u64 = 8102;

pub(super) fn run(out: &Path) -> Result<EvidenceCase> {
    let root = std::env::current_dir().map_err(display)?;
    let out = root.join(out).join("authoring");
    fs::create_dir_all(&out).map_err(display)?;
    let mut case = EvidenceCase::default();
    let authored = full_fixture();
    for (key, verify) in [
        ("add_remove", Replay::add_remove as fn(&mut Replay, &TrailRenderer2D) -> Result<Value>),
        ("reset_component", Replay::reset_component),
        ("field_reject", Replay::field_reject),
        ("field_commit", Replay::field_commit),
        ("drag_undo_redo", Replay::drag_undo_redo),
        ("drag_escape", Replay::drag_escape),
        ("delete_undo", Replay::delete_undo),
    ] {
        record(&mut case, key, Replay::new(&out, key == "reset_component").and_then(|mut editor| {
            editor.select(AUTHORED)?;
            editor.expect_trail(AUTHORED, Some(&authored))?;
            editor.expect_state([0, 0], false)?;
            verify(&mut editor, &authored)
        }));
    }
    for (key, file, binary) in [("ron_roundtrip", "TR-08.mscene.ron", false), ("binary_roundtrip", "TR-08.mscene.bin", true)] {
        record(&mut case, key, Replay::new(&out, false).and_then(|mut editor| editor.roundtrip(&out.join(file), file, binary, &authored)));
    }
    Ok(case)
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn require(ok: bool, error: impl FnOnce() -> String) -> Result { if ok { Ok(()) } else { Err(error()) } }

fn record(case: &mut EvidenceCase, key: &str, result: Result<Value>) {
    case.checks.insert(key.into(), match result {
        Ok(evidence) => json!({"passed": true, "evidence": evidence}),
        Err(error) => json!({"passed": false, "error": format!("TR-08 {key}: {error}")}),
    });
}

fn load(path: &Path, binary: bool) -> Result<SceneAsset> {
    let read = if binary { me_scene::load_scene_bin } else { me_scene::load_scene_ron };
    read(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn full_fixture() -> TrailRenderer2D {
    TrailRenderer2D { enabled: false, min_sample_distance: 0.125, lifetime_seconds: 1.75, teleport_distance: 6.0,
        head_width: 0.625, tail_width: 0.25, head_color: [0.125, 0.25, 0.5, 0.75], tail_color: [0.875, 0.625, 0.375, 0.125],
        max_samples: 37, sorting_layer: "Foreground".into(), order_in_layer: i32::MIN }
}

struct Replay {
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Replay {
    fn new(out: &Path, paired: bool) -> Result<Self> {
        let assets = out.join("assets");
        fs::create_dir_all(&assets).map_err(display)?;
        let mut replay = Self { app: crate::build_editor_app(true), state: EditorState::for_project(out.to_owned(), assets),
            input: EditorInputController::default() };
        // The stale-menu case needs two trails in the saved baseline. Injecting the
        // second one after load would be an unsaved edit independent of Reset.
        let trail = ron::to_string(&full_fixture()).map_err(display)?;
        let peer = if paired { format!(", trail_renderer_2d: Some({trail})") } else { String::new() };
        let path = out.join("fixture.mscene.ron");
        fs::write(&path, format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "TR-08 authoring", entities: [
            (stable_id: {EMPTY}, name: "Add target", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0){peer}),
            (stable_id: {AUTHORED}, name: "Authored trail", tag: "", translation: (1.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                trail_renderer_2d: Some({trail})),
        ])"#)).map_err(display)?;
        replay.state.open_scene_document(&path, &mut replay.app)?;
        Ok(replay)
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, 1600.0, 1200.0)
    }

    fn point(&mut self, id: &str) -> Result<[f32; 2]> {
        let mut tree = self.tree();
        let mut rect = find_rect(&tree, id).ok_or_else(|| format!("missing control {id}"))?;
        let mut parent = tree.iter().find(|(_, n)| n.name == id).and_then(|(_, n)| n.parent);
        while let Some(node) = parent.and_then(|id| tree.get(id)) {
            if node.name == "InspectorBody" {
                let body = node.computed_rect;
                let offset = (rect.y + rect.height + 2.0 - body.y - body.height).max(0.0) + (rect.y - body.y - 2.0).min(0.0);
                if offset != 0.0 {
                    self.state.insp_scroll = (self.state.insp_scroll + offset).max(0.0);
                    tree = self.tree();
                    rect = find_rect(&tree, id).ok_or_else(|| format!("missing control {id} after scroll"))?;
                }
                break;
            }
            parent = node.parent;
        }
        let at = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        let hit = hover_name(&tree, at[0], at[1]);
        require(hit == id, || format!("{id} center hit {hit:?} at {at:?}"))?;
        Ok(at)
    }

    fn move_to(&mut self, [x, y]: [f32; 2]) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn edge(&mut self, edge: ElementState) {
        let tree = self.tree();
        self.input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) -> Result {
        let at = self.point(id)?;
        self.move_to(at);
        self.edge(ElementState::Pressed);
        self.edge(ElementState::Released);
        Ok(())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = PLAIN;
    }

    fn draft(&mut self, id: &str, text: &str) -> Result {
        self.click(id)?;
        self.key(KeyCode::KeyA, CTRL);
        self.type_text(text);
        Ok(())
    }

    fn type_text(&mut self, text: &str) {
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, &mut self.state, &mut self.app, None);
    }

    fn field(&mut self, id: &str) -> Result<(String, bool)> {
        let value = self.label(&format!("{id}::Value")).ok_or_else(|| format!("missing field value {id}"))?;
        Ok((value, self.state.canvas_controls.focus.as_deref() == Some(id)))
    }

    fn feedback(&mut self, id: &str) -> Option<String> {
        self.label(&format!("{id}Error"))
    }

    fn label(&mut self, id: &str) -> Option<String> {
        let continuation = format!("{id}::line_");
        let text: String = self.tree().iter().filter_map(|(_, n)| match &n.kind {
            WidgetKind::Label { text, .. } if n.name == id || n.name.starts_with(&continuation) => Some(text.as_str()),
            _ => None,
        }).collect();
        (!text.trim().is_empty()).then_some(text)
    }

    fn entity(&mut self, stable_id: u64) -> Option<Entity> {
        self.app.world.query::<Entity>().iter(&self.app.world).find(|&entity| scene_record_id(&self.app.world, entity) == Some(stable_id))
    }

    fn select(&mut self, stable_id: u64) -> Result {
        let entity = self.entity(stable_id).ok_or_else(|| format!("missing scene entity {stable_id}"))?;
        self.click(&format!("EntityRow_{}", entity.to_bits()))?;
        require(self.state.selected == Some(entity), || format!("Hierarchy did not select {stable_id}"))
    }

    fn trail(&mut self, stable_id: u64) -> Result<Option<TrailRenderer2D>> {
        let entity = self.entity(stable_id).ok_or_else(|| format!("missing scene entity {stable_id}"))?;
        Ok(self.app.world.get::<TrailRenderer2D>(entity).cloned())
    }

    fn expect_trail(&mut self, stable_id: u64, expected: Option<&TrailRenderer2D>) -> Result {
        let actual = self.trail(stable_id)?;
        require(actual.as_ref() == expected, || format!("entity {stable_id}: expected trail {expected:?}, read {actual:?}"))
    }

    fn history(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    fn expect_state(&self, history: [usize; 2], dirty: bool) -> Result {
        require(self.history() == history && self.state.scene_dirty == dirty,
            || format!("expected history {history:?}, dirty {dirty}; read {:?}, dirty {}", self.history(), self.state.scene_dirty))
    }

    fn add_remove(&mut self, authored: &TrailRenderer2D) -> Result<Value> {
        self.select(EMPTY)?;
        self.expect_trail(EMPTY, None)?;
        self.expect_state([0, 0], false)?;
        self.click("OpenAddCompBtn")?;
        require(find_rect(&self.tree(), SEARCH).is_some(), || format!("missing Add Component search {SEARCH}"))?;
        self.type_text("Trail Renderer 2D");
        self.click(ADD)?;
        self.expect_trail(EMPTY, Some(&TrailRenderer2D::default()))?;
        self.expect_state([1, 0], true)?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(EMPTY, None)?;
        self.expect_state([0, 1], false)?;
        self.key(KeyCode::KeyY, CTRL);
        self.expect_trail(EMPTY, Some(&TrailRenderer2D::default()))?;
        self.expect_state([1, 0], true)?;
        self.select(AUTHORED)?;
        self.expect_trail(AUTHORED, Some(authored))?;
        self.click(MENU)?;
        self.click(REMOVE)?;
        self.expect_trail(AUTHORED, None)?;
        self.expect_state([2, 0], true)?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state([1, 1], true)?;
        Ok(json!({"actions": ["OpenAddCompBtn", SEARCH, ADD, "Ctrl+Z", "Ctrl+Y", MENU, REMOVE, "Ctrl+Z"],
            "query": "Trail Renderer 2D", "added": self.trail(EMPTY)?, "restored": authored, "undo_redo": self.history()}))
    }

    fn reset_component(&mut self, authored: &TrailRenderer2D) -> Result<Value> {
        let defaults = TrailRenderer2D::default();
        let target = self.entity(AUTHORED).ok_or("missing authored trail")?;
        let other = self.entity(EMPTY).ok_or("missing second object")?;
        let preview = |tree: &UiTree, value: &TrailRenderer2D| -> Result {
            for (index, u) in [(0, 0.0), (12, 12.0 / 23.0), (23, 1.0)] {
                let name = format!("Trail2DStylePreview::sample{index}");
                let (_, node) = tree.iter().find(|(_, n)| n.name == name).ok_or("missing strip sample")?;
                let (width, color) = value.style_at(u);
                require(node.style.fill_color == color && node.style.height == Some(width / value.head_width.max(value.tail_width) * 20.0),
                    || format!("preview sample {index} differs from trail style"))?;
            }
            Ok(())
        };
        preview(&self.tree(), authored)?;
        self.click(MENU)?;
        // A selection change between opening and activating the menu must not retarget it.
        self.expect_trail(EMPTY, Some(authored))?;
        self.state.selected = Some(other);
        crate::control_actions::handle_unity_command(RESET, &mut self.state, &mut self.app, None);
        self.expect_trail(EMPTY, Some(authored))?;
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state([0, 0], false)?;
        self.state.selected = Some(target);
        self.click(MENU)?;
        self.state.locked_entities.insert(target.to_bits());
        crate::control_actions::handle_unity_command(RESET, &mut self.state, &mut self.app, None);
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state([0, 0], false)?;
        self.state.locked_entities.remove(&target.to_bits());

        self.state.inspector_locked = true;
        self.state.locked_entity = Some(target);
        self.state.selected = Some(other);
        self.click(MENU)?;
        self.click(RESET)?;
        self.expect_trail(AUTHORED, Some(&defaults))?;
        self.expect_trail(EMPTY, Some(authored))?;
        self.expect_state([1, 0], true)?;
        preview(&self.tree(), &defaults)?;
        self.click(MENU)?;
        self.key(KeyCode::ArrowDown, PLAIN);
        self.key(KeyCode::ArrowUp, PLAIN);
        self.key(KeyCode::Enter, PLAIN);
        self.expect_trail(AUTHORED, Some(&defaults))?;
        self.expect_state([1, 0], true)?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state([0, 1], false)?;
        self.key(KeyCode::KeyY, CTRL);
        self.expect_trail(AUTHORED, Some(&defaults))?;
        self.expect_state([1, 0], true)?;
        require(!self.app.world.contains_resource::<me_render::TrailRuntime2D>(), || "style preview installed Edit history".into())?;
        Ok(json!({"checked": ["locked Inspector", "locked object", "stale menu", "no-op", "undo", "redo", "appearance ramp"]}))
    }

    fn field_reject(&mut self, authored: &TrailRenderer2D) -> Result<Value> {
        let history = self.history();
        let mut rejected = Vec::new();
        for (field, text) in [(TELEPORT, "0.05"), (MIN_DISTANCE, "7"), (MAX_SAMPLES, "2.5"), (MAX_SAMPLES, "4097"),
            (TELEPORT, "NaN"), (TELEPORT, "bad")] {
            let (committed, _) = self.field(field)?;
            self.draft(field, text)?;
            self.key(KeyCode::Enter, PLAIN);
            let reason = self.feedback(field).ok_or_else(|| format!("{field}: rejection for {text:?} lacked local error text"))?;
            require(self.field(field)? == (text.into(), true), || format!("{field}: Enter did not retain the rejected draft and focus"))?;
            self.expect_trail(AUTHORED, Some(authored))?;
            self.expect_state(history, false)?;
            self.key(KeyCode::Escape, PLAIN);
            require(self.field(field)?.0 == committed && self.feedback(field).is_none(), || format!("{field}: Escape left a draft or error"))?;
            self.expect_trail(AUTHORED, Some(authored))?;
            self.expect_state(history, false)?;
            rejected.push(json!({"control": field, "input": text, "error": reason}));
        }
        let (committed, _) = self.field(TELEPORT)?;
        self.draft(TELEPORT, "0.05")?;
        let other = self.point(HEAD_WIDTH)?;
        self.move_to(other);
        self.edge(ElementState::Pressed);
        self.edge(ElementState::Released);
        let blur = self.feedback(TELEPORT).ok_or("invalid focus loss lacked local error text")?;
        require(self.field(TELEPORT)? == (committed, false), || "invalid focus loss left a teleport draft".into())?;
        self.key(KeyCode::Escape, PLAIN);
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state(history, false)?;
        Ok(json!({"rejected": rejected, "escape_restored": true, "focus_loss_error": blur, "dirty": false, "undo_redo": history}))
    }

    fn field_commit(&mut self, before: &TrailRenderer2D) -> Result<Value> {
        let [undo, redo] = self.history();
        self.draft(TELEPORT, "0")?;
        self.expect_trail(AUTHORED, Some(before))?;
        self.expect_state([undo, redo], false)?;
        self.key(KeyCode::Enter, PLAIN);
        let authored = TrailRenderer2D { teleport_distance: 0.0, ..before.clone() };
        self.expect_trail(AUTHORED, Some(&authored))?;
        self.expect_state([undo + 1, 0], true)?;
        let hint = self.label(TELEPORT_HINT).ok_or("missing teleport hint after commit")?;
        require(hint.contains("自动断段已关闭"), || format!("zero teleport distance did not show its disabled state: {hint}"))?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(AUTHORED, Some(before))?;
        self.expect_state([undo, 1], false)?;
        self.key(KeyCode::KeyY, CTRL);
        self.expect_trail(AUTHORED, Some(&authored))?;
        self.expect_state([undo + 1, 0], true)?;
        Ok(json!({"control": TELEPORT, "input": "0", "before": before.teleport_distance, "after": authored.teleport_distance,
            "hint": hint, "undo_redo": self.history()}))
    }

    fn begin_drag(&mut self) -> Result<(String, String)> {
        let start = self.field(HEAD_WIDTH)?.0;
        let [x, y] = self.point(HEAD_WIDTH)?;
        self.move_to([x, y]);
        self.edge(ElementState::Pressed);
        self.move_to([x + 18.0, y]);
        let first = self.field(HEAD_WIDTH)?.0;
        self.move_to([x + 48.0, y]);
        let last = self.field(HEAD_WIDTH)?.0;
        require(first != start && last != first, || format!("{HEAD_WIDTH}: no continuous drag preview ({start}, {first}, {last})"))?;
        Ok((first, last))
    }

    fn drag_undo_redo(&mut self, before: &TrailRenderer2D) -> Result<Value> {
        let history = self.history();
        let preview = self.begin_drag()?;
        self.expect_trail(AUTHORED, Some(before))?;
        self.expect_state(history, false)?;
        self.edge(ElementState::Released);
        let actual = self.trail(AUTHORED)?.ok_or("drag removed the trail")?;
        let head_width = preview.1.parse::<f32>().map_err(display)?;
        require(head_width > before.head_width && actual.head_width == head_width,
            || format!("drag preview {head_width} did not commit an increased width: {}", actual.head_width))?;
        let authored = TrailRenderer2D { head_width, ..before.clone() };
        self.expect_trail(AUTHORED, Some(&authored))?;
        self.expect_state([history[0] + 1, 0], true)?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(AUTHORED, Some(before))?;
        self.expect_state([history[0], 1], false)?;
        self.key(KeyCode::KeyY, CTRL);
        self.expect_trail(AUTHORED, Some(&authored))?;
        self.expect_state([history[0] + 1, 0], true)?;
        Ok(json!({"control": HEAD_WIDTH, "preview": preview, "before": before.head_width, "after": authored.head_width, "undo_redo": self.history()}))
    }

    fn drag_escape(&mut self, authored: &TrailRenderer2D) -> Result<Value> {
        let history = self.history();
        let before = self.field(HEAD_WIDTH)?.0;
        let preview = self.begin_drag()?;
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state(history, false)?;
        self.key(KeyCode::Escape, PLAIN);
        self.edge(ElementState::Released);
        require(self.field(HEAD_WIDTH)?.0 == before, || "drag Escape or late release left a candidate value".into())?;
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_state(history, false)?;
        Ok(json!({"control": HEAD_WIDTH, "preview": preview, "restored": before, "dirty": false, "undo_redo": history}))
    }

    fn delete_undo(&mut self, authored: &TrailRenderer2D) -> Result<Value> {
        let history = self.history();
        self.key(KeyCode::Delete, PLAIN);
        require(self.entity(AUTHORED).is_none(), || "Delete left the authored entity in the scene".into())?;
        self.expect_state([history[0] + 1, 0], true)?;
        self.key(KeyCode::KeyZ, CTRL);
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_trail(EMPTY, None)?;
        self.expect_state([history[0], 1], false)?;
        Ok(json!({"deleted_stable_id": AUTHORED, "restored": self.trail(AUTHORED)?, "undo_redo": self.history()}))
    }

    fn roundtrip(&mut self, path: &Path, file: &str, binary: bool, authored: &TrailRenderer2D) -> Result<Value> {
        self.state.active_scene_path = Some(path.to_owned());
        self.state.active_scene_name = file.into();
        self.key(KeyCode::KeyS, CTRL);
        require(!self.state.scene_dirty && self.state.status_message.starts_with("Saved scene -> "),
            || format!("Ctrl+S did not save {file}: {}", self.state.status_message))?;
        let archive = load(path, binary)?;
        require(archive.schema_version == SCENE_SCHEMA_VERSION, || format!("unexpected archive schema {}", archive.schema_version))?;
        let row = archive.entities.iter().find(|row| row.stable_id == AUTHORED).ok_or("archive missing authored trail entity")?;
        require(row.trail_renderer_2d.as_ref() == Some(authored), || format!("archive fields differ: {:?}", row.trail_renderer_2d))?;
        self.state.open_scene_document(path, &mut self.app)?;
        self.expect_trail(AUTHORED, Some(authored))?;
        self.expect_trail(EMPTY, None)?;
        self.expect_state([0, 0], false)?;
        Ok(json!({"scene": format!("authoring/{file}"), "stable_id": AUTHORED, "reopened": self.trail(AUTHORED)?, "dirty": false,
            "undo_redo": self.history(), "sha256": sha256(fs::File::open(path).map_err(display)?)?}))
    }
}

#[test]
fn trail_component_reset_native_menu_undo_and_locked_target() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-trail-reset");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let out = stage.path().to_owned();
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || {
        let case = run(&out).unwrap();
        assert_eq!(case.checks.len(), 9);
        let failures: Vec<_> = case.checks.into_iter().filter(|(_, value)| value["passed"] != true).collect();
        assert!(failures.is_empty(), "{failures:?}");
    }).unwrap().join().unwrap();
}
