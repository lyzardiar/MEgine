//! Production-workspace replay for P2D-10 and P2DC-10.

mod collision;
mod limit_velocity;
mod scene;
mod prewarm;
mod pt2;
pub(super) mod ring_buffer;
pub(super) use pt2::run as run_pt2;

use super::{Contract, Editor, OffscreenCaptureTarget, Result, evidence_dir, inspector_capture::{bounds, node, visible}, require};
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, state::{EditorLayout, FocusPanel}, theme_ext::pk};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui::{DockNode, DockTab, FontKind, SplitAxis, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const SIZES: [[u32; 2]; 3] = [[1600, 900], [1024, 720], [880, 640]];
const COLLISION: &str = "assets/particles-2d-collision";
const WIDTH: f32 = 200.0;
const EPS: f32 = 0.05;

pub(super) fn run(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let output = evidence_dir(output)?;
    run_cases(&root, &output, false)
}

pub(super) fn run_limit_velocity(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let output = evidence_dir(output)?;
    run_cases(&root, &output, true)
}

fn run_cases(root: &Path, output: &Path, limit_only: bool) -> Result {
    let project = output.join("project");
    fs::create_dir(&project)?;
    for pack in [super::PACK, COLLISION] {
        crate::headless_canvas::copy_fixture(&root.join(pack), &project.join(pack))?;
    }
    let contract: Contract = serde_json::from_slice(&fs::read(root.join(super::PACK).join("contract.json"))?)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let mut probe = Probe { editor: Editor::new(project, output.to_owned(), contract, gpu)?, input: EditorInputController::default(),
        size: [0, 0], prefix: String::new(), frames: Vec::new(), checks: Vec::new() };
    for size in SIZES {
        probe.size = size;
        if limit_only {
            probe.prefix = format!("{}x{}", size[0], size[1]);
            limit_velocity::record(&mut probe);
            probe.record("t5-warning-and-recovery / 200 px", Probe::warning);
            continue;
        }
        for (preset, name) in [(Some(EditorLayout::Default), "default"), (Some(EditorLayout::TwoByThree), "2-by-3"), (None, "200px")] {
            probe.prefix = format!("{name}-{}x{}", size[0], size[1]);
            probe.record("inspector-error-and-fields", |p| p.error(preset));
            probe.record("curve-keyboard-and-camera-stack-priority", |p| p.curve(preset));
            if preset.is_none() {
                probe.record("PPW-UE-01..04 prewarm layout, keyboard and history", Probe::prewarm);
                limit_velocity::record(&mut probe);
                probe.record("collision-rows-and-layer-popup", Probe::layers);
                probe.record("t5-warning-and-recovery", Probe::warning);
                probe.record("scene-transport-input-isolation", Probe::isolation);
                probe.record("PT2-U01/U04 Scene transport", Probe::pt2_transport);
                probe.record("PT2-U01/U02/U03/U05 Inspector route and archive", |p| p.pt2_author(WIDTH));
            }
        }
    }
    let failed = probe.checks.iter().filter(|check| check["passed"] == false).count();
    let passed = probe.checks.len() - failed;
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({
        "engine_version": me_project::ENGINE_VERSION, "build_id": me_project::BUILD_ID,
        "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend) }, "dpi_scale": 1.0,
        "passed": passed, "failed": failed, "checks": probe.checks, "frames": probe.frames,
    }))?)?;
    println!("Particle 2D narrow: {passed} passed, {failed} failed, {} original frames", probe.frames.len());
    require(failed == 0, format!("see {}", output.join("summary.json").display()))
}

#[test]
fn limit_velocity_author_replay() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    let output = root.join(format!("tmp/docs-artifacts/task_a4e4f0ac/limit-velocity-{run}"));
    fs::create_dir_all(&output).unwrap();
    let worker_output = output.clone();
    std::thread::Builder::new().name("limit-velocity-author-replay".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || run_cases(root, &worker_output, true).map_err(|error| error.to_string())).unwrap().join().unwrap().unwrap();
    println!("Evidence: {}", output.display());
}

struct Probe {
    editor: Editor,
    input: EditorInputController,
    size: [u32; 2],
    prefix: String,
    frames: Vec<Value>,
    checks: Vec<Value>,
}

