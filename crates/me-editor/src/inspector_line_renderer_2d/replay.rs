use super::*;
use crate::headless_polygon_collider_2d::replay::Editor;
use me_scene::{TransactionLog, format::SCENE_SCHEMA_VERSION};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::ElementState, keyboard::ModifiersState};

type Result<T = ()> = std::result::Result<T, String>;
const A: [f32; 2] = [-4.0, 0.0];
const B: [f32; 2] = [0.0, 0.0];
const C: [f32; 2] = [0.0, 4.0];
const INSERTED: [f32; 2] = [-2.0, 0.0];
const MOVED: [f32; 2] = [-2.0, -2.0];
const INITIAL: [[f32; 2]; 3] = [A, B, C];
const AFTER_INSERT: [[f32; 2]; 4] = [A, INSERTED, B, C];
const AFTER_MOVE: [[f32; 2]; 4] = [A, MOVED, B, C];
const AFTER_DELETE: [[f32; 2]; 3] = [A, MOVED, C];
const PLAIN: ModifiersState = ModifiersState::empty();
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;

/// Replays the production input controller and returns LR-05 case records.
/// The caller folds each record's `passed` bit into its CLI exit status.
pub(crate) fn run_line_renderer_2d_authoring(output: &Path) -> Result<Vec<Value>> {
    let dir = std::env::current_dir().map_err(error)?.join(output).join("authoring");
    let assets = dir.join("assets");
    fs::create_dir_all(&assets).map_err(error)?;
    let mut replay = Replay { editor: Editor::new(&dir, &dir, [1440, 1080], true)?, assets, cases: Vec::new() };
    for (tag, scenario) in [
        ("05a–05e", Replay::history as fn(&mut Replay) -> Result),
        ("05f", Replay::cancellation),
        ("05g", Replay::invalid),
        ("05h", Replay::empty),
        ("05i", Replay::closing_edge),
    ] {
        if let Err(error) = scenario(&mut replay) {
            let mut row = replay.row(tag, "scenario_failed", None);
            row["passed"] = json!(false);
            row["error"] = json!(error);
            replay.cases.push(row);
        }
    }
    Ok(replay.cases)
}

struct Replay { editor: Editor, assets: PathBuf, cases: Vec<Value> }

impl Replay {
    fn open(&mut self, name: &str, points: &[[f32; 2]]) -> Result {
        let path = self.assets.join(format!("{name}.mscene.ron"));
        let line = LineRenderer2D { points: points.to_vec(), width: 0.5, color: [1.0, 0.0, 0.0, 1.0], ..Default::default() };
        let line = ron::to_string(&line).map_err(error)?;
        fs::write(&path, format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "LR-05", entities: [
            (stable_id: 8101, name: "Authoring Line", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                line_renderer_2d: Some({line})),
        ])"#)).map_err(error)?;
        self.editor.open_path(&path)?;
        self.editor.state.frame_2d_scene();
        self.editor.state.cam_target = me_base::Vec3::ZERO;
        self.editor.state.cam_distance = 10.0;
        self.editor.state.rect_tool = false;
        self.editor.state.show_gizmos = false;
        let entity = self.editor.entity(8101)?;
        self.editor.click(&format!("EntityRow_{}", entity.to_bits()))?;
        self.editor.click(EDIT)
    }

    fn line(&self) -> Option<&LineRenderer2D> {
        self.editor.state.selected.and_then(|entity| self.editor.app.world.get::<LineRenderer2D>(entity))
    }

    fn row(&self, tag: &str, label: &str, png: Option<&str>) -> Value {
        let state = &self.editor.state;
        let log = self.editor.app.world.get_resource::<TransactionLog>();
        let line = self.line();
        let entity = state.selected;
        json!({
            "id": "LR-05", "tag": tag, "label": label, "points": line.map(|line| &line.points),
            "selected_index": entity.zip(line).and_then(|(entity, line)| selection(state, entity, line.points.len())),
            "closed": line.map(|line| line.closed), "undo_depth": log.map(TransactionLog::undo_len),
            "redo_depth": log.map(TransactionLog::redo_len), "dirty": state.scene_dirty,
            "scene_png": png.map(|name| format!("authoring/{name}")), "passed": true
        })
    }

