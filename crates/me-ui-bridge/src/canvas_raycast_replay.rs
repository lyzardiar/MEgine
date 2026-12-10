//! Headless replay of the Canvas raycast contract against the shared Game layout and script VM.

use crate::{CanvasRuntime, CanvasView, CanvasViewport, PointerAction, CanvasPointerSample, MOUSE_POINTER_ID};
use crate::canvas_mask::{CanvasImageAlphaSnapshot, CanvasMaskAssets};
use crate::canvas_screen::{CanvasScreenCamera, CanvasScreenPlan};
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, Mat4, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, WorldTransform};
use me_platform::MouseButton::Left;
use me_render::{Camera3D, ExtractedScene, extract::ExtractedCamera, sprite_assets::SpriteSampling};
use me_scene::{CanvasGroup, CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, RectMask2D, RectTransform,
    RuntimeCanvasEntityBinding, SceneName, SceneScriptHost, ScrollRect, UiButton, UiCanvas, UiImage, UiText};
use me_script::{CanvasRaycastHit, LoadedScriptModule, ScriptCanvasCoordinates, ScriptComponents, ScriptError, ScriptHost, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};
use me_ui::{ShapedTextMetrics, UiRect};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

const PATH: &str = "canvas_raycast_replay.js";
const BEHAVIOR: &str = include_str!("canvas_raycast_replay.js");
const P: [f32; 2] = [84.0, 90.0];
const R: [f32; 4] = [40.0, 30.0, 100.0, 60.0];
const DPI_SCALE: f32 = 2.0;

struct Source;

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        assert_eq!(path, PATH);
        let executable_js = format!("export default {BEHAVIOR};");
        let content_blake3 = *blake3::hash(executable_js.as_bytes()).as_bytes();
        Ok(LoadedScriptModule {
            module_specifier: PATH.into(), executable_js, content_blake3,
            #[cfg(not(target_arch = "wasm32"))]
            source_map_v3: None,
        })
    }
}

struct Replay {
    world: World,
    runtime: CanvasRuntime,
    view: CanvasView,
    runner: Entity,
    layouts: Arc<AtomicUsize>,
}

