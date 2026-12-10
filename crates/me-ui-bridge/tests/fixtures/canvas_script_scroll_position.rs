use super::{ReplaySource, begin_replay, child, replay_phase};
use accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
use me_ecs::{Entity, LocalTransform, SceneActive, World};
use me_scene::{CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding,
    SceneName, ScrollMovementType, ScrollRect, ScrollbarAxis, UiCanvas, UiImage, UiLayoutElement, UiScrollbar, UiText};
use me_script::{ScriptComponents, ScriptHost, ScriptSlot};
use me_ui::ShapedTextMetrics;
use me_ui_bridge::canvas_a11y::{CanvasA11y, CanvasA11yDispatch, CanvasA11yHostState};
use me_ui_bridge::{CanvasLayoutMeasure, CanvasRuntime, CanvasScrollbarChangeSource, CanvasView, CanvasViewport};

const SOURCE: ReplaySource = ReplaySource { path: "canvas_script_scroll_position.js", behavior: include_str!("canvas_script_scroll_position.js") };

fn top_left(position: [f32; 2], size_delta: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: position, size_delta, ..Default::default() }
}

fn scroll(world: &mut World, root: Entity, name: &str, position: [f32; 2]) -> (Entity, Entity) {
    let owner = child(world, root, name, top_left(position, [120.0, 80.0]));
    let content = child(world, owner, &format!("{name}Content"), top_left([0.0; 2], [320.0, 240.0]));
    world.entity_mut(owner).insert((RectMask2D::default(), ScrollRect { horizontal: true, vertical: true, content: Binding::bind(content), ..Default::default() }));
    (owner, content)
}

fn bar(world: &mut World, root: Entity, target: Entity, (name, axis, position, size): (&str, ScrollbarAxis, [f32; 2], [f32; 2])) -> Entity {
    let owner = child(world, root, name, top_left(position, size));
    let handle = child(world, owner, "Handle", top_left([0.0; 2], [6.0; 2]));
    world.entity_mut(handle).insert(UiImage { raycast_target: true, ..Default::default() });
    world.entity_mut(owner).insert(UiScrollbar { axis, handle_rect: Binding::bind(handle), scroll_rect: Binding::bind(target), ..Default::default() });
    owner
}

struct Replay {
    world: World,
    runtime: CanvasRuntime,
    view: CanvasView,
    runner: Entity,
    root: Entity,
    scroll: Entity,
    content: Entity,
    bars: [Entity; 3],
}

impl Replay {
    fn new() -> Self { Self::with_world(World::new()) }

    fn with_world(mut world: World) -> Self {
        let root = world.spawn((UiCanvas { pixel_perfect: false, ..Default::default() },
            CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let (target, content) = scroll(&mut world, root, "Scroll", [10.0, -10.0]);
        let bars = [
            bar(&mut world, root, target, ("Horizontal", ScrollbarAxis::Horizontal, [10.0, -165.0], [160.0, 10.0])),
            bar(&mut world, root, target, ("Vertical", ScrollbarAxis::Vertical, [150.0, -10.0], [10.0, 120.0])),
            bar(&mut world, root, target, ("Mirror", ScrollbarAxis::Vertical, [170.0, -10.0], [10.0, 120.0])),
        ];
        let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: SOURCE.path.into(), ..Default::default() }], 2);
        let runner = world.spawn((SceneName("Runner".into()), LocalTransform::IDENTITY, slots)).id();
        let runtime = CanvasRuntime::default();
        let view = CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.0), None);
        let mut replay = Self { world, runtime, view, runner, root, scroll: target, content, bars };
        replay.start();
        replay
    }

    fn start(&mut self) {
        self.runtime.begin_play(&mut self.world);
        self.runtime.prepare_script_view(&mut self.world, self.view, None);
        begin_replay(&mut self.world, SOURCE);
        self.publish();
    }

    fn publish(&mut self) { self.runtime.layout_frame(&mut self.world, self.view); }
    fn step(&mut self, phase: u32) { replay_phase(&mut self.world, self.runner, phase); }

    #[track_caller]
    fn offset(&self, [x, y]: [f32; 2]) {
        let frame = self.runtime.frame();
        let rect = frame.effective_layout_rect(self.content).unwrap();
        let viewport = frame.node(self.scroll).unwrap().local_rect;
        close(viewport.min[0] - rect.min[0], x);
        close(rect.max[1] - viewport.max[1], y);
    }

    #[track_caller]
    fn handles(&self, front: [f32; 3], lengths: [f32; 3]) {
        for (i, &bar) in self.bars.iter().enumerate() {
            let status = self.runtime.frame().scrollbar_status(bar).unwrap();
            let handle = status.handle_rect.unwrap();
            if i == 0 {
                close(handle.min[0] - status.track_rect.min[0], front[i]);
                close(handle.size().x, lengths[i]);
            } else {
                close(status.track_rect.max[1] - handle.max[1], front[i]);
                close(handle.size().y, lengths[i]);
            }
        }
    }

    fn resize(&mut self, size_delta: [f32; 2]) {
        self.world.get_mut::<RectTransform>(self.content).unwrap().size_delta = size_delta;
        self.publish();
    }

    fn fitted(&mut self, [width, height]: [f32; 2]) {
        self.world.entity_mut(self.content).insert((ContentSizeFitter {
            horizontal_fit: ContentFitMode::PreferredSize, vertical_fit: ContentFitMode::PreferredSize, ..Default::default()
        }, UiLayoutElement { preferred_width: Some(width), preferred_height: Some(height), ..Default::default() }));
        self.publish();
    }
}

