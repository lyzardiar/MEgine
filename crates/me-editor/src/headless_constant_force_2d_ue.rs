//! Headless Inspector replay for Constant Force 2D authoring.

use crate::controls::EditorInputController;
use crate::controls_ctx::hover_name;
use crate::keyboard::EditorKeyInput;
use crate::menu_engine::MenuEntry;
use crate::physics_2d::{self as physics, constant_force as force};
use crate::state::{CompKind, EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::workspace::find_rect;
use me_app::App;
use me_ecs::{Entity, LocalTransform, SceneRecordId};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, ConstantForce2D, PhysicsWorld2D, RigidBody2D};
use me_scene::{SceneActive, SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::Path};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const FLAG: &str = "--verify-constant-force-2d-ue";
const SEED: ConstantForce2D = ConstantForce2D { enabled: true, world_force: [384.0, -192.0], local_force: [-32.0, 64.0], torque: -256.0 };
const FIELDS: [&str; 5] = ["CanvasEdit_P2_ConstantWorld_0", "CanvasEdit_P2_ConstantWorld_1", "CanvasEdit_P2_ConstantLocal_0", "CanvasEdit_P2_ConstantLocal_1", "CanvasEdit_P2_ConstantTorque_0"];
const STABLE_ID: u64 = 42001;
type Result<T = ()> = std::result::Result<T, String>;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "Expected --nographics")?;
        let output = args.get(index + 1).filter(|value| !value.to_string_lossy().starts_with("--")).ok_or("Missing UE report path")?;
        let output = Path::new(output).to_owned();
        std::thread::Builder::new().name("constant-force-2d-ue".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&output)).map_err(message)?.join().map_err(|_| "Constant Force 2D UE replay thread panicked".to_owned())?
    })())
}

fn run(output: &Path) -> Result {
    let root = fs::canonicalize(".").map_err(message)?;
    let output = if output.is_absolute() { output.to_owned() } else { root.join(output) };
    let parent = output.parent().ok_or("Missing UE evidence directory")?;
    fs::create_dir_all(parent).map_err(message)?;
    let parent = fs::canonicalize(parent).map_err(message)?;
    let mut cases = Vec::new();
    for width in [360.0, 200.0] {
        for (id, check) in [("CF2-UE-01", add_both as fn(&mut Editor) -> Result<Value>), ("CF2-UE-02", edit_existing), ("CF2-UE-03", layout),
            ("CF2-UE-04", toggle), ("CF2-UE-05", eligibility), ("CF2-UE-06", reject_input), ("CF2-UE-07", reopen), ("CF2-UE-08", stop_restore)] {
            let fixture = parent.join(format!("{id}-{width}"));
            fs::create_dir_all(&fixture).map_err(message)?;
            let result = check(&mut Editor::new(&fixture, width));
            cases.push(match result {
                Ok(evidence) => json!({ "id": id, "width": width, "passed": true, "evidence": evidence }),
                Err(error) => json!({ "id": id, "width": width, "passed": false, "error": error }),
            });
        }
    }
    let failed = cases.iter().filter(|case| case["passed"] == false).count();
    let executable = std::env::current_exe().map_err(message)?;
    let sha = crate::headless_physics_3d::evidence::sha256(fs::File::open(executable).map_err(message)?)?;
    let report = json!({ "cases": cases, "editor_sha256": sha, "passed": cases.len() - failed, "failed": failed, "command": ["me-editor", "--nographics", FLAG, &output.to_string_lossy()] });
    fs::write(output, serde_json::to_vec_pretty(&report).map_err(message)?).map_err(message)?;
    require(failed == 0, &format!("{failed} Constant Force 2D UE replay cases failed"))
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }
fn require(ok: bool, error: &str) -> Result { if ok { Ok(()) } else { Err(error.into()) } }

struct Editor { app: App, state: EditorState, input: EditorInputController, entity: Entity, width: f32 }

impl Editor {
    fn new(root: &Path, width: f32) -> Self {
        let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        let entity = app.world.spawn((SceneName("Force witness".into()), LocalTransform::IDENTITY, SceneRecordId(STABLE_ID))).id();
        state.sync_after_scene_edit(&mut app);
        state.select_entity(Some(entity), &app);
        Self { app, state, input: EditorInputController::default(), entity, width }
    }

