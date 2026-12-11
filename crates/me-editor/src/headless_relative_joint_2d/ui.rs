use super::probe;
use crate::{controls_ctx::hover_name, headless_polygon_collider_2d::replay::Editor, workspace::find_rect};
use me_ecs::{Entity, LocalTransform};
use me_physics::{RelativeBodyBinding2D, RelativeJoint2D, RigidBody2D};
use me_scene::TransactionLog;
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode as Key, ModifiersState as Mods}};

type Result<T = ()> = std::result::Result<T, String>;
const ADD: &str = "P2Add_RelativeJoint2D";
const PHYSICS_MENU: &str = "MenuSub_comp-physics-2d";
const FOLD: &str = "P2FoldRelativeJoint";
const ENABLE: &str = "P2RelativeEnabled";
const MENU: &str = "P2RelativeMenu";
const BODY: &str = "P2RelativeBodyPick";
const AUTO: &str = "P2RelativeAutoConfigureOffset";
const ANGLE: &str = "CanvasEdit_P2_RelativeAngularOffset_0";
const FORCE: &str = "CanvasEdit_P2_RelativeMaxForce_0";
const TORQUE: &str = "CanvasEdit_P2_RelativeMaxTorque_0";
const CORRECTION: &str = "CanvasEdit_P2_RelativeCorrectionFactor_0";
const WORLD: &str = "P2RelativeConnectWorld";
const X: &str = "CanvasEdit_P2_RelativeLinearOffset_0";
const Y: &str = "CanvasEdit_P2_RelativeLinearOffset_1";
const CONTROL: Mods = Mods::CONTROL;
const NO_MODS: Mods = Mods::empty();

pub(super) fn run(project: &Path, report: &Path) -> Result {
    // The offscreen replay constructs the full Editor shell and enters Play.
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("relative-joint-2d-ui-verification".into()).stack_size(16 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || replay_cases(project, report)).map_err(|error| error.to_string())?;
        job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires the Relative Joint 2D UI fixture and an offscreen GPU adapter"]
fn relative_joint_ui_offscreen() {
    let project = std::env::var_os("ME_RELATIVE_JOINT_UI_PROJECT").expect("set ME_RELATIVE_JOINT_UI_PROJECT to the UI fixture project");
    let report = std::env::var_os("ME_RELATIVE_JOINT_UI_REPORT").expect("set ME_RELATIVE_JOINT_UI_REPORT to the output JSON path");
    run(Path::new(&project), Path::new(&report)).unwrap();
}

fn replay_cases(project: &Path, report: &Path) -> Result {
    let output = report.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let output = output.join("relative-joint-ui-frames");
    let project = project.canonicalize().map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    for (width, size) in [(360, [1600, 900]), (200, [880, 640])] {
        for case in 1..=7 {
            let id = format!("RJ-UE-{case:02}");
            let folder = output.join(format!("{width}-{id}"));
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            let mut evidence = Vec::new();
            let result = (|| {
                let mut editor = Editor::new(&project, &folder, size, true)?;
                editor.set_inspector_width(width as f32);
                let fixture = match case { 6 => "Projection", 7 => "Retained", _ => "RelativeJoint" };
                // Each test and width starts from the same immutable authored scene.
                let source = project.join(format!("assets/ui/{fixture}.mscene.ron"));
                let scene = folder.canonicalize().map_err(|error| error.to_string())?.join("Author.mscene.ron");
                fs::copy(source, &scene).map_err(|error| error.to_string())?;
                editor.open_path(&scene)?;
                editor.state.frame_2d_scene();
                let mut replay = Replay { editor, evidence: &mut evidence };
                let result = replay.run(case, width as f32, &scene);
                let tree = replay.editor.tree();
                let capture = replay.editor.capture_tree(&tree, "last.png");
                result.and(capture)
            })();
            rows.push(json!({"case": id, "width": width, "viewport": size, "passed": result.is_ok(),
                "error": result.err(), "steps": evidence, "frames": folder}));
        }
    }
    probe::write_report(report, &json!({"schema": 1, "candidate_commit": std::env::var("ME_RELATIVE_JOINT_CANDIDATE").ok(),
        "executable_sha256": probe::executable_sha256()?, "command": std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        "cases": rows}))?;
    let failed: Vec<_> = rows.iter().filter(|row| row["passed"] != true).map(|row| format!("{}/{}", row["width"], row["case"])).collect();
    check(failed.is_empty(), format!("{} failed; see {}", failed.join(", "), report.display()))
}

struct Replay<'a> { editor: Editor, evidence: &'a mut Vec<Value> }