#[track_caller]
fn close(actual: f32, expected: f32) { assert!((actual - expected).abs() <= 1e-4, "{actual} != {expected}"); }

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run_canvas_script_scroll_position() -> String {
    #[cfg(target_arch = "wasm32")]
    std::panic::set_hook(Box::new(|info| {
        #[wasm_bindgen::prelude::wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_namespace = console, js_name = error)]
            fn log_panic(message: &str);
        }
        log_panic(&info.to_string());
    }));
    let cases: [fn(); 10] = [coordinates, publish_and_rollback, resize_and_order, invalid_targets, axes,
        duplicate_writes, scrollbar_replay, unrestricted, lifecycle, fitted_resize];
    #[cfg(target_arch = "wasm32")]
    for case in cases { case(); }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let failures: Vec<_> = cases.into_iter().enumerate().filter_map(|(index, case)|
            std::panic::catch_unwind(case).err().map(|_| format!("CSPOS-{:02}", index + 1))).collect();
        assert!(failures.is_empty(), "Failed cases: {}", failures.join(", "));
    }
    "CSPOS-01..10 shared ScrollRect position replay passed".into()
}

fn coordinates() {
    let mut replay = Replay::new();
    replay.step(1);
    replay.publish();
    replay.offset([50.0, 120.0]);
    replay.step(2);
    replay.publish();
    replay.offset([200.0, 160.0]);
}

fn publish_and_rollback() {
    let mut replay = Replay::new();
    replay.step(3);
    replay.offset([0.0, 0.0]);
    replay.step(4);
    replay.publish();
    replay.offset([150.0, 80.0]);
    replay.step(5);
    let mut rollback = Replay::new();
    me_script::call_canvas_entity_click(&mut rollback.world, rollback.runner, 6);
    let logs = rollback.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert_eq!(logs.len(), 1);
    assert!(logs[0].formatted_message().contains("CSPOS intentional rollback"));
    rollback.publish();
    rollback.offset([0.0; 2]);
    assert!(rollback.runtime.take_scrollbar_changes().is_empty());
    me_script::end_play_session(&mut rollback.world);
    rollback.start();
    rollback.step(7);
}

fn resize_and_order() {
    let mut replay = Replay::new();
    replay.step(1);
    replay.publish();
    assert_eq!(replay.runtime.take_scrollbar_changes().len(), 2);
    replay.resize([480.0, 320.0]);
    replay.offset([90.0, 180.0]);
    replay.handles([30.0, 67.5, 67.5], [40.0, 30.0, 30.0]);
    replay.resize([100.0, 60.0]);
    replay.offset([0.0; 2]);
    replay.step(8);
    replay.publish();
    replay.step(9);
    replay.handles([0.0; 3], [160.0, 120.0, 120.0]);
    replay.resize([320.0, 240.0]);
    replay.offset([0.0; 2]);
    assert!(replay.runtime.take_scrollbar_changes().is_empty());

    let mut replay = Replay::new();
    replay.world.entity_mut(replay.content).insert((UiText { text: "Short".into(), ..Default::default() },
        ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() }));
    replay.world.get_mut::<RectTransform>(replay.content).unwrap().size_delta[0] = 480.0;
    replay.world.insert_resource(CanvasLayoutMeasure::new(|_, text, _| {
        Ok(Some(ShapedTextMetrics { height: if text == "Tall" { 320.0 } else { 240.0 }, ..Default::default() }))
    }));
    replay.publish();
    replay.step(24);
    replay.publish();
    replay.offset([180.0, 180.0]);
}