    fn command(&mut self, command: &str) -> Result {
        require(physics::popup_press(command, &mut self.state, &mut self.app)
            || crate::control_actions::handle_unity_command(command, &mut self.state, &mut self.app, None), command)
    }

    fn add(&mut self, menu: OpenMenu) -> Result {
        self.state.open_menu = menu;
        self.command(force::ADD)
    }

    fn value(&self) -> Option<ConstantForce2D> { force::get(&self.app.world, self.entity) }
    fn body(&self) -> Option<RigidBody2D> { self.app.world.get::<RigidBody2D>(self.entity).copied() }
    fn history(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    fn tree(&self, height: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, self.width, height);
        tree.set_root(root);
        tree.compute_layout(self.width, height);
        physics::register_focus(&mut tree, &self.app, &self.state);
        if physics::reveal_focus(&mut tree, &self.state) {
            tree.compute_layout(self.width, height);
            physics::register_focus(&mut tree, &self.app, &self.state);
        }
        tree
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, tree: &UiTree, name: &str) -> Result {
        let rect = find_rect(tree, name).ok_or_else(|| format!("Missing {name}"))?;
        let x = rect.x + rect.width / 2.0;
        let y = rect.y + rect.height / 2.0;
        require(hover_name(tree, x, y) == name, &format!("Center of {name} is not hit-testable"))?;
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        for edge in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
        }
        Ok(())
    }

    fn input(&mut self, name: &str, text: &str) -> Result {
        require(physics::begin_field(name, &mut self.state, &self.app), name)?;
        if text.is_empty() { self.key(KeyCode::Backspace); }
        else { self.input.handle_ime_commit(text, &mut self.state); }
        Ok(())
    }

    fn seed(&mut self, value: ConstantForce2D) {
        self.app.world.entity_mut(self.entity).insert(value);
    }

    fn find_witness(&mut self) -> Result<Entity> {
        let world = &mut self.app.world;
        world.query::<(Entity, &SceneRecordId)>().iter(world).find(|(_, id)| id.0 == STABLE_ID)
            .map(|(entity, _)| entity).ok_or("Missing stable witness".into())
    }

    fn reselect_witness(&mut self) -> Result {
        self.entity = self.find_witness()?;
        self.state.select_entity(Some(self.entity), &self.app);
        Ok(())
    }
}

fn find_add(entry: &MenuEntry) -> Option<(&str, bool)> {
    match entry {
        MenuEntry::Item { id, shortcut, enabled, .. } if id == force::ADD => Some((shortcut, *enabled)),
        MenuEntry::Submenu { children, .. } => children.iter().find_map(find_add),
        _ => None,
    }
}