impl Probe {
    fn record(&mut self, name: &str, run: impl FnOnce(&mut Self) -> Result<Value>) {
        let start = self.frames.len();
        let (detail, error) = match run(self) {
            Ok(detail) => (detail, None),
            Err(error) => (Value::Null, Some(error.to_string())),
        };
        if let Some(error) = &error { eprintln!("{} / {name}: {error}", self.prefix); }
        self.checks.push(json!({ "case": self.prefix, "size": self.size, "name": name, "passed": error.is_none(), "error": error,
            "detail": detail, "frames": self.frames[start..].iter().map(|frame| &frame["png"]).collect::<Vec<_>>() }));
    }

    fn setup(&mut self, pack: &str, scene: &str, emitter: &str, preset: Option<EditorLayout>) -> Result<me_ecs::Entity> {
        let editor = &mut self.editor;
        if editor.state.is_playing { editor.state.exit_play_mode(&mut editor.app); }
        let path = editor.state.project_root.join(pack).join("scenes").join(format!("{scene}.mscene.ron"));
        editor.state.open_scene_document(&path, &mut editor.app)?;
        let entity = editor.select(emitter)?;
        editor.state.particle_inspector = Default::default();
        editor.state.camera_stack = Default::default();
        editor.state.insp_scroll = 0.0;
        editor.state.focus_panel = FocusPanel::Inspector;
        editor.state.scene_is_2d = true;
        editor.state.apply_layout(preset.unwrap_or(EditorLayout::Default));
        editor.state.show_activity_bar = preset.is_some();
        if preset.is_none() { self.set_inspector_width(WIDTH); }
        self.input = EditorInputController::default();
        Ok(entity)
    }

