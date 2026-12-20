use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, World, WorldTransform};
use me_render::{Camera3D, CameraProjection, ExtractedScene, FrameCamera, extract::ExtractedCamera};
use me_scene::{CanvasGroup, CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasCameraBinding, SceneName, SceneScriptHost, UiCanvas};
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptHost, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};
use me_ui::UiRect;
use me_ui_bridge::{CanvasRuntime, CanvasView, CanvasViewport};
use std::sync::Arc;

#[cfg(not(feature = "canvas-layout-replay"))]
#[path = "../src/canvas_layout_flush_replay.rs"]
mod canvas_script_layout_flush;
#[cfg(feature = "canvas-layout-replay")]
use me_ui_bridge::canvas_layout_flush_replay as canvas_script_layout_flush;
#[path = "fixtures/canvas_script_scroll_position.rs"]
mod canvas_script_scroll_position;

const PATH: &str = "canvas_script_coordinates.js";
const BEHAVIOR: &str = include_str!("fixtures/canvas_script_coordinates.js");

#[derive(Clone, Copy)]
struct ReplaySource {
    path: &'static str,
    behavior: &'static str,
}

impl ScriptSourceLoader for ReplaySource {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        assert_eq!(path, self.path);
        let executable_js = format!("export default {};", self.behavior);
        let content_blake3 = *blake3::hash(executable_js.as_bytes()).as_bytes();
        Ok(LoadedScriptModule {
            module_specifier: path.into(), executable_js, content_blake3,
            #[cfg(not(target_arch = "wasm32"))]
            source_map_v3: None,
        })
    }
}

fn begin_replay(world: &mut World, source: ReplaySource) {
    #[cfg(target_arch = "wasm32")]
    {
        let namespace = js_sys::eval(&format!("({{ default: {} }})", source.behavior)).unwrap();
        let mut modules = me_script::WebJsModules::default();
        modules.insert(source.path, source.load(None, source.path).unwrap().content_blake3, namespace).unwrap();
        world.insert_non_send(modules);
    }
    let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(source));
    me_script::begin_play_session(world, options).unwrap();
}

fn replay_phase(world: &mut World, runner: Entity, phase: u32) {
    me_script::call_canvas_entity_click(world, runner, phase);
    let diagnostics = world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
    assert!(diagnostics.is_empty(), "phase {phase}: {:?}", diagnostics.iter().map(|log| log.formatted_message()).collect::<Vec<_>>());
    assert_eq!(world.get::<LocalTransform>(runner).unwrap().translation_vec().x, (phase + 1) as f32, "phase {phase} did not commit its marker");
}

fn rect(position: [f32; 2], size: [f32; 2], pivot: [f32; 2], rotation_degrees: f32) -> RectTransform {
    RectTransform { anchor_min: [0.; 2], anchor_max: [0.; 2], anchored_position: position, size_delta: size, pivot, rotation_degrees }
}

fn child(world: &mut World, parent: Entity, name: &str, rect: RectTransform) -> Entity {
    world.spawn((ParentEntity(parent), SceneName(name.into()), rect)).id()
}

fn replace_child(world: &mut World, stale: Entity, parent: Entity, name: &str, rect: RectTransform) -> Entity {
    let replacement = world.despawn_no_free(stale).unwrap();
    assert_eq!(replacement.index(), stale.index());
    assert_ne!(replacement.generation(), stale.generation());
    world.spawn_at(replacement, (ParentEntity(parent), SceneName(name.into()), rect)).unwrap();
    replacement
}

fn frame_camera(entity: Entity, target: [u32; 2], tier: u32, projection: CameraProjection) -> FrameCamera {
    let mut camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, if tier == 0 { 625.0 / 375.0 } else { 1.6 }, 1.0, 10.0);
    if projection == CameraProjection::Orthographic {
        camera.projection = projection;
        camera.proj = Mat4::from_cols_array(&[0.1, 0.0, 0.0, 0.0, 0.0, 0.1, 0.0, 0.0, 0.0, 0.0, -1.0 / 9.0, 0.0, 0.0, 0.0, -1.0 / 9.0, 1.0]);
    }
    let scene = ExtractedScene { active_camera: Some(entity), camera, ..Default::default() };
    let mut frame = scene.frame_camera(target, 4096).unwrap();
    (frame.projection_rect, frame.visible_rect) = if tier == 0 {
        ([125,100,625,375], [125,100,625,375])
    } else {
        ([-96,120,960,600], [0,120,864,600])
    };
    frame
}