fn add_both(editor: &mut Editor) -> Result<Value> {
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Rename witness".into(), ops: vec![SceneOp::SetName { entity_bits: editor.entity.to_bits(), name: "Renamed".into() }] });
    for menu in [OpenMenu::Component, OpenMenu::AddComponent] {
        editor.state.open_menu = menu;
        let entries = if menu == OpenMenu::AddComponent { crate::menus::add_component_entries(&editor.state, &editor.app) }
            else { vec![physics::component_menu(&editor.state, &editor.app)] };
        require(entries.iter().find_map(find_add) == Some(("", true)), "Missing enabled add entry")?;
        editor.add(menu)?;
        require(editor.history() == [2, 0] && editor.value() == Some(ConstantForce2D::default()) && editor.body().is_some_and(|body| body.kind == BodyKind::Dynamic), "Default components were not created together")?;
        require(editor.state.selected == Some(editor.entity) && editor.state.status_message.ends_with("Undo removes both.") && editor.state.physics_ui.keyboard_target.as_deref() == Some(force::FOLD), "Add feedback or selection changed")?;
        require(find_add(&physics::component_menu(&editor.state, &editor.app)) == Some(("Already added", false)), "Duplicate add entry is enabled")?;
        editor.add(menu)?;
        require(editor.history() == [2, 0], "A duplicate command created a transaction")?;
        let tree = editor.tree(400.0);
        let header = find_rect(&tree, force::FOLD).ok_or("Constant force was not expanded")?;
        let body = find_rect(&tree, "P2FoldBody").ok_or("Body header missing")?;
        let pane = find_rect(&tree, "InspectorBody").ok_or("Inspector body missing")?;
        require(body.y < header.y && header.y >= pane.y && header.y + header.height <= pane.y + pane.height, "Constant force header was not revealed after body")?;
        require(editor.state.undo(&mut editor.app).as_deref() == Some(force::ADD_WITH_BODY_LABEL) && editor.history() == [1, 1] && editor.value().is_none() && editor.body().is_none(), "Undo did not remove both components")?;
        require(editor.app.world.get::<SceneName>(editor.entity).is_some_and(|name| name.0 == "Renamed") && editor.state.physics_ui.keyboard_target.as_deref() == Some("OpenAddCompBtn"), "Undo removed rename or missed Add Component focus")?;
        require(editor.state.redo(&mut editor.app).as_deref() == Some(force::ADD_WITH_BODY_LABEL) && editor.value().is_some() && editor.body().is_some() && editor.state.physics_ui.keyboard_target.as_deref() == Some(force::FOLD), "Redo did not restore both components and focus")?;
        editor.state.undo(&mut editor.app);
    }
    Ok(json!({ "entries": ["Component", "Add Component"], "atomic_undo_redo": true, "rename_preserved": true }))
}

fn edit_existing(editor: &mut Editor) -> Result<Value> {
    editor.app.world.entity_mut(editor.entity).insert(RigidBody2D { gravity_scale: -0.75, linear_damping: 1.25, lock_rotation: true, ..Default::default() });
    let original = editor.body().unwrap();
    editor.add(OpenMenu::AddComponent)?;
    require(editor.history() == [1, 0] && editor.body() == Some(original), "Add changed existing body")?;
    for (offset, (name, number)) in FIELDS.into_iter().zip(["384", "-192", "-32", "64", "-256"]).enumerate() {
        editor.input(name, number)?;
        editor.key(KeyCode::Enter);
        require(editor.history() == [offset + 2, 0], "Scalar commit did not create one transaction")?;
    }
    require(editor.value() == Some(SEED), "Authored scalars did not persist")?;
    require(editor.state.undo(&mut editor.app).is_some() && editor.value().is_some_and(|value| value.torque == 0.0), "Scalar Undo failed")?;
    require(editor.state.redo(&mut editor.app).is_some() && editor.value() == Some(SEED), "Scalar Redo failed")?;
    editor.command(force::MENU)?;
    editor.command(force::REMOVE)?;
    require(editor.value().is_none() && editor.body() == Some(original), "Remove changed existing body")?;
    require(editor.state.undo(&mut editor.app).is_some() && editor.value() == Some(SEED), "Remove Undo failed")?;
    require(editor.state.redo(&mut editor.app).is_some() && editor.value().is_none(), "Remove Redo failed")?;
    Ok(json!({ "scalar_transactions": 5, "existing_body_preserved": true }))
}

fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn diagnostic_bounds(tree: &UiTree, prefix: &str, width: f32, above: UiRect, below: Option<UiRect>) -> Result<Vec<[f32; 4]>> {
    let mut rows = Vec::new();
    let mut top = above.y + above.height;
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with(prefix) && matches!(&node.kind, WidgetKind::Label { .. })) {
        let rect = node.computed_rect;
        require(rect.x >= 0.0 && rect.x + rect.width <= width + 0.1 && rect.y >= top - 0.1, "Diagnostic overflows Inspector or overlaps another row")?;
        require(below.is_none_or(|next| rect.y + rect.height <= next.y + 0.1), "Diagnostic overlaps the next field")?;
        top = rect.y + rect.height;
        rows.push(bounds(rect));
    }
    require(!rows.is_empty(), "Diagnostic text missing")?;
    Ok(rows)
}