    fn set_inspector_width(&mut self, width: f32) {
        let editor = &mut self.editor;
        let pane = |id, name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, name, true)], active: 0 });
        // Split exactly at integer pixels in the production dock host. Scene and Game share a column.
        let split = |axis, ratio, first, second| DockNode::Split { axis, ratio, first, second };
        let span = self.size[0] as f32 - crate::dock_host::DOCK_SPLIT_PX;
        let viewports = split(SplitAxis::Vertical, 0.72, pane("scene_view", "Scene"), pane("game_view", "Game"));
        let remaining = span - width - crate::dock_host::DOCK_SPLIT_PX;
        let left = split(SplitAxis::Horizontal, (WIDTH + 0.25) / remaining, Box::new(viewports), pane("hierarchy", "Hierarchy"));
        editor.state.dock.main = split(SplitAxis::Horizontal, (span - width + 0.25) / span, Box::new(left), pane("inspector", "Inspector"));
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::layout_published_workspace(&mut self.editor.app, &self.editor.state, self.size[0] as f32, self.size[1] as f32)
    }

    fn window(&self) -> UiRect { UiRect { width: self.size[0] as f32, height: self.size[1] as f32, ..Default::default() } }

    fn shot(&mut self, tree: &UiTree, name: &str) -> Result {
        let editor = &mut self.editor;
        let target = OffscreenCaptureTarget::new(&editor.gpu, self.size[0], self.size[1]);
        let paint = editor.compositor.collect_ui_paint(tree);
        let (scene, mesh, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let views: Vec<_> = [scene.as_ref(), mesh.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, view)| view.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        editor.compositor.render_frame(&views, crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, self.size);
        let pixels = target.readback_rgba8(&editor.gpu)?;
        let png = format!("{}-{name}.png", self.prefix);
        image::save_buffer(editor.output.join(&png), &pixels, self.size[0], self.size[1], image::ColorType::Rgba8)?;
        self.frames.push(json!({ "png": png, "size": self.size, "rgba_blake3": blake3::hash(&pixels).to_hex().to_string() }));
        Ok(())
    }

    fn scroll_to(&mut self, name: &str, offset: f32) -> Result<UiTree> {
        let tree = self.tree();
        let y = rect(&tree, name)?.y - rect(&tree, "InspectorBody")?.y;
        let scroll = &mut self.editor.state.insp_scroll;
        *scroll = (*scroll + y - offset).max(0.0);
        Ok(self.tree())
    }

    fn move_to(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.editor.state, &mut self.editor.app);
    }

    fn button(&mut self, tree: &UiTree, button: MouseButton, edge: ElementState) {
        self.input.handle_mouse_button(button, edge, tree, &mut self.editor.state, &mut self.editor.app, None);
    }

    fn click(&mut self, tree: &UiTree, name: &str) -> Result {
        self.move_to(tree, hit(tree, name)?);
        self.button(tree, MouseButton::Left, ElementState::Pressed);
        self.button(tree, MouseButton::Left, ElementState::Released);
        Ok(())
    }

    fn key(&mut self, code: KeyCode, shift: bool, text: Option<&str>) {
        self.key_with_modifiers(code, if shift { ModifiersState::SHIFT } else { ModifiersState::empty() }, text);
    }

    fn key_with_modifiers(&mut self, code: KeyCode, modifiers: ModifiersState, text: Option<&str>) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: text.filter(|_| pressed) },
                &mut self.editor.state, &mut self.editor.app, None);
        }
    }

    fn error(&mut self, preset: Option<EditorLayout>) -> Result<Value> {
        const TIME: &str = "Particle2DField_bursts[0].time_seconds";
        const COUNT: &str = "Particle2DField_bursts[0].count";
        const ISSUE: &str = "Particle2D::note-bursts[0].time_seconds-issue::text-";
        let emitter = self.setup(super::PACK, "Main", super::MAIN, preset)?;
        self.editor.app.world.entity_mut(emitter).insert(me_render::CameraStack2D::default());
        let before = self.editor.app.world.get::<me_vfx::ParticleSystem2D>(emitter).ok_or("missing Main emitter")?.clone();
        let history = self.editor.history();
        let tree = self.scroll_to(TIME, 72.0)?;
        self.click(&tree, TIME)?;
        self.key(KeyCode::Digit9, false, Some("999"));
        self.key(KeyCode::Enter, false, None);
        let tree = self.tree();
        self.shot(&tree, "error")?;
        let body = rect(&tree, "InspectorBody")?;
        let overflow = horizontal_overflow(&tree, "Particle2D", body);
        require(overflow <= EPS, format!("Inspector particle controls overflow horizontally by {overflow}px"))?;
        let lines = text_lines(&tree, ISSUE, body)?;
        require(compact(&lines.join(" ")) == compact("bursts[0].time_seconds · must be in [0, duration)"), format!("incomplete burst error {lines:?}"))?;
        let (time, count) = (rect(&tree, TIME)?, rect(&tree, COUNT)?);
        if body.width < 260.0 { require(lines.len() >= 2 && time.y + time.height <= count.y && (time.width - count.width).abs() < EPS,
            "narrow burst rows or error did not wrap")?; }
        require(self.editor.state.numeric_field.as_deref() == Some(TIME) && self.editor.state.numeric_draft == "999"
            && self.editor.app.world.get::<me_vfx::ParticleSystem2D>(emitter) == Some(&before)
            && self.editor.history() == history && !self.editor.state.scene_dirty, "invalid field did not retain its draft or changed the document")?;
        self.key(KeyCode::Escape, false, None);
        let tree = self.tree();
        self.click(&tree, TIME)?;
        let mut traversal = Vec::new();
        for (shift, target) in [(false, COUNT), (true, TIME)] {
            self.key(KeyCode::Tab, shift, None);
            let tree = self.tree();
            require(self.editor.state.numeric_field.as_deref() == Some(target), format!("Inspector Tab did not focus {target}"))?;
            traversal.push(hit(&tree, target)?);
            visible(&tree, node(&tree, target)?, body)?;
        }
        if preset.is_none() { require((body.width - WIDTH).abs() < EPS, "Inspector is not 200 logical px")?; }
        Ok(json!({ "inspector": bounds(body), "error_lines": lines, "burst_time": bounds(time), "burst_count": bounds(count),
            "tab_shift_tab": [COUNT, TIME], "center_hits": traversal, "overflow_x": overflow, "author_unchanged": true }))
    }

    fn curve(&mut self, preset: Option<EditorLayout>) -> Result<Value> {
        const OPEN: &str = "Particle2DColorCurve";
        const POPUP: &str = "Particle2DCurvePopup";
        const CANCEL: &str = "Particle2DCurveCancel";
        const APPLY: &str = "Particle2DCurveApply";
        const KEY_TIME: &str = "Particle2DField_key.t";
        const ALPHA: &str = "Particle2DField_key.rgba[3]";
        let emitter = self.setup(super::PACK, "Main", super::MAIN, preset)?;
        self.editor.app.world.entity_mut(emitter).insert(me_render::CameraStack2D::default());
        self.tree();
        self.key(KeyCode::Tab, false, None);
        let camera_focus = focused(&self.tree(), "CameraStack2D_")?;
        let tree = self.scroll_to("Particle2DFoldAppearance", 32.0)?;
        self.click(&tree, "Particle2DFoldAppearance")?;
        let tree = self.scroll_to(OPEN, 32.0)?;
        self.click(&tree, OPEN)?;
        let tree = self.tree();
        let popup = rect(&tree, POPUP)?;
        self.shot(&tree, "curve")?;
        visible(&tree, node(&tree, POPUP)?, self.window())?;
        let mut forward = Vec::new();
        for _ in 0..24 {
            self.key(KeyCode::Tab, false, None);
            let tree = self.tree();
            let target = focused_in(&tree, "Particle2D", Some(POPUP))?;
            visible(&tree, node(&tree, &target)?, popup)?;
            hit(&tree, &target)?;
            if target == ALPHA { self.shot(&tree, "curve-key-focus")?; }
            forward.push(target);
            if forward.last().is_some_and(|target| target == CANCEL) { break; }
        }
        require([APPLY, KEY_TIME, ALPHA, CANCEL].iter().all(|id| forward.iter().any(|target| target == id)),
            format!("curve Tab missed required controls: {forward:?}"))?;
        for target in forward.iter().rev().skip(1) {
            self.key(KeyCode::Tab, true, None);
            let tree = self.tree();
            require(focused_in(&tree, "Particle2D", Some(POPUP))? == *target, format!("curve Shift+Tab missed {target}"))?;
            hit(&tree, target)?;
        }
        let history = self.editor.history();
        self.key(KeyCode::Enter, false, None);
        require(rect(&self.tree(), POPUP).is_err() && self.editor.history() == history, "keyboard Apply did not close the unchanged curve")?;
        let tree = self.scroll_to(OPEN, 32.0)?;
        self.click(&tree, OPEN)?;
        self.tree();
        self.key(KeyCode::Enter, false, None);
        require(rect(&self.tree(), POPUP).is_err() && self.editor.history() == history, "keyboard Cancel did not close the curve")?;
        Ok(json!({ "popup": bounds(popup), "tab": forward, "shift_tab": forward.iter().rev().skip(1).collect::<Vec<_>>(),
            "camera_stack_positive_control": camera_focus, "keyboard_apply_and_cancel": true }))
    }
}