fn invalid_targets() {
    let mut replay = Replay::new();
    let (stale, _) = scroll(&mut replay.world, replay.root, "Stale", [300.0, -10.0]);
    let (closed, _) = scroll(&mut replay.world, replay.root, "Closed", [300.0, -10.0]);
    replay.world.get_mut::<ScrollRect>(closed).unwrap().enabled = false;
    let (missing, _) = scroll(&mut replay.world, replay.root, "Missing", [300.0, -10.0]);
    replay.world.get_mut::<ScrollRect>(missing).unwrap().content = Binding::Unassigned;
    let (cross, _) = scroll(&mut replay.world, replay.root, "Cross", [300.0, -10.0]);
    let other_canvas = replay.world.spawn(UiCanvas::default()).id();
    let outside = child(&mut replay.world, other_canvas, "Outside", top_left([0.0; 2], [320.0, 240.0]));
    replay.world.get_mut::<ScrollRect>(cross).unwrap().content = Binding::bind(outside);
    let (second, _) = scroll(&mut replay.world, replay.root, "Second", [300.0, -10.0]);
    replay.publish();
    replay.step(10);
    assert!(replay.world.despawn(stale));
    let _replacement = scroll(&mut replay.world, replay.root, "Replacement", [300.0, -10.0]);
    replay.publish();
    replay.step(10);
    replay.step(11);
    replay.publish();
    assert_eq!(replay.world.get::<SceneActive>(replay.content).map(|active| active.0), Some(false));
    assert_eq!(replay.world.get::<RectTransform>(replay.content).unwrap().anchored_position, [0.0; 2]);
    assert_eq!(replay.runtime.scroll_status(&replay.world, second).unwrap().offset, [150.0, 80.0]);
    let mut foreign = Replay::new();
    foreign.step(26);
    Replay::new().step(25);
}

fn axes() {
    let mut replay = Replay::new();
    replay.step(12);
    replay.publish();
    replay.offset([0.0; 2]);
    replay.step(13);
    replay.publish();
    replay.offset([200.0, 160.0]);
    let mut replay = Replay::new();
    replay.world.get_mut::<ScrollRect>(replay.scroll).unwrap().horizontal = false;
    replay.world.get_mut::<RectTransform>(replay.content).unwrap().anchored_position[0] = -30.0;
    replay.publish();
    replay.step(14);
    replay.publish();
    replay.offset([30.0, 80.0]);
    replay.world.get_mut::<ScrollRect>(replay.scroll).unwrap().vertical = false;
    replay.publish();
    replay.step(15);
    replay.publish();
    replay.offset([30.0, 80.0]);
}

fn duplicate_writes() {
    let mut replay = Replay::new();
    replay.step(16);
    replay.publish();
    replay.offset([50.0, 120.0]);
    assert_eq!(replay.runtime.take_scrollbar_changes().len(), 2);
    replay.publish();
    replay.offset([50.0, 120.0]);
    assert!(replay.runtime.take_scrollbar_changes().is_empty());
    let mut replay = Replay::new();
    replay.step(17);
    replay.publish();
    replay.offset([0.0; 2]);
    assert_eq!(replay.runtime.take_scrollbar_changes().len(), 4);
}

fn unrestricted() {
    let mut replay = Replay::new();
    replay.world.get_mut::<ScrollRect>(replay.scroll).unwrap().movement_type = ScrollMovementType::Unrestricted;
    replay.publish();
    replay.step(19);
    replay.publish();
    replay.offset([-50.0, -40.0]);
    replay.step(20);
    assert!(replay.runtime.frame().scrollbar_status(replay.bars[0]).unwrap().issue.is_some());
    assert!(replay.runtime.take_scrollbar_changes().is_empty());
}

fn lifecycle() {
    let mut replay = Replay::new();
    replay.fitted([320.0, 240.0]);
    let author = *replay.world.get::<RectTransform>(replay.content).unwrap();
    replay.step(1);
    replay.publish();
    replay.offset([50.0, 120.0]);
    replay.handles([25.0, 60.0, 60.0], [60.0, 40.0, 40.0]);
    assert_eq!(*replay.world.get::<RectTransform>(replay.content).unwrap(), author);
    me_script::end_play_session(&mut replay.world);
    replay.start();
    replay.step(9);
    replay.offset([0.0; 2]);

    #[cfg(not(target_arch = "wasm32"))]
    hot_reload_replay();
}

