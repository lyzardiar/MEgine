//! Ring-buffer authoring and Scene replay through the docked Editor workspace.

mod preview;

use super::*;
use crate::{inspector_particle_2d::{RING_MODE, focused_control, ring_menu_open}, particle_preview::{self, Playback}, workspace::find_rect};
use me_app::Time;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_scene::{SceneName, TransactionLog};
use me_vfx::{ParticleBurst, ParticleRingBuffer2D as Ring, ParticleSeed, ParticleSystem2D};
use std::time::Instant;

const SIZE: [u32; 2] = [1569, 900];
const DT: f64 = 0.125;
const EMITTER: &str = "Ring Emitter";
const START: &str = "Particle2DField_ring_buffer.start";
const END: &str = "Particle2DField_ring_buffer.end";
const SPACE: &str = "Particle2DSpace";
const ERROR: &str = "Particle2D::note-loop-range-error::text-";
const QUARTER: Ring = Ring::LoopUntilReplaced { start: 0.25, end: 0.75 };
const FULL: Ring = Ring::LoopUntilReplaced { start: 0.0, end: 1.0 };
const MODE_EDIT: &str = "Change Particle Ring Buffer Mode";
const RANGE_EDIT: &str = "Edit Particle Loop Range";

pub(in crate::headless_particles_2d) fn run(path: &Path) -> Result {
    let output = evidence_dir(path)?;
    let project = output.join("project");
    fs::create_dir(&project)?;
    fs::create_dir_all(project.join("assets/scenes"))?;
    let contract: Contract = serde_json::from_slice(&fs::read(Path::new(super::super::PACK).join("contract.json"))?)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let mut probe = Probe { editor: Editor::new(project, output.clone(), contract, gpu)?, input: EditorInputController::default(),
        size: SIZE, prefix: String::new(), frames: Vec::new(), checks: Vec::new() };
    for width in [360, 200] {
        probe.prefix = format!("{width}px");
        probe.record("PRB-UE-05 layout and keyboard", |p| p.ring_keyboard(width));
        probe.record("PRB-UE-04 invalid drafts and Esc after blur", |p| p.ring_invalid(width));
        probe.record("PRB-UE-06 history and persistence", |p| p.ring_history(width));
        probe.record("PRB-UE-07 Scene feedback", |p| p.ring_feedback(width));
        probe.record("PRB-UE-08 toolbar Play and Stop", |p| p.ring_stop(width));
    }
    let passed = probe.checks.iter().filter(|case| case["passed"] == true).count();
    let failed = probe.checks.len() - passed;
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({
        "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend) },
        "dpi_scale": 1, "logical_inspector_widths": [360, 200], "fixed_dt": DT,
        "passed": passed, "failed": failed, "checks": probe.checks, "frames": probe.frames,
    }))?)?;
    println!("Particle ring buffer: {passed} passed, {failed} failed, {} offscreen frames", probe.frames.len());
    require(failed == 0, format!("see {}", output.join("summary.json").display()))
}

fn fixture(ring_buffer: Ring) -> ParticleSystem2D {
    ParticleSystem2D {
        duration: 7.0 * DT, looping: false, rate_per_second: 0.0,
        bursts: [(0, 1), (1, 1), (2, 1), (5, 1), (6, 3)].map(|(step, count)| ParticleBurst { time_seconds: f64::from(step) * DT, count }).to_vec(),
        max_particles: 2, start_speed: [0.0; 2], acceleration: [0.0; 2], lifetime: [4.0 * DT; 2],
        seed: ParticleSeed::Fixed(7), ring_buffer, ..Default::default()
    }
}

impl Probe {
    fn ring_setup(&mut self, width: u32, config: ParticleSystem2D) -> Result<Entity> {
        let editor = &mut self.editor;
        editor.state.new_2d_scene(&mut editor.app);
        editor.state.apply_layout(EditorLayout::Default);
        editor.state.show_activity_bar = false;
        editor.app.world.resource_mut::<Time>().fixed_dt = DT as f32;
        let entity = editor.app.world.spawn((SceneName(EMITTER.into()), LocalTransform::default(), WorldTransform::IDENTITY, config)).id();
        editor.state.select_entity(Some(entity), &editor.app);
        self.input = EditorInputController::default();
        self.set_inspector_width(width as f32);
        let layout = self.tree();
        require(rect(&layout, "InspectorBody")?.width == width as f32, format!("expected {width}px Inspector"))?;
        Ok(entity)
    }

