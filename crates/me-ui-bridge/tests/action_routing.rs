use me_ecs::{Mut, ParentEntity, Resource, World};
use me_platform::action_eval::{ActionEvaluator, ActionPhase};
use me_platform::action_model::{ActionBindings, ActionDef, ConflictPolicy, InputActionAsset, InputBinding, InputTrigger};
use me_platform::action_rebind::RebindStatus;
use me_platform::{KeyCode, Modifiers, MouseButton};
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas, UiImage};
use me_ui_bridge::canvas_replay::{ActionObservation, CanvasEvent, ImeEvent, KeyPhase, parse_action_acceptance, parse_event_script};
use me_ui_bridge::input_actions::{CanvasActionFeedback, GameActionRuntime};
use me_ui_bridge::{CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, MOUSE_POINTER_ID, PointerAction};
use std::path::Path;
use std::time::Duration;

const JUMP: &str = "Gameplay/Jump";

#[derive(Resource)]
struct Actions(ActionEvaluator);

fn access(world: &mut World) -> Option<&mut ActionEvaluator> {
    world.get_resource_mut::<Actions>().map(|actions| &mut actions.into_inner().0)
}

fn setup(asset: InputActionAsset) -> (World, GameActionRuntime) {
    let mut world = World::new();
    world.insert_resource(Actions(ActionEvaluator::new(ActionBindings::new(asset).unwrap())));
    let mut runtime = GameActionRuntime::default();
    runtime.set_enabled(&mut world, access, true, |_| {});
    runtime.begin_frame(&mut world, access, 1, Duration::ZERO);
    (world, runtime)
}

fn key(key: KeyCode, phase: KeyPhase) -> CanvasEvent {
    CanvasEvent::Key { key, phase, modifiers: Modifiers::default() }
}

fn edges(world: &World) -> Vec<(&str, ActionPhase)> {
    world.resource::<Actions>().0.events().iter().map(|event| (event.action_id.as_str(), event.phase)).collect()
}

#[test]
fn neutral_canvas_feedback_skips_action_lookup_until_a_key_is_consumed() {
    let (mut world, mut runtime) = setup(InputActionAsset::builtin_default());
    runtime.route_event(&mut world, access, key(KeyCode::Space, KeyPhase::Down), false, |_, _| Ok::<_, ()>(Default::default())).unwrap();
    let mut feedback = CanvasActionFeedback::default();
    runtime.sync_canvas(&mut world, |_| panic!("neutral feedback cannot cancel a binding"), &feedback);
    assert_eq!(edges(&world), [(JUMP, ActionPhase::Started)]);
    feedback.nav.keys.insert(KeyCode::Space);
    runtime.sync_canvas(&mut world, access, &feedback);
    assert_eq!(edges(&world), [(JUMP, ActionPhase::Started), (JUMP, ActionPhase::Canceled)]);
}

#[test]
fn callback_rebind_and_reset_take_effect_before_the_next_edge() {
    use ActionPhase::*;
    use KeyCode::*;
    use KeyPhase::*;
    let (mut world, mut runtime) = setup(InputActionAsset::builtin_default());
    let mut callback = |world: &mut World, event| {
        if let CanvasEvent::Pointer(PointerAction::Release(MouseButton::Left), Some([x, _])) = event {
            if x == 1.0 { access(world).unwrap().start_interactive_rebind(JUMP, 0, ConflictPolicy::Reject, None).unwrap(); }
            else { access(world).unwrap().reset_all_bindings(None).unwrap(); }
        }
        assert!(!matches!(event, CanvasEvent::Key { key: F12, .. }), "captured key leaked to Canvas");
        Ok::<_, ()>(CanvasActionFeedback { pointer_consumed: matches!(event, CanvasEvent::Pointer(..)), ..Default::default() })
    };
    runtime.route_event(&mut world, access, CanvasEvent::left(Some([1.0, 0.0]), false), false, &mut callback).unwrap();
    runtime.route_event(&mut world, access, key(F12, Tap), false, &mut callback).unwrap();
    assert!(matches!(access(&mut world).unwrap().rebind_status(), RebindStatus::Completed { .. }));
    assert!(edges(&world).is_empty());

    runtime.route_event(&mut world, access, CanvasEvent::left(Some([2.0, 0.0]), false), false, &mut callback).unwrap();
    runtime.route_event(&mut world, access, key(Space, Tap), false, &mut callback).unwrap();
    assert_eq!(edges(&world), [(JUMP, Started), (JUMP, Released)]);
    let observed = ActionObservation::read(access(&mut world).unwrap(), [(JUMP, 0)]);
    assert_eq!(observed.binding_labels, [(JUMP.to_string(), 0, "Space".to_string())]);
    assert!(observed.pressed_actions.is_empty());
}

