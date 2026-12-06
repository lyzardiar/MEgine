//! Headless check of the CanvasRuntime EventTrigger commit boundaries.

use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SiblingIndex, World};
use me_platform::{KeyCode, MouseButton::Left};
use me_scene::{CanvasScaleMode, CanvasScaler, CanvasTriggerKind, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName,
    SceneScriptHost, ScrollRect, UiButton, UiCanvas, UiEventTrigger, UiEventTriggerBinding, UiImage};
use me_script::{ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, begin_play_session, end_play_session};
use me_ui_bridge::{CanvasEventTriggerTraceRow, CanvasNavInput, CanvasRuntime, CanvasViewport, PointerAction};
use std::{fs, path::{Path, PathBuf}};

const A: [f32; 2] = [90., 40.];
const B: [f32; 2] = [110., 40.];
const C: [f32; 2] = [220., 40.];
const D: [f32; 2] = [40., 140.];
const EMPTY: [f32; 2] = [300., 150.];

fn rect([x, y, width, height]: [f32; 4]) -> RectTransform {
    RectTransform { anchor_min: [0., 1.], anchor_max: [0., 1.], pivot: [0., 1.], size_delta: [width, height],
        anchored_position: [x, -y], ..Default::default() }
}

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_4026f47f")
            .join(format!("route-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("trigger.js"), r#"
            export default {
                record(ctx, event) {
                    if (event.kind.startsWith("Focus")) {
                        if (event.pointerId !== null || event.targetPx !== null) throw Error("focus payload");
                    } else if (event.pointerId !== 0 || (event.kind !== "PointerExit" &&
                        (!Array.isArray(event.targetPx) || event.targetPx.length !== 2))) throw Error("pointer payload");
                    ctx.log.info(event.kind + ":" + ctx.slotId);
                },
                explode() { throw Error("authored failure"); },
                onCanvasClick(ctx) { ctx.log.info("BuiltInAction:" + ctx.slotId); }
            };
        "#).unwrap();
        Self(root)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("trigger.js"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn slot(slot_id: u32) -> ScriptSlot { ScriptSlot { slot_id, script_path: "trigger.js".into(), ..Default::default() } }

struct Fixture {
    app: App,
    runtime: CanvasRuntime,
    root: Entity,
    a: Entity,
    b: Entity,
    c: Entity,
    mask: Entity,
    receiver: Entity,
    case: &'static str,
    step: usize,
}

impl Fixture {
    fn new(case: &'static str) -> Self {
        let mut app = App::new();
        app.add_plugin(ScriptPlugin);
        let world = &mut app.world;
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let receiver = world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(3), slot(2), slot(1)], 4))).id();
        let a = image(world, root, 0, [20., 20., 140., 80.], "A");
        let mask = world.spawn((ParentEntity(root), SiblingIndex(1), rect([80., 20., 100., 80.]),
            RectMask2D { padding: [20., 0., 0., 0.], ..Default::default() })).id();
        let b = image(world, mask, 0, [0., 0., 100., 80.], "B");
        let c = image(world, root, 2, [200., 20., 60., 40.], "C");
        world.entity_mut(c).insert((UiButton::default(), LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(7)], 8)));
        let scroll = world.spawn((ParentEntity(root), SiblingIndex(3), rect([20., 118., 100., 50.]), RectMask2D::default())).id();
        let content = world.spawn((ParentEntity(scroll), rect([0., 0., 100., 150.]))).id();
        world.entity_mut(scroll).insert(ScrollRect { content: Binding::bind(content), ..Default::default() });
        let d = image(world, content, 0, [0., 2., 80., 40.], "D");
        for entity in [a, b, c, d] {
            let mut trigger = UiEventTrigger { click_to_focus: entity != c, ..Default::default() };
            for kind in CanvasTriggerKind::ALL { trigger.bindings_mut(kind).push(binding(receiver, 1, "record")); }
            world.entity_mut(entity).insert(trigger);
        }
        Self { app, runtime: CanvasRuntime::default(), root, a, b, c, mask, receiver, case, step: 0 }
    }

    fn mark(&mut self) {
        self.runtime.canvas_event_trigger_trace_step(self.case, self.step);
        self.step += 1;
    }

    fn play(&mut self, project: &Project) {
        begin_play_session(&mut self.app.world, ScriptSessionOptions::editor(&project.0, None).with_adapter(SceneScriptHost)).unwrap();
        self.runtime.begin_play(&mut self.app.world);
        self.layout();
    }

    fn layout(&mut self) {
        self.mark();
        self.runtime.layout_frame(&mut self.app.world, CanvasViewport::from_target(320, 180, 1.0));
    }

    fn pointer(&mut self, action: PointerAction, position: [f32; 2]) {
        self.mark();
        self.runtime.handle_pointer(&mut self.app.world, Some(position), action);
    }

    fn click(&mut self, position: [f32; 2]) {
        self.pointer(PointerAction::Press(Left), position);
        self.pointer(PointerAction::Release(Left), position);
    }

    fn nav(&mut self, input: CanvasNavInput) {
        self.mark();
        self.runtime.route_nav_input(&mut self.app.world, &input);
    }

    fn rows(&mut self) -> Vec<CanvasEventTriggerTraceRow> { self.runtime.take_canvas_event_trigger_trace() }

    fn expect(&mut self, expected: &str) {
        let rows = self.rows();
        let actual = rows.iter().filter(|row| row.result == "success").map(|row| {
            let code = match row.kind {
                "PointerEnter" => "E", "PointerExit" => "X", "PointerClick" => "K", "FocusGained" => "G", "FocusLost" => "L",
                "BuiltInAction" => "O", "Cancel" => row.reason.as_deref().unwrap(), _ => unreachable!(),
            };
            format!("{}.{code}", row.source)
        }).collect::<Vec<_>>().join(" ");
        assert_eq!(actual, expected, "{}", self.case);
        let mut last = None;
        for row in rows {
            assert_eq!(row.case, self.case);
            let expected = last.filter(|&(step, _)| step == row.step).map_or(0, |(_, order)| order + 1);
            assert_eq!(row.order, expected);
            last = Some((row.step, row.order));
        }
    }
}

