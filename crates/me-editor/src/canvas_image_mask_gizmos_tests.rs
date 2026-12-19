use super::*;
use crate::{compositor::EditorCompositor, workspace::find_rect};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{CanvasDraw, RenderPipelineAsset};
use me_scene::RectTransform;
use me_ui::paint::{PaintOutput, ViewportSlotRect};
use me_ui_bridge::{CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, PointerAction, MOUSE_POINTER_ID};
use std::path::{Path, PathBuf};

const SIZE: [u32; 2] = [1280, 720];
const VIEW: UiRect = UiRect { x: 0.0, y: 0.0, width: SIZE[0] as f32, height: SIZE[1] as f32 };
const PACK: &str = "assets/canvas-image-mask";

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn setup() -> (Project, App, EditorState, EditorCompositor) {
    let root = std::env::current_dir().ok().filter(|root| root.join(PACK).is_dir())
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let project = Project(root.join("tmp/docs-artifacts/canvas-image-mask").join(format!("scene-probe-{}-{stamp}", std::process::id())));
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project.0.join(PACK)).unwrap();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let compositor = EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut app = crate::build_editor_app(true);
    app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    let mut state = EditorState::for_project(project.0.clone(), project.0.join("assets"));
    state.set_mask_checks(&mut app, true);
    state.open_scene_document(&project.0.join(PACK).join("scenes/Main.mscene.ron"), &mut app).unwrap();
    app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    state.scene_is_2d = true;
    state.show_grid = false;
    state.cam_target = me_base::Vec3::ZERO;
    state.cam_distance = state.canvas_reference(&mut app.world).window_slot.height * (0.005 / 0.45);
    (project, app, state, compositor)
}

fn capture(compositor: &mut EditorCompositor, app: &mut App, state: &mut EditorState, view_id: u32) -> Vec<u8> {
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id, rect: VIEW });
    let (scene, _, game) = compositor.prepare_views(app, state, &paint);
    let (scene, w, h) = if view_id == 0 { scene } else { game }.unwrap();
    assert_eq!([w, h], SIZE);
    let canvas = CanvasDraw { primitives: compositor.canvas.primitives(view_id), glyph_atlas: Some(&compositor.canvas_atlas) };
    compositor.scene_renderer.render_headless_capture_with_draws(&scene, w, h, canvas).unwrap().0
}

fn pixel(data: &[u8], [x, y]: [u32; 2]) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    data[offset..offset + 4].try_into().unwrap()
}

#[cfg(test)]
#[derive(Clone, Default)]
struct MaskWarnings(std::sync::Arc<std::sync::Mutex<Vec<(u64, u64)>>>);

#[cfg(test)]
impl tracing::Subscriber for MaskWarnings {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN && metadata.target() == "me_ui_bridge::canvas_input"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id { tracing::span::Id::from_u64(1) }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        #[derive(Default)]
        struct Fields { missing: bool, view: Option<u64>, entity: Option<u64> }
        impl tracing::field::Visit for Fields {
            fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
                match field.name() { "view_id" => self.view = Some(value), "node_id" => self.entity = Some(value), _ => {} }
            }
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "reason" { self.missing = format!("{value:?}") == "MissingMaskSprite"; }
            }
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.missing && let Some(pair) = fields.view.zip(fields.entity) { self.0.lock().unwrap().push(pair); }
    }
}