#[test]
fn nav_modifiers_text_focus_and_lifecycle_preserve_ownership() {
    use ActionPhase::*;
    use KeyCode::*;
    use KeyPhase::*;
    let (mut world, mut runtime) = setup(InputActionAsset::builtin_default());
    let mut editing = false;
    let mut route = |runtime: &mut GameActionRuntime, world: &mut World, event| {
        runtime.route_event(world, access, event, false, |_, event| {
            if let CanvasEvent::Pointer(PointerAction::Press(MouseButton::Left), _) = event { editing = !editing; }
            let mut result = CanvasActionFeedback { text_editing: editing, pointer_consumed: editing, ..Default::default() };
            if let CanvasEvent::Key { key: key @ (Enter | ShiftLeft), .. } = event { result.nav.keys.insert(key); }
            if matches!(event, CanvasEvent::Ime(_)) { result.nav.ime = true; }
            Ok::<_, ()>(result)
        }).unwrap();
    };
    route(&mut runtime, &mut world, key(ShiftLeft, Down));
    route(&mut runtime, &mut world, key(Enter, Tap));
    route(&mut runtime, &mut world, key(E, Down));
    route(&mut runtime, &mut world, key(ShiftLeft, Up));
    assert_eq!(edges(&world), [("Gameplay/SpecialInteract", Started)]);
    route(&mut runtime, &mut world, CanvasEvent::Ime(ImeEvent::Preedit("ni".into(), None)));
    route(&mut runtime, &mut world, key(E, Down));
    route(&mut runtime, &mut world, key(E, Up));
    assert_eq!(edges(&world), [("Gameplay/SpecialInteract", Started), ("Gameplay/SpecialInteract", Canceled)]);

    route(&mut runtime, &mut world, key(Space, Down));
    route(&mut runtime, &mut world, CanvasEvent::FocusLost);
    route(&mut runtime, &mut world, key(D, Tap));
    route(&mut runtime, &mut world, CanvasEvent::FocusGained);
    route(&mut runtime, &mut world, key(Space, Repeat));
    route(&mut runtime, &mut world, key(Space, Down));
    route(&mut runtime, &mut world, key(Space, Up));
    assert_eq!(&edges(&world)[2..], [(JUMP, Started), (JUMP, Canceled)]);
    route(&mut runtime, &mut world, key(Space, Down));
    runtime.set_enabled(&mut world, access, false, |_| {});
    runtime.set_enabled(&mut world, access, true, |_| {});
    route(&mut runtime, &mut world, key(Space, Down));
    route(&mut runtime, &mut world, key(Space, Up));
    route(&mut runtime, &mut world, key(Space, Tap));
    assert_eq!(&edges(&world)[4..], [(JUMP, Started), (JUMP, Canceled), (JUMP, Started), (JUMP, Released)]);

    runtime.begin_frame(&mut world, access, 2, Duration::ZERO);
    route(&mut runtime, &mut world, key(D, Down));
    for pressed in [true, false] { route(&mut runtime, &mut world, CanvasEvent::left(Some([1., 0.]), pressed)); }
    route(&mut runtime, &mut world, key(Space, Tap));
    for pressed in [true, false] { route(&mut runtime, &mut world, CanvasEvent::left(Some([2., 0.]), pressed)); }
    route(&mut runtime, &mut world, key(D, Down));
    route(&mut runtime, &mut world, key(D, Up));
    assert_eq!(edges(&world), [("Gameplay/MoveRight", Started), ("Gameplay/MoveRight", Canceled),
        ("Gameplay/PrimaryFire", Started), ("Gameplay/PrimaryFire", Released)]);
}