impl Replay<'_> {
    fn run(&mut self, case: u32, width: f32, scene: &Path) -> Result {
        self.select(1)?;
        let body = rect(&self.editor.tree(), "InspectorBody")?;
        self.evidence.push(json!({"inspector": bounds(body), "requested_width": width}));
        check((body.width - width).abs() <= 1.0, format!("measured Inspector width {}", body.width))?;
        if case < 6 { self.add(false)?; }
        match case {
            1 => {
                self.traverse_header()?;
                let added = self.history();
                self.click("Menu_Component")?;
                self.open_physics_menu()?;
                let duplicate_menu = self.editor.tree();
                check(duplicate_menu.iter().any(|(_, node)| matches!(&node.kind,
                    WidgetKind::Label { text, .. } if text == "Already added")), "duplicate-add reason is missing")?;
                self.record(&duplicate_menu, json!({"disabled_duplicate": ADD}));
                self.key(Key::Escape, NO_MODS);
                check(self.history() == added, "Opening duplicate add changed the undo stack")?;
                self.key(Key::KeyZ, CONTROL);
                check(self.joint(1).is_err(), "Undo left the added joint")?;
                self.key(Key::KeyY, CONTROL);
                check(self.joint(1).is_ok() && self.history() == added, "Redo did not restore the original transaction")?;
                self.click(AUTO)?;
                let tree = self.editor.tree();
                let [x, y] = [rect(&tree, X)?, rect(&tree, Y)?];
                check((x.y == y.y) == (width == 360.0), "Linear Offset layout disagrees with the width breakpoint")?;
                check([x, y].into_iter().all(|r| r.width >= 20.0 && r.x >= body.x && r.x + r.width <= body.x + body.width),
                    "Linear Offset is horizontally clipped")?;
                self.traverse_fields(NO_MODS)?;
                self.traverse_fields(Mods::SHIFT)?;
                self.frame("existing-body.png")?;
                self.select(3)?;
                let before = self.history();
                self.add(true)?;
                let entity = self.editor.entity(3)?;
                check(self.editor.app.world.get::<RigidBody2D>(entity).is_some() && self.history()[0] == before[0] + 1,
                    "Missing default Rigidbody or add was not a single Undo transaction")?;
                self.key(Key::KeyZ, CONTROL);
                let entity = self.editor.entity(3)?;
                check(self.joint(3).is_err() && self.editor.app.world.get::<RigidBody2D>(entity).is_none(), "Undo did not remove both newly added components")?;
                self.key(Key::KeyY, CONTROL);
                check(self.joint(3).is_ok(), "Redo did not restore both components")?;
                self.click("P2RelativeMenu")?;
                self.click("P2RelativeRemove")?;
                check(self.joint(3).is_err() && self.editor.app.world.get::<RigidBody2D>(entity).is_some(), "Remove changed the host Rigidbody")
            }
            2 => {
                self.pick(2, "Static Pivot")?;
                for (id, name) in [(4, "Dynamic Pivot"), (5, "Kinematic Pivot"), (2, "Static Pivot")] {
                    let before = self.history();
                    self.drag(id)?;
                    self.bound(id)?;
                    check(self.history()[0] == before[0] + 1, "Valid drag did not add exactly one Undo entry")?;
                    let dropped = self.joint(1)?;
                    let after = self.history();
                    self.pick(id, name)?;
                    check(self.joint(1)? == dropped && self.history() == after, "Picking the dropped body changed the joint or Undo stack")?;
                }
                let before = self.history();
                let connected = self.joint(1)?;
                for id in [1, 3, 6, 7] {
                    self.drag(id)?;
                    let tree = self.editor.tree();
                    check(find_rect(&tree, "P2RelativeBindingError").is_some(), format!("Invalid drag #{id} did not show a diagnostic"))?;
                    check(self.joint(1)? == connected && self.history() == before, format!("Invalid drag #{id} changed the joint or Undo stack"))?;
                }
                self.click(AUTO)?;
                self.click("P2RelativeCollideConnected")?;
                self.edit(X, "1", Key::Tab)?;
                self.edit(Y, "-1", Key::Enter)?;
                self.edit(ANGLE, "-90", Key::Enter)?;
                let before = self.joint(1)?;
                self.click(WORLD)?;
                let actual = self.joint(1)?;
                check(actual.connected_body == RelativeBodyBinding2D::World && actual.linear_offset == [1.0, -1.0]
                    && actual.angular_offset_deg == -90.0, "Explicit World binding did not retain manual offsets")?;
                let tree = self.editor.tree();
                check(find_rect(&tree, "P2RelativeCollideConnected::readonly").is_some() && actual.collide_connected == before.collide_connected,
                    "World binding did not retain the read-only collision setting")?;
                self.key(Key::KeyZ, CONTROL);
                check(self.joint(1)? == before, "Undo did not restore prior connection settings")
            }
            3 => {
                self.pick(2, "Static Pivot")?;
                let before = self.joint(1)?;
                self.select(2)?;
                self.key(Key::Delete, NO_MODS);
                self.select(1)?;
                let after = self.joint(1)?;
                check(after.connected_body == RelativeBodyBinding2D::Missing(2) && after.linear_offset == before.linear_offset
                    && after.angular_offset_deg == before.angular_offset_deg,
                    "Deleting B did not preserve stable ID and offsets")?;
                let tree = self.editor.tree();
                check(find_rect(&tree, "P2RelativeTargetStatus").is_some(), "Missing reference diagnostic was not shown")?;
                let guide = guide_nodes(&tree);
                check(guide.iter().any(|(id, _)| id == "RelativeJointInactive") && guide.iter().any(|(id, _)| id == "RelativeJointActual")
                    && guide.iter().all(|(id, _)| matches!(id.as_str(), "RelativeJointInactive" | "RelativeJointActual" | "RelativeJointActualHeading")),
                    "Missing body must show only the inactive host pose")?;
                self.frame("missing.png")?;
                self.key(Key::KeyZ, CONTROL);
                self.bound(2)?;
                let restored = self.joint(1)?;
                check(restored.linear_offset == before.linear_offset && restored.angular_offset_deg == before.angular_offset_deg,
                    "Undo did not restore both offsets")
            }
            4 => {
                self.pick(2, "Static Pivot")?;
                self.offset([1.0, 2.0], 100.0)?;
                self.select(2)?;
                self.edit("Scrub_Pos_X", "4", Key::Enter)?;
                self.offset([1.0, 3.0], 100.0)?;
                self.key(Key::KeyZ, CONTROL);
                self.offset([1.0, 2.0], 100.0)?;
                self.key(Key::KeyY, CONTROL);
                self.offset([1.0, 3.0], 100.0)?;
                self.select(1)?;
                self.click(AUTO)?;
                self.offset([1.0, 3.0], 100.0)?;
                self.edit(X, "2", Key::Enter)?;
                self.offset([2.0, 3.0], 100.0)?;
                self.click(AUTO)?;
                self.offset([1.0, 3.0], 100.0)?;
                self.click(WORLD)?;
                self.offset([1.0, 2.0], -170.0)?;
                self.key(Key::KeyZ, CONTROL);
                self.offset([1.0, 3.0], 100.0)
            }
            5 => {
                self.click(AUTO)?;
                for invalid in ["", "abc", "NaN", "Inf", "1e100"] {
                    let old = self.joint(1)?;
                    let history = self.history();
                    self.edit(FORCE, invalid, Key::Enter)?;
                    check(self.joint(1)? == old && self.history() == history, format!("Invalid input {invalid:?} committed"))?;
                    self.key(Key::Escape, NO_MODS);
                }
                let old = self.joint(1)?;
                self.edit(X, "9", Key::Tab)?;
                self.edit(Y, "NaN", Key::Enter)?;
                check(self.joint(1)?.linear_offset == old.linear_offset, "Invalid Y partially committed X")?;
                self.click("P2FoldRelativeJoint")?;
                self.click("P2FoldRelativeJoint")?;
                for (field, input) in [(FORCE, "-1"), (TORQUE, "-1"), (CORRECTION, "1.5"), (CORRECTION, "-0.25"), (ANGLE, "180"), (ANGLE, "450")] {
                    self.edit(field, input, Key::Enter)?;
                    let joint = self.joint(1)?;
                    let expected = match input { "1.5" => 1.0, "180" => -180.0, "450" => 90.0, _ => 0.0 };
                    let actual = match field { FORCE => joint.max_force, TORQUE => joint.max_torque, CORRECTION => joint.correction_factor, _ => joint.angular_offset_deg };
                    check(expected == actual, format!("{field} normalization: {actual}, expected {expected}"))?;
                }
                Ok(())
            }
            6 => {
                let target = self.editor.project([5.0, 5.0])?;
                let actual = self.editor.project([2.0, 2.0])?;
                let tree = self.editor.tree();
                let guide = guide_nodes(&tree);
                self.evidence.push(json!({"target_world": [5, 5], "target_angle_deg": -180, "expected_target": target,
                    "expected_actual": actual, "guide": guide.iter().map(|(id, rect)| (id, bounds(*rect))).collect::<Vec<_>>() }));
                self.mark(&guide, "RelativeJointTarget", target)?;
                self.mark(&guide, "RelativeJointActual", actual)?;
                self.mark(&guide, "RelativeJointTargetHeading", [target[0] - 10.0, target[1]])?;
                self.frame("scene-guide.png")?;
                self.select(2)?;
                self.edit("Scrub_Scale_X", "2", Key::Enter)?;
                let target_entity = self.editor.entity(2)?;
                check(self.editor.app.world.get::<LocalTransform>(target_entity).is_some_and(|transform| transform.scale[0] == 2.0),
                    "Inspector scale edit did not reach the connected body")?;
                // Inspector scale entry clamps to positive values. Apply the mirrored pose as a scene transaction.
                self.editor.state.edit_selected_transform(&mut self.editor.app, |transform| transform.scale[0] = -2.0, "Mirror relative joint target");
                check(self.editor.app.world.get::<LocalTransform>(target_entity).is_some_and(|transform| transform.scale[0] == -2.0),
                    "Transform transaction did not mirror the connected body")?;
                self.select(1)?;
                let target = self.editor.project([5.0, 5.0])?;
                let guide = guide_nodes(&self.editor.tree());
                self.mark(&guide, "RelativeJointTarget", target)?;
                self.mark(&guide, "RelativeJointTargetHeading", [target[0] - 10.0, target[1]])?;
                self.click("Scene2DBtn")?;
                check(!self.editor.state.scene_is_2d && guide_nodes(&self.editor.tree()).is_empty(), "Scene 3D rendered a guide")?;
                self.click("Scene2DBtn")?;
                let game = me_ui::DockTab::new("game_view", "Game", true);
                self.editor.state.dock.focus_or_open_tab(game, &["scene_view"]);
                let tree = self.editor.tree();
                check(find_rect(&tree, "game_view").is_some() && guide_nodes(&tree).is_empty(), "Game rendered a guide")?;
                self.editor.state.dock.focus_or_open_tab(me_ui::DockTab::new("scene_view", "Scene", true), &["game_view"]);
                check(!guide_nodes(&self.editor.tree()).is_empty(), "Returning to Scene did not restore the guide")?;
                self.click("ToggleGizmosBtn")?;
                check(guide_nodes(&self.editor.tree()).is_empty(), "Scene guide remained visible with Gizmos off")
            }
            7 => {
                let before = self.joint(1)?;
                self.offset([1.0, -2.0], 90.0)?;
                self.key(Key::KeyS, CONTROL);
                self.editor.open_path(scene)?;
                self.select(1)?;
                self.offset(before.linear_offset, before.angular_offset_deg)?;
                let original = self.position()?;
                self.click("PlayButton")?;
                self.click("PauseButton")?;
                self.click("StepButton")?;
                check(self.editor.state.is_playing && self.editor.state.is_paused && self.editor.state.play_step_count == 1,
                    "Play/Pause/Step did not complete one fixed step")?;
                let tree = self.editor.tree();
                check(["P2RelativeBodyPick::readonly", "P2RelativeEnabled::readonly", "P2Readonly::P2_RelativeLinearOffset_0"]
                    .iter().all(|id| find_rect(&tree, id).is_some()) && [BODY, AUTO, X, Y, ANGLE, FORCE, TORQUE, CORRECTION]
                    .iter().all(|id| find_rect(&tree, id).is_none()), "Play did not show read-only authored settings")?;
                self.offset(before.linear_offset, before.angular_offset_deg)?;
                check(self.position()? != original, "Fixed step did not pull runtime body away from the authored pose")?;
                self.frame("paused.png")?;
                self.click("PlayButton")?;
                self.offset(before.linear_offset, before.angular_offset_deg)?;
                check(self.position()? == original, "Stop did not restore the authored pose")?;
                self.click("PlayButton")?;
                check(self.editor.state.is_playing && self.editor.state.play_step_count == 0, "Re-entering Play did not reset fixed step")
            }
            _ => Err(format!("unknown UI case {case}")),
        }
    }

    fn add(&mut self, inspector: bool) -> Result {
        self.click(if inspector { "OpenAddCompBtn" } else { "Menu_Component" })?;
        self.open_physics_menu()?;
        self.click(ADD)
    }

    fn open_physics_menu(&mut self) -> Result {
        let tree = self.editor.tree();
        let [x, y] = center(rect(&tree, PHYSICS_MENU)?);
        let hit = hover_name(&tree, x, y);
        check(hit == PHYSICS_MENU, format!("{PHYSICS_MENU}: expected hit, got {hit:?}"))?;
        self.editor.move_to([x, y]);
        self.record(&tree, json!({"hover": PHYSICS_MENU, "hit": hit}));
        Ok(())
    }

    fn history(&self) -> [usize; 2] {
        let log = self.editor.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    fn joint(&mut self, id: u64) -> Result<RelativeJoint2D> {
        let entity = self.editor.entity(id)?;
        self.editor.app.world.get::<RelativeJoint2D>(entity).copied().ok_or_else(|| format!("{id} has no Relative Joint 2D"))
    }

    fn bound(&mut self, id: u64) -> Result {
        let joint = self.joint(1)?;
        self.evidence.push(json!({"settings": format!("{joint:?}"), "undo_redo": self.history()}));
        check(matches!(joint.connected_body, RelativeBodyBinding2D::Entity { stable_id, .. } if stable_id == id), format!("expected binding to #{id}"))
    }

    fn offset(&mut self, xy: [f32; 2], angle: f32) -> Result {
        let joint = self.joint(1)?;
        self.evidence.push(json!({"settings": format!("{joint:?}"), "undo_redo": self.history()}));
        check((joint.linear_offset[0]-xy[0]).hypot(joint.linear_offset[1]-xy[1]) <= 2e-5
            && (joint.angular_offset_deg-angle).abs() <= 2e-4, format!("expected offsets {xy:?}, {angle}: {joint:?}"))
    }

    fn select(&mut self, id: u64) -> Result {
        let entity = self.editor.entity(id)?;
        self.click(&row(entity))?;
        check(self.editor.state.selected == Some(entity), format!("did not select #{id}"))
    }

    fn pick(&mut self, stable: u64, name: &str) -> Result {
        let entity = self.editor.entity(stable)?;
        self.click(BODY)?;
        self.click("P2ConnectedBodySearch")?;
        self.editor.text(name);
        let tree = self.editor.tree();
        let item = format!("P2RelativeBody_{}_{stable}", entity.to_bits());
        check(find_rect(&tree, &item).is_some(), format!("body picker search did not show {name}"))?;
        self.key(Key::ArrowDown, NO_MODS);
        self.key(Key::Enter, NO_MODS);
        self.bound(stable)
    }

    fn position(&mut self) -> Result<[f32; 3]> {
        let owner = self.editor.entity(1)?;
        self.editor.app.world.get::<LocalTransform>(owner).map(|transform| transform.translation).ok_or("missing host transform".into())
    }

    fn mark(&mut self, guide: &[(String, UiRect)], id: &str, expected: [f32; 2]) -> Result {
        let union = guide.iter().filter(|(name, _)| name == id)
            .fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |old, (_, rect)| {
                [old[0].min(rect.x), old[1].min(rect.y), old[2].max(rect.x + rect.width), old[3].max(rect.y + rect.height)]
            });
        let actual = [(union[0] + union[2]) * 0.5, (union[1] + union[3]) * 0.5];
        self.evidence.push(json!({"marker": id, "expected": expected, "actual": actual}));
        check((actual[0] - expected[0]).hypot(actual[1] - expected[1]) <= 1.0, format!("{id}: projected {actual:?}, expected {expected:?}"))
    }

    fn drag(&mut self, id: u64) -> Result {
        let entity = self.editor.entity(id)?;
        let source = center(rect(&self.editor.tree(), &row(entity))?);
        let dest = center(rect(&self.editor.tree(), BODY)?);
        self.editor.move_to(source);
        self.editor.edge(ElementState::Pressed);
        self.editor.move_to([source[0] + 12.0, source[1] + 4.0]);
        self.editor.move_to(dest);
        let tree = self.editor.tree();
        let hit = hover_name(&tree, dest[0], dest[1]);
        self.editor.edge(ElementState::Released);
        self.record(&tree, json!({"dragged": id, "source": source, "destination": dest, "hit": hit}));
        check(hit == BODY, format!("Drag #{id}: expected {BODY}, got {hit}"))
    }

    fn click(&mut self, control: &str) -> Result {
        for _ in 0..8 {
            let tree = self.editor.tree();
            let r = rect(&tree, control)?;
            let [x, y] = center(r);
            let hit = hover_name(&tree, x, y);
            if hit == control {
                self.editor.click(control)?;
                self.record(&tree, json!({"control": control, "rect": bounds(r), "hit": hit}));
                return Ok(());
            }
            if let Some(body) = find_rect(&tree, "InspectorBody").filter(|body| !body.contains(x, y)
                && (relative_name(control) || control == "OpenAddCompBtn" || control.starts_with("Scrub_"))) {
                self.editor.move_to(center(body));
                self.editor.wheel(if y > body.y { -5.0 } else { 5.0 });
            } else {
                self.record(&tree, json!({"control": control, "rect": bounds(r), "hit": hit}));
                return Err(format!("{control}: expected hit, got {hit:?}"));
            }
        }
        Err(format!("{control}: could not scroll into view"))
    }

    fn edit(&mut self, field: &str, value: &str, key: Key) -> Result {
        self.click(field)?;
        if field.starts_with("Scrub_") {
            // Transform inputs handle Backspace on their numeric draft.
            for _ in 0..self.editor.state.numeric_draft.chars().count() { self.key(Key::Backspace, NO_MODS); }
            check(self.editor.state.numeric_draft.is_empty(), format!("{field}: failed to clear the numeric draft"))?;
        } else {
            self.key(Key::KeyA, CONTROL);
        }
        if value.is_empty() { self.key(Key::Backspace, NO_MODS); } else { self.editor.text(value); }
        self.key(key, NO_MODS);
        Ok(())
    }

    fn key(&mut self, key: Key, modifiers: Mods) {
        self.editor.key(key, modifiers);
        let tree = self.editor.tree();
        self.record(&tree, json!({"key": format!("{key:?}"), "modifiers": format!("{modifiers:?}")}));
    }

    fn traverse_header(&mut self) -> Result {
        check(self.editor.state.physics_ui.keyboard_target.as_deref() == Some(FOLD), "Adding the joint did not focus its fold control")?;
        for (modifiers, expected) in [(NO_MODS, ENABLE), (NO_MODS, MENU), (Mods::SHIFT, ENABLE), (Mods::SHIFT, FOLD)] {
            self.key(Key::Tab, modifiers);
            let actual = self.editor.state.physics_ui.keyboard_target.as_deref();
            check(actual == Some(expected), format!("Header Tab {modifiers:?}: expected {expected}, got {actual:?}"))?;
        }
        Ok(())
    }

    fn traverse_fields(&mut self, modifiers: Mods) -> Result {
        let mut remaining = HashSet::from([BODY, AUTO, X, Y, ANGLE, FORCE, TORQUE, CORRECTION]);
        let mut visited = HashSet::new();
        loop {
            self.key(Key::Tab, modifiers);
            let Some(id) = self.editor.state.physics_ui.keyboard_target.clone() else { break; };
            if !visited.insert(id.clone()) { break; }
            if !remaining.remove(id.as_str()) { continue; }
            let tree = self.editor.tree();
            let body = rect(&tree, "InspectorBody")?;
            let field = rect(&tree, &id)?;
            check(body.contains(center(field)[0], center(field)[1]), format!("Keyboard focus on {id} is out of view"))?;
            if remaining.is_empty() { return Ok(()); }
        }
        let mut remaining: Vec<_> = remaining.into_iter().collect();
        remaining.sort_unstable();
        Err(format!("Tab {modifiers:?} did not reach {remaining:?}"))
    }

    fn frame(&mut self, name: &str) -> Result {
        let tree = self.editor.tree();
        self.editor.capture_tree(&tree, name)?;
        self.record(&tree, json!({"frame": name}));
        Ok(())
    }

    fn record(&mut self, tree: &UiTree, input: Value) {
        let widgets: Vec<_> = tree.iter().filter(|(_, node)| relative_name(&node.name)).map(|(_, node)| {
            json!({"id":node.name, "rect":bounds(node.computed_rect), "widget":format!("{:?}", node.kind)})
        }).collect();
        let focus = self.editor.state.physics_ui.keyboard_target.as_deref();
        self.evidence.push(json!({"input": input, "focus": format!("{:?}", self.editor.state.focused_input), "focus_control": focus,
            "focus_rect": focus.and_then(|id| find_rect(tree, id)).map(bounds),
            "status": self.editor.state.status_message, "undo_redo": self.history(), "widgets": widgets}));
    }
}

fn check(ok: bool, error: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(error.into()) } }
fn row(entity: Entity) -> String { format!("EntityRow_{}", entity.to_bits()) }
fn rect(tree: &UiTree, name: &str) -> Result<UiRect> { find_rect(tree, name).ok_or_else(|| format!("missing control {name}")) }
fn bounds(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }
fn center(r: UiRect) -> [f32; 2] { [r.x + r.width/2.0, r.y + r.height/2.0] }
fn relative_name(name: &str) -> bool { name.contains("Relative") }
fn guide_nodes(tree: &UiTree) -> Vec<(String, UiRect)> {
    tree.iter().filter(|(_, node)| node.name.starts_with("RelativeJoint"))
        .map(|(_, node)| (node.name.clone(), node.computed_rect)).collect()
}
