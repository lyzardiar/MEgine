use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneRecordId, SiblingIndex, SiblingOrdinal, World};
use me_platform::MouseButton::Left;
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, SceneName, SceneScriptHost, UiButton, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader, begin_play_session, call_canvas_action, end_play_session};
use me_ui_bridge::{CanvasDrawCommand, CanvasPointerSample, CanvasPrimitive, CanvasRuntime, CanvasView, CanvasViewport, MOUSE_POINTER_ID, PointerAction};
use std::sync::Arc;

const PATH: &str = "assets/canvas_sibling_order.js";
const SOURCE: &str = include_str!("canvas_sibling_order.mjs");
const P: [f32; 2] = [80.0, 80.0];
const Q: [f32; 2] = [240.0, 80.0];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

#[cfg(target_arch = "wasm32")]
type Module = wasm_bindgen::JsValue;
#[cfg(not(target_arch = "wasm32"))]
type Module = ();

struct Loader;

impl ScriptSourceLoader for Loader {
    fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        assert_eq!(path, PATH);
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: SOURCE.into(), content_blake3: *blake3::hash(SOURCE.as_bytes()).as_bytes(),
            #[cfg(not(target_arch = "wasm32"))]
            source_map_v3: None,
        })
    }
}

fn start(world: &mut World, _module: &Module) {
    #[cfg(target_arch = "wasm32")]
    {
        let mut modules = me_script::WebJsModules::default();
        modules.insert(PATH, *blake3::hash(SOURCE.as_bytes()).as_bytes(), _module.clone()).unwrap();
        world.insert_non_send(modules);
    }
    let mut options = ScriptSessionOptions::player("", None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Loader));
    begin_play_session(world, options).unwrap();
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [w, h], anchored_position: [x, -y], ..Default::default() }
}

fn child(world: &mut World, parent: Entity, name: &str, index: u32, rect: RectTransform) -> Entity {
    world.spawn((LocalTransform::default(), ParentEntity(parent), SceneName(name.into()), SiblingIndex(index), rect)).id()
}

struct Fixture {
    world: World,
    canvas: CanvasRuntime,
    a: Entity, b: Entity, c: Entity, d: Entity, e: Entity,
    p: Entity, q: Entity,
    old: Entity,
    samples: usize,
}