fn world_plane(world: &mut World, entity: Entity, x: Vec3, origin: Vec3) {
    let matrix = Mat4::from_cols(x.extend(0.0), Vec3::Y.extend(0.0), x.cross(Vec3::Y).extend(0.0), origin.extend(1.0));
    world.entity_mut(entity).insert(WorldTransform { matrix: matrix.to_cols_array() });
}

struct ReplayScene {
    overlay: Entity,
    camera: Entity,
    other_camera: Entity,
    camera_root: Entity,
    world_root: Entity,
    runner: Entity,
    base: RectTransform,
}

fn spawn_replay_scene(world: &mut World) -> ReplayScene {
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1.25, ..Default::default() };
    let overlay = world.spawn((UiCanvas::default(), scaler)).id();
    let base = rect([100.25,70.5], [40.,20.], [0.25,0.75], 0.0);
    child(world, overlay, "overlay", base);
    let parent = child(world, overlay, "rotated", rect([160.25,110.5], [80.,60.], [0.;2], 90.0));
    child(world, parent, "nested", rect([30.5,20.25], [40.,20.], base.pivot, -45.0));
    let mask = child(world, overlay, "mask", rect([0.;2], [1.;2], [0.;2], 0.0));
    world.entity_mut(mask).insert((RectMask2D::default(), CanvasGroup { blocks_raycasts: false, ..Default::default() }));
    child(world, mask, "clipped", base);
    child(world, overlay, "zero", RectTransform { size_delta: [0.,20.], ..base });
    world.spawn((base, SceneName("orphan".into())));
    let camera = world.spawn(Camera3D::default()).id();
    let other_camera = world.spawn(Camera3D::default()).id();
    let binding = RuntimeCanvasCameraBinding::bind(camera);
    let camera_root = world.spawn((UiCanvas { render_mode: CanvasRenderMode::ScreenSpaceCamera, camera_binding: binding,
        plane_distance: 4.0, ..Default::default() }, scaler)).id();
    child(world, camera_root, "camera", rect([20.25,90.5], base.size_delta, base.pivot, 0.0));
    let world_root = world.spawn((UiCanvas { render_mode: CanvasRenderMode::WorldSpace, camera_binding: binding,
        world_pixels_per_unit: 20.0, ..Default::default() }, RectTransform { size_delta: [80.,60.], ..Default::default() }, LocalTransform::default(), SceneName("world".into()))).id();
    let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2);
    let runner = world.spawn((LocalTransform::default(), slots)).id();
    ReplayScene { overlay, camera, other_camera, camera_root, world_root, runner, base }
}