#[test]
fn native_game_reference_mask_warnings_confirm_once_after_publication() {
    let (project, mut app, mut state, mut compositor) = setup();
    // Keep separate live dispatchers for both hosts. With just one, a
    // concurrent test can register the shared callsite against its own
    // thread's empty default and cache "never" for the capturing thread.
    let immediate_warnings = MaskWarnings::default();
    let immediate_trace = tracing::dispatcher::Dispatch::new(immediate_warnings.clone());
    let warnings = MaskWarnings::default();
    let _trace = tracing::subscriber::set_default(warnings.clone());
    app.world.remove_resource::<me_ui_bridge::CanvasMaskAssets>();
    let entities: Vec<_> = app.world.query::<(me_ecs::Entity, &me_scene::SceneName)>().iter(&app.world)
        .filter_map(|(entity, name)| matches!(name.0.as_str(), "Mask_MissingSlice" | "Mask_HideGraphic").then_some((name.0.clone(), entity))).collect();
    let missing = entities.iter().find(|(name, _)| name == "Mask_MissingSlice").unwrap().1;
    let good = entities.iter().find(|(name, _)| name == "Mask_HideGraphic").unwrap().1;
    let original = app.world.get::<UiImage>(missing).unwrap().clone();
    let repaired = app.world.get::<UiImage>(good).unwrap().clone();
    let expected = (2, missing.to_bits());
    let read_warnings = || warnings.0.lock().unwrap().clone();

    state.refresh_canvas_reference(&mut app);
    state.log_canvas_diagnostics(&mut app);
    assert!(state.game_input.pending_mask_checks.as_ref().unwrap().len() > 1);
    assert!(read_warnings().is_empty());
    let pending = state.game_input.pending_mask_checks.as_ref().unwrap().len();
    let mut isolated = crate::build_editor_app(true);
    state.finish_mask_checks(&mut isolated);
    assert_eq!(state.game_input.pending_mask_checks.as_ref().unwrap().len(), pending);
    assert!(read_warnings().is_empty());
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert_eq!(read_warnings(), [expected]);
    assert!(state.game_input.pending_mask_checks.as_ref().unwrap().is_empty());
    assert_eq!(state.console_logs.iter().filter(|entry| entry.message.contains("reason=MissingMaskSprite")).count(), 1);

    state.refresh_canvas_reference(&mut app);
    // This time no normal drain: publication must still consume deferred issues.
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert_eq!(read_warnings(), [expected]);
    *app.world.get_mut::<UiImage>(missing).unwrap() = repaired;
    state.refresh_canvas_reference(&mut app);
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert_eq!(read_warnings(), [expected]);
    *app.world.get_mut::<UiImage>(missing).unwrap() = original;
    state.refresh_canvas_reference(&mut app);
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert_eq!(read_warnings(), [expected, expected]);

    // A separate Runtime keeps default immediate WARN semantics even in this World.
    let mut immediate = CanvasRuntime::default();
    tracing::dispatcher::with_default(&immediate_trace, || {
        immediate.layout_frame(&mut app.world, CanvasView::new(2, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0), None));
    });
    assert_eq!(*immediate_warnings.0.lock().unwrap(), [expected]);
    assert_eq!(read_warnings(), [expected, expected]);

    state.open_scene_document(&project.0.join(PACK).join("scenes/Main.mscene.ron"), &mut app).unwrap();
    app.world.remove_resource::<me_ui_bridge::CanvasMaskAssets>();
    state.refresh_canvas_reference(&mut app);
    assert_eq!(read_warnings(), [expected, expected], "replaced runtime emitted provisional warnings");
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert_eq!(read_warnings().len(), 3, "replaced runtime lost confirmed warning");
    assert_eq!(*immediate_warnings.0.lock().unwrap(), [expected]);
}