impl Replay {
    fn new(id: u64, preload: &impl Fn(&mut World, &str, &str, [u8; 32])) -> Self {
        let mut world = World::new();
        let slots = ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: PATH.into(), ..Default::default() }], 2);
        let runner = world.spawn((LocalTransform::default(), slots)).id();
        let module = Source.load(None, PATH).unwrap();
        preload(&mut world, PATH, BEHAVIOR, module.content_blake3);
        let mut options = ScriptSessionOptions::editor(".", None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(Source));
        me_script::begin_play_session(&mut world, options).unwrap();

        let layouts = Arc::new(AtomicUsize::new(0));
        let count = layouts.clone();
        world.insert_resource(crate::CanvasLayoutMeasure::new(move |_, text, _| {
            count.fetch_add(1, Ordering::Relaxed);
            let lines = text.lines().count();
            Ok(Some(ShapedTextMetrics { width: 16.0, height: lines as f32 * 12.0, line_height: 12.0, line_count: lines, ..Default::default() }))
        }));
        let viewport = CanvasViewport { window_slot: UiRect { x: 24.0, y: 40.0, width: 320.0, height: 200.0 }, target_size: [640, 400], dpi_scale: DPI_SCALE };
        let mut runtime = CanvasRuntime::default();
        runtime.canvas_event_trigger_trace_step("CRA", 0);
        Self { world, runtime, view: CanvasView::new(id, viewport, None), runner, layouts }
    }

    fn publish(&mut self, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
        self.runtime.prepare_script_view(&mut self.world, self.view, None);
        layout(&mut self.world, &mut self.runtime, self.view);
    }

    fn check(&mut self, point: [f32; 2], expected: &[(Entity, Entity, bool)]) {
        let hits = self.world.get_resource::<ScriptCanvasCoordinates>().unwrap().raycast_all(point);
        let expected: Vec<_> = expected.iter().map(|&(entity, canvas, interactable)| CanvasRaycastHit { entity, canvas, interactable }).collect();
        assert_eq!(hits, expected, "Canvas raycast stack at {point:?}");
        let raw = self.runtime.frame().hit_test_detail(point).map(|hit| CanvasRaycastHit { entity: hit.entity, canvas: hit.canvas, interactable: hit.interactable });
        assert_eq!(raw.as_ref(), expected.first(), "Raw Canvas pointer hit at {point:?}");
    }

    fn phase(&mut self, phase: u32) {
        self.runtime.take_canvas_event_trigger_trace();
        self.runtime.take_canvas_event_trigger_routes();
        let before = self.layouts.load(Ordering::Relaxed);
        let publication = self.world.get_resource::<ScriptCanvasCoordinates>().cloned();
        let focus = self.runtime.focused_entity();
        let capture = self.runtime.pointer_capture(MOUSE_POINTER_ID);
        me_script::call_canvas_entity_click(&mut self.world, self.runner, phase);
        let diagnostics = self.world.get_non_send_mut::<ScriptHost>().unwrap().drain_logs();
        assert!(diagnostics.is_empty(), "CRA phase {phase}: {:?}", diagnostics.iter().map(|log| log.formatted_message()).collect::<Vec<_>>());
        assert_eq!(self.world.get::<LocalTransform>(self.runner).unwrap().translation_vec().x, (phase + 1) as f32, "CRA phase {phase} did not commit");
        if phase == 70 {
            assert!(self.layouts.load(Ordering::Relaxed) > before, "CRA-07 flush did not measure text");
        } else {
            assert_eq!(self.layouts.load(Ordering::Relaxed), before, "CRA phase {phase} measured text");
        }
        assert!(publication.as_ref() == self.world.get_resource::<ScriptCanvasCoordinates>());
        assert!(me_script::drain_canvas_value_events(&mut self.world).is_empty());
        assert!(self.runtime.take_canvas_event_trigger_trace().is_empty());
        assert!(self.runtime.take_canvas_event_trigger_routes().is_empty());
        assert_eq!(self.runtime.focused_entity(), focus);
        assert_eq!(self.runtime.pointer_capture(MOUSE_POINTER_ID), capture);
    }
}

impl Drop for Replay {
    fn drop(&mut self) { me_script::end_play_session(&mut self.world); }
}

fn rect([x, y, w, h]: [f32; 4]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y], size_delta: [w, h], ..Default::default() }
}

fn root(world: &mut World, name: &str, canvas: UiCanvas) -> Entity {
    // ConstantPixelSize multiplies the authored scale by DPR. Keep one layout unit per slot pixel.
    world.spawn((SceneName(name.into()), UiCanvas { pixel_perfect: false, ..canvas },
        CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: 1.0 / DPI_SCALE, ..Default::default() })).id()
}

fn node(world: &mut World, parent: Entity, name: &str, bounds: [f32; 4], index: u32) -> Entity {
    world.spawn((ParentEntity(parent), SceneName(name.into()), rect(bounds), SiblingIndex(index))).id()
}

fn image(world: &mut World, parent: Entity, name: &str, bounds: [f32; 4], index: u32) -> Entity {
    let entity = node(world, parent, name, bounds, index);
    world.entity_mut(entity).insert(UiImage::default());
    entity
}