    fn ring_value(&self) -> Result<Ring> {
        let entity = self.editor.state.selected.ok_or("ring emitter is not selected")?;
        Ok(self.editor.app.world.get::<ParticleSystem2D>(entity).ok_or("missing particle authoring component")?.ring_buffer)
    }

    fn ring_click(&mut self, id: &str) -> Result {
        let tree = self.tree();
        let target = rect(&tree, id)?;
        let body = rect(&tree, "InspectorBody")?;
        let in_column = target.x >= body.x && target.x + target.width <= body.x + body.width;
        let tree = if in_column && (target.y < body.y || target.y + target.height > body.y + body.height) {
            self.scroll_to(id, 70.0)?
        } else { tree };
        self.click(&tree, id)
    }

    fn ring_focus(&mut self, code: KeyCode, shift: bool, expected: &str) -> Result<Value> {
        self.key(code, shift, None);
        let tree = self.tree();
        let actual = focused_control(&self.editor.state);
        let style = node(&tree, expected)?.style;
        require(actual == Some(expected) && style.border_width > 0.0 && [pk::PINK, pk::ERR].contains(&style.border_color),
            format!("{code:?} (shift={shift}) focused {actual:?}, expected outlined {expected}"))?;
        let body = rect(&tree, "InspectorBody")?;
        Ok(json!({ "key": format!("{code:?}"), "shift": shift, "target": ring_hit(&tree, expected, body)? }))
    }

    fn ring_mode(&mut self, index: usize) -> Result {
        self.ring_click(RING_MODE)?;
        self.ring_click(&format!("CanvasPick_{RING_MODE}_{index}"))
    }

    fn ring_text(&mut self, text: &str) {
        if text.is_empty() { self.key(KeyCode::Backspace, false, None); }
        else { self.input.handle_ime_commit(text, &mut self.editor.state); }
    }

    fn ring_pair(&mut self, start: &str, end: &str) -> Result {
        self.ring_click(START)?;
        self.ring_text(start);
        self.key(KeyCode::Tab, false, None);
        self.ring_text(end);
        let tree = self.tree();
        require(field_text(&tree, START)? == start && field_text(&tree, END)? == end, format!("draft did not receive {start:?}/{end:?}"))
    }

    fn ring_author(&self) -> Result<Value> {
        let (undo, redo) = self.editor.history();
        let log = self.editor.app.world.resource::<TransactionLog>();
        Ok(json!({ "value": self.ring_value()?, "undo": undo, "redo": redo, "dirty": self.editor.state.scene_dirty,
            "undo_label": log.last_undo_label(), "redo_label": log.last_redo_label() }))
    }

