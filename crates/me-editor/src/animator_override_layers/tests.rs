use super::SLIDER;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, inspector_anim2d as doc, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, anim2d::ControllerRef, controller::OverrideLayer2D};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneName, TransactionLog, animation_2d::{AnimationDriver2D, AnimationPlayer2D, RuntimeAnimationTarget2D}};
use me_ui::{UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const PACK: &str = "assets/sprite-canvas-animation";
const CONTROLLER: &str = "Animations/Animation.controller.ron";
const WEIGHT: &str = "Field_AnimLayerWeight";

struct Replay {
    state: EditorState,
    app: App,
    input: EditorInputController,
    owner: Entity,
    graph: PathBuf,
    project: me_project::StagingDir,
}

impl Replay {
    fn open() -> Self {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scratch = repo.join("tmp/docs-artifacts/task_909a981f");
        fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let pack = project.path().join(PACK);
        for relative in [CONTROLLER, "Animations/Loop.anim2d.ron", "Animations/Alert.anim2d.ron", "Textures/AnimationFrames.png"] {
            let target = pack.join(relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(repo.join(PACK).join(relative), target).unwrap();
            let meta = format!("{relative}.meta");
            fs::copy(repo.join(PACK).join(&meta), pack.join(&meta)).unwrap();
        }
        let graph = pack.join(CONTROLLER);
        let guid = crate::canvas_preview::asset_meta(&graph).unwrap().guid;
        let mut app = App::new();
        app.world.init_resource::<TransactionLog>();
        app.world.init_resource::<me_ui_bridge::CanvasRuntime>();
        let sprite = app.world.spawn(SceneName("Sprite target".into())).id();
        let canvas = app.world.spawn(SceneName("Canvas target".into())).id();
        let mut player = AnimationPlayer2D::default();
        player.driver = AnimationDriver2D::Animator(ControllerRef { guid, path: format!("{PACK}/{CONTROLLER}") });
        player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(sprite)));
        player.set_binding(2, Some(RuntimeAnimationTarget2D::bind(canvas)));
        let owner = app.world.spawn((player, SceneName("Animator fixture".into()))).id();
        let state = Self::load(&project, &app, owner);
        Self { state, app, input: EditorInputController::default(), owner, graph, project }
    }

    fn load(project: &me_project::StagingDir, app: &App, owner: Entity) -> EditorState {
        let mut state = EditorState::for_project(project.path().into(), project.path().join("assets"));
        state.refresh_assets();
        state.selected = Some(owner);
        state.focus_panel = FocusPanel::Animator;
        doc::sync_controller(&mut state, app);
        state
    }

    fn restart_editor(&mut self) { self.state = Self::load(&self.project, &self.app, self.owner); }
    fn command(&mut self, id: &str) { assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn controller(&self) -> &AnimatorController { doc::controller(&self.state, &self.app).unwrap() }
    fn layer(&self) -> &OverrideLayer2D { self.controller().override_layer_2d.as_ref().unwrap() }
    fn depth(&self) -> (usize, usize) { doc::controller_history_lengths(&self.state).unwrap() }
    fn bytes(&self) -> Vec<u8> { fs::read(&self.graph).unwrap() }
    fn assert_scene_clean(&self) {
        let log = self.app.world.resource::<TransactionLog>();
        assert_eq!((log.undo_labels().len(), log.redo_labels().len(), self.state.scene_dirty), (0, 0, false));
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn weight(&mut self, text: &str) {
        self.command(WEIGHT);
        self.state.numeric_draft = text.into();
        self.key(KeyCode::Enter);
    }

    fn undo_or_redo(&mut self, key: KeyCode) { assert!(doc::key(key, true, &mut self.state, &mut self.app)); }

    fn attach_loop_clip(&mut self) {
        self.command("Slot_AnimStateMotion2D");
        let choice = self.state.asset_index.iter().position(|asset| asset.name == "Loop.anim2d.ron").unwrap();
        self.state.close_menus();
        self.command(&format!("Anim2dMotion_Slot_AnimStateMotion2D_{choice}@{}", self.state.asset_index_revision));
    }

    fn ui(&self, width: f32, height: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::animator_panel::build_animator_body(&mut tree, &self.app, &self.state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        if doc::blend::layout(&mut tree, &self.state) { tree.compute_layout(width, height); }
        tree
    }
}

#[test]
fn base_layer_is_locked_and_switching_preserves_the_graph_view() {
    let mut replay = Replay::open();
    let base = replay.controller().clone();
    replay.command("AnimTab_Layers");
    replay.command("AnimLayerBase");
    let ui = replay.ui(381.0, 290.0);
    assert!(ui.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Weight 1"))));
    assert!(!ui.iter().any(|(_, node)| node.name == "AnimLayerRemove" || node.name == WEIGHT));
    assert_eq!(replay.depth(), (0, 0));

    replay.command("AnimState_1");
    replay.state.tools.anim_pan = [37.0, 20.0];
    replay.command("AnimBeginTransBtn");
    assert!(replay.state.tools.anim_pending_src.is_some());
    replay.command("AnimLayerAdd");
    assert_eq!(replay.depth(), (1, 0));
    assert!(replay.state.animator2d.layer.override_selected);
    assert!(replay.state.tools.anim_pending_src.is_none());
    assert_eq!(replay.layer().weight, 0.0);
    assert!(replay.layer().default_state.is_empty() && replay.layer().states.is_empty() && replay.layer().transitions.is_empty());

    replay.command("AnimAddStateBtn");
    assert_eq!(replay.depth(), (2, 0));
    assert_eq!(replay.layer().default_state, replay.layer().states[0].name);
    replay.state.tools.anim_pan = [11.0, 40.0];
    replay.command("AnimLayerBase");
    assert_eq!(replay.state.tools.anim_selected, AnimatorSelection::State(1));
    assert_eq!(replay.state.tools.anim_pan, [37.0, 20.0]);
    replay.command("AnimLayerOverride");
    assert_eq!(replay.state.tools.anim_selected, AnimatorSelection::State(0));
    assert_eq!(replay.state.tools.anim_pan, [11.0, 40.0]);
    assert_eq!(replay.depth(), (2, 0));
    assert_eq!(replay.controller().states, base.states);
    assert_eq!(replay.controller().transitions, base.transitions);
    replay.assert_scene_clean();
}

#[test]
fn layers_tab_reveals_weight_and_preserves_focus_in_narrow_sidebars() {
    let mut replay = Replay::open();
    replay.command("AnimTab_Layers");
    replay.command("AnimLayerAdd");
    for (width, sidebar_width) in [(409.0, 228.0), (381.0, 200.0), (200.0, 200.0)] {
        replay.command("AnimLayerBase");
        replay.key(KeyCode::ArrowDown);
        assert_eq!(replay.state.animator2d.blend.focus(), Some("AnimLayerOverride"));
        assert!(!replay.state.animator2d.layer.override_selected);
        replay.key(KeyCode::Space);
        assert!(replay.state.animator2d.layer.override_selected);
        replay.ui(width, 180.0);
        replay.key(KeyCode::Tab);
        assert_eq!(replay.state.animator2d.blend.focus(), Some(WEIGHT));
        replay.weight("abc");
        let tree = replay.ui(width, 180.0);
        let rect = |name| crate::workspace::find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        let side = rect("AnimatorSidebar");
        assert!((side.width - sidebar_width).abs() < 0.02, "{side:?}");
        for name in ["AnimLayerBase", "AnimLayerOverride", WEIGHT, "AnimLayerWeight::error", SLIDER, "AnimLayerRemove"] {
            let child = rect(name);
            assert!(child.x >= side.x - 0.02 && child.x + child.width <= side.x + side.width + 0.02, "{name}: {child:?} / {side:?}");
        }
        let (_, weight) = tree.iter().find(|(_, node)| node.name == WEIGHT).unwrap();
        assert_eq!(weight.style.border_color, doc::CYAN);
        let error = rect("AnimLayerWeight::error");
        assert!(error.y >= side.y - 0.02 && error.y + error.height <= side.y + side.height + 0.02, "{error:?} / {side:?}");
        replay.key(KeyCode::Escape);
        replay.input.modifiers = ModifiersState::SHIFT;
        replay.key(KeyCode::Tab);
        replay.input.modifiers = ModifiersState::empty();
        assert_eq!(replay.state.animator2d.blend.focus(), Some("AnimLayerOverride"));
        assert_eq!(replay.depth(), (1, 0));
    }
    assert!(crate::workspace::find_rect(&replay.ui(200.0, 180.0), "AnimLayerGraph").is_some());
    replay.command("AnimLayerGraph");
    let graph = replay.ui(200.0, 180.0);
    assert!(crate::workspace::find_rect(&graph, "AnimatorCanvas").is_some());
    assert!(crate::workspace::find_rect(&graph, "AnimatorSidebar").is_none());
    assert_eq!(replay.depth(), (1, 0));
}

#[test]
fn weight_draft_rejects_invalid_input_and_drag_commits_once() {
    let mut replay = Replay::open();
    let original = replay.bytes();
    replay.command("AnimTab_Layers");
    replay.command("AnimLayerAdd");
    for (index, (input, expected)) in [("0.25", 0.25_f32), ("0.4999", 0.4999), ("0.5", 0.5), ("1", 1.0), ("-0", 0.0)].into_iter().enumerate() {
        replay.weight(input);
        assert_eq!(replay.layer().weight.to_bits(), expected.to_bits());
        assert_eq!(replay.depth(), (index + 2, 0));
    }
    replay.weight("0");
    assert_eq!(replay.depth(), (6, 0));
    for invalid in ["-1", "2", "NaN", "Inf", "abc"] {
        replay.weight(invalid);
        assert_eq!(replay.state.numeric_field.as_deref(), Some(WEIGHT));
        assert_eq!(replay.state.numeric_draft, invalid);
        assert_eq!(replay.layer().weight, 0.0);
        assert_eq!(replay.depth(), (6, 0));
        replay.command("AnimSaveAssetBtn");
        assert_eq!(replay.bytes(), original);
        replay.key(KeyCode::Escape);
        assert!(replay.state.numeric_field.is_none());
    }

    let ui = replay.ui(409.0, 370.0);
    let slider = crate::workspace::find_rect(&ui, SLIDER).unwrap();
    let y = slider.y + slider.height * 0.5;
    let x = |weight| slider.x + slider.width * weight;
    assert_eq!(crate::controls_ctx::hover_name(&ui, x(0.22), y), SLIDER);
    replay.input.handle_cursor_moved(x(0.22), y, Some(&ui), &mut replay.state, &mut replay.app);
    replay.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &ui, &mut replay.state, &mut replay.app, None);
    for sample in [0.70, 0.45, 0.75] {
        replay.input.handle_cursor_moved(x(sample), y, Some(&ui), &mut replay.state, &mut replay.app);
        assert_eq!(replay.depth(), (6, 0));
        assert_eq!(replay.layer().weight, 0.0);
    }
    replay.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &ui, &mut replay.state, &mut replay.app, None);
    assert!((replay.layer().weight - 0.75).abs() < 1e-6);
    let committed = replay.layer().weight;
    assert_eq!(replay.depth(), (7, 0));
    replay.undo_or_redo(KeyCode::KeyZ);
    assert_eq!(replay.layer().weight, 0.0);
    assert_eq!(replay.depth(), (6, 1));
    assert_eq!(replay.state.animator2d.blend.focus(), Some(SLIDER));
    replay.undo_or_redo(KeyCode::KeyY);
    assert_eq!(replay.layer().weight, committed);
    assert_eq!(replay.depth(), (7, 0));
    assert_eq!(replay.state.animator2d.blend.focus(), Some(SLIDER));
    replay.assert_scene_clean();
}

#[test]
fn remove_and_reopen_preserve_graph_order_clips_and_player_bindings() {
    let mut replay = Replay::open();
    let base = replay.controller().clone();
    let player = replay.app.world.get::<AnimationPlayer2D>(replay.owner).unwrap().clone();
    let meta_path = me_asset::AssetMeta::sidecar_path(&replay.graph);
    let meta = fs::read(&meta_path).unwrap();
    replay.command("AnimTab_Layers");
    replay.command("AnimLayerAdd");
    replay.command("AnimTab_Params");
    replay.command("AnimAddParam_Bool");
    let shared = replay.controller().parameters.clone();
    assert_eq!(shared.len(), base.parameters.len() + 1);
    replay.command("AnimTab_Layers");
    replay.command("AnimAddStateBtn");
    replay.attach_loop_clip();
    replay.command("AnimAddStateBtn");
    for (from, to) in [(0, 1), (1, 0)] {
        replay.command(&format!("AnimState_{from}"));
        replay.command("AnimBeginTransBtn");
        replay.command(&format!("AnimState_{to}"));
    }
    replay.command("AnimLayerConditionParam");
    replay.key(KeyCode::ArrowUp);
    replay.key(KeyCode::Enter);
    assert_eq!(replay.layer().transitions[1].condition.as_ref().unwrap().param, shared.last().unwrap().name);
    replay.weight("0.5");
    let authored = replay.layer().clone();
    assert_eq!(authored.states[0].motion_2d, base.states[0].motion_2d);
    assert_eq!(authored.transitions.len(), 2);
    for (edge, (from, to)) in authored.transitions.iter().zip([(0, 1), (1, 0)]) {
        assert_eq!(edge.from_state, authored.states[from].name);
        assert_eq!(edge.to_state, authored.states[to].name);
    }
    let (count, _) = replay.depth();
    replay.command("AnimLayerRemove");
    replay.command("AnimLayerCancel");
    assert_eq!(replay.layer(), &authored);
    assert_eq!(replay.depth(), (count, 0));

    replay.command("AnimLayerRemove");
    replay.command("AnimLayerConfirm");
    assert!(replay.controller().override_layer_2d.is_none());
    assert!(!replay.state.animator2d.layer.override_selected);
    assert_eq!(replay.depth(), (count + 1, 0));
    replay.undo_or_redo(KeyCode::KeyZ);
    assert_eq!(replay.layer(), &authored);
    assert!(replay.state.animator2d.layer.override_selected);
    replay.undo_or_redo(KeyCode::KeyY);
    assert!(replay.controller().override_layer_2d.is_none());
    replay.undo_or_redo(KeyCode::KeyZ);
    assert!(doc::controller_dirty(&replay.state));
    replay.command("AnimSaveAssetBtn");
    assert!(!doc::controller_dirty(&replay.state));
    assert!(String::from_utf8(replay.bytes()).unwrap().contains("override_layer_2d"));

    replay.restart_editor();
    assert_eq!(replay.layer(), &authored);
    assert!(!replay.state.animator2d.layer.override_selected);
    assert_eq!(replay.depth(), (0, 0));
    assert_eq!(replay.controller().parameters, shared);
    assert_eq!(replay.app.world.get::<AnimationPlayer2D>(replay.owner).unwrap(), &player);
    replay.command("AnimTab_Layers");
    replay.command("AnimLayerOverride");
    replay.command("AnimLayerRemove");
    replay.command("AnimLayerConfirm");
    replay.command("AnimSaveAssetBtn");
    assert!(!String::from_utf8(replay.bytes()).unwrap().contains("override_layer_2d"));
    assert_eq!(fs::read(meta_path).unwrap(), meta);
    replay.restart_editor();
    assert!(replay.controller().override_layer_2d.is_none());
    assert_eq!(replay.controller().default_state, base.default_state);
    assert_eq!(replay.controller().states, base.states);
    assert_eq!(replay.controller().transitions, base.transitions);
    assert_eq!(replay.controller().parameters, shared);
    replay.assert_scene_clean();
}

#[test]
fn override_transition_parameter_menu_sets_resets_and_clears_only_the_condition() {
    use crate::menu_engine::MenuEntry;
    use me_anim::{AnimatorParamValue, ConditionOp};

    let mut replay = Replay::open();
    replay.command("AnimLayerAdd");
    replay.command("AnimAddStateBtn");
    replay.command("AnimAddStateBtn");
    replay.command("AnimState_0");
    replay.command("AnimBeginTransBtn");
    replay.command("AnimState_1");
    replay.command("AnimAddParam_Float");
    replay.command("AnimAddParam_Bool");
    replay.command("AnimAddParam_Int");
    replay.command("AnimTrans_0");

    let params = &replay.controller().parameters;
    let float_index = params.iter().rposition(|param| matches!(param.value, AnimatorParamValue::Float(_))).unwrap();
    let bool_index = params.iter().rposition(|param| matches!(param.value, AnimatorParamValue::Bool(_))).unwrap();
    let int_index = params.iter().rposition(|param| matches!(param.value, AnimatorParamValue::Int(_))).unwrap();
    let float = params[float_index].clone();
    let boolean = params[bool_index].clone();
    let integer = params[int_index].clone();
    let original_edge = replay.layer().transitions[0].clone();
    assert!(original_edge.has_exit_time);
    let original_meta = fs::read(me_asset::AssetMeta::sidecar_path(&replay.graph)).unwrap();
    let original_asset = replay.bytes();

    let anchor = "AnimLayerConditionParam";
    let choose = |replay: &mut Replay, choice: &str, label: &str, badge: &str| {
        replay.command(anchor);
        assert_eq!(replay.state.canvas_picker.as_deref(), Some(anchor));
        let entries = crate::timeline_2d_actions::pick_entries(&replay.state, &replay.app, anchor).unwrap();
        assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item {
            id, label: name, shortcut, enabled: true, ..
        } if id == choice && name == label && shortcut == badge)), "{choice}");
        replay.state.close_menus();
        replay.command(choice);
    };

    choose(&mut replay, &format!("AnimLayerParameter_{float_index}"), &float.name, float.value.kind_badge());
    let guard = replay.layer().transitions[0].condition.as_ref().unwrap();
    assert_eq!((guard.param.as_str(), guard.op, guard.threshold), (float.name.as_str(), ConditionOp::Greater, 0.0));
    replay.command("AnimLayerConditionOp");
    replay.command("Field_AnimLayerConditionThreshold");
    replay.state.numeric_draft = "0.75".into();
    replay.key(KeyCode::Enter);
    let guard = replay.layer().transitions[0].condition.as_ref().unwrap();
    assert_eq!((guard.op, guard.threshold), (ConditionOp::Less, 0.75));

    choose(&mut replay, &format!("AnimLayerParameter_{int_index}"), &integer.name, integer.value.kind_badge());
    let threshold = "Field_AnimLayerConditionThreshold";
    let before = replay.depth().0;
    replay.command(threshold);
    replay.state.numeric_draft = i32::MIN.to_string();
    replay.key(KeyCode::Enter);
    let stored = replay.layer().transitions[0].clone();
    assert_eq!(stored.condition.as_ref().unwrap().threshold, i32::MIN as f32);
    assert_eq!(replay.depth(), (before + 1, 0));
    let ui = replay.ui(381.0, 500.0);
    assert!(ui.iter().any(|(_, node)| node.name == threshold && node.accessible_label.as_deref() == Some("-2147483648")));
    for invalid in ["1.5", "16777217", "2147483648", "-2147483649"] {
        replay.command(threshold);
        assert_eq!(replay.state.numeric_draft, "-2147483648");
        replay.state.numeric_draft = invalid.into();
        replay.key(KeyCode::Enter);
        assert!(replay.state.animator2d.blend.issue().is_some_and(|(field, _)| field == threshold));
        assert_eq!(replay.layer().transitions, [stored.clone()]);
        assert_eq!(replay.depth(), (before + 1, 0));
    }
    replay.command(threshold);
    replay.key(KeyCode::Enter);
    assert_eq!(replay.depth(), (before + 1, 0));

    choose(&mut replay, &format!("AnimLayerParameter_{bool_index}"), &boolean.name, boolean.value.kind_badge());
    let with_boolean = replay.layer().transitions[0].clone();
    let guard = with_boolean.condition.as_ref().unwrap();
    assert_eq!((guard.param.as_str(), guard.op, guard.threshold), (boolean.name.as_str(), ConditionOp::IfTrue, 0.0));
    choose(&mut replay, "AnimLayerParameterNone", "None", "");
    assert_eq!(replay.layer().transitions, [original_edge.clone()]);
    assert_eq!(replay.bytes(), original_asset);
    replay.undo_or_redo(KeyCode::KeyZ);
    assert_eq!(replay.layer().transitions, [with_boolean]);
    replay.undo_or_redo(KeyCode::KeyY);
    assert_eq!(replay.layer().transitions, [original_edge.clone()]);
    replay.command("AnimTrans_0");

    let current = replay.depth();
    replay.state.is_playing = true;
    assert!(crate::timeline_2d_actions::pick_entries(&replay.state, &replay.app, anchor).is_none());
    handle_unity_command(&format!("AnimLayerParameter_{float_index}"), &mut replay.state, &mut replay.app, None);
    replay.state.is_playing = false;
    replay.command("AnimLayerRemove");
    assert!(crate::timeline_2d_actions::pick_entries(&replay.state, &replay.app, anchor).is_none());
    handle_unity_command(&format!("AnimLayerParameter_{float_index}"), &mut replay.state, &mut replay.app, None);
    replay.command("AnimLayerCancel");
    replay.command("AnimTrans_99");
    assert!(crate::timeline_2d_actions::pick_entries(&replay.state, &replay.app, anchor).is_none());
    replay.command(anchor);
    assert_ne!(replay.state.open_menu, crate::state::OpenMenu::CanvasPicker);
    replay.command("AnimLayerParameterNone");
    replay.command(&format!("AnimLayerParameter_{float_index}"));
    assert_eq!(replay.layer().transitions, [original_edge.clone()]);
    assert_eq!(replay.depth(), current);

    replay.command("AnimSaveAssetBtn");
    replay.restart_editor();
    assert_eq!(replay.layer().transitions, [original_edge]);
    assert_eq!(fs::read(me_asset::AssetMeta::sidecar_path(&replay.graph)).unwrap(), original_meta);
    replay.assert_scene_clean();
}