impl Fixture {
    fn new(module: &Module) -> Self {
        let mut world = World::new();
        let root = world.spawn((LocalTransform::default(), SceneName("Root".into()))).id();
        let canvas = child(&mut world, root, "Canvas", 0, rect(0.0, 0.0, 320.0, 200.0));
        world.entity_mut(canvas).insert((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() }));
        let p = child(&mut world, canvas, "P", 0, rect(0.0, 0.0, 320.0, 200.0));
        let q = child(&mut world, canvas, "Q", 1, rect(0.0, 0.0, 320.0, 200.0));
        let only_group = child(&mut world, canvas, "Single", 2, rect(0.0, 0.0, 0.0, 0.0));
        child(&mut world, only_group, "Only", 73, rect(0.0, 0.0, 0.0, 0.0));
        let order_group = child(&mut world, canvas, "Other", 3, rect(0.0, 0.0, 0.0, 0.0));
        let nested = child(&mut world, order_group, "Nested Canvas", 1, rect(0.0, 0.0, 0.0, 0.0));
        world.entity_mut(nested).insert((UiCanvas::default(), SceneActive(false)));
        let old = child(&mut world, order_group, "Old", 7, rect(0.0, 0.0, 0.0, 0.0));
        for _ in 0..32 { world.spawn_empty(); }
        let mut button = |parent, name, index, id, x, color: [u8; 4]| {
            let entity = child(&mut world, parent, name, index, rect(x, 48.0, 80.0, 64.0));
            let color = color.map(|channel| f32::from(channel) / 255.0);
            world.entity_mut(entity).insert((SceneRecordId(id), UiImage { color, ..Default::default() }, UiButton {
                normal_color: color, hovered_color: color, focused_color: color, pressed_color: color, disabled_color: color, ..Default::default()
            }));
            entity
        };
        let a = button(p, "A", 10, 1, 32.0, RED);
        let b = button(p, "B", 30, 2, 64.0, BLUE);
        let c = button(p, "C", 70, 3, 0.0, BLACK);
        let d = button(q, "D", 4, 4, 192.0, GREEN);
        let e = button(q, "E", 20, 5, 224.0, YELLOW);
        world.entity_mut(c).insert(SceneActive(false));
        world.entity_mut(a).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2));
        start(&mut world, module);
        let mut fixture = Self { world, canvas: CanvasRuntime::default(), a, b, c, d, e, p, q, old, samples: 0 };
        fixture.canvas.begin_play(&mut fixture.world);
        fixture.layout();
        fixture
    }

    fn layout(&mut self) {
        self.canvas.layout_frame(&mut self.world, CanvasView::new(1, CanvasViewport::from_target(320, 200, 1.0), None));
    }

    fn action(&mut self, action: &str) {
        assert!(call_canvas_action(&mut self.world, self.a, action, self.b, 1), "{action}");
        let logs = self.world.non_send_mut::<ScriptHost>().drain_logs();
        if action == "abort" {
            assert_eq!(logs.len(), 1, "{logs:?}");
            assert!(format!("{:?}", logs[0]).contains("CSO-10 rollback"), "{logs:?}");
        } else {
            assert!(logs.is_empty(), "{action}: {logs:?}");
        }
    }

    fn keys<const N: usize>(&self, entities: [Entity; N], expected: [u32; N]) {
        assert_eq!(entities.map(|entity| self.world.get::<SiblingIndex>(entity).unwrap().0), expected);
    }

    fn pointer(&mut self, action: PointerAction, point: [f32; 2]) -> Option<u64> {
        self.canvas.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(point), time: 1 })
            .click.map(|click| self.world.get::<SceneRecordId>(click.button).unwrap().0)
    }

    fn click(&mut self, point: [f32; 2], expected: u64) {
        assert_eq!(self.pointer(PointerAction::Press(Left), point), None);
        assert_eq!(self.pointer(PointerAction::Release(Left), point), Some(expected));
    }

    fn color(&mut self, point: [f32; 2], expected: [u8; 4]) {
        let covers = |command: &CanvasDrawCommand<'_>| {
            matches!(command.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }) && !command.projected
                && command.rect.contains(point[0], point[1]) && command.clip.contains(point[0], point[1])
        };
        let commands = self.canvas.draw_commands(&self.world, |_, _, _| None);
        let actual = commands.iter().rfind(|command| covers(command)).map_or(BLACK, |command| command.color.map(|channel| (channel * 255.0).round() as u8));
        assert_eq!(actual, expected, "pixel {point:?}");
        self.samples += 1;
    }

    fn palette(&mut self, p: [u8; 4], q: [u8; 4]) {
        for (point, expected) in [(P, p), (Q, q), ([40.0, 80.0], RED), ([136.0, 80.0], BLUE),
            ([200.0, 80.0], GREEN), ([296.0, 80.0], YELLOW), ([160.0, 80.0], BLACK)] { self.color(point, expected); }
    }

    fn capture(&self) -> Option<Entity> { self.canvas.pointer_capture(MOUSE_POINTER_ID).map(|receiver| receiver.entity) }
}

