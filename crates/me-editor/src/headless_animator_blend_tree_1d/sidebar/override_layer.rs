//! Offscreen interaction and persistence evidence for Animator Layers.

use super::{Capture, click_ssm, command, doc, fs, key, open};
use crate::headless_canvas::copy_fixture;
use crate::{animator_override_layers::{BASE, OVERRIDE}, animator_override_preview as preview, controls::EditorInputController, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, tool_state::AnimatorSelection, workspace};
use me_anim::{AnimatorController, anim2d::TrackProperty2D};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{TransactionLog, animation_2d::{AnimationPlayer2D, AnimationRuntime2D, AnimationValue2D, blend_tree_evidence::{OVERRIDE_LAYER_SCENES, Replay}}};
use me_ui::{UiTree, WidgetKind};
use serde_json::{Map, Value, json};
use std::{panic::{AssertUnwindSafe, catch_unwind}, path::Path, sync::Arc};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const LEGACY: &str = "assets/sprite-canvas-animation";
const LEGACY_SCENE: &str = "assets/sprite-canvas-animation/scenes/Animator.mscene.ron";
const LEGACY_CONTROLLER: &str = "assets/sprite-canvas-animation/Animations/Animation.controller.ron";
const PERSISTENCE: &str = "assets/animator-override-layer/scenes/Interrupt.mscene.ron";
const PERSISTENCE_CONTROLLER: &str = "assets/animator-override-layer/Animations/Interrupt.controller.ron";
const TRANSITION: &str = "assets/animator-override-layer/scenes/Transition.mscene.ron";
const WEIGHT50: &str = "assets/animator-override-layer/scenes/Weight50.mscene.ron";
const WEIGHT: &str = "Field_AnimLayerWeight";
const SLIDER: &str = crate::animator_override_layers::SLIDER;
const LAYER_NAMES: [(&str, &str); 2] = [(BASE, "Base Layer"), (OVERRIDE, "Override Layer")];

pub(crate) fn run(project: &Path, output: &Path, selected_width: Option<u32>) -> Result<(), String> {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string());
    let mut failures = Vec::new();
    for (width, sidebar) in [(409, 228), (381, 200), (200, 200)] {
        if selected_width.is_some_and(|selected| selected != width) { continue; }
        if let Err(error) = run_width(project, &output.join(width.to_string()), width, sidebar, &gpu) {
            failures.push(format!("{width} px: {error}"));
        }
    }
    require(failures.is_empty(), failures.join("\n"))
}

fn run_width(project: &Path, output: &Path, width: u32, sidebar: u32, gpu: &Result<Arc<GpuDevice>, String>) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let mut frames = Vec::new();
    let mut stages = Map::new();
    let result: Result<(), String> = catch_unwind(AssertUnwindSafe(|| {
        let gpu = gpu.as_ref().map_err(Clone::clone)?;
        let scratch = me_project::StagingDir::new(output).map_err(|error| error.to_string())?;
        let root = scratch.path().canonicalize().map_err(|error| error.to_string())?;
        for pack in [LEGACY, "assets/animator-override-layer"] {
            copy_fixture(&project.join(pack), &root.join(pack)).map_err(|error| format!("Copy {pack}: {error}"))?;
        }
        let mut capture = Capture::with_size(gpu.clone(), output.to_owned(), sidebar, [width, if width == 200 { 180 } else { 500 }]);
        let mut failures = Vec::new();
        let mut stage = |name: &str, scene, check: fn(&mut Probe<'_>, &Path) -> Result<(), String>| {
            stages.insert(name.to_owned(), json!({"result": "running"}));
            let result = Probe::new(&mut capture, &mut frames, &root, scene).and_then(|mut probe| check(&mut probe, &root));
            stages.insert(name.to_owned(), json!({"result": if result.is_ok() { "passed" } else { "failed" }, "error": result.as_ref().err()}));
            if let Err(error) = result { failures.push(format!("{name}: {error}")); }
        };
        stage("authoring", LEGACY_SCENE, |probe, _| probe.author());
        stage("preview", TRANSITION, |probe, root| {
            probe.preview_silence()?;
            probe.reopen(root, WEIGHT50)?;
            probe.preview()
        });
        stage("play", TRANSITION, |probe, _| probe.play());
        stage("save_reopen", PERSISTENCE, |probe, root| probe.persistence(root));
        require(failures.is_empty(), failures.join("; "))
    })).unwrap_or_else(|panic| {
        let reason = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("unknown panic");
        Err(format!("Authoring replay panicked: {reason}"))
    });
    if let Err(error) = &result {
        for name in ["authoring", "save_reopen", "preview", "play"] {
            let stage = stages.entry(name.to_owned()).or_insert_with(|| json!({"result": "not_run", "error": error}));
            if stage["result"] == "running" { *stage = json!({"result": "failed", "error": error}); }
        }
    }
    let verdict = json!({"result": if result.is_ok() { "passed" } else { "failed" }, "error": result.as_ref().err(), "width": width, "sidebar_width": sidebar,
        "stages": stages, "frames": frames});
    fs::write(output.join("verdict.json"), serde_json::to_vec_pretty(&verdict).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    println!("Animator Layers {width} px: {} checked frames", frames.len());
    result
}