    fn ring_keyboard(&mut self, width: u32) -> Result<Value> {
        self.ring_setup(width, fixture(Ring::Disabled))?;
        self.ring_click(RING_MODE)?;
        let menu = self.tree();
        let column = rect(&menu, "InspectorBody")?;
        let popover = rect(&menu, "ActivePopoverMenu")?;
        require(popover.x >= column.x - EPS && popover.x + popover.width <= column.x + column.width + EPS, "menu overflows Inspector horizontally")?;
        let mut choices = Vec::new();
        for (index, label) in ["Disabled", "Pause Until Replaced", "Loop Until Replaced"].into_iter().enumerate() {
            let id = format!("CanvasPick_{RING_MODE}_{index}");
            let hit = ring_hit(&menu, &id, popover)?;
            require(text_lines(&menu, &format!("ActivePopoverMenu_{index}::lbl"), rect(&menu, &id)?)? == [label], format!("missing option label {label}"))?;
            choices.push(hit);
        }
        self.shot(&menu, "menu")?;
        let before = self.ring_author()?;
        let mut keys = vec![self.ring_focus(KeyCode::Escape, false, RING_MODE)?];
        require(!ring_menu_open(&self.editor.state) && self.ring_author()? == before, "menu Esc changed authoring")?;
        keys.push(self.ring_focus(KeyCode::Tab, false, SPACE)?);
        keys.push(self.ring_focus(KeyCode::Tab, true, RING_MODE)?);
        self.key(KeyCode::Enter, false, None);
        require(ring_menu_open(&self.editor.state), "Enter did not open ring menu")?;
        self.key(KeyCode::ArrowDown, false, None);
        keys.push(self.ring_focus(KeyCode::Enter, false, RING_MODE)?);
        require(self.ring_value()? == Ring::PauseUntilReplaced && self.editor.history() == (1, 0), "Down/Enter did not commit retention once")?;
        keys.push(self.ring_focus(KeyCode::Tab, false, SPACE)?);
        keys.push(self.ring_focus(KeyCode::Tab, true, RING_MODE)?);
        self.key(KeyCode::Space, false, None);
        require(ring_menu_open(&self.editor.state), "Space did not open ring menu")?;
        self.key(KeyCode::ArrowUp, false, None);
        self.key(KeyCode::ArrowUp, false, None);
        keys.push(self.ring_focus(KeyCode::Enter, false, RING_MODE)?);
        require(self.ring_value()? == FULL && self.editor.history() == (2, 0), "Up/Enter did not enter loop with the default pair")?;
        let tree = self.scroll_to(RING_MODE, 70.0)?;
        let body = rect(&tree, "InspectorBody")?;
        let [start, end, space] = [rect(&tree, START)?, rect(&tree, END)?, rect(&tree, SPACE)?];
        require(if width == 360 { (start.y - end.y).abs() < EPS && start.x + start.width <= end.x + EPS }
            else { start.y + start.height <= end.y + EPS }, "loop fields overlap or use the wrong orientation")?;
        require(end.y + end.height <= space.y + EPS, "Loop Range overlaps Simulation Space")?;
        let fields = [RING_MODE, START, END, SPACE].map(|id| ring_hit(&tree, id, body)).into_iter().collect::<Result<Vec<_>>>()?;
        for (shift, target) in [(false, START), (false, END), (false, SPACE), (true, END), (true, START), (true, RING_MODE)] {
            keys.push(self.ring_focus(KeyCode::Tab, shift, target)?);
        }
        self.ring_pair(".25", ".75")?;
        self.key(KeyCode::Enter, false, None);
        self.ring_click(START)?;
        self.ring_text(".8");
        keys.push(self.ring_focus(KeyCode::Tab, false, END)?);
        let midway = self.ring_author()?;
        require(self.ring_value()? == QUARTER && self.editor.history() == (3, 0), "intermediate Tab committed the pair")?;
        self.ring_text("9e-1");
        self.key(KeyCode::Enter, false, None);
        require(self.ring_value()? == (Ring::LoopUntilReplaced { start: 0.8, end: 0.9 }) && self.editor.history() == (4, 0), "Enter did not commit the pair once")?;
        let committed = self.ring_author()?;
        self.ring_pair(".1", ".2")?;
        self.key(KeyCode::Escape, false, None);
        require(self.ring_author()? == committed && field_text(&self.tree(), START)? == "0.8" && field_text(&self.tree(), END)? == "0.9", "focused Esc did not restore values")?;
        self.ring_mode(1)?;
        require(find_rect(&self.tree(), START).is_none(), "retention still exposes Loop Range")?;
        self.ring_mode(2)?;
        require(self.ring_value()? == FULL && self.editor.history() == (6, 0), "re-entering loop did not restore defaults")?;
        let reentered = self.ring_author()?;
        self.ring_mode(2)?;
        require(self.ring_author()? == reentered, "selecting the current mode changed authoring")?;
        Ok(json!({ "menu": choices, "controls": fields, "keys": keys, "intermediate": midway, "committed": committed, "reentered": reentered }))
    }