fn replay_cases(module: &Module) -> String {
    let mut pixels = 0;
    for case in 1..=12 {
        let mut f = Fixture::new(module);
        let (a, b, c, d, e, p, q) = (f.a, f.b, f.c, f.d, f.e, f.p, f.q);
        match case {
            1 => { f.action("initial"); f.palette(BLUE, YELLOW); f.click(P, 2); f.click(Q, 5); }
            2 => { f.action("first"); f.keys([b, a, c], [0, 1, 2]); f.layout(); f.palette(RED, YELLOW); f.click(P, 1); f.click(Q, 5); }
            3 => { f.action("last"); f.keys([b, c, a], [0, 1, 2]); f.click(P, 1); f.click(Q, 5); f.palette(RED, YELLOW); }
            4 => {
                let revision = me_script::canvas_sibling_order_revision(&f.world);
                f.action("same"); f.keys([a, b, c], [10, 30, 70]);
                assert_eq!(me_script::canvas_sibling_order_revision(&f.world), revision);
                f.color(P, BLUE); f.click(P, 2);
                f.action("deferred-same"); f.keys([a, b, c], [0, 1, 2]);
            }
            5 => {
                f.action("other"); f.keys([e, d], [0, 1]); f.keys([a, b, c], [10, 30, 70]);
                assert_eq!([a, b, c, d, e].map(|entity| f.world.get::<ParentEntity>(entity).unwrap().0), [p, p, p, q, q]);
                f.click(Q, 4); f.click(P, 2); f.palette(BLUE, GREEN);
            }
            6 | 7 => {
                assert_eq!(f.pointer(PointerAction::Press(Left), P), None);
                assert_eq!(f.capture(), Some(b));
                f.action(if case == 6 { "first" } else { "hidden" });
                if case == 7 { f.keys([c, a, b], [0, 1, 2]); }
                f.layout();
                if case == 6 { f.palette(RED, YELLOW); } else { f.color(P, BLUE); }
                assert_eq!(f.capture(), Some(b));
                assert_eq!(f.pointer(PointerAction::Release(Left), P), (case == 7).then_some(2));
                assert!(f.canvas.take_pointer_cancels().is_empty());
                assert_eq!(f.capture(), None);
                if case == 6 {
                    f.click(P, 1);
                    let mut queued = Fixture::new(module);
                    add_enter_trigger(&mut queued);
                    assert_eq!(queued.pointer(PointerAction::Press(Left), P), None);
                    assert_eq!(queued.capture(), Some(queued.b));
                    queued.color(P, RED);
                    assert_eq!(queued.pointer(PointerAction::Release(Left), P), None);
                    assert!(queued.canvas.take_pointer_cancels().is_empty());
                    queued.click(P, 1);
                    pixels += queued.samples;
                }
            }
            8 => {
                let snapshot = me_scene::capture_scene_snapshot(&mut f.world, "sibling order");
                f.action("first"); f.pointer(PointerAction::Press(Left), P);
                assert_eq!(f.capture(), Some(a));
                f.color(P, RED);
                end_play_session(&mut f.world);
                assert_eq!(me_script::canvas_sibling_order_revision(&f.world), 0);
                let restored = me_scene::restore_scene_snapshot(&mut f.world, &snapshot);
                [f.a, f.b, f.c, f.p] = [a, b, c, p].map(|entity| restored[&entity.to_bits()]);
                f.keys([f.a, f.b, f.c], [10, 30, 70]);
                assert_eq!([f.a, f.b, f.c].map(|entity| f.world.get::<ParentEntity>(entity).unwrap().0), [f.p; 3]);
                start(&mut f.world, module);
                f.canvas.begin_play(&mut f.world);
                f.layout(); f.action("initial"); f.color(P, BLUE);
                assert_eq!(f.pointer(PointerAction::Release(Left), P), None);
                // Snapshot record IDs use previous entity bits. Check the remapped handle and its click count.
                f.pointer(PointerAction::Press(Left), P);
                assert_eq!(f.capture(), Some(f.b));
                assert!(f.pointer(PointerAction::Release(Left), P).is_some());
                assert_eq!(f.canvas.click_count(f.b), 1);
            }
            9 => {
                let dead = f.world.spawn_empty().id();
                let empty = rect(0.0, 0.0, 0.0, 0.0);
                child(&mut f.world, dead, "Detached", 0, empty);
                assert!(f.world.despawn(dead));
                let cycle = child(&mut f.world, p, "Cycle", 4, empty);
                let cyclic = child(&mut f.world, cycle, "Cyclic", 0, empty);
                f.world.entity_mut(cycle).insert(ParentEntity(cyclic));
                let parent = f.world.get::<ParentEntity>(f.old).unwrap().0;
                let next_generation = f.world.try_despawn_no_free(f.old).unwrap();
                let replacement = f.world.spawn_at(next_generation, (LocalTransform::default(), ParentEntity(parent), SceneName("Replacement".into()), SiblingIndex(7), empty)).unwrap().id();
                assert_eq!(replacement.index(), f.old.index());
                assert_ne!(replacement, f.old);
                f.action("invalid"); f.keys([b, c, a, replacement], [0, 1, 2, 7]);
                f.layout(); f.color(P, RED); f.color(Q, YELLOW); f.color([160.0, 80.0], BLACK);
            }
            10 => {
                f.action("batch"); f.action("read-batch"); f.keys([c, b, a], [0, 1, 2]);
                f.click(P, 1); f.color(P, RED);
                let mut failed = Fixture::new(module);
                failed.action("abort"); failed.keys([failed.a, failed.b, failed.c], [10, 30, 70]);
                failed.color(P, BLUE); failed.click(P, 2);
                pixels += failed.samples;
            }
            11 => {
                f.world.entity_mut(a).insert((SiblingIndex(30), SiblingOrdinal(4)));
                f.world.entity_mut(b).insert(SiblingOrdinal(9));
                f.world.entity_mut(c).remove::<SiblingIndex>();
                f.action("initial"); f.color(P, BLUE); f.action("first"); f.keys([b, a, c], [0, 1, 2]);
                assert_eq!([a, b].map(|entity| f.world.get::<SiblingOrdinal>(entity).unwrap().0), [4, 9]);
                f.click(P, 1); f.color(P, RED);
            }
            12 => {
                f.world.entity_mut(p).insert(UiLayoutGroup::default());
                for entity in [a, b] { f.world.entity_mut(entity).insert(UiLayoutElement { min_width: Some(80.0), preferred_width: Some(80.0), preferred_height: Some(64.0), ..Default::default() }); }
                let center = [40.0, 32.0];
                f.layout();
                let slots = [a, b].map(|entity| f.canvas.frame().layout_slot(entity).unwrap());
                f.color(center, RED); f.click(center, 1);
                f.action("first"); f.click(center, 2); f.color(center, BLUE);
                assert_eq!([b, a].map(|entity| f.canvas.frame().layout_slot(entity).unwrap()), slots);
            }
            _ => unreachable!(),
        }
        pixels += f.samples;
    }
    assert_eq!(pixels, 49);
    format!("CSO-01–12 passed; {pixels} draw-stream pixel samples")
}