/// Run CRA-01 through CRA-10 in a host's normal layout entry, without a window or GPU.
pub fn verify_canvas_raycast_all(id: u64, layout: impl Fn(&mut World, &mut CanvasRuntime, CanvasView), preload: impl Fn(&mut World, &str, &str, [u8; 32])) {
    let fresh = || Replay::new(id, &preload);
    for ties in [false, true] {
        let mut r = fresh();
        let world = &mut r.world;
        let front = root(world, "R1", UiCanvas { sorting_order: if ties { 0 } else { 4 }, ..Default::default() });
        let back = root(world, "R0", UiCanvas { sorting_order: if ties { 0 } else { -1 }, ..Default::default() });
        let l = image(world, back, "L", R, 0);
        let expected = if ties {
            world.entity_mut(front).insert((SiblingIndex(5), SiblingOrdinal(2)));
            world.entity_mut(back).insert((SiblingIndex(5), SiblingOrdinal(1)));
            let c = image(world, front, "C", R, 7);
            let a = image(world, front, "A", R, 7);
            let b = image(world, front, "B", R, 7);
            for (entity, ordinal) in [(c, 20), (a, 10), (b, 20)] { world.entity_mut(entity).insert(SiblingOrdinal(ordinal)); }
            vec![(b, front, false), (c, front, false), (a, front, false), (l, back, false)]
        } else {
            let m = image(world, front, "M", R, 1);
            let h = image(world, front, "H", R, 2);
            vec![(h, front, false), (m, front, false), (l, back, false)]
        };
        r.publish(&layout);
        r.check(P, &expected);
        r.phase(if ties { 2 } else { 1 });
    }

    let mut r = fresh();
    let world = &mut r.world;
    let canvas = root(world, "R0", UiCanvas::default());
    let l = image(world, canvas, "L", R, 0);
    let mask = node(world, canvas, "Mask", [40.0, 30.0, 46.0, 60.0], 1);
    world.entity_mut(mask).insert(RectMask2D::default());
    let m = image(world, mask, "M", [0.0, 0.0, 100.0, 60.0], 0);
    let scroll = node(world, canvas, "Scroll", R, 2);
    let viewport = node(world, scroll, "Viewport", [0.0, 0.0, 20.0, 60.0], 0);
    // Match the default Scroll View, whose viewport mask clips its content.
    world.entity_mut(viewport).insert(RectMask2D::default());
    let content = node(world, viewport, "Content", [0.0, 0.0, 100.0, 60.0], 0);
    let h = image(world, content, "H", [0.0, 0.0, 100.0, 60.0], 0);
    world.entity_mut(scroll).insert(ScrollRect { viewport: RuntimeCanvasEntityBinding::bind(viewport), content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
    r.publish(&layout);
    let order = [(h, canvas, false), (m, canvas, false), (l, canvas, false)];
    for (point, start) in [([79.0, 90.0], 0), (P, 1), ([110.0, 90.0], 2)] { r.check(point, &order[start..]); }
    r.phase(3);

    for disabled_group in [false, true] {
        let mut r = fresh();
        let world = &mut r.world;
        let canvas = root(world, "R0", UiCanvas::default());
        let l = image(world, canvas, "L", R, 0);
        world.entity_mut(l).insert(UiButton::default());
        let parent = if disabled_group {
            let group = node(world, canvas, "DisabledGroup", [0.0, 0.0, 320.0, 200.0], 1);
            world.entity_mut(group).insert(CanvasGroup { interactable: false, ..Default::default() });
            group
        } else { canvas };
        let b = image(world, parent, "B", R, 1);
        world.entity_mut(b).insert(UiButton { interactable: disabled_group, ..Default::default() });
        let i = image(world, canvas, "I", R, 2);
        world.get_mut::<UiImage>(i).unwrap().raycast_target = false;
        let group = node(world, canvas, "Group", [0.0, 0.0, 320.0, 200.0], 3);
        world.entity_mut(group).insert(CanvasGroup { blocks_raycasts: false, ..Default::default() });
        image(world, group, "G", R, 0);
        let inactive = node(world, canvas, "Inactive", [0.0, 0.0, 320.0, 200.0], 4);
        world.entity_mut(inactive).insert(SceneActive(false));
        let u = image(world, inactive, "U", R, 0);
        world.entity_mut(u).insert(UiButton::default());
        r.publish(&layout);
        r.check(P, &[(b, canvas, false), (l, canvas, true)]);
        r.phase(4);
        assert_eq!(r.runtime.click_count(l), 0);
        for (time, action) in [PointerAction::Press(Left), PointerAction::Release(Left)].into_iter().enumerate() {
            let event = r.runtime.route_pointer(&mut r.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(P), action, time: time as u64 });
            assert_eq!(event.hit.map(|hit| hit.entity), Some(b));
            assert!(event.click.is_none());
        }
        assert_eq!(r.runtime.click_count(l), 0);
    }

    replay_publication(fresh(), &layout);
    replay_inputs(fresh(), &layout);
    replay_flush(fresh(), &layout);
    replay_alpha(fresh(), &layout);
    replay_cameras(fresh());
    replay_generation(fresh(), &layout);
}

fn replay_publication(mut r: Replay, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
    let canvas = root(&mut r.world, "R0", UiCanvas::default());
    let a = image(&mut r.world, canvas, "A", R, 0);
    let check = |r: &mut Replay, phase| {
        assert!(!r.world.contains_resource::<ScriptCanvasCoordinates>());
        r.phase(phase);
    };
    check(&mut r, 50);
    r.publish(layout);
    r.check(P, &[(a, canvas, false)]);
    r.phase(51);
    let original = r.view;
    r.view.viewport.window_slot.width = 0.0;
    r.publish(layout);
    assert!(r.runtime.frame().hit_test_detail(P).is_none());
    check(&mut r, 52);
    layout(&mut r.world, &mut r.runtime, original);
    check(&mut r, 55);
    r.view = original;
    r.runtime.prepare_script_view(&mut r.world, r.view, None);
    check(&mut r, 53);
    let mut offscreen = CanvasRuntime::default();
    offscreen.layout_frame(&mut r.world, CanvasView { id: 0, ..original });
    offscreen.layout_frame(&mut r.world, CanvasView { id: crate::render_texture::AUX_CANVAS_VIEW, ..original });
    check(&mut r, 54);
    r.publish(layout);
    r.check(P, &[(a, canvas, false)]);
    r.phase(51);

    // A delayed layout for the old view identity also cannot restore the publication.
    r.view.id += 4;
    r.runtime.prepare_script_view(&mut r.world, r.view, None);
    layout(&mut r.world, &mut r.runtime, original);
    check(&mut r, 55);
    r.publish(layout);
    r.phase(51);
    me_script::end_play_session(&mut r.world);
    assert!(!r.world.contains_resource::<ScriptCanvasCoordinates>());
}

fn replay_inputs(mut r: Replay, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
    let canvas = root(&mut r.world, "R0", UiCanvas::default());
    let a = image(&mut r.world, canvas, "A", R, 0);
    r.publish(layout);
    for point in [[170.0, 90.0], [344.0, 90.0], [164.0, 90.0]] { r.check(point, &[]); }
    r.check([64.0, 90.0], &[(a, canvas, false)]);
    r.phase(6);
}

fn replay_flush(mut r: Replay, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
    let canvas = root(&mut r.world, "R0", UiCanvas::default());
    let l = image(&mut r.world, canvas, "L", R, 0);
    let t = image(&mut r.world, canvas, "T", [40.0, 30.0, 100.0, 12.0], 1);
    r.world.entity_mut(t).insert((UiText { text: "one".into(), raycast_target: false, ..Default::default() },
        ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() }));
    r.publish(layout);
    assert_eq!(r.runtime.frame().node(t).unwrap().local_rect.size().y, 12.0);
    r.check(P, &[(l, canvas, false)]);
    r.phase(70);
    r.check(P, &[(l, canvas, false)]);
    r.phase(71);
    r.publish(layout);
    r.check(P, &[(t, canvas, false), (l, canvas, false)]);
    r.phase(72);
}