    fn ring_invalid(&mut self, width: u32) -> Result<Value> {
        let entity = self.ring_setup(width, fixture(FULL))?;
        self.ring_pair(".25", ".75")?;
        self.key(KeyCode::Enter, false, None);
        require(self.ring_value()? == QUARTER && self.editor.history() == (1, 0), "fixture pair was not committed")?;
        self.editor.state.save_current_scene(&mut self.editor.app);
        require(!self.editor.state.scene_dirty, "fixture save did not clear the dirty flag")?;
        self.ring_step_to(5)?;
        // Expose the entire group, including the error rows below the two inputs.
        self.scroll_to(RING_MODE, 70.0)?;
        let preview = self.ring_snapshot(entity)?;
        let author = self.ring_author()?;
        let mut trials = Vec::new();
        for (start, end, invalid, blur) in [
            ("", ".75", [true, false], false), ("abc", ".75", [true, false], true),
            ("NaN", ".75", [true, false], false), ("0", "inf", [false, true], true),
            ("-.1", ".75", [true, false], false), (".25", "1.1", [false, true], true),
            (".5", ".5", [true, true], true), (".8", ".2", [true, true], false),
        ] {
            self.ring_pair(start, end)?;
            let focus = self.ring_focus(if blur { KeyCode::Tab } else { KeyCode::Enter }, false, if blur { SPACE } else { END })?;
            let tree = self.tree();
            let body = rect(&tree, "InspectorBody")?;
            let lines = text_lines(&tree, ERROR, body)?;
            require(compact(&lines.join(" ")) == compact("Enter finite values with 0 ≤ Start < End ≤ 1.")
                && (width != 200 || lines.len() > 1), format!("missing or unwrapped validation for {start:?}/{end:?}"))?;
            let borders = [node(&tree, START)?.style.border_color == pk::ERR, node(&tree, END)?.style.border_color == pk::ERR];
            require(borders == invalid && field_text(&tree, START)? == start && field_text(&tree, END)? == end, format!("wrong error markers or draft for {start:?}/{end:?}"))?;
            require(self.ring_author()? == author && self.ring_snapshot(entity)? == preview, "invalid entry changed authoring or the preview")?;
            let error_rects = tree.iter().filter(|(_, node)| node.name.starts_with(ERROR)).map(|(_, node)| bounds(node.computed_rect)).collect::<Vec<_>>();
            if start == ".5" { self.shot(&tree, "equal-after-blur")?; }
            let escape = self.ring_focus(KeyCode::Escape, false, if blur { SPACE } else { END })?;
            let tree = self.tree();
            require(find_rect(&tree, &format!("{ERROR}0")).is_none() && field_text(&tree, START)? == "0.25" && field_text(&tree, END)? == "0.75"
                && [START, END].into_iter().all(|id| node(&tree, id).is_ok_and(|n| n.style.border_color != pk::ERR)), "Esc did not clear validation and restore the committed pair")?;
            require(self.ring_author()? == author && self.ring_snapshot(entity)? == preview, "Esc changed authoring or the preview")?;
            if start == ".5" { self.shot(&tree, "equal-after-escape")?; }
            trials.push(json!({ "draft": [start, end], "invalid_fields": borders, "error": lines, "error_rects": error_rects,
                "validation": focus, "escape": escape, "restored": ["0.25", "0.75"], "author": self.ring_author()? }));
        }
        self.ring_pair(".5", ".5")?;
        self.key(KeyCode::Enter, false, None);
        self.ring_pair("0", "1")?;
        self.key(KeyCode::Enter, false, None);
        let recovery = self.ring_author()?;
        self.ring_sync();
        require(self.ring_value()? == FULL && self.editor.history() == (2, 0) && recovery["undo_label"] == RANGE_EDIT
            && self.editor.state.scene_dirty && find_rect(&self.tree(), &format!("{ERROR}0")).is_none()
            && self.editor.state.particle_preview.playback() == Playback::Ready, "correcting the invalid draft did not commit a single boundary pair")?;
        Ok(json!({ "baseline": author, "preserved_preview": preview, "trials": trials, "0/1_recovery": recovery }))
    }
}

fn ring_hit(tree: &UiTree, id: &str, scope: UiRect) -> Result<Value> {
    let n = node(tree, id)?;
    let r = n.computed_rect;
    require(r.width >= 20.0 && r.height >= 20.0, format!("{id} has undersized hit bounds {r:?}"))?;
    visible(tree, n, scope)?;
    Ok(json!({ "id": id, "rect": bounds(r), "hit": hit(tree, id)? }))
}

fn field_text(tree: &UiTree, id: &str) -> Result<String> {
    for suffix in ["draft", "value"] {
        if let Ok(n) = node(tree, &format!("{id}::{suffix}")) {
            match &n.kind {
                WidgetKind::TextInput { value, .. } | WidgetKind::Label { text: value, .. } => return Ok(value.clone()),
                _ => {}
            }
        }
    }
    Err(format!("missing value for {id}").into())
}