    fn record(&mut self, tag: &str, label: &str, points: &[[f32; 2]], index: Option<usize>, history: [usize; 2], dirty: bool, frame: bool) -> Result {
        let mut row = self.row(tag, label, None);
        let result = (|| {
            let line = self.line().ok_or("fixture line missing")?;
            if line.points.len() != points.len() || !line.points.iter().zip(points).all(|(&a, &b)| same_point(a, b))
                || row["selected_index"] != json!(index) || row["undo_depth"] != json!(history[0]) || row["redo_depth"] != json!(history[1]) || row["dirty"] != json!(dirty) {
                return Err(format!("Expected {points:?}, index={index:?}, history={history:?}, dirty={dirty}. Got {row}"));
            }
            let tree = self.editor.tree();
            let has = |name: &str| tree.iter().any(|(_, node)| node.name == name);
            if index.is_some() && (!has(&format!("{ROW_PREFIX}{}", index.unwrap())) || !has("scene_view::line_selected")) {
                return Err("Inspector row or corresponding Scene handle missing".into());
            }
            if matches!(label, "insert_hint" | "closing_hint") && !has("scene_view::line_insert") { return Err("Scene insertion hint missing".into()); }
            if label == "dragging" && !has("Line2DMoving") { return Err("Inspector is missing the active drag readout".into()); }
            if label.starts_with("invalid_") && !has("Line2DFieldError") { return Err("Inspector is missing inline validation feedback".into()); }
            if label == "empty" && (!has("Line2DNoPoints") || has("scene_view::line_point") || has("scene_view::line_edge")) {
                return Err("Empty-state controls or Scene clearing did not match the point table".into());
            }
            if frame {
                let filename = format!("{tag}-{label}.png");
                self.editor.capture_tree(&tree, &filename)?;
                row["scene_png"] = json!(format!("authoring/{filename}"));
            }
            Ok(())
        })();
        if let Err(error) = &result {
            row["error"] = json!(error);
            row["passed"] = json!(false);
        }
        self.cases.push(row);
        result
    }

    fn move_to(&mut self, point: [f32; 2]) -> Result {
        let cursor = self.editor.project(point)?;
        self.editor.move_to(cursor);
        Ok(())
    }

    fn press(&mut self, point: [f32; 2]) -> Result {
        self.move_to(point)?;
        self.editor.edge(ElementState::Pressed);
        Ok(())
    }

    fn release(&mut self) { self.editor.edge(ElementState::Released); }

    fn click_point(&mut self, point: [f32; 2]) -> Result { self.press(point)?; self.release(); Ok(()) }

    fn history(&mut self) -> Result {
        self.open("history", &INITIAL)?;
        self.click_point(B)?;
        self.record("05a", "scene_select", &INITIAL, Some(1), [0, 0], false, true)?;
        self.editor.click("Line2DPoint_2")?;
        self.record("05a", "inspector_select", &INITIAL, Some(2), [0, 0], false, false)?;
        self.click_point(B)?;
        self.editor.input.modifiers = SHIFT;
        self.move_to(INSERTED)?;
        self.record("05b", "insert_hint", &INITIAL, Some(1), [0, 0], false, true)?;
        self.click_point(INSERTED)?;
        self.editor.input.modifiers = PLAIN;
        self.record("05b", "inserted", &AFTER_INSERT, Some(1), [1, 0], true, false)?;
        self.press(INSERTED)?;
        self.move_to(MOVED)?;
        self.record("05c", "dragging", &AFTER_INSERT, Some(1), [1, 0], true, true)?;
        self.editor.key(KeyCode::KeyS, CTRL);
        let path = self.editor.state.active_scene_path.as_ref().ok_or("no active scene path")?;
        let saved = me_scene::load_scene_ron(path).map_err(error)?;
        let saved_points = &saved.entities.iter().find_map(|entity| entity.line_renderer_2d.as_ref()).ok_or("saved line missing")?.points;
        if saved_points.len() != AFTER_INSERT.len() || !saved_points.iter().zip(AFTER_INSERT).all(|(&actual, expected)| same_point(actual, expected)) {
            return Err(format!("Save during drag contained preview points: {saved_points:?}"));
        }
        self.record("05c", "saved_committed_points", &AFTER_INSERT, Some(1), [1, 0], false, false)?;
        self.release();
        self.record("05c", "moved", &AFTER_MOVE, Some(1), [2, 0], true, false)?;
        self.click_point(B)?;
        self.editor.key(KeyCode::Delete, PLAIN);
        self.record("05d", "deleted", &AFTER_DELETE, Some(2), [3, 0], true, false)?;
        for (i, (expected, label)) in [(&AFTER_MOVE[..], "undo_delete"), (&AFTER_INSERT[..], "undo_move"), (&INITIAL[..], "undo_insert")].into_iter().enumerate() {
            self.editor.key(KeyCode::KeyZ, CTRL);
            self.record("05e", label, expected, Some(2), [2 - i, i + 1], true, i == 0)?;
        }
        for (i, (expected, label)) in [(&AFTER_INSERT[..], "redo_insert"), (&AFTER_MOVE[..], "redo_move"), (&AFTER_DELETE[..], "redo_delete")].into_iter().enumerate() {
            self.editor.key(KeyCode::KeyY, CTRL);
            self.record("05e", label, expected, Some(2), [i + 1, 2 - i], true, false)?;
        }
        Ok(())
    }

