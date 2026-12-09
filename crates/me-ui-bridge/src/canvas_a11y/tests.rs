use super::*;
use super::replay::{CanvasA11yReplay, CanvasA11yReplayOutcome, CanvasA11yReplayReport};
use crate::{CanvasImeEvent, CanvasKeySample, CanvasMaskAssets, CanvasNavInput, CanvasSprite, CanvasView, CanvasViewport, PointerAction};
use crate::canvas_replay::{CanvasEvent, parse_a11y_event_script, parse_event_script};
use accesskit::{Rect, Role, Toggled, TreeInfo};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex};
use me_gpu::QuadFilter;
use me_platform::{KeyCode, Modifiers, MouseButton::Left};
use me_scene::{
    BoolValueBinding, CanvasGroup, CanvasScaleMode, CanvasScaler, FloatValueBinding, InputContentType, InputLineType, NavigationMode,
    RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName, SliderDirection, UiButton, UiCanvas,
    UiImage, UiInputField, UiMask, UiNavigation, UiSlider, UiText, UiToggle, UiToggleGroup,
};
use std::path::Path;

mod scrollbar;
mod pointer_release;

const LIVE: CanvasA11yHostState = CanvasA11yHostState::OPERABLE;

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y],
        size_delta: [w, h], ..Default::default() }
}