fn image(world: &mut World, parent: Entity, order: u32, bounds: [f32; 4], name: &str) -> Entity {
    world.spawn((ParentEntity(parent), SiblingIndex(order), rect(bounds), UiImage::default(), SceneName(name.into()))).id()
}

fn binding(target: Entity, slot: u32, method: &str) -> UiEventTriggerBinding {
    UiEventTriggerBinding { target: Binding::bind(target), slot_id: Some(slot), method: method.into() }
}

#[test]
fn event_trigger_committed_route() {
    let project = Project::new();
    masking_and_return(&project);
    cancelled_press_and_sync(&project);
    builtin_and_navigation(&project);
    invalid_receivers(&project);
    host_boundaries(&project);
}

fn masking_and_return(project: &Project) {
    let mut f = Fixture::new("ET-01");
    f.play(project);
    f.pointer(PointerAction::Move, EMPTY);
    f.pointer(PointerAction::Move, A);
    f.pointer(PointerAction::Move, A);
    f.click(A);
    f.pointer(PointerAction::Move, B);
    f.click(B);
    f.pointer(PointerAction::Move, EMPTY);
    f.click(EMPTY);
    f.expect("A.E A.G A.K A.X B.E A.L B.G B.K B.X B.L");

    let mut f = Fixture::new("ET-01-blocker");
    let blocker = image(&mut f.app.world, f.root, 4, [100., 20., 60., 60.], "Blocker");
    f.play(project);
    f.click(B);
    assert_eq!(f.runtime.take_canvas_event_trigger_routes().last().unwrap().hit.as_deref(), Some("Blocker"));
    f.expect("");
    f.app.world.get_mut::<UiImage>(blocker).unwrap().raycast_target = false;
    f.layout();
    f.click(B);
    f.expect("B.E B.G B.K");

    let mut f = Fixture::new("ET-02");
    f.play(project);
    f.pointer(PointerAction::Move, A);
    f.pointer(PointerAction::Press(Left), A);
    assert!(f.runtime.pointer_capture(0).is_none());
    f.pointer(PointerAction::Move, EMPTY);
    f.pointer(PointerAction::Move, A);
    f.pointer(PointerAction::Release(Left), A);
    f.expect("A.E A.X A.E A.G A.K");

    let mut f = Fixture::new("ET-02-outside");
    f.play(project);
    f.pointer(PointerAction::Press(Left), B);
    f.pointer(PointerAction::Move, EMPTY);
    f.pointer(PointerAction::Release(Left), EMPTY);
    f.expect("B.E B.X");
}