fn fitted_resize() {
    let mut replay = Replay::new();
    for bar in replay.bars { replay.world.despawn(bar); }
    replay.fitted([320.0, 240.0]);
    replay.step(1);
    replay.publish();
    replay.offset([50.0, 120.0]);
    replay.fitted([520.0, 400.0]);
    replay.offset([50.0, 120.0]);
    replay.step(22);
    replay.fitted([140.0, 120.0]);
    replay.offset([20.0, 40.0]);
    replay.step(23);
    assert!(replay.runtime.take_scrollbar_changes().is_empty());
}

fn scrollbar_replay() {
    let mut replay = Replay::new();
    replay.step(1);
    replay.publish();
    replay.handles([25.0, 60.0, 60.0], [60.0, 40.0, 40.0]);
    let changes = replay.runtime.take_scrollbar_changes();
    assert_eq!(changes.iter().map(|change| (change.stable_id, change.source, change.old_progress, change.new_progress)).collect::<Vec<_>>(),
        [(replay.scroll.to_bits(), CanvasScrollbarChangeSource::Script, 0.0, 0.25),
         (replay.scroll.to_bits(), CanvasScrollbarChangeSource::Script, 0.0, 0.75)]);
    let mut a11y = CanvasA11y::default();
    let read = |a11y: &mut CanvasA11y, replay: &Replay, expected| {
        let snapshot = a11y.sync(&replay.runtime, &replay.world, CanvasA11yHostState::OPERABLE);
        let values: Vec<_> = snapshot.nodes.iter().filter(|(_, n)| n.role() == Role::ScrollBar).collect();
        assert_eq!(values.len(), 3);
        assert_eq!(values.iter().filter(|(_, n)| n.numeric_value() == Some(expected)).count(), 2);
        values.iter().find(|(_, n)| n.numeric_value() == Some(expected)).unwrap().0
    };
    let vertical = read(&mut a11y, &replay, 75.0);
    let request = |id| a11y.gate().prepare(id, ActionRequest {
        action: Action::SetValue, target_tree: TreeId::ROOT, target_node: vertical, data: Some(ActionData::NumericValue(50.0)),
    }).unwrap();
    assert_eq!(a11y.dispatch(&mut replay.runtime, &mut replay.world, request(1)), CanvasA11yDispatch::Applied);
    assert_eq!(a11y.dispatch(&mut replay.runtime, &mut replay.world, request(2)), CanvasA11yDispatch::NoChange);
    read(&mut a11y, &replay, 50.0);
    replay.step(18);
    replay.offset([50.0, 80.0]);
    replay.handles([25.0, 40.0, 40.0], [60.0, 40.0, 40.0]);
    let changes = replay.runtime.take_scrollbar_changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].source, CanvasScrollbarChangeSource::Accessibility);
}

#[cfg(not(target_arch = "wasm32"))]
fn hot_reload_replay() {
    use me_script::{ScriptPlugin, ScriptReloadState, ScriptSessionOptions, poll_script_reload, script_reload_status, script_reload_watch};
    use std::{fs, path::Path};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_01b3fad1");
    fs::create_dir_all(&root).unwrap();
    let relative = format!("cspos-reload-{}.js", std::process::id());
    let file = root.join(&relative);
    fs::write(&file, format!("export default {};", SOURCE.behavior)).unwrap();
    let mut app = me_app::App::new();
    app.add_plugin(ScriptPlugin);
    let mut replay = Replay::with_world(std::mem::take(&mut app.world));
    me_script::end_play_session(&mut replay.world);
    replay.world.get_mut::<ScriptComponents>(replay.runner).unwrap().slots[0].script_path = relative;
    me_script::begin_play_session(&mut replay.world, ScriptSessionOptions::editor(&root, None).with_adapter(me_scene::SceneScriptHost)).unwrap();
    replay.fitted([320.0, 240.0]);
    replay.step(1);
    replay.publish();
    fs::write(&file, format!("export default {};\nexport const revision = 2;", SOURCE.behavior)).unwrap();
    let watch = script_reload_watch(&replay.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut replay.world);
    app.world = std::mem::take(&mut replay.world);
    app.tick_fixed_once();
    replay.world = std::mem::take(&mut app.world);
    fs::remove_file(file).unwrap();
    assert!(script_reload_status(&replay.world).iter().any(|receipt| matches!(receipt.state, ScriptReloadState::Applied { generation: 1, .. })));
    replay.step(21);
    replay.publish();
    replay.offset([50.0, 120.0]);
}