#[test]
fn hierarchical_animator_int_rule_keeps_the_exact_threshold() {
    let mut replay = Replay::open();
    for command in ["AnimAddParam_Int", "AnimAddParam_Float", "AnimSSMCreate", "AnimSSMAny", "AnimSSMRoute_0", "AnimSSMRule_0"] { replay.command(command); }
    let field = "Input_AnimSSMDraftThreshold";
    let original_edges = replay.controller().sub_state_machine_2d.as_ref().unwrap().edges.clone();
    let depth = replay.depth();
    for input in ["-2147483648", "1.5", "16777217", "2147483648"] {
        replay.command(field);
        replay.state.numeric_draft = input.into();
        replay.key(KeyCode::Enter);
        assert_eq!(replay.depth(), depth);
        assert_eq!(replay.controller().sub_state_machine_2d.as_ref().unwrap().edges, original_edges);
        let ui = replay.ui(381.0, 500.0);
        assert_eq!(ui.iter().any(|(_, node)| node.name == "AnimSSMError"), input != "-2147483648");
    }
    replay.command(field);
    assert_eq!(replay.state.numeric_draft, "-2147483648");
    replay.key(KeyCode::Enter);
    replay.command("AnimSSMCommitLink");
    let graph = replay.controller().sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.edges.len(), original_edges.len() + 1);
    assert_eq!(graph.edges.last().unwrap().condition.as_ref().unwrap().threshold, i32::MIN as f32);
    assert_eq!(replay.depth(), (depth.0 + 1, 0));
    let ui = replay.ui(381.0, 500.0);
    assert!(ui.iter().any(|(_, node)| node.name == "AnimSSMCondition" && matches!(&node.kind, WidgetKind::Label { text, .. } if text.ends_with("-2147483648"))));

    for command in ["AnimSSMAny", "AnimSSMRoute_1", "AnimSSMRule_1", field] { replay.command(command); }
    replay.state.numeric_draft = "0.75".into();
    replay.key(KeyCode::Enter);
    replay.command("AnimSSMCommitLink");
    let graph = replay.controller().sub_state_machine_2d.as_ref().unwrap();
    assert_eq!(graph.edges.last().unwrap().condition.as_ref().unwrap().threshold, 0.75);
    assert_eq!(replay.depth(), (depth.0 + 2, 0));
    replay.assert_scene_clean();
}