fn rect(tree: &UiTree, name: &str) -> Result<UiRect> { Ok(node(tree, name)?.computed_rect) }

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

fn hit(tree: &UiTree, name: &str) -> Result<[f32; 2]> {
    let [x, y] = center(rect(tree, name)?);
    let hit = hover_name(tree, x, y);
    require(hit == name, format!("{name} center hit {hit:?}"))?;
    Ok([x, y])
}

fn focused(tree: &UiTree, prefix: &str) -> Result<String> {
    focused_in(tree, prefix, None)
}

fn focused_in(tree: &UiTree, prefix: &str, scope: Option<&str>) -> Result<String> {
    let matches: Vec<_> = tree.iter().filter(|(_, n)| n.name.starts_with(prefix)
        && !n.name.contains("::") && n.style.border_width >= 1.0 && n.style.border_color == pk::PINK).filter(|(_, n)| {
        let Some(scope) = scope else { return true; };
        let mut parent = n.parent;
        while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
            if ancestor.name == scope { return true; }
            parent = ancestor.parent;
        }
        false
    }).map(|(_, n)| n.name.clone()).collect();
    require(matches.len() == 1, format!("expected one {prefix} focus outline, found {matches:?}"))?;
    Ok(matches[0].clone())
}

fn text_lines(tree: &UiTree, prefix: &str, scope: UiRect) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut bottom = scope.y;
    for (_, label) in tree.iter().filter(|(_, n)| n.name.starts_with(prefix)) {
        let WidgetKind::Label { text, font_size } = &label.kind else { continue };
        let r = label.computed_rect;
        visible(tree, label, scope)?;
        require(r.y + EPS >= bottom && crate::kit::measure(text, *font_size, FontKind::Sans) <= r.width + EPS,
            format!("{} overlaps or clips {text:?} at {r:?}", label.name))?;
        bottom = r.y + r.height;
        lines.push(text.clone());
    }
    require(!lines.is_empty(), format!("missing text {prefix}"))?;
    Ok(lines)
}

fn compact(text: &str) -> String { text.chars().filter(|c| !c.is_whitespace()).collect() }

fn horizontal_overflow(tree: &UiTree, prefix: &str, scope: UiRect) -> f32 {
    tree.iter().filter(|(_, node)| node.name.starts_with(prefix)).map(|(_, node)| {
        let r = node.computed_rect;
        (scope.x - r.x).max(r.x + r.width - scope.x - scope.width)
    }).fold(0.0, f32::max)
}