#[test]
fn five_mouse_buttons_use_real_canvas_hit_and_keep_the_down_owner_until_up() {
    use ActionPhase::*;
    use MouseButton::*;
    let buttons = [Left, Right, Middle, Back, Forward];
    let mut asset = InputActionAsset::builtin_default();
    asset.maps[0].actions = buttons.map(|button| ActionDef {
        name: format!("{button:?}"), bindings: [InputBinding::new(InputTrigger::Mouse(button)), InputBinding::UNBOUND],
    }).into();
    let (mut world, mut runtime) = setup(asset);
    let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    world.spawn((ParentEntity(root), RectTransform { anchor_min: [0., 1.], anchor_max: [0., 1.], pivot: [0., 1.], size_delta: [50., 50.], ..Default::default() }, UiImage::default()));
    let mut canvas = CanvasRuntime::default();
    canvas.layout_frame(&mut world, CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.), None));
    world.insert_resource(canvas);

    for (index, button) in buttons.into_iter().enumerate() {
        runtime.begin_frame(&mut world, access, index as u64 + 2, Duration::ZERO);
        for (action, position) in [(PointerAction::Press(button), [25., 25.]), (PointerAction::Release(button), [300., 200.]),
            (PointerAction::Press(button), [300., 200.]), (PointerAction::Release(button), [25., 25.])]
        {
            runtime.route_event(&mut world, access, CanvasEvent::Pointer(action, Some(position)), false, |world, _| {
                Ok::<_, ()>(world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
                    let result = canvas.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: 0 });
                    CanvasActionFeedback::from_canvas(&canvas, result.consumed, Default::default())
                }))
            }).unwrap();
        }
        let id = format!("Gameplay/{button:?}");
        assert_eq!(edges(&world), [(id.as_str(), Started), (id.as_str(), Released)]);
    }
}

#[test]
fn checkpoint_fields_distinguish_omission_from_exact_empty_and_check_edge_order() {
    let path = Path::new("action-test.ron");
    let frames = parse_action_acceptance(r#"CanvasAcceptance(frames: [(input: "[Frame([KeyDown(ShiftLeft), KeyDown(E), KeyUp(E), FocusLost, FocusGained, Key(K)])]",
        checks: [(id: "omitted"), (id: "empty", action_events: [], pressed_actions: [], binding_labels: [])])])"#, path).unwrap();
    let frame = &frames[0];
    assert_eq!(frame.input.len(), 6);
    assert!(matches!(frame.input[3..5], [CanvasEvent::FocusLost, CanvasEvent::FocusGained]));
    assert!(parse_event_script("[Key(ShiftTab), Key(Other(42))]", path).is_ok());
    let mut actual = ActionObservation::default();
    frame.checks[1].assert_matches(&actual).unwrap();
    actual.action_events.push((JUMP.into(), "Started".into()));
    frame.checks[0].assert_matches(&actual).unwrap();
    assert!(frame.checks[1].assert_matches(&actual).unwrap_err().contains("action_events"));
    actual.action_events.push((JUMP.into(), "Released".into()));
    let mut ordered = me_ui_bridge::canvas_replay::ActionCheckpoint { action_events: Some(actual.action_events.clone()), ..Default::default() };
    ordered.assert_matches(&actual).unwrap();
    ordered.action_events.as_mut().unwrap().reverse();
    assert!(ordered.assert_matches(&actual).unwrap_err().contains("action_events"));
    actual.action_events.clear();
    actual.pressed_actions.push(JUMP.into());
    assert!(frame.checks[1].assert_matches(&actual).unwrap_err().contains("pressed_actions"));
    actual.pressed_actions.clear();
    actual.binding_labels.push((JUMP.into(), 0, "Space".into()));
    assert!(frame.checks[1].assert_matches(&actual).unwrap_err().contains("binding_labels"));
}

#[test]
#[ignore = "pass the authoritative RON through MEGINE_ACTION_TRUTH_RON"]
fn parses_authoritative_fixture() {
    let source = std::env::var("MEGINE_ACTION_TRUTH_RON").unwrap();
    let frames = parse_action_acceptance(&source, Path::new("assets/input-action-bindings/repros/action-truth.ron")).unwrap();
    assert_eq!(frames.len(), 18);
    assert!(matches!(frames[3].input.as_slice(), [CanvasEvent::Key { key: KeyCode::ShiftLeft, .. }, CanvasEvent::Key { key: KeyCode::E, .. }]));
    assert!(matches!(frames[12].input.as_slice(), [CanvasEvent::FocusLost]));
    assert_eq!(frames[13].checks[0].id, "F14");
    assert!(matches!(frames[15].input.last(), Some(CanvasEvent::Key { key: KeyCode::K, .. })));
}