fn layout(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    let tree = editor.tree(1400.0);
    let mut fields = Vec::new();
    for (name, label) in [(FIELDS[0], "P2ConstantWorldRow::title"), (FIELDS[2], "P2ConstantLocalRow::title"), (FIELDS[4], "P2ConstantTorqueRow::title")] {
        let number = find_rect(&tree, name).ok_or(name)?;
        let label = find_rect(&tree, label).ok_or(label)?;
        if editor.width < 280.0 {
            require(label.y + label.height <= number.y && number.x >= 8.0, "Narrow label is not stacked")?;
        } else {
            require((label.width - 112.0).abs() < 1.0 && number.y < label.y + label.height && number.x >= label.x + label.width + 8.0, "Wide label is not on the field row")?;
        }
    }
    for name in FIELDS {
        let rect = find_rect(&tree, name).ok_or(name)?;
        require(rect.width > 24.0 && rect.x >= 8.0 && rect.x + rect.width <= editor.width - 8.0 + 0.1, "Input overflows Inspector")?;
        require(hover_name(&tree, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0) == name, "Input center missed")?;
        fields.push(bounds(rect));
    }
    for index in [0, 2] {
        let ([x, y, width, _], [other_x, other_y, other_width, _]) = (fields[index], fields[index + 1]);
        require((width - other_width).abs() <= 1.0 && y == other_y && (other_x - x - width - 8.0).abs() <= 1.0, "XY controls must be equal and share one row")?;
    }
    editor.state.focus_panel = FocusPanel::Inspector;
    editor.state.physics_ui.keyboard_target = Some(force::FOLD.into());
    let mut forward = Vec::new();
    for name in [force::ENABLE, force::MENU].into_iter().chain(FIELDS) {
        require(physics::navigate_focus(KeyCode::Tab, false, &mut editor.state, &mut editor.app), "Tab was not handled")?;
        require(editor.state.physics_ui.keyboard_target.as_deref() == Some(name), &format!("Tab missed {name}"))?;
        forward.push(name);
    }
    let mut backward = Vec::new();
    for name in [force::FOLD, force::ENABLE, force::MENU].into_iter().chain(FIELDS.into_iter().take(4)).rev() {
        require(physics::navigate_focus(KeyCode::Tab, true, &mut editor.state, &mut editor.app), "Shift+Tab was not handled")?;
        require(editor.state.physics_ui.keyboard_target.as_deref() == Some(name), &format!("Shift+Tab missed {name}"))?;
        backward.push(name);
    }
    let tree = editor.tree(1400.0);
    editor.click(&tree, FIELDS[0])?;
    require(editor.state.numeric_field.as_deref() == Some("P2_ConstantWorld_0"), "Pointer did not begin field editing")?;
    let _ = editor.tree(260.0);
    for name in FIELDS.into_iter().skip(1) {
        require(physics::navigate_focus(KeyCode::Tab, false, &mut editor.state, &mut editor.app), "Scroll traversal missed field")?;
        let tree = editor.tree(260.0);
        let pane = find_rect(&tree, "InspectorBody").ok_or("Inspector body missing")?;
        let rect = find_rect(&tree, name).ok_or(name)?;
        require(rect.y >= pane.y - 0.1 && rect.y + rect.height <= pane.y + pane.height + 0.1, "Tab did not scroll the focused field into view")?;
    }
    editor.key(KeyCode::Escape);
    editor.command("P2BodyMenu")?;
    editor.command("P2RemoveBody")?;
    editor.state.close_menus();
    let tree = editor.tree(1400.0);
    let header = find_rect(&tree, force::FOLD).ok_or("Missing component header")?;
    let label = find_rect(&tree, "P2ConstantWorldRow::title").ok_or("Missing world force label")?;
    let missing = diagnostic_bounds(&tree, "P2ConstantForceStatus", editor.width, header, Some(label))?;
    editor.input(FIELDS[0], "NaN")?;
    editor.key(KeyCode::Enter);
    let tree = editor.tree(1400.0);
    let node = tree.iter().find_map(|(_, node)| (node.name == FIELDS[0]).then_some(node)).ok_or("Missing focused field")?;
    require(node.style.border_color == crate::theme_ext::pk::ERR && node.style.border_width > 0.0, "Invalid field lost its focus indicator")?;
    let error = diagnostic_bounds(&tree, "P2ConstantWorldRowError", editor.width, node.computed_rect, find_rect(&tree, "P2ConstantLocalRow::title"))?;
    Ok(json!({ "field_bounds": fields, "missing_body_bounds": missing, "error_bounds": error, "error_focus_bounds": bounds(node.computed_rect),
        "tab_forward": forward, "tab_backward": backward, "focus_reveal_at_height": 260, "pointer_field": FIELDS[0] }))
}