fn add_enter_trigger(f: &mut Fixture) {
    use me_scene::{RuntimeCanvasEntityBinding, UiEventTrigger, UiEventTriggerBinding};
    f.world.entity_mut(f.b).insert(UiEventTrigger { pointer_enter: vec![UiEventTriggerBinding {
        target: RuntimeCanvasEntityBinding::bind(f.a), slot_id: Some(1), method: "reorderOnEnter".into(),
    }], ..Default::default() });
    f.canvas.set_canvas_event_trigger_input_active(&mut f.world, true);
    f.layout();
}

#[cfg(not(target_arch = "wasm32"))]
fn write_project(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    use me_scene::{RuntimeCanvasEntityBinding, UiEventTrigger, UiEventTriggerBinding};
    let mut f = Fixture::new(&());
    end_play_session(&mut f.world);
    let trigger = child(&mut f.world, f.p, "Reorder", 80, rect(160.0, 144.0, 32.0, 32.0));
    f.world.entity_mut(trigger).insert((UiImage::default(), UiEventTrigger { pointer_enter: vec![UiEventTriggerBinding {
        target: RuntimeCanvasEntityBinding::bind(f.a), slot_id: Some(1), method: "reorderB".into(),
    }], ..Default::default() }));
    std::fs::create_dir_all(root.join("assets"))?;
    let scene = me_scene::capture_scene_document(&mut f.world, "Canvas sibling order replay");
    me_scene::save_scene_ron(&root.join("assets/Main.mscene.ron"), &scene)?;
    std::fs::write(root.join(PATH), SOURCE)?;
    std::fs::write(root.join("meproject.ron"), r#"(schema_version: 1, name: "Canvas sibling order replay", engine_version: "2.0.0-alpha.0", template: Some(Canvas2D), startup_scene: "assets/Main.mscene.ron")"#)?;
    std::fs::write(root.join("player-replay.ron"), include_str!("canvas_sibling_order_player.ron"))?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => println!("QuickJS: {}", replay_cases(&())),
        [flag, root] if flag == "--write-project" => write_project(std::path::Path::new(root))?,
        _ => return Err("usage: canvas_sibling_order_replay [--write-project DIR]".into()),
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn report_panic(message: &str);
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn replay_canvas_sibling_order(module: Module) -> String {
    std::panic::set_hook(Box::new(|panic| report_panic(&panic.to_string())));
    replay_cases(&module)
}
