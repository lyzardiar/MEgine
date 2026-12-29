use super::*;
use crate::{inspector_anim2d::blend, keyboard::EditorKeyInput, menu_engine::MenuEntry, tool_state::AnimatorSelection};
use me_anim::{AnimatorParam, AnimatorParamValue, BlendTree3D, anim2d::AnimationEventParam2D as Param};
use winit::keyboard::KeyCode;

struct Replay {
    app: App,
    state: EditorState,
    input: EditorInputController,
    entity: Entity,
    _project: me_project::StagingDir,
}

impl Replay {
    fn new() -> Self {
        let project = stage();
        let path = model(project.path(), "Runner", 1.0);
        let mut document: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut turn = document["animations"][0].clone();
        turn["name"] = serde_json::json!("Turn");
        document["animations"].as_array_mut().unwrap().push(turn);
        std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        let source = ModelSource::from_file(project.path(), &path).unwrap();
        let mut graph = AnimatorController::default();
        let mut idle = AnimatorStateNode::empty("Idle".into(), [0.0; 2]);
        idle.motion = "Move".into();
        graph.states = vec![idle, AnimatorStateNode::empty("Run".into(), [100.0, 0.0])];
        graph.current_state = "Idle".into();
        graph.default_state = "Idle".into();
        graph.parameters = ["Speed", "Strafe", "Turn"].into_iter().map(|name| AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }).collect();
        let mut app = crate::build_editor_app(true);
        let binding = SerializedSkinnedMesh3D { model_path: source.relative, clip_name: "Move".into(), ..Default::default() };
        let entity = app.world.spawn((SkinnedMesh3D::from(&binding), MeshRenderer::default(), graph, SceneName("Runner".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let mut state = EditorState::for_project(project.path().into(), project.path().join("assets"));
        state.select_entity(Some(entity), &app);
        state.sync_after_scene_edit(&mut app);
        state.tools.anim_selected = AnimatorSelection::State(0);
        state.focus_panel = FocusPanel::Animator;
        let mut replay = Self { app, state, entity, input: EditorInputController::default(), _project: project };
        replay.click("Btn_AnimatorSkin3dSidebar");
        replay
    }

    fn graph(&mut self) -> UiTree { self.graph_at(200.0) }

    fn graph_at(&mut self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = animator_panel::build_animator_body(&mut tree, &self.app, &self.state, width, 420.0);
        tree.set_root(root);
        tree.compute_layout(width, 420.0);
        if blend::layout(&mut tree, &self.state) { tree.compute_layout(width, 420.0); }
        if self.state.open_menu != OpenMenu::None {
            crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, width, 420.0);
            tree.compute_layout(width, 420.0);
        }
        tree
    }

    fn click(&mut self, id: &str) {
        if id != "Btn_AnimatorSkin3dSidebar" { blend::set_focus(&mut self.state, id); }
        let tree = self.graph();
        click(&tree, &mut self.input, &mut self.state, &mut self.app, id, 0.5);
    }

    fn command(&mut self, id: &str) {
        assert!(control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn option(&self, label: &str) -> String {
        let (_, entries) = crate::skinning_3d::picker_entries(&self.state, &self.app, 420.0).unwrap();
        entries.into_iter().find_map(|entry| match entry {
            MenuEntry::Item { id, label: text, enabled: true, .. } if text == label => Some(id),
            _ => None,
        }).unwrap_or_else(|| panic!("Missing picker option {label}"))
    }

    fn pick(&mut self, id: &str, label: &str) {
        self.click(id);
        let option = self.option(label);
        let tree = self.graph();
        click(&tree, &mut self.input, &mut self.state, &mut self.app, &option, 0.5);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn field(&mut self, id: &str, value: &str) {
        self.click(id);
        crate::keyboard::handle_ime_commit(&mut self.state, value);
        self.key(KeyCode::Enter);
    }

    fn controller(&self) -> &AnimatorController { self.app.world.get::<AnimatorController>(self.entity).unwrap() }
    fn node(&self) -> &AnimatorStateNode { &self.controller().states[0] }
    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

#[test]
fn skin3d_animator_responsive_panes_keep_graph_and_parameters_reachable() {
    let mut editor = Replay::new();
    {
        let mut controller = editor.app.world.get_mut::<AnimatorController>(editor.entity).unwrap();
        controller.states[0].position = [172.0, 32.0];
        controller.states[1].position = [172.0, 112.0];
        controller.entry_pos = [20.0, 36.0];
        controller.any_state_pos = [20.0, 116.0];
        controller.exit_pos = [20.0, 196.0];
    }
    let toggle = "Btn_AnimatorSkin3dSidebar";
    let history = editor.history();
    for width in [200.0, 320.0, 381.0, 512.0, 513.0, 519.0, 520.0, 640.0, 720.0] {
        editor.state.skin_ui.sidebar = false;
        let graph = editor.graph_at(width);
        for id in ["AnimSaveAssetBtn", "AnimExportCopyBtn", "AnimLiveLinkBtn", "AnimAddStateBtn", "AnimResetViewBtn"] {
            let button = rect(&graph, id);
            assert!(button.x >= 0.0 && button.x + button.width <= width && button.width >= 21.0, "{width} {id} {button:?}");
            assert_eq!(hover_name(&graph, button.x + button.width * 0.5, button.y + button.height * 0.5), id, "{width} {id}");
        }
        if width < 320.0 {
            for (id, label) in [("AnimSaveAssetBtn", "Save As"), ("AnimExportCopyBtn", "Export Copy")] {
                assert!(graph.iter().any(|(_, node)| node.name == id && node.accessible_label.as_deref() == Some(label)));
            }
        }
        if width < 520.0 {
            assert_eq!(rect(&graph, "AnimatorCanvas").width, width);
            assert!(find_rect(&graph, "AnimatorSidebar").is_none());
            click(&graph, &mut editor.input, &mut editor.state, &mut editor.app, toggle, 0.5);
        } else {
            assert!(find_rect(&graph, toggle).is_none());
            assert!(find_rect(&graph, "AnimTab_Layers").is_some());
        }
        let graph = editor.graph_at(width);
        let side = rect(&graph, "AnimatorSidebar");
        let field = rect(&graph, "Input_AnimGraphName_0");
        let cursor = [side.x + side.width * 0.5, side.y + side.height * 0.5];
        let lines = (cursor[1] - field.y - field.height * 0.5) / 66.0;
        crate::controls_ctx::route_wheel_scroll(cursor, winit::event::MouseScrollDelta::LineDelta(0.0, lines), Some(&graph), &mut editor.state, &mut editor.app);
        let graph = editor.graph_at(width);
        let field = rect(&graph, "Input_AnimGraphName_0");
        assert!(field.x >= side.x && field.x + field.width <= side.x + side.width && field.y >= side.y && field.y + field.height <= side.y + side.height, "{width} {field:?} {side:?}");
        assert_eq!(hover_name(&graph, field.x + field.width * 0.5, field.y + field.height * 0.5), "Input_AnimGraphName_0", "{width} {field:?}");
        if width < 513.0 {
            assert_eq!((side.x, side.width), (0.0, width));
            assert!(find_rect(&graph, "AnimatorCanvas").is_none());
        } else {
            let canvas = rect(&graph, "AnimatorCanvas");
            assert_eq!(canvas.x, side.x + side.width + 1.0);
            assert_eq!(canvas.x + canvas.width, width);
            assert!(canvas.width >= 312.0);
            if width == 720.0 { assert_eq!(side.width, 228.0); }
            for id in ["AnimNode_Entry::box", "AnimNode_Any::box", "AnimNode_Exit::box", "AnimState_0", "AnimState_1"] {
                let node = rect(&graph, id);
                assert!(node.x >= canvas.x && node.x + node.width <= canvas.x + canvas.width, "{width} {id} {node:?}");
                assert!(node.y >= canvas.y && node.y + node.height <= canvas.y + canvas.height, "{width} {id} {node:?}");
                let hit = graph.hit_test(node.x + node.width * 0.5, node.y + node.height * 0.5).and_then(|id| graph.get(id)).unwrap();
                assert!(hit.name.starts_with(id.trim_end_matches("::box")), "{width} {id} {}", hit.name);
            }
            click(&graph, &mut editor.input, &mut editor.state, &mut editor.app, "AnimState_1", 0.5);
            assert_eq!(editor.state.tools.anim_selected, AnimatorSelection::State(1));
        }
        if width < 520.0 {
            click(&graph, &mut editor.input, &mut editor.state, &mut editor.app, toggle, 0.5);
            let graph = editor.graph_at(width);
            assert_eq!(rect(&graph, "AnimatorCanvas").width, width);
            assert!(find_rect(&graph, "AnimatorSidebar").is_none());
        }
    }
    assert_eq!(editor.history(), history);
}

#[test]
fn skin3d_animator_authoring_replays_blend_trees_and_undo_in_narrow_sidebar() {
    let mut editor = Replay::new();
    editor.graph();
    for _ in 0..4 { editor.key(KeyCode::Tab); }
    assert_eq!(editor.state.animator2d.blend.focus(), Some("Pick_Anim3dMode"));
    editor.graph();
    editor.key(KeyCode::Enter);
    let linear = editor.option("1D Blend Tree");
    assert!(find_rect(&editor.graph(), &linear).is_some());
    editor.key(KeyCode::Home);
    editor.key(KeyCode::ArrowDown);
    assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some(linear.as_str()));
    editor.key(KeyCode::Enter);
    assert!(editor.state.scene_dirty);
    assert!(editor.graph_at(520.0).iter().any(|(_, node)| node.name == "AnimState_0::m" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "1D Blend Tree")));
    editor.field("Input_Anim3dPeriod", "2.25");
    editor.pick("Pick_Anim3dParamX", "Turn");
    editor.click("Btn_Anim3dAdd");
    editor.pick("Pick_Anim3dClip_2", "Turn");
    editor.field("Input_Anim3dThreshold_2", "-1.5");
    let Some(BlendTree3D::Linear(tree)) = editor.node().blend_tree_3d.as_deref() else { panic!("missing linear tree") };
    assert_eq!(editor.node().duration, 2.25);
    assert_eq!(tree.parameter, "Turn");
    assert_eq!((tree.children[0].threshold, tree.children[0].clip.as_str()), (-1.5, "Turn"));
    let inspector = reveal(&mut editor.app, &mut editor.state, "Slider_Skin3dTime", 200.0, 640.0);
    assert!(inspector.iter().any(|(_, node)| node.name == "Slider_Skin3dTime::value" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "0.00s / 2.25s")));
    click(&inspector, &mut editor.input, &mut editor.state, &mut editor.app, "Slider_Skin3dTime", 0.75);
    let sampler = editor.app.world.get::<AnimatorStateMachine>(editor.entity).unwrap();
    assert!((sampler.current_time - 1.6875).abs() < 1e-4);
    assert_eq!(sampler.effective_duration(), 2.25);
    let pose = editor.app.world.get::<SkinMatrices>(editor.entity).unwrap();
    assert!((pose.palette[0].cols[3][0] - 0.75).abs() < 1e-4);
    let history = editor.history();
    editor.field("Input_Anim3dThreshold_2", "0");
    assert_eq!(editor.history(), history);
    editor.click("Btn_Anim3dRemove_1");
    assert!(matches!(editor.node().blend_tree_3d.as_deref(), Some(BlendTree3D::Linear(tree)) if tree.children.len() == 2));

    editor.pick("Pick_Anim3dMode", "2D Directional Blend Tree");
    editor.pick("Pick_Anim3dParamY", "Turn");
    editor.pick("Pick_Anim3dCenter", "Turn");
    editor.click("Btn_Anim3dAdd");
    editor.field("Input_Anim3dDirection_1", "-1, 0");
    let Some(BlendTree3D::Directional(tree)) = editor.node().blend_tree_3d.as_deref() else { panic!("missing directional tree") };
    assert_eq!((&*tree.parameter_x, &*tree.parameter_y), ("Speed", "Turn"));
    assert_eq!(tree.center.as_deref(), Some("Turn"));
    assert!(tree.directions.iter().any(|row| row.x == -1.0 && row.y == 0.0));
    editor.click("Btn_Anim3dClearCenter");
    assert!(matches!(editor.node().blend_tree_3d.as_deref(), Some(BlendTree3D::Directional(tree)) if tree.center.is_none()));
    editor.click("Btn_Anim3dRemove_1");

    let prior = editor.node().clone();
    editor.pick("Pick_Anim3dMode", "Single Clip");
    assert!(editor.node().blend_tree_3d.is_none());
    assert_eq!(editor.node().motion, "Move");
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.node(), &prior);
    editor.state.redo(&mut editor.app).unwrap();
    assert!(editor.node().blend_tree_3d.is_none());
}

#[test]
fn skin3d_animator_authoring_orders_typed_events_and_rejects_stale_targets() {
    let mut editor = Replay::new();
    editor.click("Btn_Anim3dAddEvent");
    editor.field("Input_Anim3dEventFunction", "onContact");
    editor.pick("Pick_Anim3dEventType", "Int");
    editor.field("Input_Anim3dEventValue", "-17");
    editor.field("Input_Anim3dEventTick", "1000");
    editor.click("Btn_Anim3dAddEvent");
    editor.field("Input_Anim3dEventFunction", "onTurn");
    editor.pick("Pick_Anim3dEventType", "String");
    editor.field("Input_Anim3dEventValue", " 左 ");
    editor.field("Input_Anim3dEventTick", "500");
    let events = &editor.node().events_3d;
    assert_eq!((events[0].tick, events[0].slot, &events[0].param), (500, 0, &Param::String(" 左 ".into())));
    assert_eq!((events[1].tick, events[1].slot, &events[1].param), (1000, 0, &Param::Int(-17)));
    let history = editor.history();
    editor.field("Input_Anim3dEventFunction", "invalid function");
    editor.field("Input_Anim3dEventTick", "1001");
    assert_eq!(editor.history(), history);
    editor.field("Input_Anim3dEventTick", "1000");
    assert_eq!(editor.node().events_3d.iter().map(|e| e.function.as_str()).collect::<Vec<_>>(), ["onTurn", "onContact"]);
    editor.pick("Pick_Anim3dEvent", "1000 · onContact");
    editor.click("Btn_Anim3dRemoveEvent");
    assert_eq!(editor.node().events_3d.len(), 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.node().events_3d.len(), 2);

    editor.click("Pick_Anim3dMode");
    let stale = editor.option("1D Blend Tree");
    let history = editor.history();
    editor.state.tools.anim_selected = AnimatorSelection::State(1);
    editor.command(&stale);
    assert_eq!(editor.history(), history);
    assert!(editor.controller().states.iter().all(|state| state.blend_tree_3d.is_none()));
    editor.state.tools.anim_selected = AnimatorSelection::State(0);
    editor.click("Pick_Anim3dMode");
    let stale = editor.option("1D Blend Tree");
    editor.app.world.get_mut::<SkinnedMesh3D>(editor.entity).unwrap().skin_index = 1;
    editor.command(&stale);
    assert_eq!(editor.history(), history);
    assert!(editor.node().blend_tree_3d.is_none());
    editor.app.world.get_mut::<SkinnedMesh3D>(editor.entity).unwrap().skin_index = 0;
    editor.click("Input_Anim3dEventFunction");
    editor.state.tools.anim_selected = AnimatorSelection::State(1);
    editor.state.numeric_draft = "onStale".into();
    crate::inspector_2d_actions::commit_field(&mut editor.state, &mut editor.app);
    assert_eq!(editor.history(), history);
}

#[test]
fn skin3d_animator_authoring_protects_blend_parameter_references() {
    let mut editor = Replay::new();
    editor.pick("Pick_Anim3dMode", "2D Directional Blend Tree");
    editor.field("Input_AnimGraphName_1", "Vertical");
    assert!(matches!(editor.node().blend_tree_3d.as_deref(), Some(BlendTree3D::Directional(tree)) if tree.parameter_y == "Vertical"));
    let history = editor.history();
    editor.click("AnimGraphRemove_1");
    editor.pick("Pick_Anim3dParamType_1", "Int");
    assert_eq!(editor.history(), history);
    assert_eq!(editor.controller().parameters[1].value, AnimatorParamValue::Float(0.0));
    editor.pick("Pick_Anim3dParamType_2", "Int");
    assert_eq!(editor.controller().parameters[2].value, AnimatorParamValue::Int(0));
    editor.state.locked_entities.insert(editor.entity.to_bits());
    editor.command("Btn_Anim3dAddEvent");
    assert!(editor.node().events_3d.is_empty());
}