fn toggle(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    editor.seed(SEED);
    editor.state.physics_ui.keyboard_target = Some(force::ENABLE.into());
    let _ = editor.tree(1400.0);
    editor.key(KeyCode::Space);
    editor.input.route_key(EditorKeyInput { code: Some(KeyCode::Space), pressed: true, repeat: true, text: None }, &mut editor.state, &mut editor.app, None);
    let disabled = ConstantForce2D { enabled: false, ..SEED };
    require(editor.value() == Some(disabled) && editor.history() == [2, 0] && labels(&editor.tree(1400.0), "P2ConstantForceDisabled") == "Constant Force 2D is disabled.", "Space changed values, repeated, or missed disable feedback")?;
    require(editor.state.undo(&mut editor.app).is_some() && editor.value() == Some(SEED), "Toggle Undo failed")?;
    require(editor.state.redo(&mut editor.app).is_some() && editor.value() == Some(disabled), "Toggle Redo failed")?;
    editor.input(FIELDS[1], "-7")?;
    editor.key(KeyCode::Enter);
    let edited = ConstantForce2D { world_force: [384.0, -7.0], ..disabled };
    require(editor.value() == Some(edited), "Disabled component cannot preconfigure")?;
    for paused in [false, true] {
        editor.state.is_playing = true;
        editor.state.is_paused = paused;
        editor.command(force::ENABLE)?;
        require(find_rect(&editor.tree(1400.0), FIELDS[0]).is_none() && editor.value() == Some(edited), "Play or Pause exposed editable values")?;
    }
    editor.state.is_playing = false;
    editor.state.is_paused = false;
    editor.command(force::ENABLE)?;
    require(editor.value() == Some(ConstantForce2D { enabled: true, ..edited }), "Re-enable lost edited values")?;
    Ok(json!({ "play_and_pause_read_only": true, "disabled_can_preconfigure": true, "space_repeat_ignored": true }))
}

fn labels(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn eligibility(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    require(force::host_issue(&editor.app, &editor.state, editor.entity) == Ok(false), "Default dynamic body is ineligible in Edit")?;
    editor.app.world.entity_mut(editor.entity).remove::<RigidBody2D>();
    require(force::host_issue(&editor.app, &editor.state, editor.entity) == Err(force::MISSING_BODY), "Missing body diagnosis failed")?;
    for (body, active, expected) in [
        (RigidBody2D::default(), false, "Object is inactive."),
        (RigidBody2D { enabled: false, ..Default::default() }, true, "Rigidbody 2D is disabled."),
        (RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, true, "Requires a Dynamic Rigidbody 2D."),
        (RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() }, true, "Requires a Dynamic Rigidbody 2D."),
    ] {
        editor.app.world.entity_mut(editor.entity).insert(body).insert(SceneActive(active));
        require(force::host_issue(&editor.app, &editor.state, editor.entity).is_err_and(|error| error.starts_with(expected)), expected)?;
        require(labels(&editor.tree(1400.0), "P2ConstantForceStatus").starts_with(expected), "Status was not displayed")?;
    }
    editor.app.world.entity_mut(editor.entity).insert(RigidBody2D { lock_rotation: true, ..Default::default() });
    require(force::host_issue(&editor.app, &editor.state, editor.entity) == Ok(true), "Rotation lock changed linear eligibility")?;
    require(labels(&editor.tree(1400.0), "P2ConstantForceRotationLock") == "Rotation is locked. Torque is not applied.", "Rotation lock note missing")?;
    editor.state.is_playing = true;
    let mut runtime = editor.app.world.remove_resource::<PhysicsWorld2D>().ok_or("Missing physics resource")?;
    require(force::host_issue(&editor.app, &editor.state, editor.entity).is_err_and(|error| error.contains("not registered")), "Missing runtime registration diagnosis failed")?;
    editor.app.world.insert_resource(runtime);
    me_physics::sync_bodies_and_colliders_2d(&mut editor.app.world);
    runtime = editor.app.world.remove_resource::<PhysicsWorld2D>().ok_or("Missing physics resource")?;
    runtime.set_body_frozen(editor.entity, true);
    editor.app.world.insert_resource(runtime);
    require(force::host_issue(&editor.app, &editor.state, editor.entity).is_err_and(|error| error.contains("is frozen")), "Frozen body diagnosis failed")?;
    Ok(json!({ "diagnoses": 7 }))
}

