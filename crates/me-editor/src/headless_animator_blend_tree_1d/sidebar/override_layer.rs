//! Offscreen interaction and persistence evidence for Animator Layers.

use super::{Capture, click_ssm, command, copy_fixture, doc, fs, key, open};
use crate::{animator_override_preview as preview, controls::EditorInputController, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, tool_state::AnimatorSelection, workspace};
use me_anim::{AnimatorController, anim2d::TrackProperty2D};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{TransactionLog, animation_2d::{AnimationPlayer2D, AnimationRuntime2D, AnimationValue2D, blend_tree_evidence::{OVERRIDE_LAYER_SCENES, Replay}}};
use me_ui::UiTree;
use serde_json::{Value, json};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const LEGACY: &str = "assets/sprite-canvas-animation";
const LEGACY_SCENE: &str = "assets/sprite-canvas-animation/scenes/Animator.mscene.ron";
const TRANSITION: &str = "assets/animator-override-layer/scenes/Transition.mscene.ron";
const WEIGHT50: &str = "assets/animator-override-layer/scenes/Weight50.mscene.ron";
const WEIGHT: &str = "Field_AnimLayerWeight";
const SLIDER: &str = crate::animator_override_layers::SLIDER;

pub(crate) fn run(project: &Path, output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let scratch = me_project::StagingDir::new(output).map_err(|error| error.to_string())?;
    let root = scratch.path().canonicalize().map_err(|error| error.to_string())?;
    for pack in [LEGACY, "assets/animator-override-layer"] {
        copy_fixture(&project.join(pack), &root.join(pack)).map_err(|error| error.to_string())?;
    }
    for (sidebar, width) in [(228, 409), (200, 381), (200, 200)] {
        let dir = output.join(width.to_string());
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let capture = Capture::with_size(gpu.clone(), dir, sidebar, [width, if width == 200 { 180 } else { 500 }]);
        let mut probe = Probe::new(capture, &root, LEGACY_SCENE)?;
        let result: Result<(), String> = (|| {
            probe.author()?;
            if width == 409 {
                probe.reopen(&root, TRANSITION)?;
                probe.persistence(&root)?;
                probe.preview_silence()?;
                probe.reopen(&root, WEIGHT50)?;
                probe.preview()?;
                probe.reopen(&root, TRANSITION)?;
                probe.play()?;
            }
            Ok(())
        })();
        let verdict = json!({"result": if result.is_ok() { "passed" } else { "failed" }, "error": result.as_ref().err(), "frames": probe.frames});
        fs::write(probe.capture.output.join("verdict.json"), serde_json::to_vec_pretty(&verdict).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        result?;
        println!("Animator Layers {} px: {} checked frames", sidebar, probe.frames.len());
    }
    Ok(())
}

struct Probe {
    capture: Capture,
    state: EditorState,
    app: App,
    input: EditorInputController,
    frames: Vec<Value>,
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

impl Probe {
    fn new(capture: Capture, root: &Path, scene: &str) -> Result<Self, String> {
        let (state, app) = open_layers(root, scene)?;
        Ok(Self { capture, state, app, input: EditorInputController::default(), frames: Vec::new() })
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
        tree
    }

    fn frame(&mut self, id: &str, tree: UiTree) -> Result<(), String> {
        let (sidebar_id, sidebar) = tree.iter().find(|(_, node)| node.name == "AnimatorSidebar").ok_or("AnimatorSidebar is missing")?;
        let sidebar = sidebar.computed_rect;
        require((sidebar.width - self.capture.sidebar_width as f32).abs() < 0.02, format!("{id}: sidebar width {}", sidebar.width))?;
        for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("AnimLayer") || node.name.starts_with("AnimOverride") || matches!(node.name.as_str(), WEIGHT | SLIDER)) {
            if !std::iter::successors(node.parent, |parent| tree.get(*parent).and_then(|node| node.parent)).any(|parent| parent == sidebar_id) { continue; }
            let rect = node.computed_rect;
            require(rect.x >= sidebar.x - 0.02 && rect.x + rect.width <= sidebar.x + sidebar.width + 0.02, format!("{id}: {} overflows {sidebar:?}", node.name))?;
        }
        self.capture.render_tree(id, &self.state, &self.app, &tree)?;
        let labels = super::labels(&tree);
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
            "play": play, "preview_event_dispatches": preview::dispatched_events(&self.state)}));
        Ok(())
    }

    fn graph(&self) -> Result<&AnimatorController, String> { doc::controller(&self.state, &self.app).ok_or_else(|| "missing authoring Controller".into()) }
    fn history(&self) -> Result<(usize, usize), String> { doc::controller_history_lengths(&self.state).ok_or_else(|| "missing Controller history".into()) }
    fn focus(&self) -> Option<&str> { self.state.animator2d.blend.focus() }
    fn command(&mut self, id: &str) -> Result<(), String> { command(id, &mut self.state, &mut self.app) }
    fn click(&mut self, id: &str) -> Result<(), String> {
        let tree = self.tree();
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
        let tree = self.tree();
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

    fn author(&mut self) -> Result<(), String> {
        let base = self.graph()?.clone();
        let path = self.state.project_root.join(LEGACY).join("Animations/Animation.controller.ron");
        let original = fs::read(&path).map_err(|error| error.to_string())?;
        self.click("AnimLayerBase")?;
        self.key(KeyCode::Delete, ModifiersState::empty());
        let tree = self.tree();
        require(super::labels(&tree).contains(&"Weight 1") && workspace::find_rect(&tree, "AnimLayerRemove").is_none() && self.history()? == (0, 0), "AOL-U02 base layer protection")?;
        self.frame("base-protected", tree)?;
        self.click("AnimLayerAdd")?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.states.is_empty() && layer.default_state.is_empty() && layer.weight == 0.0)
            && self.history()? == (1, 0), "AOL-U02 create a zero-weight empty layer")?;
        self.frame("override-created", self.tree())?;
        if self.capture.size[0] == 200 {
            self.click("AnimLayerGraph")?;
            require(workspace::find_rect(&self.tree(), "AnimatorCanvas").is_some(), "AOL-U01 compact Graph button")?;
            self.click("AnimTab_Layers")?;
        }
        self.command("AnimAddStateBtn")?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.states.first().is_some_and(|state| state.name == layer.default_state)), "AOL-U02 first state default")?;
        self.click("AnimLayerBase")?;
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
            self.click("AnimSaveAssetBtn")?;
            require(fs::read(&path).map_err(|error| error.to_string())? == original && self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.0),
                format!("AOL-U03 invalid draft {invalid} leaves Controller unchanged"))?;
            if invalid == "abc" { self.frame("weight-rejected", tree)?; }
            self.key(KeyCode::Escape, ModifiersState::empty());
        }
        self.key(KeyCode::Tab, ModifiersState::SHIFT);
        require(self.focus() == Some("AnimLayerOverride") && self.graph()?.states == base.states && self.graph()?.transitions == base.transitions
            && !self.state.scene_dirty && self.app.world.resource::<TransactionLog>().undo_labels().is_empty(), "AOL-U01 reverse Tab and preserved base graph")?;
        if self.capture.size[0] == 409 {
            self.drag_weight()?;
            self.graph_isolation(&base)?;
        }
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
        self.click("AnimLayerBase")?;
        require(self.state.tools.anim_pending_src.is_none() && self.graph()?.states == base.states && self.graph()?.transitions == base.transitions,
            "AOL-U02 switching clears the connection and preserves base endpoints")?;
        self.frame("same-name-base", self.tree())?;
        self.click("AnimLayerOverride")?;
        require(self.state.tools.anim_selected == AnimatorSelection::State(0) && self.state.tools.anim_pan == pan && self.history()? == depth
            && doc::graph(&self.state, &self.app).is_some_and(|graph| graph.states.len() == 1 && graph.states[0].name == *name && graph.parameters == base.parameters),
            "AOL-U02 switching restores override selection, view and shared parameters")?;
        self.frame("same-name-override", self.tree())?;

        let name = "Override State With a Long Name for the Narrow Animator Graph";
        doc::edit_graph(&mut self.state, &mut self.app, |_, graph| {
            graph.states[0].name = name.into();
            graph.default_state = name.into();
        }).ok_or("missing editable override graph")?;
        let tree = self.tree();
        require(tree.iter().any(|(_, node)| node.name == "AnimState_0" && node.accessible_label.as_deref() == Some(name)), "AOL-U01 graph retains the full state name")?;
        self.frame("long-state-name", tree)
    }

    fn persistence(&mut self, root: &Path) -> Result<(), String> {
        let initial = self.graph()?.clone();
        let owner = self.state.inspected_entity().ok_or("missing Animator owner")?;
        let player = self.app.world.get::<AnimationPlayer2D>(owner).ok_or("missing Animator binding")?.driver.clone();
        self.click("AnimLayerOverride")?;
        self.weight(WEIGHT, "0.25")?;
        let authored = self.graph()?.override_layer_2d.clone().ok_or("missing authored override layer")?;
        let path = root.join("assets/animator-override-layer/Animations/Transition.controller.ron");
        let meta_path = path.with_extension("ron.meta");
        let original = fs::read(&path).map_err(|error| error.to_string())?;
        let meta = fs::read(&meta_path).map_err(|error| error.to_string())?;
        self.click("AnimSaveAssetBtn")?;
        let saved = fs::read_to_string(&path).map_err(|error| error.to_string())?;
        require(!doc::controller_dirty(&self.state) && fs::read(&meta_path).map_err(|error| error.to_string())? == meta, "AOL-U05 save preserves Controller sidecar")?;
        self.frame("saved", self.tree())?;
        self.reopen(root, TRANSITION)?;
        let reopened = self.graph()?;
        let binding = self.state.inspected_entity().and_then(|owner| self.app.world.get::<AnimationPlayer2D>(owner)).ok_or("missing reopened Animator binding")?;
        require(saved.contains("override_layer_2d") && reopened.override_layer_2d.as_ref() == Some(&authored) && reopened.parameters == initial.parameters && binding.driver == player
            && self.history()? == (0, 0) && !self.state.animator2d.layer.override_selected, "AOL-U05 save and reopen layered graph")?;
        self.frame("reopened", self.tree())?;
        self.click("AnimLayerOverride")?;
        self.command("AnimLayerRemove")?;
        require(self.focus() == Some("AnimLayerCancel"), "AOL-U04 confirm defaults to Cancel")?;
        self.frame("remove-confirmation", self.tree())?;
        self.key(KeyCode::Escape, ModifiersState::empty());
        require(self.focus() == Some("AnimLayerRemove") && self.history()? == (0, 0), "AOL-U04 cancel restores focus")?;
        self.command("AnimLayerRemove")?;
        self.command("AnimLayerConfirm")?;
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
        self.reopen(root, TRANSITION)?;
        require(self.graph()?.override_layer_2d.is_none() && self.graph()?.states == initial.states && self.graph()?.transitions == initial.transitions && self.graph()?.default_state == initial.default_state,
            "AOL-U05 removed layer stays absent after reopening")?;
        self.frame("removed-reopened", self.tree())?;
        require(fs::read(meta_path).map_err(|error| error.to_string())? == meta, "AOL-U05 removal preserves Controller sidecar")?;
        fs::write(&path, original).map_err(|error| error.to_string())?;
        self.reopen(root, TRANSITION)
    }

    fn preview_silence(&mut self) -> Result<(), String> {
        self.command(preview::START)?;
        for _ in 0..=5 { self.command(preview::STEP)?; }
        require(preview::dispatched_events(&self.state) == Some(0) && self.history()? == (0, 0) && !doc::controller_dirty(&self.state) && !self.state.scene_dirty,
            "AOL-U06 event-bearing Preview stays silent and clean")?;
        self.frame("preview-events-suppressed", self.tree())?;
        self.command(preview::EXIT)
    }

    fn preview(&mut self) -> Result<(), String> {
        self.command(preview::START)?;
        for (weight, x, slice) in [("0", 10.0, 1), ("0.25", 15.0, 1), ("0.4999", 19.998, 1), ("0.5", 20.0, 3), ("1", 30.0, 3)] {
            self.weight(preview::WEIGHT, weight)?;
            self.command(preview::RESTART)?;
            let (pose, _) = preview::pose(&self.state).ok_or("AOL-U06 preview pose unavailable")?;
            require(pose.writes().iter().any(|write| write.channel.property == TrackProperty2D::AnchoredPosition
                && matches!(write.value, AnimationValue2D::Position(value) if (value[0] - x).abs() < 1e-5))
                && pose.writes().iter().any(|write| write.channel.property == TrackProperty2D::SpriteFrame
                && matches!(&write.value, AnimationValue2D::Sprite(value) if value.slice_id == slice)), format!("AOL-U06 preview truth for weight {weight}"))?;
            self.frame(&format!("preview-weight-{weight}"), self.tree())?;
        }
        self.weight(preview::WEIGHT, "0.25")?;
        self.click("AnimLayerOverride")?;
        let tree = self.tree();
        require(super::labels(&tree).contains(&"Applied Weight 1.0 · F0") && super::labels(&tree).contains(&"Preview Weight pending next step"), "AOL-U06 pending preview weight")?;
        self.frame("preview-pending", tree)?;
        self.command(preview::STEP)?;
        let tree = self.tree();
        require(super::labels(&tree).contains(&"Applied Weight 0.25 · F1"), "AOL-U06 preview Step samples pending weight")?;
        self.frame("preview-stepped", tree)?;
        self.command(preview::EXIT)?;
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
            let tree = self.tree();
            require(super::labels(&tree).contains(&format!("Applied Weight {weight:?} · F{step}").as_str())
                && (step != 5 || super::labels(&tree).contains(&"Muted at weight 0")), format!("AOL-U07 Live Link label F{step}"))?;
            self.frame(&format!("play-f{step}"), tree)?;
        }
        require(self.app.world.resource_mut::<AnimationRuntime2D>().set_override_weight(owner, 1.0), "AOL-U07 paused runtime weight input")?;
        for _ in 0..2 { require(super::labels(&self.tree()).contains(&"Applied Weight 0.5 · F6"), "AOL-U07 refresh is read-only when paused")?; }
        self.state.step_play_frame(&mut self.app);
        let tree = self.tree();
        require(super::labels(&tree).contains(&"Applied Weight 1.0 · F7"), "AOL-U07 Step samples runtime weight")?;
        self.frame("play-paused-step", tree)?;
        self.state.exit_play_mode(&mut self.app);
        self.frame("play-stopped", self.tree())?;
        require(self.graph()?.override_layer_2d.as_ref().is_some_and(|layer| layer.weight == 0.5), "AOL-U07 Stop restores authoring weight")?;
        super::start(*replay, &mut self.state, &mut self.app)?;
        let tree = self.tree();
        require(super::labels(&tree).contains(&"Applied Weight 0.5 · F0"), "AOL-U07 second Play starts with authoring weight")?;
        self.frame("play-restarted", tree)?;
        self.state.exit_play_mode(&mut self.app);
        Ok(())
    }
}