struct Probe<'a> {
    capture: &'a mut Capture,
    state: EditorState,
    app: App,
    input: EditorInputController,
    frames: &'a mut Vec<Value>,
}

fn open_layers(root: &Path, scene: &str) -> Result<(EditorState, App), String> {
    let (mut state, mut app) = open(root, &root.join(scene))?;
    state.select_by_name(&mut app, if scene == LEGACY_SCENE { "Animation" } else { "PlayerHost" });
    doc::sync_controller(&mut state, &app);
    state.focus_panel = FocusPanel::Animator;
    command("AnimTab_Layers", &mut state, &mut app)?;
    Ok((state, app))
}

fn require(ok: bool, detail: impl Into<String>) -> Result<(), String> {
    if ok { Ok(()) } else { Err(detail.into()) }
}

impl<'a> Probe<'a> {
    fn new(capture: &'a mut Capture, frames: &'a mut Vec<Value>, root: &Path, scene: &str) -> Result<Self, String> {
        let (state, app) = open_layers(root, scene)?;
        Ok(Self { capture, state, app, input: EditorInputController::default(), frames })
    }

    fn reopen(&mut self, root: &Path, scene: &str) -> Result<(), String> {
        (self.state, self.app) = open_layers(root, scene)?;
        self.input = EditorInputController::default();
        Ok(())
    }