fn canvas(world: &mut World, sorting_order: i32) -> Entity {
    world.spawn((UiCanvas { sorting_order, ..Default::default() }, CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

fn label(world: &mut World, parent: Entity, order: u32, text: &str, alpha: f32) -> Entity {
    world.spawn((ParentEntity(parent), SiblingIndex(order), rect(0.0, 0.0, 100.0, 20.0),
        UiText { text: text.into(), color: [1.0, 1.0, 1.0, alpha], ..Default::default() })).id()
}

struct Fixture {
    world: World,
    runtime: CanvasRuntime,
    a11y: CanvasA11y,
    canvas: Entity,
    container: Entity,
    button: Entity,
    toggle: Entity,
    slider: Entity,
    input: Entity,
    view: CanvasView,
}

impl Fixture {
    fn new() -> Self {
        let mut world = World::new();
        let canvas = canvas(&mut world, 1);
        let container = world.spawn((ParentEntity(canvas), rect(40.0, 40.0, 280.0, 184.0), RectMask2D::default())).id();
        let button = world.spawn((ParentEntity(container), SiblingIndex(0), rect(16.0, 16.0, 100.0, 32.0), UiButton::default(), UiImage::default(),
            UiText { text: "开始".into(), ..Default::default() })).id();
        label(&mut world, button, 0, "备用名称", 1.0);
        let toggle = world.spawn((ParentEntity(container), SiblingIndex(1), rect(16.0, 64.0, 100.0, 32.0), UiToggle::default(), UiImage::default())).id();
        label(&mut world, toggle, 4, "备用名称", 1.0);
        label(&mut world, toggle, 0, "隐藏名称", 0.0);
        label(&mut world, toggle, 2, "音乐", 1.0);
        let slider = world.spawn((ParentEntity(container), SiblingIndex(2), rect(16.0, 112.0, 160.0, 32.0), UiSlider {
            value: 4.0, min_value: 0.0, max_value: 10.0, step_size: 2.0, direction: SliderDirection::RightToLeft, whole_numbers: true,
            on_value_changed: FloatValueBinding::SyncText { target_name: "SliderValue".into(), prefix: String::new(), decimals: 0 },
            ..Default::default()
        })).id();
        let value_label = label(&mut world, slider, 0, "4", 1.0);
        world.entity_mut(value_label).insert(SceneName("SliderValue".into()));
        label(&mut world, slider, 1, "音量", 1.0);
        let input = world.spawn((ParentEntity(container), SiblingIndex(3), rect(16.0, 160.0, 160.0, 32.0), UiInputField {
            text: "小雨".into(), character_limit: 2, ..Default::default()
        })).id();
        let body = label(&mut world, input, 0, "文本绑定", 1.0);
        let placeholder = label(&mut world, input, 1, "占位绑定", 1.0);
        label(&mut world, input, 2, "昵称", 1.0);
        let mut field = world.get_mut::<UiInputField>(input).unwrap();
        field.text_entity = Binding::bind(body);
        field.placeholder_entity = Binding::bind(placeholder);
        world.get_mut::<UiCanvas>(canvas).unwrap().first_selected = Binding::bind(button);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        let a11y = CanvasA11y::default();
        let view = CanvasView::new(2, CanvasViewport::from_target(640, 360, 1.0), None);
        let mut fixture = Self { world, runtime, a11y, canvas, container, button, toggle, slider, input, view };
        fixture.layout();
        fixture.sync(LIVE);
        fixture
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, self.view); }

    fn sync(&mut self, state: CanvasA11yHostState) -> &CanvasA11ySnapshot { self.a11y.sync(&self.runtime, &self.world, state) }

    fn node(&self, name: &str) -> (NodeId, &Node) { self.find(name).unwrap() }

    fn find(&self, name: &str) -> Option<(NodeId, &Node)> {
        self.a11y.snapshot().nodes.iter().find(|(_, node)| node.label() == Some(name)).map(|(id, node)| (*id, node))
    }

    fn prepare(&self, id: u64, name: &str, action: Action, data: Option<ActionData>) -> Result<CanvasA11yRequest, CanvasA11yPrepareError> {
        self.a11y.gate().prepare(id, ActionRequest { action, target_tree: TreeId::ROOT, target_node: self.node(name).0, data })
    }

    fn dispatch(&mut self, request: CanvasA11yRequest) -> CanvasA11yDispatch { self.a11y.dispatch(&mut self.runtime, &mut self.world, request) }

    fn run(&mut self, id: u64, name: &str, action: Action, data: Option<ActionData>) -> CanvasA11yDispatch {
        self.sync(LIVE);
        let request = self.prepare(id, name, action, data).unwrap();
        self.dispatch(request)
    }

    fn nav(&mut self, input: CanvasNavInput) { self.runtime.route_nav_input(&mut self.world, &input); }

    fn replay(&mut self, replay: &mut CanvasA11yReplay, script: &str) -> Vec<CanvasA11yReplayReport> {
        parse_a11y_event_script(script, Path::new("fixture.ron")).unwrap().into_iter().map(|frame| {
            let mut input = CanvasNavInput::default();
            for event in frame.input {
                match event {
                    CanvasEvent::Key { key, phase: crate::canvas_replay::KeyPhase::Tap, .. } => {
                        input.keys_just_pressed.push(key);
                        input.keys_just_released.push(key);
                    }
                    _ => panic!("unexpected fixture input"),
                }
            }
            self.runtime.route_nav_input_with_a11y(&mut self.world, &input, |runtime, world, _| {
                replay.apply(&mut self.a11y, runtime, world, LIVE, frame.accessibility);
            });
            let snapshot = self.a11y.sync(&self.runtime, &self.world, LIVE);
            replay.finish_frame(snapshot, &self.runtime)
        }).collect()
    }
}

fn num(value: f64) -> Option<ActionData> { Some(ActionData::NumericValue(value)) }
fn text(value: &str) -> Option<ActionData> { Some(ActionData::Value(value.into())) }

fn assert_bounds(actual: Rect, expected: Rect) {
    for (actual, expected) in [actual.x0, actual.y0, actual.x1, actual.y1].into_iter().zip([expected.x0, expected.y0, expected.x1, expected.y1]) {
        assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
    }
}

#[test]
fn a11y_tree_order_names_roles_bounds_and_host_composition() {
    let mut f = Fixture::new();
    let nodes = &f.a11y.snapshot().nodes;
    let expected = [
        ("开始", Role::Button, Rect::new(56.0, 56.0, 156.0, 88.0)),
        ("音乐", Role::CheckBox, Rect::new(56.0, 104.0, 156.0, 136.0)),
        ("音量", Role::Slider, Rect::new(56.0, 152.0, 216.0, 184.0)),
        ("昵称", Role::TextInput, Rect::new(56.0, 200.0, 216.0, 224.0)),
    ];
    assert_eq!(nodes.len(), expected.len());
    for ((_, node), (label, role, bounds)) in nodes.iter().zip(expected) {
        assert_eq!((node.label(), node.role()), (Some(label), role));
        assert_bounds(node.bounds().unwrap(), bounds);
    }
    assert_eq!(nodes[1].1.toggled(), Some(Toggled::False));
    assert_eq!((nodes[2].1.min_numeric_value(), nodes[2].1.max_numeric_value(), nodes[2].1.numeric_value_step(), nodes[2].1.numeric_value()),
        (Some(0.0), Some(10.0), Some(2.0), Some(4.0)));
    assert_eq!(nodes[3].1.value(), Some("小雨"));
    assert_eq!(f.a11y.snapshot().focus, Some(nodes[0].0));
    let start = nodes[0].0;
    let root = NodeId(1);
    let host_child = NodeId(2);
    let mut parent = Node::new(Role::Window);
    parent.set_children(vec![host_child]);
    let mut host = TreeUpdate { nodes: vec![(root, parent), (host_child, Node::new(Role::Label))],
        tree: Some(TreeInfo::new(root)), tree_id: TreeId::ROOT, focus: host_child };
    assert!(f.a11y.snapshot().attach_to(&mut host, root));
    assert_eq!(host.focus, start);
    assert_eq!(host.nodes[0].1.children(), [host_child, nodes[0].0, nodes[1].0, nodes[2].0, nodes[3].0]);
    f.sync(CanvasA11yHostState::Withdrawn).attach_to(&mut host, root);
    assert_eq!(host.focus, root);
    assert_eq!(host.nodes[0].1.children(), [host_child]);
    assert_eq!(host.nodes.len(), 2);

    let upper = canvas(&mut f.world, 2);
    f.world.spawn((ParentEntity(upper), rect(300.0, 210.0, 50.0, 25.0), UiButton::default(), SceneName("Upper".into())));
    let original = f.view.viewport;
    f.view.viewport = CanvasViewport { dpi_scale: 1.5, window_slot: me_ui::UiRect { x: 20.0, y: 30.0, ..original.window_slot }, ..original };
    f.layout();
    let top = f.sync(LIVE);
    assert_eq!(top.nodes[0].1.label(), Some("Upper"));
    let current = f.node("开始");
    assert_ne!(current.0, start);
    let shifted_start = current.0;
    assert_bounds(current.1.bounds().unwrap(), Rect::new(104.0, 114.0, 254.0, 162.0));
    f.view.viewport = original;
    f.layout();
    f.sync(LIVE);
    assert_eq!(f.node("开始").0, shifted_start);
}

#[test]
fn a11y_replay_cross_frame_confirm_dedup_and_payload_free_counts() {
    let mut f = Fixture::new();
    let mut replay = CanvasA11yReplay::default();
    let reports = f.replay(&mut replay, r#"[
        A11y(Queue(1, Label("开始"), Click)),
        Frame([Key(Enter), A11y(Dispatch)]),
        Frame([A11y(Resubmit(1)), A11y(Dispatch), A11y(Queue(1, Index(0), Click))]),
        Frame([A11y(Queue(2, Id(1), Click)), A11y(Dispatch)]),
        Frame([A11y(Queue(3, Label("音乐"), Click)), A11y(Dispatch)]),
        Frame([A11y(Queue(4, Label("音乐"), Click)), A11y(Dispatch)]),
    ]"#);
    use CanvasA11yDispatch::*;
    use CanvasA11yReplayOutcome::*;
    assert_eq!(reports.iter().map(|frame| frame.events.clicks).collect::<Vec<_>>(), [0, 1, 1, 2, 2, 2]);
    assert_eq!(reports[1].receipts[0].outcome, Dispatched(NoChange));
    assert_eq!(reports[2].receipts.iter().map(|receipt| receipt.outcome).collect::<Vec<_>>(),
        [Requeued, Dispatched(Duplicate), Rejected(CanvasA11yPrepareError::Duplicate)]);
    assert_eq!((reports[4].nodes[1].toggled, reports[5].nodes[1].toggled), (Some(true), Some(false)));
    assert_eq!(reports[5].events.toggle_value_changes, 2);
    assert_eq!(parse_event_script("[Key(Enter)]", Path::new("old.ron")).unwrap().len(), 1);
    assert!(parse_event_script("[A11y(Dispatch)]", Path::new("old.ron")).is_err());
}

#[test]
fn a11y_confirm_clears_latch_and_only_deduplicates_the_same_control() {
    use CanvasA11yDispatch::*;
    let mut f = Fixture::new();
    f.nav(CanvasNavInput { keys_just_pressed: vec![KeyCode::Space], ..Default::default() });
    assert!(f.runtime.nav.submit.is_some());
    assert_eq!(f.run(1, "开始", Action::Click, None), Applied);
    assert!(f.runtime.nav.submit.is_none());
    assert_eq!(f.run(2, "音乐", Action::Click, None), Applied);
    assert_eq!(f.run(3, "音乐", Action::Click, None), NoChange);
    f.nav(CanvasNavInput { keys_just_released: vec![KeyCode::Space], ..Default::default() });
    assert_eq!(f.runtime.click_count(f.button), 1);

    f.runtime.handle_pointer(&mut f.world, Some([70.0, 70.0]), PointerAction::Press(Left));
    assert!(f.runtime.handle_pointer(&mut f.world, Some([70.0, 70.0]), PointerAction::Release(Left)).is_some());
    assert_eq!(f.run(4, "开始", Action::Click, None), NoChange);
    f.nav(CanvasNavInput::default());
    assert_eq!(f.run(5, "开始", Action::Click, None), Applied);
    f.runtime.handle_pointer(&mut f.world, Some([70.0, 70.0]), PointerAction::Press(Left));
    assert!(f.runtime.handle_pointer(&mut f.world, Some([70.0, 70.0]), PointerAction::Release(Left)).is_none());
    f.nav(CanvasNavInput::default());
    assert_eq!(f.runtime.click_count(f.button), 3);

    let group = f.world.spawn((ParentEntity(f.canvas), UiToggleGroup::default())).id();
    let alternate = f.world.spawn((ParentEntity(f.container), rect(140.0, 64.0, 90.0, 32.0), SceneName("备选".into()), UiToggle {
        group: Binding::bind(group), on_value_changed: BoolValueBinding::SyncText { target_name: "State".into(), on_text: "on".into(), off_text: "off".into() },
        ..Default::default()
    })).id();
    f.world.get_mut::<UiToggle>(f.toggle).unwrap().group = Binding::bind(group);
    f.layout();
    assert_eq!(f.run(6, "音乐", Action::Click, None), NoChange);
    assert_eq!(f.runtime.standard.slider_and_toggle_counts(), (0, 1));
    assert_eq!(f.run(7, "备选", Action::Click, None), Applied);
    assert!(!f.world.get::<UiToggle>(f.toggle).unwrap().is_on);
    assert!(f.world.get::<UiToggle>(alternate).unwrap().is_on);
    assert_eq!(f.runtime.standard.slider_and_toggle_counts(), (0, 3));
}

#[test]
fn a11y_slider_reuses_clamping_and_frame_coalescing() {
    use CanvasA11yDispatch::*;
    let mut f = Fixture::new();
    for (index, action, data, expected) in [
        (1, Action::Increment, None, 6.0),
        (2, Action::Decrement, None, 4.0),
        (3, Action::SetValue, num(99.0), 10.0),
    ] {
        assert_eq!(f.run(index, "音量", action, data), Applied);
        f.nav(CanvasNavInput::default());
        assert_eq!(f.world.get::<UiSlider>(f.slider).unwrap().value, expected);
        assert_eq!(f.runtime.standard.slider_and_toggle_counts(), (index, 0));
    }
    assert_eq!(f.run(4, "音量", Action::Increment, None), NoChange);
    assert_eq!(f.run(5, "音量", Action::SetValue, num(10.0)), NoChange);
    assert!(matches!(f.prepare(6, "音量", Action::SetValue, num(f64::NAN)), Err(CanvasA11yPrepareError::InvalidData)));
    assert_eq!(f.run(7, "音量", Action::SetValue, num(1.1)), Applied);
    assert_eq!(f.run(8, "音量", Action::Increment, None), Applied);
    f.nav(CanvasNavInput::default());
    assert_eq!(f.world.get::<UiSlider>(f.slider).unwrap().value, 3.0);
    assert_eq!(f.runtime.standard.slider_and_toggle_counts(), (4, 0));
}

#[test]
fn a11y_text_uses_editor_state_machine_and_never_publishes_password_data() {
    use CanvasA11yDispatch::*;
    let mut f = Fixture::new();
    assert_eq!(f.run(1, "昵称", Action::Focus, None), Applied);
    assert_eq!(f.runtime.focus_state(), crate::CanvasFocusState::Selected);
    assert_eq!(f.run(2, "昵称", Action::Click, None), Applied);
    assert_eq!(f.runtime.inputs.callback_counts(), (0, 0));
    assert_eq!(f.runtime.focus_state(), crate::CanvasFocusState::Editing);
    assert_eq!(f.run(3, "昵称", Action::SetValue, text("阿青花")), Applied);
    assert_eq!(f.world.get::<UiInputField>(f.input).unwrap().text, "阿青");
    let queued = f.prepare(4, "昵称", Action::SetValue, text("未提交")).unwrap();
    f.runtime.route_ime(&mut f.world, CanvasImeEvent::Preedit("临时", None), 1);
    assert_eq!(f.dispatch(queued), Blocked);
    f.sync(LIVE);
    assert_eq!(f.node("昵称").1.value(), Some("阿青"));
    assert!(matches!(f.prepare(5, "昵称", Action::Click, None), Err(CanvasA11yPrepareError::Blocked)));
    f.runtime.route_ime(&mut f.world, CanvasImeEvent::Disabled, 2);
    assert_eq!(f.run(6, "昵称", Action::Click, None), Applied);
    assert_eq!(f.runtime.inputs.callback_counts(), (1, 1));
    assert_eq!(f.run(7, "昵称", Action::SetValue, text("")), Applied);

    let mut field = f.world.get_mut::<UiInputField>(f.input).unwrap();
    field.read_only = true;
    field.text = "只读值".into();
    field.line_type = InputLineType::MultiLineSubmit;
    f.layout();
    f.sync(LIVE);
    assert_eq!(f.node("昵称").1.role(), Role::MultilineTextInput);
    assert!(f.node("昵称").1.is_read_only());
    assert_eq!(f.node("昵称").1.value(), Some("只读值"));
    assert!(matches!(f.prepare(8, "昵称", Action::SetValue, text("写")), Err(CanvasA11yPrepareError::Unsupported)));

    let password = f.world.spawn((ParentEntity(f.canvas), rect(355.0, 200.0, 120.0, 32.0), SceneName("private-name".into()), UiInputField {
        content_type: InputContentType::Password, text: "raw-secret-a".into(), ..Default::default()
    })).id();
    let body = label(&mut f.world, password, 0, "raw-secret-a", 1.0);
    f.world.get_mut::<UiInputField>(password).unwrap().text_entity = Binding::bind(body);
    f.layout();
    assert_eq!(f.run(9, "密码", Action::Focus, None), Applied);
    assert_eq!(f.run(10, "密码", Action::Click, None), Applied);
    f.runtime.route_key(&mut f.world, CanvasKeySample { key: KeyCode::A, modifiers: Modifiers { ctrl: true, ..Default::default() }, time: 2 }, None);
    f.runtime.route_ime(&mut f.world, CanvasImeEvent::Preedit("secret-preedit", None), 3);
    f.layout();
    f.sync(LIVE);
    let mut replay = CanvasA11yReplay::default();
    let before = replay.finish_frame(f.a11y.snapshot(), &f.runtime);
    let password_node = f.node("密码").1;
    assert_eq!(password_node.role(), Role::PasswordInput);
    assert!(password_node.value().is_none() && password_node.text_selection().is_none());
    let mut field = f.world.get_mut::<UiInputField>(password).unwrap();
    field.text = "longer-raw-secret-b".into();
    f.layout();
    f.sync(LIVE);
    let after = replay.finish_frame(f.a11y.snapshot(), &f.runtime);
    assert_eq!(before, after);
    let bytes = serde_json::to_string(&after).unwrap();
    let tree = format!("{:?}", f.a11y.snapshot());
    for denied in ["raw-secret", "secret-preedit", "private-name", "••", "**", "\"value\":\"longer"] {
        assert!(!bytes.contains(denied) && !tree.contains(denied));
    }
    assert!(matches!(f.prepare(11, "密码", Action::SetValue, text("password-request")), Err(CanvasA11yPrepareError::Unsupported)));
    assert_eq!(f.runtime.inputs.callback_counts(), (2, 1));
}

#[test]
fn a11y_clipping_modal_disabling_focus_recovery_and_lifecycle() {
    use CanvasA11yDispatch::*;
    let mut f = Fixture::new();
    let original_toggle = f.node("音乐").0;
    assert_eq!(f.run(1, "音乐", Action::Focus, None), Applied);
    let queued = f.prepare(2, "音乐", Action::Click, None).unwrap();
    f.world.get_mut::<UiToggle>(f.toggle).unwrap().interactable = false;
    f.layout();
    f.sync(LIVE);
    assert_eq!(f.runtime.focused_entity(), Some(f.slider));
    assert_eq!(f.a11y.snapshot().focus, Some(f.node("音量").0));
    assert_eq!(f.node("音乐").0, original_toggle);
    assert!(f.node("音乐").1.is_disabled() && !f.node("音乐").1.supports_action(Action::Focus));
    assert_eq!(f.dispatch(queued), Stale);

    f.world.get_mut::<UiToggle>(f.toggle).unwrap().interactable = true;
    f.world.entity_mut(f.toggle).insert(UiNavigation { mode: NavigationMode::None, ..Default::default() });
    f.sync(LIVE);
    assert!(!f.node("音乐").1.is_disabled() && !f.node("音乐").1.supports_action(Action::Click));
    f.world.entity_mut(f.toggle).remove::<UiNavigation>();
    f.layout();
    f.sync(LIVE);
    let before_hidden = f.prepare(5, "音乐", Action::Click, None).unwrap();
    f.world.entity_mut(f.toggle).insert(CanvasGroup { alpha: 0.0, ..Default::default() });
    f.layout();
    f.sync(LIVE);
    assert!(f.find("音乐").is_none());
    f.world.entity_mut(f.toggle).remove::<CanvasGroup>();
    f.layout();
    f.sync(LIVE);
    assert_eq!(f.node("音乐").0, original_toggle);
    assert_eq!(f.dispatch(before_hidden), Stale);
    assert!(!f.world.get::<UiToggle>(f.toggle).unwrap().is_on);

    assert_eq!(f.run(3, "昵称", Action::Click, None), Applied);
    f.runtime.route_ime(&mut f.world, CanvasImeEvent::Preedit("preedit", None), 1);
    f.world.get_mut::<RectTransform>(f.input).unwrap().anchored_position[1] = -230.0;
    f.layout();
    f.sync(LIVE);
    assert!(f.find("昵称").is_none());
    assert!(!f.runtime.input_is_composing());
    assert_eq!(f.world.get::<UiInputField>(f.input).unwrap().text, "小雨");
    assert_eq!(f.runtime.focused_entity(), Some(f.slider));
    assert_eq!(f.runtime.inputs.callback_counts(), (0, 0));

    f.world.entity_mut(f.canvas).insert(me_script::ScriptCanvasState { modal: Some(f.container), ..Default::default() });
    let behind = f.world.spawn((ParentEntity(f.canvas), rect(340.0, 40.0, 60.0, 32.0), UiButton::default(), SceneName("Behind".into()))).id();
    f.layout();
    f.sync(LIVE);
    assert!(f.find("Behind").is_none());
    let live = f.prepare(4, "开始", Action::Click, None).unwrap();
    let start = f.node("开始").0;
    f.sync(CanvasA11yHostState::Frozen { publish_focus: true });
    assert!(f.a11y.snapshot().focus.is_some());
    f.world.entity_mut(f.button).insert(SceneActive(false));
    f.layout();
    f.sync(CanvasA11yHostState::FROZEN);
    assert_eq!(f.node("开始").0, start);
    assert!(!f.node("开始").1.supports_action(Action::Click));
    assert!(f.a11y.snapshot().focus.is_none());
    f.world.entity_mut(f.button).remove::<SceneActive>();
    f.layout();
    f.sync(CanvasA11yHostState::READABLE);
    assert_eq!(f.node("开始").0, start);
    f.sync(LIVE);
    assert_eq!(f.dispatch(live), Stale);
    assert_eq!(f.runtime.click_count(f.button), 0);
    assert_eq!(f.runtime.click_count(behind), 0);
}

#[test]
fn a11y_alpha_mask_bounds_and_thread_safe_withdrawal() {
    let mut f = Fixture::new();
    let mut assets = CanvasMaskAssets::default();
    assets.insert_probe("piece", CanvasSprite { texture_size: [2, 1], rect_px: [0, 0, 2, 1], filter: QuadFilter::Nearest, ..Default::default() }, &[255, 0]);
    f.world.insert_resource(assets);
    let mask = f.world.spawn((ParentEntity(f.canvas), rect(330.0, 20.0, 100.0, 60.0), UiMask::default(), UiImage { sprite_path: "piece".into(), ..Default::default() })).id();
    f.world.spawn((ParentEntity(mask), rect(25.0, 10.0, 60.0, 20.0), UiButton::default(), SceneName("部分可见".into())));
    f.world.spawn((ParentEntity(mask), rect(58.0, 35.0, 32.0, 20.0), UiButton::default(), SceneName("透明孔".into())));
    f.layout();
    f.sync(LIVE);
    assert!(f.find("透明孔").is_none());
    let (node, partial) = f.node("部分可见");
    assert_bounds(partial.bounds().unwrap(), Rect::new(355.0, 30.0, 380.0, 50.0));
    let gate = f.a11y.gate();
    let queued = std::thread::spawn(move || {
        let request = ActionRequest { action: Action::Click, target_tree: TreeId::ROOT, target_node: node, data: None };
        gate.prepare(1, request).unwrap()
    }).join().unwrap();
    f.world.get_mut::<UiImage>(mask).unwrap().sprite_path = "invalid".into();
    f.layout();
    f.sync(LIVE);
    assert!(f.find("部分可见").is_none());
    assert_eq!(f.dispatch(queued), CanvasA11yDispatch::Stale);
    assert_eq!(f.runtime.total_clicks(), 0);

    let queued = f.prepare(2, "开始", Action::Click, None).unwrap();
    f.runtime.focus_lost(&mut f.world);
    assert_eq!(f.dispatch(queued), CanvasA11yDispatch::Stale);
    f.sync(LIVE);
    let queued = f.prepare(3, "开始", Action::Click, None).unwrap();
    f.runtime.begin_play(&mut f.world);
    f.layout();
    assert_eq!(f.dispatch(queued), CanvasA11yDispatch::Stale);
    assert_eq!(f.runtime.total_clicks(), 0);
}