fn replay_alpha(mut r: Replay, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
    let path = "cra-alpha.png";
    let canvas = root(&mut r.world, "R0", UiCanvas::default());
    let l = image(&mut r.world, canvas, "L", R, 0);
    let a = image(&mut r.world, canvas, "A", R, 1);
    r.world.entity_mut(a).insert(UiImage { sprite_path: path.into(), alpha_hit_threshold: Some(0.5), ..Default::default() });
    let backing = crate::CanvasSprite { texture_size: [2, 1], rect_px: [0, 0, 2, 1], ..Default::default() };
    let source = me_asset::SpriteRegion { rect_px: backing.rect_px, pixels_per_unit: backing.pixels_per_unit, border: backing.border, pivot: backing.pivot,
        filter_mode: me_asset::SpriteFilterMode::Nearest };
    let snapshot = CanvasImageAlphaSnapshot::probe(source, backing, SpriteSampling::Source { path: path.into() }, 1, Arc::from([0, 255]));
    let mut assets = CanvasMaskAssets::default();
    assets.insert_image_alpha_probe(path, Ok(snapshot));
    r.world.insert_resource(assets);
    r.publish(layout);
    r.check(P, &[(l, canvas, false)]);
    r.check([144.0, 90.0], &[(a, canvas, false), (l, canvas, false)]);
    r.phase(8);
}