fn cancelled_press_and_sync(project: &Project) {
    let mut f = Fixture::new("ET-03-scroll");
    f.play(project);
    f.pointer(PointerAction::Move, D);
    f.pointer(PointerAction::Press(Left), D);
    f.pointer(PointerAction::Move, [40., 134.]);
    f.pointer(PointerAction::Release(Left), [40., 134.]);
    f.expect("D.E D.ScrollCapture");

    for (case, destroy) in [("ET-03-disabled", false), ("ET-03-destroyed", true)] {
        let mut f = Fixture::new(case);
        f.play(project);
        f.pointer(PointerAction::Press(Left), A);
        if destroy { f.app.world.despawn(f.a); }
        else { f.app.world.entity_mut(f.a).insert(SceneActive(false)); }
        f.layout();
        f.pointer(PointerAction::Release(Left), A);
        f.expect(if destroy { "A.E A.ReceiverInvalid" } else { "A.E A.ReceiverInvalid A.X" });
    }

    let mut f = Fixture::new("ET-08");
    f.play(project);
    f.click(A);
    f.app.world.entity_mut(f.a).insert(SceneActive(false));
    f.app.world.get_mut::<RectMask2D>(f.mask).unwrap().padding[0] = 0.;
    f.layout();
    f.layout();
    f.layout();
    f.expect("A.E A.G A.K A.X B.E A.L");
    assert_eq!(f.runtime.focused_entity(), None);
}

fn builtin_and_navigation(project: &Project) {
    let mut f = Fixture::new("ET-04");
    f.play(project);
    f.pointer(PointerAction::Move, C);
    f.click(C);
    f.click(C);
    // Commit the pointer frame before testing a separate keyboard activation.
    f.nav(CanvasNavInput::default());
    f.nav(CanvasNavInput { keys_down: vec![KeyCode::Enter], keys_just_pressed: vec![KeyCode::Enter], ..Default::default() });
    f.nav(CanvasNavInput { keys_just_released: vec![KeyCode::Enter], ..Default::default() });
    f.pointer(PointerAction::Move, B);
    f.click(B);
    assert!(!f.runtime.frame().focusable(&f.app.world, f.b));
    f.nav(CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], ..Default::default() });
    f.expect("C.E C.O C.G C.K C.O C.K C.O C.X B.E C.L B.G B.K B.L C.G");
    let logs = f.app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert_eq!(logs.iter().filter(|log| log.message == "BuiltInAction:7").count(), 3);
    assert_eq!(f.runtime.click_count(f.c), 3);
}