fn reject_input(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    editor.seed(SEED);
    editor.state.scene_dirty = false;
    for (name, error_row, expected) in [(FIELDS[0], "P2ConstantWorldRowError", "X: "), (FIELDS[3], "P2ConstantLocalRowError", "Y: "), (FIELDS[4], "P2ConstantTorqueRowError", "")] {
        for text in ["", "invalid", "NaN", "inf", "-inf", "1e100"] {
            for exit in [KeyCode::Escape, KeyCode::Tab] {
                editor.input(name, text)?;
                editor.key(KeyCode::Enter);
                require(editor.state.focused_input == FocusedInput::InspectorCanvas && editor.state.numeric_draft == text, "Invalid Enter did not retain the focused draft")?;
                let tree = editor.tree(1400.0);
                let actual = labels(&tree, error_row);
                require(actual == format!("{expected}Enter a finite number."), &format!("{error_row} for {text:?} showed {actual:?}"))?;
                let before = find_rect(&tree, name).ok_or(name)?;
                let err = find_rect(&tree, &format!("{error_row}::0")).ok_or(error_row)?;
                require(err.y >= before.y + before.height && err.x + err.width <= editor.width, "Field error overlaps a control")?;
                editor.key(exit);
                let tree = editor.tree(1400.0);
                require(labels(&tree, error_row).is_empty(), "Blur or Escape did not clear the error")?;
                if exit == KeyCode::Tab { require(editor.state.status_message == "Invalid number. Reverted to the last valid value.", "Blur feedback missing")?; }
                require(editor.value() == Some(SEED) && !editor.state.scene_dirty && editor.history() == [1, 0], "Invalid input changed author value, dirty flag or history")?;
            }
        }
    }
    editor.input(FIELDS[0], "-12.5")?;
    editor.key(KeyCode::Enter);
    require(editor.value() == Some(ConstantForce2D { world_force: [-12.5, -192.0], ..SEED }) && editor.history() == [2, 0] && editor.state.scene_dirty, "Legal correction did not commit only the focused scalar")?;
    Ok(json!({ "invalid_enter_exit_replays": 36, "legal_commit": -12.5 }))
}

fn reopen(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    for enabled in [true, false] {
        let seeded = ConstantForce2D { enabled, ..SEED };
        editor.seed(seeded);
        editor.command("P2BodyMenu")?;
        require(editor.state.open_menu == OpenMenu::CompContext && editor.state.context_comp == Some(CompKind::RigidBody2D), "Rigidbody component menu did not open")?;
        editor.command("P2RemoveBody")?;
        editor.state.close_menus();
        require(editor.body().is_none() && editor.value() == Some(seeded) && force::host_issue(&editor.app, &editor.state, editor.entity) == Err(force::MISSING_BODY), "Removing the body did not retain the force")?;
        require(editor.state.undo(&mut editor.app).is_some() && editor.body().is_some() && editor.value() == Some(seeded), "Undo body removal did not restore body")?;
        require(editor.state.redo(&mut editor.app).is_some() && editor.body().is_none() && editor.value() == Some(seeded), "Redo body removal did not restore orphan")?;
        let path = editor.state.assets_root.join(format!("orphan-{enabled}.mscene.ron"));
        editor.state.active_scene_path = Some(path.clone());
        editor.state.save_current_scene(&mut editor.app);
        require(path.is_file() && !editor.state.scene_dirty, "Orphan did not save")?;
        editor.state.new_2d_scene(&mut editor.app);
        editor.state.open_scene_document(&path, &mut editor.app)?;
        editor.reselect_witness()?;
        let tree = editor.tree(1400.0);
        require(editor.value() == Some(seeded) && editor.body().is_none() && labels(&tree, "P2ConstantForceStatus") == force::MISSING_BODY, "Reopen did not retain orphan values and diagnosis")?;
        editor.command("P2AddBody")?;
        require(editor.history() == [1, 0] && editor.value() == Some(seeded) && force::host_issue(&editor.app, &editor.state, editor.entity) == Ok(false), "Re-adding body did not clear only the missing-body state")?;
        require(editor.state.undo(&mut editor.app).is_some() && editor.body().is_none() && force::host_issue(&editor.app, &editor.state, editor.entity) == Err(force::MISSING_BODY), "Undo did not restore missing-body state")?;
        editor.state.redo(&mut editor.app);
    }
    Ok(json!({ "orphan_reopen": [true, false], "stable_id": STABLE_ID }))
}