#[cfg_attr(test, test)]
pub(crate) fn image_mask_scene_fixture_probe_pick_and_ghost() {
    use me_platform::MouseButton::Left;
    let (_project, mut app, mut state, mut compositor) = setup();
    let game_before = capture(&mut compositor, &mut app, &mut state, 2);
    assert!(state.game_input.pending_mask_checks.as_ref().unwrap().is_empty());
    let scene_before = capture(&mut compositor, &mut app, &mut state, 0);
    let frame = crate::rect_tool::viewport_frame(&mut app, VIEW, &state);
    let game_view = CanvasView::new(2, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0), None);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut app.world);
    runtime.layout_frame(&mut app.world, game_view);
    for (cursor, expected, verdict) in [
        ([176.0, 176.0], "Btn_UnderHole", "Pass-through Hole"),
        ([112.0, 176.0], "Btn_MaskedA1", "Pass"),
        ([400.0, 176.0], "Btn_UnderBandA2", "Pass-through Cutoff"),
        ([256.0, 456.0], "Btn_UnderNestC", "Pass-through"),
        ([800.0, 528.0], "Btn_SafeUnderMissing", "Fail-Closed Pass-through (Missing Slice #9999)"),
    ] {
        let probe = probe_mask_ray(&frame, &app.world, frame.image_mask_sampler(), cursor);
        let hit = probe.hit.unwrap();
        let winner = hit.button.unwrap_or(hit.entity);
        assert_eq!(name(&app.world, winner), expected, "{cursor:?} {probe:?}");
        assert!(probe.verdict.starts_with(verdict), "{cursor:?} {probe:?}");
        for action in [PointerAction::Press(Left), PointerAction::Release(Left)] {
            let result = runtime.route_pointer(&mut app.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(cursor), time: 1 });
            assert_eq!(result.hit.map(|hit| hit.entity), Some(hit.entity));
        }
        if cursor == [400.0, 176.0] { assert!(probe.detail.contains("u8=102"), "{probe:?}"); }
        if cursor == [256.0, 456.0] { assert_eq!(probe.detail.matches(" · ").count(), 4, "{probe:?}"); }
    }

    let position = [568.0, 176.0];
    let hidden = crate::rect_tool::pick(&mut app, &state, position, VIEW).unwrap();
    assert_eq!(name(&app.world, hidden), "Mask_HideGraphic");
    let broken = crate::rect_tool::pick(&mut app, &state, [800.0, 528.0], VIEW).unwrap();
    assert_eq!(name(&app.world, broken), "Mask_MissingSlice");
    let missing = state.console_logs.iter().filter(|log| log.message.contains("reason=MissingMaskSprite"))
        .map(|log| log.message.as_str()).collect::<Vec<_>>();
    assert!(!missing.is_empty());
    assert!(missing.iter().all(|message| message.contains(&format!("entity={} ", broken.to_bits()))), "{missing:?}");
    state.select_entity(Some(hidden), &app);
    state.set_rect_tool(true);
    state.show_gizmos = true;
    let before = *app.world.get::<RectTransform>(hidden).unwrap();
    let mut drag = crate::rect_tool::begin(&mut app, &state, position, VIEW).expect("hidden mask author drag");
    assert!(crate::rect_tool::update(&mut drag, [580.0, 182.0], false, false, &state, &mut app, Some(VIEW)));
    crate::rect_tool::finish(drag, &mut state, &mut app, Some(VIEW));
    assert_ne!(*app.world.get::<RectTransform>(hidden).unwrap(), before);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(*app.world.get::<RectTransform>(hidden).unwrap(), before);

    state.tools.scene_mask_aperture_preview = true;
    state.scene_mask_clip = false;
    let scene_ghost = capture(&mut compositor, &mut app, &mut state, 0);
    let game_after = capture(&mut compositor, &mut app, &mut state, 2);
    for point in [[112, 176], [256, 536], [568, 176]] { assert_eq!(pixel(&scene_before, point), pixel(&scene_ghost, point), "{point:?}"); }
    for point in [[176, 176], [400, 176], [800, 528]] { assert_ne!(pixel(&scene_before, point), pixel(&scene_ghost, point), "{point:?}"); }
    assert_eq!(game_before.len(), game_after.len());
    let game_max = game_before.iter().zip(&game_after).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
    assert_eq!(game_max, 0, "maximum Game channel delta");
    let mut unchanged = 0;
    for node in frame.nodes.iter().filter(|node| matches!(name(&app.world, node.entity), "Btn_MaskedA1" | "Btn_MaskedA2" | "Btn_DeepTarget" | "Btn_RotClippedSquare")) {
        let [l, t, r, b] = raster::pixel_rect(&frame, node.target_rect).unwrap();
        for y in t..b {
            for x in l..r {
                if frame.window_to_local(node.entity, raster::target_point(x, y)).is_some_and(|p| p.in_view && p.in_frustum && p.in_rect && p.in_clip) {
                    assert_eq!(pixel(&scene_before, [x, y]), pixel(&scene_ghost, [x, y]), "visible sample [{x}, {y}]");
                    unchanged += 1;
                }
            }
        }
    }
    assert!(unchanged > 0);

    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle { width: Some(640.0), height: Some(480.0), ..Default::default() });
    tree.set_root(root);
    let scene = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle { width: Some(640.0), height: Some(360.0), ..Default::default() });
    tree.add_child(root, scene);
    tree.compute_layout(640.0, 480.0);
    state.hovered = "scene_view".into();
    state.camera_follow_gizmo.cursor = [88.0, 88.0];
    state.tools.scene_mask_aperture_preview = false;
    state.show_gizmos = true;
    state.selected = None;
    assert!(!attach(&mut tree, &mut app, &state));
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with("scene_view::im_")));
    state.selected = Some(hidden);
    assert!(attach(&mut tree, &mut app, &state));
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::im_local_quad"));
    state.tools.scene_mask_aperture_preview = true;
    assert!(attach(&mut tree, &mut app, &state));
    for id in ["im_local_quad", "im_pass", "im_hole_hatch", "im_threshold", "im_probe_cross", "im_ray_probe::Verdict", "im_ray_probe::Detail", "im_aperture_legend"] {
        assert!(tree.iter().any(|(_, node)| node.name == format!("scene_view::{id}")), "{id}");
    }
    assert!(tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::im_")).all(|(_, node)| node.style.corner_radius == 0.0));
    // A genuinely missing sprite must still be reported after publication.
    let target = state.selected.unwrap();
    let mut image = app.world.get_mut::<UiImage>(target).unwrap();
    image.sprite_path = "assets/does-not-exist.png".to_owned();
    image.sprite_guid = None;
    state.refresh_canvas_reference(&mut app);
    state.log_canvas_diagnostics(&mut app);
    compositor.canvas.sync_mask_assets(&mut app, &mut state, &mut compositor.scene_renderer);
    assert!(state.console_logs.iter().any(|log| log.message.contains("reason=MissingMaskSprite")
        && log.message.contains(&format!("entity={} ", target.to_bits()))));
    eprintln!("IM Scene fixture: five runtime winners, hidden/closed author pick and undo, {unchanged} visible pixels zero LSB, three ghost points, Game zero LSB");
}