fn invalid_receivers(project: &Project) {
    for cause in ["SlotMissing", "SlotDisabled", "MethodMissing", "SlotFaulted", "TargetMissing", "CallbackFailed", "Valid"] {
        let mut f = Fixture::new("ET-05");
        let target = if cause == "TargetMissing" {
            f.app.world.spawn((LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![slot(2)], 3))).id()
        } else { f.receiver };
        let method = match cause { "MethodMissing" => "absent", "CallbackFailed" => "explode", _ => "record" };
        f.app.world.get_mut::<UiEventTrigger>(f.a).unwrap().pointer_click = vec![
            binding(f.receiver, 1, "record"), binding(target, 2, method), binding(f.receiver, 3, "record"),
        ];
        match cause {
            "SlotMissing" => f.app.world.get_mut::<ScriptComponents>(target).unwrap().slots.retain(|slot| slot.slot_id != 2),
            "SlotDisabled" => f.app.world.get_mut::<ScriptComponents>(target).unwrap().slots.iter_mut().find(|slot| slot.slot_id == 2).unwrap().enabled = false,
            "TargetMissing" => { f.app.world.despawn(target); }
            _ => {}
        }
        f.play(project);
        if cause == "SlotFaulted" {
            let event = me_script::CanvasTriggerEvent {
                kind: me_script::CanvasTriggerKind::PointerClick, source: f.a, canvas: f.root, pointer_id: Some(0), target_px: Some(A),
            };
            assert!(matches!(me_script::dispatch_canvas_trigger(&mut f.app.world, f.receiver, 2, "explode", &event), me_script::CanvasTriggerDispatch::Failed(_)));
        }
        f.click(A);
        f.click(A);
        let rows = f.rows();
        let success = rows.iter().filter(|row| row.kind == "PointerClick" && row.result == "success").filter_map(|row| row.slot_id).collect::<Vec<_>>();
        assert_eq!(success, if cause == "Valid" { vec![1, 2, 3, 1, 2, 3] } else { vec![1, 3, 1, 3] }, "{cause}");
        let diagnostics = f.runtime.take_canvas_event_trigger_diagnostics();
        let reasons = diagnostics.iter().map(|diagnostic| diagnostic.reason.as_str()).collect::<Vec<_>>();
        match cause {
            "Valid" => assert!(reasons.is_empty()),
            "CallbackFailed" => assert_eq!(reasons, ["CallbackFailed", "SlotFaulted"]),
            _ => assert_eq!(reasons, [cause]),
        }
        assert_eq!(rows.iter().filter(|row| row.kind == "PointerClick" && row.slot_id == Some(2) && row.result == "attempt").count(),
            match cause { "Valid" => 2, "CallbackFailed" => 1, _ => 0 }, "{cause}");
    }
}

fn host_boundaries(project: &Project) {
    let mut f = Fixture::new("ET-07-loss");
    f.play(project);
    f.click(A);
    f.pointer(PointerAction::Press(Left), A);
    f.mark();
    f.runtime.focus_lost(&mut f.app.world);
    f.pointer(PointerAction::Release(Left), A);
    f.click(A);
    f.expect("A.E A.G A.K A.Host A.X A.L A.E A.G A.K");

    let mut f = Fixture::new("ET-07-pause");
    f.play(project);
    f.click(A);
    f.pointer(PointerAction::Press(Left), A);
    f.mark();
    f.runtime.set_nav_paused(&f.app.world, true);
    f.pointer(PointerAction::Release(Left), A);
    f.mark();
    f.runtime.set_nav_paused(&f.app.world, false);
    f.pointer(PointerAction::Release(Left), A);
    f.expect("A.E A.G A.K A.Host");
    assert_eq!(f.runtime.focused_entity(), Some(f.a));

    let mut f = Fixture::new("ET-07-stop");
    f.app.world.get_mut::<UiCanvas>(f.root).unwrap().first_selected = Binding::bind(f.c);
    f.app.world.get_mut::<UiEventTrigger>(f.a).unwrap().click_to_focus = false;
    f.layout();
    f.click(A);
    f.expect("");
    f.play(project);
    f.pointer(PointerAction::Press(Left), A);
    f.mark();
    end_play_session(&mut f.app.world);
    f.runtime.reset_interaction();
    f.play(project);
    f.expect("C.G A.E C.L C.G");
    assert_eq!(f.runtime.focused_entity(), Some(f.c));
}