    fn cancellation(&mut self) -> Result {
        self.open("cancellation", &AFTER_DELETE)?;
        for label in ["escape", "focus_lost", "focus_inspector", "no_motion"] {
            self.press(MOVED)?;
            if label != "no_motion" { self.move_to([-3.0, -2.0])?; }
            match label {
                "escape" => self.editor.key(KeyCode::Escape, PLAIN),
                "focus_lost" => self.editor.blur(),
                "focus_inspector" => self.editor.click("Line2DPoint_1")?,
                _ => {}
            }
            self.release();
            self.record("05f", label, &AFTER_DELETE, Some(1), [0, 0], false, false)?;
        }
        Ok(())
    }

    fn invalid(&mut self) -> Result {
        self.open("invalid", &AFTER_DELETE)?;
        for (label, input) in [("invalid_nan", "NaN"), ("invalid_inf", "Inf"), ("invalid_limit", "100001")] {
            self.editor.click("Line2DPoint_1_X")?;
            self.editor.text(input);
            self.editor.key(KeyCode::Enter, PLAIN);
            self.record("05g", label, &AFTER_DELETE, Some(1), [0, 0], false, false)?;
        }
        self.editor.click("Line2DPoint_1_X")?;
        self.editor.key(KeyCode::Delete, PLAIN);
        self.editor.key(KeyCode::Escape, PLAIN);
        self.record("05g", "delete_owned_by_text", &AFTER_DELETE, Some(1), [0, 0], false, false)
    }

    fn empty(&mut self) -> Result {
        self.open("empty", &[B])?;
        self.click_point(B)?;
        self.editor.key(KeyCode::Delete, PLAIN);
        self.record("05h", "empty", &[], None, [1, 0], true, false)?;
        self.editor.click(INSERT)?;
        self.record("05h", "add_from_empty", &[B], Some(0), [2, 0], true, false)
    }

    fn closing_edge(&mut self) -> Result {
        self.open("closing", &INITIAL)?;
        self.editor.click(CLOSED)?;
        self.click_point(A)?;
        self.editor.input.modifiers = SHIFT;
        self.move_to([-2.0, 2.0])?;
        self.record("05i", "closing_hint", &INITIAL, Some(0), [1, 0], true, false)?;
        self.click_point([-2.0, 2.0])?;
        self.editor.input.modifiers = PLAIN;
        if !self.line().is_some_and(|line| line.closed) { return Err("Closing-edge insertion lost Closed".into()); }
        self.record("05i", "append_to_closed", &[A, B, C, [-2.0, 2.0]], Some(3), [2, 0], true, false)
    }
}

fn same_point(a: [f32; 2], b: [f32; 2]) -> bool { me_base::Vec2::from_array(a).distance(me_base::Vec2::from_array(b)) <= 1e-4 }
fn error(error: impl std::fmt::Display) -> String { error.to_string() }

#[test]
fn line_renderer_2d_authoring_offscreen() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let out = std::env::var_os("ME_EDITOR_LR05_OUTPUT").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().join("tmp/docs-artifacts/subtask_70438860"));
        let cases = super::run_line_renderer_2d_authoring(&out).unwrap();
        let report = json!({"schema_version": 1, "cases": cases});
        fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).unwrap()).unwrap();
        let failed: Vec<_> = cases.iter().filter(|row| row["passed"] != true).collect();
        assert!(failed.is_empty(), "LR-05 failed: {failed:?}");
    }).unwrap().join().unwrap();
}