fn replay_cameras(mut r: Replay) {
    let world = &mut r.world;
    let c0 = world.spawn(Camera3D::default()).id();
    let c1 = world.spawn(Camera3D::default()).id();
    let target = r.view.viewport.target_size;
    let camera = |entity| {
        let camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 5.0, 1.6);
        let frame = ExtractedScene { active_camera: Some(entity), camera, ..Default::default() }.frame_camera(target, 4096);
        CanvasScreenCamera { entity: Some(entity), frame, layer_mask: u32::MAX }
    };
    let plan = Arc::new(CanvasScreenPlan::new(target, true, false, [camera(c0), camera(c1)], []));
    let mut world_image = |name: &str, graphic: &str, camera, depth: f32| {
        let canvas = root(world, name, UiCanvas { render_mode: CanvasRenderMode::WorldSpace, camera_binding: RuntimeCanvasEntityBinding::bind(camera),
            world_pixels_per_unit: 1.0, ..Default::default() });
        world.entity_mut(canvas).insert((RectTransform { size_delta: [4.0, 2.0], ..Default::default() },
            WorldTransform { matrix: Mat4::from_translation(Vec3::new(0.0, 0.0, -depth)).to_cols_array() }));
        (image(world, canvas, graphic, [0.0, 0.0, 4.0, 2.0], 0), canvas, false)
    };
    let w8 = world_image("R8", "W8", c0, 8.0);
    let w4 = world_image("R4", "W4", c0, 4.0);
    let w1 = world_image("R1", "W1", c1, 1.0);
    let bounds = [120.0, 80.0, 80.0, 40.0];
    let camera_canvas = root(world, "S", UiCanvas { render_mode: CanvasRenderMode::ScreenSpaceCamera, camera_binding: RuntimeCanvasEntityBinding::bind(c0),
        plane_distance: 4.0, ..Default::default() });
    let s = image(world, camera_canvas, "S0", bounds, 0);
    let overlay = root(world, "R0", UiCanvas::default());
    let o = image(world, overlay, "O", bounds, 0);
    r.publish(&|world, runtime, view| { runtime.layout_screen(world, view.id, view.viewport, plan.clone()); });
    r.check([184.0, 140.0], &[(o, overlay, false), w1, (s, camera_canvas, false), w4, w8]);
    r.phase(9);
}

fn replay_generation(mut r: Replay, layout: &impl Fn(&mut World, &mut CanvasRuntime, CanvasView)) {
    let canvas = root(&mut r.world, "R0", UiCanvas::default());
    let l = image(&mut r.world, canvas, "L", R, 0);
    let a = image(&mut r.world, canvas, "A", R, 1);
    r.publish(layout);
    r.check(P, &[(a, canvas, false), (l, canvas, false)]);
    r.phase(100);
    let b = r.world.despawn_no_free(a).unwrap();
    r.world.spawn_at(b, (ParentEntity(canvas), SceneName("B".into()), rect(R), SiblingIndex(1), UiImage::default())).unwrap();
    assert_eq!(a.index(), b.index());
    assert_ne!(a.generation(), b.generation());
    r.check(P, &[(a, canvas, false), (l, canvas, false)]);
    r.phase(101);
    r.publish(layout);
    r.check(P, &[(b, canvas, false), (l, canvas, false)]);
    r.phase(102);
}