fn replay_tier(tier: u32, world: &mut World, runtime: &mut CanvasRuntime, scene: &ReplayScene) {
    let (slot, target_size, dpi_scale) = if tier == 0 { ([24.,40.,800.,500.], [1000,625], 1.25) }
        else { ([100.,28.,1024.,640.], [1536,960], 1.5) };
    let [x, y, width, height] = slot;
    let viewport = CanvasViewport { window_slot: UiRect { x, y, width, height }, target_size, dpi_scale };
    let ReplayScene { overlay, camera, other_camera, camera_root, world_root, runner, base } = *scene;
    let stale = child(world, overlay, "stale", base);
    let binding = RuntimeCanvasCameraBinding::bind(camera);
    let replay = |world: &mut World, step| replay_phase(world, runner, 100 * tier + step);
    let view = |projection| CanvasView::new(u64::from(tier) + 1, viewport, Some(frame_camera(camera, target_size, tier, projection)));
    let orthographic = view(CameraProjection::Orthographic);
    let perspective = view(CameraProjection::Perspective);

    let publish = |runtime: &mut CanvasRuntime, world: &mut World, view| { runtime.layout_frame(world, view); };
    let previous_view = runtime.frame().view();
    runtime.prepare_script_viewport(world, viewport);
    if let Some(previous_view) = previous_view { publish(runtime, world, previous_view); }
    replay(world, 0);
    world.get_mut::<UiCanvas>(overlay).unwrap().pixel_perfect = true;
    world_plane(world, world_root, Vec3::new(0.6, 0.0, 0.8), Vec3::new(0.5, -0.25, -4.0));
    publish(runtime, world, perspective);
    replay(world, 1);
    publish(runtime, world, orthographic);
    replay(world, 20);
    world.get_mut::<UiCanvas>(overlay).unwrap().pixel_perfect = false;
    publish(runtime, world, orthographic);
    replay(world, 2);
    let replacement = replace_child(world, stale, overlay, "replacement", base);
    publish(runtime, world, perspective);
    replay(world, 3);
    #[cfg(not(target_arch = "wasm32"))]
    println!("QuickJS CSC-11 tier {tier}: replacement and stale handle queries passed, callback write committed");

    for root in [camera_root, world_root] {
        world.get_mut::<UiCanvas>(root).unwrap().camera_binding = RuntimeCanvasCameraBinding::Missing(999);
    }
    publish(runtime, world, perspective);
    replay(world, 4);
    for root in [camera_root, world_root] {
        world.get_mut::<UiCanvas>(root).unwrap().camera_binding = RuntimeCanvasCameraBinding::Unassigned;
    }
    publish(runtime, world, perspective);
    replay(world, 5);
    for root in [camera_root, world_root] {
        world.get_mut::<UiCanvas>(root).unwrap().camera_binding = binding;
    }
    world.get_mut::<Camera3D>(camera).unwrap().active = false;
    publish(runtime, world, perspective);
    replay(world, 6);
    world.get_mut::<Camera3D>(camera).unwrap().active = true;
    let other = frame_camera(other_camera, target_size, tier, CameraProjection::Perspective);
    publish(runtime, world, CanvasView::new(perspective.id, viewport, Some(other)));
    replay(world, 7);
    let mut invalid_view = perspective;
    invalid_view.viewport.window_slot.width = 0.0;
    runtime.prepare_script_viewport(world, invalid_view.viewport);
    publish(runtime, world, invalid_view);
    replay(world, 8);
    runtime.prepare_script_viewport(world, viewport);
    let mut invalid_view = perspective;
    let invalid_scene = ExtractedScene { active_camera: Some(camera), camera: ExtractedCamera { proj: Mat4::ZERO, ..Default::default() }, ..Default::default() };
    invalid_view.camera = invalid_scene.frame_camera(target_size, 4096);
    assert!(invalid_view.camera.is_none());
    publish(runtime, world, invalid_view);
    replay(world, 9);
    world.entity_mut(camera).remove::<Camera3D>();
    publish(runtime, world, perspective);
    replay(world, 21);
    world.entity_mut(camera).insert(Camera3D::default());

    for (step, delta) in [(10, 0.0_f32), (11, 5e-7), (12, 2e-6)] {
        world_plane(world, world_root, Vec3::new(delta, 0.0, (1.0 - delta * delta).sqrt()), Vec3::new(0.0, 0.0, -4.0));
        publish(runtime, world, perspective);
        replay(world, step);
    }
    for (step, z) in [(13, -0.5), (14, -1.0), (15, -12.0)] {
        world_plane(world, world_root, Vec3::X, Vec3::new(0.0, 0.0, z));
        publish(runtime, world, perspective);
        replay(world, step);
    }
    replay(world, 16);

    world_plane(world, world_root, Vec3::X, Vec3::new(0.0, 0.0, -4.0));
    publish(runtime, world, perspective);
    replay(world, 17);
    let moved = world.get::<LocalTransform>(world_root).unwrap().translation_vec();
    assert_eq!(moved, Vec3::new(0.5, 0.0, -4.0));
    world_plane(world, world_root, Vec3::X, moved);
    replay(world, 18);
    publish(runtime, world, perspective);
    replay(world, 19);
    assert!(world.despawn(replacement));
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run_canvas_script_coordinates() {
    let mut runtime = CanvasRuntime::default();
    let mut world = World::new();
    let scene = spawn_replay_scene(&mut world);
    let source = ReplaySource { path: PATH, behavior: BEHAVIOR };
    begin_replay(&mut world, source);
    replay_tier(0, &mut world, &mut runtime, &scene);
    replay_tier(1, &mut world, &mut runtime, &scene);
    me_script::end_play_session(&mut world);
    begin_replay(&mut world, source);
    replay_phase(&mut world, scene.runner, 100);
    me_script::end_play_session(&mut world);
}

struct ComponentReplay {
    world: World,
    view: CanvasView,
}

impl ComponentReplay {
    fn new() -> Self {
        let mut world = World::new();
        world.init_resource::<CanvasRuntime>();
        let [width, height] = canvas_script_layout_flush::SIZE;
        let view = CanvasView::new(1, CanvasViewport::from_target(width, height, 1.0), None);
        Self { world, view }
    }
}

impl canvas_script_layout_flush::Host for ComponentReplay {
    fn world(&self) -> &World { &self.world }
    fn world_mut(&mut self) -> &mut World { &mut self.world }
    fn start(&mut self) {
        let options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
        let options = canvas_script_layout_flush::script_options(&mut self.world, options);
        me_script::begin_play_session(&mut self.world, options).unwrap();
    }
    fn prepare_view(&mut self, [width, height]: [u32; 2]) {
        self.view = CanvasView::new(1, CanvasViewport::from_target(width, height, 1.0), None);
        self.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.prepare_script_view(world, self.view, None));
    }
    fn frame(&mut self) {
        self.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.layout_frame(world, self.view); });
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run_canvas_script_layout_flush() -> String {
    canvas_script_layout_flush::run(ComponentReplay::new, |_| {})
}