    fn tree(&self) -> UiTree {
        let [width, height] = self.capture.size.map(|value| value as f32);
        let mut tree = UiTree::new();
        let root = crate::animator_panel::build_animator_body(&mut tree, &self.app, &self.state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        if doc::blend::layout(&mut tree, &self.state) { tree.compute_layout(width, height); }
        if doc::blend::tooltip(&mut tree, root, &self.state, [width, height]) { tree.compute_layout(width, height); }
        tree
    }

    fn frame(&mut self, id: &str, tree: UiTree) -> Result<(), String> {
        let (sidebar_id, sidebar) = tree.iter().find(|(_, node)| node.name == "AnimatorSidebar").ok_or("AnimatorSidebar is missing")?;
        let sidebar = sidebar.computed_rect;
        require((sidebar.width - self.capture.sidebar_width as f32).abs() < 0.02, format!("{id}: sidebar width {}", sidebar.width))?;
        let mut overflow = 0.0_f32;
        for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("AnimLayer") || node.name.starts_with("AnimOverride") || matches!(node.name.as_str(), WEIGHT | SLIDER)) {
            if !std::iter::successors(node.parent, |parent| tree.get(*parent).and_then(|node| node.parent)).any(|parent| parent == sidebar_id) { continue; }
            let rect = node.computed_rect;
            let excess = (sidebar.x - rect.x).max(rect.x + rect.width - (sidebar.x + sidebar.width));
            overflow = overflow.max(excess);
            require(excess <= 0.02, format!("{id}: {} overflows {sidebar:?}", node.name))?;
        }
        self.capture.render_tree(id, &self.state, &self.app, &tree)?;
        let labels = super::labels(&tree);
        let tooltip = tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == "AnimBt::tooltip" => Some(text),
            _ => None,
        });
        let save = workspace::find_rect(&tree, "AnimSaveAssetBtn").map(|rect| {
            let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
            json!({"center": [x, y], "hit": crate::controls_ctx::hover_name(&tree, x, y)})
        });
        let (undo, redo) = self.history()?;
        let transactions = self.app.world.resource::<TransactionLog>();
        let layer = self.graph()?.override_layer_2d.as_ref();
        let play = self.app.world.get_resource::<AnimationRuntime2D>().zip(self.state.inspected_entity()).and_then(|(runtime, owner)| {
            let base = runtime.animator_fixed_frame(owner)?;
            let upper = runtime.override_fixed_frame(owner)?;
            let events: Vec<_> = runtime.delivered_events().iter().map(|event| json!({"layer": format!("{:?}", event.layer), "function": event.marker.function, "script_slots": event.committed_script_slots})).collect();
            Some(json!({"step": upper.step, "weight": upper.weight, "base_state": base.state, "override_state": upper.frame.state,
                "base_tick": base.raw_tick, "override_tick": upper.frame.raw_tick, "events": events}))
        });
        self.frames.push(json!({"frame": format!("{id}.png"), "sidebar_width": sidebar.width, "focus": self.focus(), "selected_layer": if self.state.animator2d.layer.override_selected { "Override" } else { "Base" },
            "weight": layer.map(|layer| layer.weight), "labels": labels, "undo": undo, "redo": redo, "controller_dirty": doc::controller_dirty(&self.state),
            "scene_dirty": self.state.scene_dirty, "scene_undo": transactions.undo_labels().len(), "scene_redo": transactions.redo_labels().len(),
            "save_button": save, "play": play, "preview_event_dispatches": preview::dispatched_events(&self.state),
            "layer_horizontal_overflow_px": overflow, "tooltip": tooltip}));
        Ok(())
    }

    fn layer_name_tip(&mut self, id: &str, expected: &str, trigger: &str) -> Result<(), String> {
        let [width, height] = self.capture.size.map(|value| value as f32);
        let mut tree = self.tree();
        require(workspace::find_rect(&tree, "AnimBt::tooltip").is_none(), "AOL-U01 a fully visible layer name should not show a tooltip")?;
        let (caption, node) = tree.iter().find(|(_, node)| node.name == format!("{id}::lbl")).ok_or_else(|| format!("AOL-U01 missing {id} caption"))?;
        let mut style = node.style.clone();
        // Force clipping to exercise the fallback at both sidebar widths.
        style.width = Some(18.0);
        style.flex_grow = 0.0;
        tree.set_style(caption, style);
        tree.compute_layout(width, height);
        let root = tree.root().ok_or("AOL-U01 missing Animator root")?;
        require(doc::blend::tooltip(&mut tree, root, &self.state, [width, height]), format!("AOL-U01 missing {id} {trigger} tooltip"))?;
        tree.compute_layout(width, height);
        let (_, tip) = tree.iter().find(|(_, node)| node.name == "AnimBt::tooltip").ok_or("AOL-U01 missing tooltip node")?;
        let rect = tip.computed_rect;
        require(matches!(&tip.kind, WidgetKind::Label { text, .. } if text == expected) && !tip.style.ellipsis && tip.style.hit_test_transparent
            && rect.x >= 0.0 && rect.x + rect.width <= width && rect.y >= 0.0 && rect.y + rect.height <= height,
            format!("AOL-U01 {id} {trigger} tooltip must show the full name within the viewport"))?;
        self.frame(&format!("{id}-{trigger}"), tree)
    }

    fn graph(&self) -> Result<&AnimatorController, String> { doc::controller(&self.state, &self.app).ok_or_else(|| "missing authoring Controller".into()) }
    fn history(&self) -> Result<(usize, usize), String> { doc::controller_history_lengths(&self.state).ok_or_else(|| "missing Controller history".into()) }
    fn focus(&self) -> Option<&str> { self.state.animator2d.blend.focus() }
    fn command(&mut self, id: &str) -> Result<(), String> { command(id, &mut self.state, &mut self.app) }
    fn click(&mut self, id: &str) -> Result<(), String> {
        let tree = self.tree();
        if id == "AnimSaveAssetBtn" {
            let rect = workspace::find_rect(&tree, id).ok_or("AOL-U05 missing Save button")?;
            require(rect.x >= 0.0 && rect.x + rect.width <= self.capture.size[0] as f32, format!("AOL-U05 Save clipped at {rect:?}"))?;
        }
        click_ssm(&mut self.input, &tree, &mut self.state, &mut self.app, id)
    }
    fn reveal_sidebar(&mut self, id: &str) -> Result<UiTree, String> {
        let tree = self.tree();
        let view = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("missing Animator sidebar")?;
        let rect = workspace::find_rect(&tree, id).ok_or_else(|| format!("missing {id}"))?;
        if rect.y >= view.y && rect.y + rect.height <= view.y + view.height { return Ok(tree); }
        let shift = view.y + (view.height - rect.height) * 0.5 - rect.y;
        self.input.handle_cursor_moved(view.x + view.width * 0.5, view.y + view.height * 0.5, Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, shift / 66.0), Some(&tree), &mut self.state, &mut self.app);
        let tree = self.tree();
        let rect = workspace::find_rect(&tree, id).ok_or_else(|| format!("missing {id} after scrolling"))?;
        require(rect.y >= view.y - 0.02 && rect.y + rect.height <= view.y + view.height + 0.02, format!("{id} is clipped after scrolling: {rect:?}"))?;
        Ok(tree)
    }
    fn click_sidebar(&mut self, id: &str) -> Result<(), String> {
        let tree = self.reveal_sidebar(id)?;
        click_ssm(&mut self.input, &tree, &mut self.state, &mut self.app, id)
    }
    fn key(&mut self, code: KeyCode, mods: ModifiersState) {
        self.input.modifiers = mods;
        key(&mut self.input, code, &mut self.state, &mut self.app);
        self.input.modifiers = ModifiersState::empty();
    }
    fn weight(&mut self, id: &str, text: &str) -> Result<(), String> {
        self.command(id)?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, &mut self.state, &mut self.app, None);
        self.key(KeyCode::Enter, ModifiersState::empty());
        Ok(())
    }

    fn drag_weight(&mut self) -> Result<(), String> {
        let tree = self.reveal_sidebar(SLIDER)?;
        let slider = workspace::find_rect(&tree, SLIDER).ok_or("AOL-U03 missing weight slider")?;
        let x = |weight| slider.x + slider.width * weight;
        let y = slider.y + slider.height * 0.5;
        let depth = self.history()?;
        require(crate::controls_ctx::hover_name(&tree, x(0.22), y) == SLIDER, "AOL-U03 slider is not reachable")?;
        self.input.handle_cursor_moved(x(0.22), y, Some(&tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        for sample in [0.70, 0.45, 0.75] {
            self.input.handle_cursor_moved(x(sample), y, Some(&tree), &mut self.state, &mut self.app);
            require(self.history()? == depth, "AOL-U03 drag draft changed history")?;
        }
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
        let current = self.graph()?.override_layer_2d.as_ref().ok_or("missing drag target")?.weight;
        require(self.history()? == (depth.0 + 1, 0) && (current - 0.75).abs() < 0.01, "AOL-U03 slider commits one transaction on release")?;
        self.frame("weight-dragged", self.tree())?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.0), "AOL-U03 Undo restores weight")?;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == current), "AOL-U03 Redo restores drag result")
    }

    fn tab_layers(&mut self) -> Result<(), String> {
        self.click("AnimTab_Layers")?;
        let mut stops = vec!["AnimTab_Params", "AnimTab_Layers"];
        if self.capture.size[0] == 200 { stops.push("AnimLayerGraph"); }
        stops.extend([BASE, OVERRIDE, WEIGHT, SLIDER, "AnimLayerRemove", preview::START]);
        stops.extend(["Field_AnimLayerStateName", "Slot_AnimStateMotion2D", "AnimStateLoopToggle", "AnimBeginTransBtn", "AnimSetDefaultBtn", "AnimDelStateBtn"]);
        let depth = self.history()?;
        self.key(KeyCode::Tab, ModifiersState::SHIFT);
        require(self.focus() == Some(stops[0]), "AOL-U01 Shift+Tab from Layers must reach Parameters")?;
        let forward = stops[1..].iter().chain(&stops[..1]).map(|&name| (name, ModifiersState::empty(), "forward"));
        let reverse = stops.iter().rev().map(|&name| (name, ModifiersState::SHIFT, "reverse"));
        for (name, mods, direction) in forward.chain(reverse) {
            self.tree();
            self.key(KeyCode::Tab, mods);
            require(self.focus() == Some(name), format!("AOL-U01 Tab expected {name}, got {:?}", self.focus()))?;
            let tree = self.tree();
            let rect = workspace::find_rect(&tree, name).ok_or_else(|| format!("AOL-U01 focused control missing: {name}"))?;
            let region = if name.starts_with("AnimTab_") { "AnimatorBar" } else { "AnimatorSidebar" };
            let view = workspace::find_rect(&tree, region).ok_or_else(|| format!("AOL-U01 missing {region}"))?;
            require(rect.y >= view.y - 0.02 && rect.y + rect.height <= view.y + view.height + 0.02, format!("AOL-U01 focused control clipped: {name}"))?;
            self.frame(&format!("tab-{direction}-{name}"), tree)?;
        }
        require(self.history()? == depth && self.state.animator2d.layer.override_selected, "AOL-U01 Tab traversal changed the selected layer or history")
    }

    fn author(&mut self) -> Result<(), String> {
        let base = self.graph()?.clone();
        let path = self.state.project_root.join(LEGACY_CONTROLLER);
        let original = fs::read(&path).map_err(|error| error.to_string())?;
        self.click_sidebar("AnimLayerBase")?;
        self.key(KeyCode::Delete, ModifiersState::empty());
        let tree = self.reveal_sidebar(BASE)?;
        let row = workspace::find_rect(&tree, BASE).ok_or("AOL-U02 missing base row")?;
        self.input.handle_cursor_moved(row.x + row.width * 0.5, row.y + row.height * 0.5, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Right, action, &tree, &mut self.state, &mut self.app, None);
        }
        require(self.state.open_menu == crate::state::OpenMenu::None, "AOL-U02 base row opened a context menu")?;
        let menu = crate::context_menus::build_animator_context_menu(&self.state);
        require(menu.iter().all(|entry| match entry {
            crate::menu_engine::MenuEntry::Item { id, .. } | crate::menu_engine::MenuEntry::Submenu { id, .. } => !id.starts_with("AnimLayer"),
            crate::menu_engine::MenuEntry::Separator => true,
        }), "AOL-U02 base graph menu exposed a layer command")?;
        require(super::labels(&tree).contains(&"Weight 1") && workspace::find_rect(&tree, "AnimLayerRemove").is_none()
            && self.graph()?.states == base.states && self.graph()?.transitions == base.transitions && self.history()? == (0, 0), "AOL-U02 base layer protection")?;
        self.frame("base-protected", tree)?;
        self.click_sidebar("AnimLayerAdd")?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.states.is_empty() && layer.default_state.is_empty() && layer.weight == 0.0)
            && self.history()? == (1, 0), "AOL-U02 create a zero-weight empty layer")?;
        self.frame("override-created", self.tree())?;
        if self.capture.size[0] == 200 {
            self.click_sidebar("AnimLayerGraph")?;
            require(workspace::find_rect(&self.tree(), "AnimatorCanvas").is_some(), "AOL-U01 compact Graph button")?;
            self.click("AnimTab_Layers")?;
        }
        self.command("AnimAddStateBtn")?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.states.first().is_some_and(|state| state.name == layer.default_state)), "AOL-U02 first state default")?;
        self.click_sidebar("AnimLayerBase")?;
        self.key(KeyCode::ArrowDown, ModifiersState::empty());
        require(self.focus() == Some("AnimLayerOverride") && !self.state.animator2d.layer.override_selected, "AOL-U01 arrows move focus")?;
        self.key(KeyCode::Space, ModifiersState::empty());
        self.tree();
        self.key(KeyCode::Tab, ModifiersState::empty());
        require(self.focus() == Some(WEIGHT) && self.history()? == (2, 0), "AOL-U01 Tab and layer switch")?;
        self.frame("layer-switched", self.tree())?;
        for (index, (value, expected)) in [("0.25", 0.25_f32), ("0.4999", 0.4999), ("0.5", 0.5), ("1", 1.0), ("-0", 0.0)].into_iter().enumerate() {
            self.weight(WEIGHT, value)?;
            require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight.to_bits() == expected.to_bits()) && self.history()? == (index + 3, 0), format!("AOL-U03 commit {value}"))?;
            if matches!(value, "0.4999" | "0.5") {
                let tree = self.tree();
                require(super::labels(&tree).contains(&format!("Weight {value}").as_str()), format!("AOL-U03 display {value}"))?;
                self.frame(&format!("weight-{value}"), tree)?;
            }
        }
        for invalid in ["-1", "2", "NaN", "Inf", "abc"] {
            self.weight(WEIGHT, invalid)?;
            let tree = self.tree();
            let expected = if invalid == "-1" || invalid == "2" { "Weight must be between 0 and 1." } else { "Enter a finite number." };
            require(super::labels(&tree).contains(&expected) && self.focus() == Some(WEIGHT) && self.history()? == (7, 0), format!("AOL-U03 reject {invalid}"))?;
            let view = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("AOL-U01 missing sidebar")?;
            let error = workspace::find_rect(&tree, "AnimLayerWeight::error").ok_or("AOL-U01 missing weight error")?;
            require(error.y >= view.y - 0.02 && error.y + error.height <= view.y + view.height + 0.02
                && tree.iter().any(|(_, node)| node.name == WEIGHT && node.style.border_color == doc::CYAN), "AOL-U01 weight error scrolls into view with focus outline")?;
            self.click("AnimSaveAssetBtn")?;
            require(fs::read(&path).map_err(|error| error.to_string())? == original && self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.0)
                && self.focus() == Some(WEIGHT) && self.state.numeric_field.as_deref() == Some(WEIGHT) && self.history()? == (7, 0),
                format!("AOL-U03 invalid draft {invalid} leaves Controller unchanged"))?;
            if invalid == "abc" {
                for (id, name) in LAYER_NAMES {
                    let (_, node) = tree.iter().find(|(_, node)| node.name == format!("{id}::lbl")).ok_or_else(|| format!("AOL-U01 missing {id} caption"))?;
                    let rect = node.computed_rect;
                    require(matches!(&node.kind, WidgetKind::Label { text, font_size } if text == name
                        && crate::kit::measure(text, *font_size, node.style.font) <= rect.width)
                        && rect.y >= view.y && rect.y + rect.height <= view.y + view.height, format!("AOL-U01 clipped name in error state: {name}"))?;
                }
                self.frame("weight-rejected", tree)?;
                for (id, name) in LAYER_NAMES {
                    let tree = self.reveal_sidebar(id)?;
                    let rect = workspace::find_rect(&tree, id).ok_or_else(|| format!("AOL-U01 missing {id} hover target"))?;
                    self.state.hovered = crate::controls_ctx::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
                    require(self.state.hovered == id && self.focus() == Some(WEIGHT), format!("AOL-U01 cannot hover {id} with weight focused"))?;
                    self.layer_name_tip(id, name, "hover")?;
                }
                self.state.hovered.clear();
            }
            self.key(KeyCode::Escape, ModifiersState::empty());
        }
        self.key(KeyCode::Tab, ModifiersState::SHIFT);
        require(self.focus() == Some("AnimLayerOverride") && self.graph()?.states == base.states && self.graph()?.transitions == base.transitions
            && !self.state.scene_dirty && self.app.world.resource::<TransactionLog>().undo_labels().is_empty(), "AOL-U01 reverse Tab and preserved base graph")?;
        self.layer_name_tip(OVERRIDE, "Override Layer", "focus")?;
        self.key(KeyCode::ArrowUp, ModifiersState::empty());
        require(self.focus() == Some(BASE), "AOL-U01 ArrowUp focuses base layer")?;
        self.layer_name_tip(BASE, "Base Layer", "focus")?;
        self.tree();
        self.key(KeyCode::Enter, ModifiersState::empty());
        require(!self.state.animator2d.layer.override_selected && self.history()? == (7, 0), "AOL-U01 Enter selects Base without a transaction")?;
        self.frame("layer-keyboard-base", self.tree())?;
        self.key(KeyCode::ArrowDown, ModifiersState::empty());
        self.key(KeyCode::Space, ModifiersState::empty());
        require(self.state.animator2d.layer.override_selected && self.history()? == (7, 0), "AOL-U01 Space selects Override without a transaction")?;
        self.frame("layer-keyboard-override", self.tree())?;
        self.tab_layers()?;
        self.drag_weight()?;
        self.graph_isolation(&base)?;
        self.weight(WEIGHT, "abc")?;
        self.click("AnimTab_Params")?;
        require(self.state.numeric_field.is_none(), "AOL-U03 losing focus discards the draft")?;
        Ok(())
    }

    fn graph_isolation(&mut self, base: &AnimatorController) -> Result<(), String> {
        let name = &base.states.first().ok_or("missing base state")?.name;
        doc::edit_graph(&mut self.state, &mut self.app, |_, graph| {
            graph.states[0].name.clone_from(name);
            graph.default_state.clone_from(name);
        }).ok_or("missing editable override graph")?;
        self.command("AnimState_0")?;
        let position = self.graph()?.override_layer_2d.as_ref().ok_or("missing override layer")?.states[0].position;
        let pan = [20.0 - position[0], 24.0 - position[1]];
        self.state.tools.anim_pan = pan;
        self.command("AnimBeginTransBtn")?;
        require(self.state.tools.anim_pending_src.as_ref() == Some(name), "AOL-U02 pending override connection")?;
        let depth = self.history()?;
        self.click_sidebar("AnimLayerBase")?;
        require(self.state.tools.anim_pending_src.is_none() && self.graph()?.states == base.states && self.graph()?.transitions == base.transitions,
            "AOL-U02 switching clears the connection and preserves base endpoints")?;
        self.frame("same-name-base", self.tree())?;
        self.click_sidebar("AnimLayerOverride")?;
        require(self.state.tools.anim_selected == AnimatorSelection::State(0) && self.state.tools.anim_pan == pan && self.history()? == depth
            && doc::graph(&self.state, &self.app).is_some_and(|graph| graph.states.len() == 1 && graph.states[0].name == *name && graph.parameters == base.parameters),
            "AOL-U02 switching restores override selection, view and shared parameters")?;
        self.frame("same-name-override", self.tree())?;

        let name = "Override State With a Long Name for the Narrow Animator Graph";
        doc::edit_graph(&mut self.state, &mut self.app, |_, graph| {
            graph.states[0].name = name.into();
            graph.default_state = name.into();
        }).ok_or("missing editable override graph")?;
        let compact = self.capture.size[0] == 200;
        if compact { self.click_sidebar("AnimLayerGraph")?; }
        let tree = self.tree();
        require(tree.iter().any(|(_, node)| node.name == "AnimState_0" && node.accessible_label.as_deref() == Some(name)), "AOL-U01 graph retains the full state name")?;
        if compact { self.click("AnimTab_Layers")?; }
        self.frame("long-state-name", self.tree())
    }

    fn persistence(&mut self, root: &Path) -> Result<(), String> {
        let initial = self.graph()?.clone();
        let player = |probe: &Self| {
            let binding = probe.state.inspected_entity().and_then(|owner| probe.app.world.get::<AnimationPlayer2D>(owner)).ok_or("missing Animator binding")?;
            let targets = binding.bindings().iter().map(|(&slot, &target)| (slot, target.stable_id(), target.target(&probe.app.world).is_some())).collect::<Vec<_>>();
            Ok::<_, String>((binding.driver.clone(), targets))
        };
        let binding = player(self)?;
        self.click_sidebar("AnimLayerOverride")?;
        self.weight(WEIGHT, "0.25")?;
        let authored = self.graph()?.override_layer_2d.clone().ok_or("missing authored override layer")?;
        require(authored.weight == 0.25 && authored.transitions.len() >= 2 && authored.states.iter().all(|state| state.motion_2d.is_some())
            && doc::controller_dirty(&self.state) && self.history()? == (1, 0), "AOL-U05 layered fixture needs weight, ordered edges, Clip references and one author transaction")?;
        let path = root.join(PERSISTENCE_CONTROLLER);
        let meta_path = path.with_extension("ron.meta");
        let meta = fs::read(&meta_path).map_err(|error| error.to_string())?;
        self.click("AnimSaveAssetBtn")?;
        let saved = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        require(!doc::controller_dirty(&self.state) && !self.state.scene_dirty && self.history()? == (1, 0)
            && fs::read(&meta_path).map_err(|error| error.to_string())? == meta, "AOL-U05 Save clears Controller dirty and preserves Scene, history and sidecar")?;
        self.frame("saved", self.tree())?;
        self.reopen(root, PERSISTENCE)?;
        let reopened = self.graph()?;
        require(saved.contains("override_layer_2d") && reopened.override_layer_2d.as_ref() == Some(&authored) && reopened.parameters == initial.parameters
            && reopened.states == initial.states && reopened.transitions == initial.transitions && reopened.default_state == initial.default_state
            && player(self)? == binding && self.history()? == (0, 0) && !self.state.animator2d.layer.override_selected && self.state.animator2d.graph.group.is_none(),
            "AOL-U05 reopen preserves weights, both graphs, Clip and Scene bindings, parameters and base root")?;
        self.frame("reopened", self.tree())?;
        self.click_sidebar("AnimLayerOverride")?;
        self.click_sidebar("AnimLayerRemove")?;
        require(self.focus() == Some("AnimLayerCancel"), "AOL-U04 confirm defaults to Cancel")?;
        self.frame("remove-confirmation", self.tree())?;
        self.key(KeyCode::Escape, ModifiersState::empty());
        require(self.focus() == Some("AnimLayerRemove") && self.history()? == (0, 0), "AOL-U04 cancel restores focus")?;
        self.click_sidebar("AnimLayerRemove")?;
        self.click_sidebar("AnimLayerConfirm")?;
        require(self.graph()?.override_layer_2d.is_none() && self.history()? == (1, 0) && self.focus() == Some("AnimLayerBase"), "AOL-U04 remove only override")?;
        self.frame("removed", self.tree())?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.graph()?.override_layer_2d.as_ref() == Some(&authored) && self.focus() == Some("AnimLayerOverride") && self.history()? == (0, 1), "AOL-U04 Undo restores complete layer")?;
        self.frame("remove-undone", self.tree())?;
        self.key(KeyCode::KeyY, ModifiersState::CONTROL);
        require(self.graph()?.override_layer_2d.is_none() && self.history()? == (1, 0), "AOL-U04 Redo removes override")?;
        self.frame("remove-redone", self.tree())?;
        self.click("AnimSaveAssetBtn")?;
        require(!fs::read_to_string(&path).map_err(|error| error.to_string())?.contains("override_layer_2d"), "AOL-U05 removed extension omitted")?;
        self.reopen(root, PERSISTENCE)?;
        require(self.graph()?.override_layer_2d.is_none() && self.graph()?.states == initial.states && self.graph()?.transitions == initial.transitions && self.graph()?.default_state == initial.default_state,
            "AOL-U05 removed layer stays absent after reopening")?;
        self.frame("removed-reopened", self.tree())?;
        require(fs::read(meta_path).map_err(|error| error.to_string())? == meta, "AOL-U05 removal preserves Controller sidecar")?;
        self.reopen(root, LEGACY_SCENE)?;
        let legacy = self.graph()?.clone();
        let binding = player(self)?;
        let legacy_path = root.join(LEGACY_CONTROLLER);
        let legacy_meta = legacy_path.with_extension("ron.meta");
        let original = fs::read_to_string(&legacy_path).map_err(|error| error.to_string())?;
        let meta = fs::read(&legacy_meta).map_err(|error| error.to_string())?;
        self.click("AnimSaveAssetBtn")?;
        self.reopen(root, LEGACY_SCENE)?;
        let reopened = self.graph()?;
        require(!original.contains("override_layer_2d") && fs::read_to_string(&legacy_path).map_err(|error| error.to_string())? == original
            && fs::read(legacy_meta).map_err(|error| error.to_string())? == meta && player(self)? == binding && reopened.override_layer_2d.is_none()
            && reopened.default_state == legacy.default_state && reopened.states == legacy.states && reopened.transitions == legacy.transitions,
            "AOL-U05 legacy Save and reopen preserve entry, edges, references, GUID and extension omission")?;
        self.frame("legacy-reopened", self.tree())
    }

    fn preview_silence(&mut self) -> Result<(), String> {
        self.click_sidebar(preview::START)?;
        for _ in 0..=5 { self.click_sidebar(preview::STEP)?; }
        require(preview::dispatched_events(&self.state) == Some(0) && self.history()? == (0, 0) && !doc::controller_dirty(&self.state) && !self.state.scene_dirty,
            "AOL-U06 event-bearing Preview stays silent and clean")?;
        let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
        self.frame("preview-events-suppressed", tree)?;
        self.click_sidebar(preview::EXIT)
    }

    fn preview(&mut self) -> Result<(), String> {
        self.click_sidebar(preview::START)?;
        for (weight, x, slice) in [("0", 10.0, 1), ("0.25", 15.0, 1), ("0.4999", 19.998, 1), ("0.5", 20.0, 3), ("1", 30.0, 3)] {
            self.weight(preview::WEIGHT, weight)?;
            self.click_sidebar(preview::RESTART)?;
            let (pose, _) = preview::pose(&self.state).ok_or("AOL-U06 preview pose unavailable")?;
            require(pose.writes().iter().any(|write| write.channel.property == TrackProperty2D::AnchoredPosition
                && matches!(write.value, AnimationValue2D::Position(value) if (value[0] - x).abs() < 1e-5))
                && pose.writes().iter().any(|write| write.channel.property == TrackProperty2D::SpriteFrame
                && matches!(&write.value, AnimationValue2D::Sprite(value) if value.slice_id == slice)), format!("AOL-U06 preview truth for weight {weight}"))?;
            let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
            self.frame(&format!("preview-weight-{weight}"), tree)?;
        }
        self.weight(preview::WEIGHT, "0.25")?;
        self.click_sidebar("AnimLayerOverride")?;
        let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
        require(super::labels(&tree).contains(&"Applied Weight 1.0 · F0") && super::labels(&tree).contains(&"Preview Weight pending next step"), "AOL-U06 pending preview weight")?;
        self.frame("preview-pending", tree)?;
        self.click_sidebar(preview::STEP)?;
        let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
        require(super::labels(&tree).contains(&"Applied Weight 0.25 · F1"), "AOL-U06 preview Step samples pending weight")?;
        self.frame("preview-stepped", tree)?;
        self.click_sidebar(preview::EXIT)?;
        require(preview::pose(&self.state).is_none() && self.history()? == (0, 0) && !doc::controller_dirty(&self.state) && !self.state.scene_dirty
            && self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.5), "AOL-U06 preview isolated from authoring")
    }

    fn play(&mut self) -> Result<(), String> {
        let [replay] = Replay::for_scene(Path::new(OVERRIDE_LAYER_SCENES[4]))? else { return Err("missing transition replay".into()); };
        super::start(*replay, &mut self.state, &mut self.app)?;
        self.state.set_play_paused(true);
        let owner = self.state.inspected_entity().ok_or("missing Play Animator owner")?;
        self.app.world.resource_mut::<AnimationRuntime2D>().animator_mut(owner).ok_or("missing Play Animator")?.fire_trigger("Go");
        let cases: [&[&str]; 7] = [&["A0", "U0"], &["A1", "B0", "U1", "V0"], &["B1", "V1"], &[], &[], &["B4", "B0"], &["B1", "V1"]];
        for (step, events) in cases.into_iter().enumerate() {
            if step != 0 { self.state.step_play_frame(&mut self.app); }
            let runtime = self.app.world.resource::<AnimationRuntime2D>();
            let frame = runtime.override_fixed_frame(owner).ok_or("missing Live Link override frame")?;
            let base = runtime.animator_fixed_frame(owner).ok_or("missing Live Link base frame")?;
            let weight = if step == 5 { 0.0 } else { 0.5 };
            let (base_state, override_state) = if step == 0 { ("A", "U") } else { ("B", "V") };
            let raw_tick = step.saturating_sub(1) as f64;
            require(frame.step == step as u64 && frame.weight == weight && frame.frame.state == override_state && base.state == base_state
                && [base.raw_tick, frame.frame.raw_tick].into_iter().all(|tick| tick.is_some_and(|tick| (tick - raw_tick).abs() < 1e-5)),
                format!("AOL-U07 published frame F{step}"))?;
            let delivered = runtime.delivered_events();
            require(delivered.len() == events.len() && delivered.iter().zip(events).all(|(event, name)| event.marker.function == *name && event.committed_script_slots == [1]),
                format!("AOL-U07 animation events F{step}"))?;
            let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
            require(super::labels(&tree).contains(&format!("Applied Weight {weight:?} · F{step}").as_str())
                && (step != 5 || super::labels(&tree).contains(&"Muted at weight 0")), format!("AOL-U07 Live Link label F{step}"))?;
            self.frame(&format!("play-f{step}"), tree)?;
        }
        require(self.app.world.resource_mut::<AnimationRuntime2D>().set_override_weight(owner, 1.0), "AOL-U07 paused runtime weight input")?;
        for _ in 0..2 { require(super::labels(&self.tree()).contains(&"Applied Weight 0.5 · F6"), "AOL-U07 refresh is read-only when paused")?; }
        self.state.step_play_frame(&mut self.app);
        let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
        require(super::labels(&tree).contains(&"Applied Weight 1.0 · F7"), "AOL-U07 Step samples runtime weight")?;
        self.frame("play-paused-step", tree)?;
        self.state.exit_play_mode(&mut self.app);
        self.frame("play-stopped", self.tree())?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.5), "AOL-U07 Stop restores authoring weight")?;
        super::start(*replay, &mut self.state, &mut self.app)?;
        let tree = self.reveal_sidebar("AnimOverrideAppliedWeight")?;
        require(super::labels(&tree).contains(&"Applied Weight 0.5 · F0"), "AOL-U07 second Play starts with authoring weight")?;
        self.frame("play-restarted", tree)?;
        self.state.exit_play_mode(&mut self.app);
        Ok(())
    }
}