#[cfg_attr(test, test)]
pub(crate) fn image_mask_scene_toolbar_and_hotkey_contract() {
    use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
    use winit::keyboard::{KeyCode::KeyM, ModifiersState};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(PathBuf::new(), PathBuf::new());
    state.scene_is_2d = true;
    state.focus_panel = FocusPanel::Scene;
    assert!(!state.tools.scene_mask_aperture_preview);
    let mut input = EditorInputController::default();
    input.modifiers = ModifiersState::ALT;
    for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
        input.route_key(EditorKeyInput { code: Some(KeyM), pressed, repeat, text: None }, &mut state, &mut app, None);
    }
    assert!(state.tools.scene_mask_aperture_preview);
    for width in [380.0, 520.0, 720.0] {
        let mut tree = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut tree, &mut app, &state, width, 520.0);
        tree.set_root(root);
        tree.compute_layout(width, 520.0);
        let button = find_rect(&tree, TOGGLE).unwrap();
        let clip = find_rect(&tree, "Btn_SceneToggleMaskClip").unwrap();
        assert!(button.x >= clip.x + clip.width && button.x + button.width <= width, "{width}");
        assert_eq!(crate::controls_ctx::hover_name(&tree, button.x + button.width * 0.5, button.y + button.height * 0.5), TOGGLE);
    }
    assert!(state.canvas_control_menu(&mut app, TOGGLE));
    assert!(!state.tools.scene_mask_aperture_preview && !state.scene_dirty);
    state.scene_is_2d = false;
    input.route_key(EditorKeyInput { code: Some(KeyM), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(!state.tools.scene_mask_aperture_preview);
}