// A passive Canvas may host scripts on descendants without claiming input.
// The first callback can precede the first layout of the Game view.
#[cfg(not(target_arch = "wasm32"))]
fn replay_passive_canvas_size() {
    let mut runtime = CanvasRuntime::default();
    let mut world = World::new();
    let scaler = CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 2.0, ..Default::default() };
    let canvas = world.spawn((UiCanvas::default(), SceneName("passive".into()), scaler,
        rect([0.; 2], [360., 640.], [0.5; 2], 0.))).id();
    let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2);
    let runner = world.spawn((LocalTransform::default(), slots, ParentEntity(canvas),
        rect([0.; 2], [37., 54.], [0.5; 2], 0.))).id();
    let behavior = r#"{
        onCanvasClick(ctx, phase) {
            const size = ctx.getCanvasSize(ctx.findEntityByName("passive"));
            const [w, h] = [[360, 640], [400, 300], [500, 300]][phase];
            if (!size || size[0] !== w || size[1] !== h || ctx.getCanvasSize(ctx.entity) !== null) {
                throw new Error("Unexpected passive Canvas size " + JSON.stringify(size));
            }
            ctx.setPosition(ctx.entity, [phase + 1, 0, 0]);
        }
    }"#;
    begin_replay(&mut world, ReplaySource { path: PATH, behavior });
    replay_phase(&mut world, runner, 0);
    for (phase, width) in [(1, 800), (2, 1000)] {
        let view = CanvasView::new(1, CanvasViewport::from_target(width, 600, 1.0), None);
        runtime.prepare_script_view(&mut world, view, None);
        runtime.layout_frame(&mut world, view);
        replay_phase(&mut world, runner, phase);
        assert!(world.get::<me_script::ScriptCanvasState>(canvas).is_none());
    }
    me_script::end_play_session(&mut world);
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(index) = std::env::args_os().position(|arg| arg == "--clf-jsonl") {
            let path = std::env::args_os().nth(index + 1).expect("--clf-jsonl requires a path");
            let writer = std::fs::File::create(path).unwrap();
            canvas_script_layout_flush::write_jsonl(writer, "component", ComponentReplay::new).unwrap();
            return;
        }
        if std::env::args().any(|arg| arg == "--cspos") {
            println!("{}", canvas_script_scroll_position::run_canvas_script_scroll_position());
            return;
        }
        replay_passive_canvas_size();
        println!("QuickJS passive Canvas: startup and resize passed");
        run_canvas_script_coordinates();
        println!("QuickJS CSC-01..15: 45 callback phases passed");
        println!("{}", run_canvas_script_layout_flush());
    }
}