fn stop_restore(editor: &mut Editor) -> Result<Value> {
    editor.add(OpenMenu::AddComponent)?;
    let value = ConstantForce2D { world_force: [384.0, 0.0], local_force: [0.0; 2], torque: 256.0, enabled: true };
    editor.seed(value);
    editor.app.world.entity_mut(editor.entity)
        .insert(Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [1.0, 1.0] }, density: 1.5, ..Default::default() })
        .insert(RigidBody2D { gravity_scale: 0.0, angular_damping: 0.0, can_sleep: false, ..Default::default() });
    editor.state.duplicate_selected(&mut editor.app);
    let copy = editor.state.selected.ok_or("Duplicate did not select its result")?;
    require(copy != editor.entity && force::get(&editor.app.world, copy) == Some(value), "Duplicate lost force configuration")?;
    editor.state.delete_selected(&mut editor.app);
    require(editor.state.undo(&mut editor.app).is_some() && editor.app.world.query::<&ConstantForce2D>().iter(&editor.app.world).count() == 2, "Delete Undo lost force configuration")?;
    require(editor.state.redo(&mut editor.app).is_some(), "Delete Redo failed")?;
    for steps in [5, 1] {
        editor.state.enter_play_mode(&mut editor.app);
        require(editor.state.is_playing, "Editor did not enter Play")?;
        editor.reselect_witness()?;
        editor.app.world.resource_mut::<me_app::Time>().fixed_dt = 1.0 / 64.0;
        me_physics::sync_bodies_and_colliders_2d(&mut editor.app.world);
        for step in 0..=steps {
            let sample = me_physics::sample_physics_2d(&editor.app.world, &[], &[], &[editor.entity]).bodies[0].ok_or("Missing body sample")?;
            let expected = [0.0, 1.0, 2.0, 2.0, 2.0, 3.0][step];
            require((sample.linear_velocity.x - expected).abs() <= 2.0e-5 && (sample.angular_velocity - expected).abs() <= 2.0e-5, "CF2-04 velocity did not match author replay")?;
            if step == steps { break; }
            editor.seed(ConstantForce2D { enabled: !matches!(step, 2 | 3), ..value });
            editor.app.tick_fixed_once();
        }
        editor.state.exit_play_mode(&mut editor.app);
        editor.reselect_witness()?;
        require(editor.value() == Some(value), "Stop did not restore author values")?;
    }
    Ok(json!({ "duplicate_and_delete_undo": true, "stop_replay_steps": [5, 1], "prefab_coverage": "scene archive tests" }))
}

#[cfg(test)]
#[test]
fn constant_force_2d_inspector_replay() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_3f46c5ed").join(format!("inspector-test-{}", std::process::id()));
    let output = root.join("report.json");
    let args = ["--nographics".into(), FLAG.into(), output.as_os_str().to_owned()];
    if let Err(error) = run_if_requested(&args).expect("Inspector replay flag was not recognized") {
        let report = fs::read_to_string(&output).unwrap_or_default();
        let cases: Value = serde_json::from_str(&report).unwrap_or_default();
        let failures = cases["cases"].as_array().into_iter().flatten().filter(|case| case["passed"] == false).collect::<Vec<_>>();
        panic!("{error}: {failures:?}. Report: {}", output.display());
    }
}
