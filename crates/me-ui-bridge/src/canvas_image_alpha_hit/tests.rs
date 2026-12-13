use super::*;
use crate::{ButtonState, CanvasCancelReason, CanvasPointerEvent, CanvasPointerSample, CanvasPrimitive, CanvasRuntime, CanvasSprite,
    CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};
use me_ecs::{ParentEntity, SiblingIndex};
use me_gpu::QuadFilter;
use me_platform::MouseButton::Left;
use me_scene::{CanvasGroup, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding,
    ScrollRect, UiButton, UiCanvas, UiInputField, UiMask, UiText, UiTextLinks};
use std::sync::Arc;

const EQUAL: f32 = 128.0 / 255.0;
const ABOVE: f32 = 129.0 / 255.0;
const ORIGIN: [f32; 2] = [20.0, 20.0];

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y],
        size_delta: [w, h], ..Default::default() }
}

fn sprite(filter: QuadFilter) -> CanvasSprite {
    CanvasSprite { texture_size: [5; 2], rect_px: [0, 0, 5, 5], border: [1.0; 4], filter, ..Default::default() }
}

fn publish(assets: &mut CanvasMaskAssets, path: &str, row: [u8; 5], filter_mode: SpriteFilterMode, version: u64) {
    // The draw backing uses Linear even when the Sprite's source import requests Point.
    let backing = sprite(QuadFilter::Linear);
    let source = me_asset::SpriteRegion { rect_px: backing.rect_px, pixels_per_unit: backing.pixels_per_unit, border: backing.border,
        pivot: backing.pivot, filter_mode };
    let snapshot = CanvasImageAlphaSnapshot::probe(source, backing, SpriteSampling::Source { path: path.into() }, version, Arc::from(row.repeat(5)));
    assets.insert_image_alpha_probe(path, Ok(snapshot));
}

struct Fixture { world: World, runtime: CanvasRuntime, canvas: Entity, top: Entity, under: Entity }

impl Fixture {
    fn new(mode: SpriteDrawMode, [w, h]: [f32; 2]) -> Self {
        let mut world = World::new();
        let mut assets = CanvasMaskAssets::default();
        let row = [255, 0, 128, 255, 0];
        publish(&mut assets, "point", row, SpriteFilterMode::Nearest, 1);
        publish(&mut assets, "linear", row, SpriteFilterMode::Linear, 2);
        publish(&mut assets, "clear", [0; 5], SpriteFilterMode::Nearest, 3);
        assets.insert_image_alpha_probe("bad-slice", Err(CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::InvalidSlice("bad slice".into()))));
        assets.insert_image_alpha_probe("missing", Err(CanvasImageAlphaUnavailable::Resolve(SpriteSourceAlphaError::MissingSource("missing sprite".into()))));
        assets.insert_probe("point", sprite(QuadFilter::Nearest), &row.repeat(5));
        world.insert_resource(assets);
        let canvas = world.spawn((UiCanvas { pixel_perfect: false, ..Default::default() },
            CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let position = rect(ORIGIN[0], ORIGIN[1], w, h);
        let under = world.spawn((ParentEntity(canvas), SiblingIndex(0), position, UiImage::default(), UiButton::default())).id();
        let top = world.spawn((ParentEntity(canvas), SiblingIndex(1), position, UiButton::default(), UiImage {
            sprite_path: "point".into(), alpha_hit_threshold: Some(EQUAL), draw_mode: mode, ..Default::default() })).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        Self { world, runtime, canvas, top, under }
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, CanvasViewport::from_target(256, 256, 1.0)); }
    fn image(&mut self) -> Mut<'_, UiImage> { self.world.get_mut(self.top).unwrap() }
    fn frame(&self) -> &CanvasFrame { self.runtime.frame() }
    fn window([x, y]: [f32; 2]) -> [f32; 2] { [x + ORIGIN[0], y + ORIGIN[1]] }
    fn winner(&self, point: [f32; 2]) -> Entity { self.frame().hit_test_detail(Self::window(point)).unwrap().entity }
    fn probe(&self, point: [f32; 2]) -> CanvasImageAlphaHitProbe<'_> { self.frame().image_alpha_hit_probe(self.top, Self::window(point)).unwrap() }
    fn route(&mut self, point: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(Self::window(point)), action, time: 1 })
    }
    fn counts(&self) -> [u32; 2] { [self.runtime.click_count(self.top), self.runtime.click_count(self.under)] }
}

#[test]
fn image_alpha_hit_threshold_equality_transparent_zero_and_rectangle() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let points = [5.0, 15.0, 25.0, 35.0, 45.0].map(|x| [x, 25.0]);
    for (threshold, expected) in [
        (Some(EQUAL), [f.top, f.under, f.top, f.top, f.under]), (Some(ABOVE), [f.top, f.under, f.under, f.top, f.under]),
        (Some(0.0), [f.top, f.under, f.top, f.top, f.under]), (Some(1.0), [f.top, f.under, f.under, f.top, f.under]), (None, [f.top; 5]),
    ] {
        f.image().alpha_hit_threshold = threshold;
        f.layout();
        assert_eq!(points.map(|p| f.winner(p)), expected);
        if threshold.is_some() {
            let probes = points.map(|p| f.probe(p));
            assert_eq!(probes.map(|p| p.alpha.unwrap()), [1.0, 0.0, EQUAL, 1.0, 0.0]);
            assert_eq!(probes[1].failure, Some(CanvasImageAlphaHitFailure::Transparent));
            assert_eq!(probes[2].failure.is_none(), threshold.unwrap() <= EQUAL);
            assert_eq!(probes[2].threshold, threshold.unwrap());
            assert!(me_base::Vec2::from(probes[2].point.unwrap().local).distance(me_base::Vec2::new(25.0, -25.0)) < 1e-4);
            assert_eq!(probes[2].filter, Some(SpriteFilterMode::Nearest));
            assert!(matches!(probes[2].sampling, Some(SpriteSampling::Source { path }) if path == "point"));
            assert_eq!(probes[2].version, Some(1));
        }
    }
    f.image().alpha_hit_threshold = Some(EQUAL);
    f.image().raycast_target = false;
    f.layout();
    assert_eq!(points.map(|p| f.winner(p)), [f.under; 5]);
    assert!(f.frame().image_alpha_source(f.top).is_none());
}

#[test]
fn canvas_image_gradient_does_not_change_source_alpha_hits_or_capture() {
    use me_scene::{UiImageLinearGradient, UiOutline};
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let points = [5.0, 15.0, 25.0, 35.0, 45.0].map(|x| [x, 25.0]);
    let expected = [f.top, f.under, f.top, f.top, f.under];
    f.layout();
    assert_eq!(points.map(|p| f.winner(p)), expected);
    assert_eq!(f.route(points[0], PointerAction::Press(Left)).capture.unwrap().entity, f.top);
    f.image().linear_gradient = Some(UiImageLinearGradient { start_color: [0.0; 4], end_color: [0.0; 4], reverse: true, ..Default::default() });
    f.image().color = [0.0; 4];
    f.world.entity_mut(f.top).insert(UiOutline { enabled: true, color: [1.0; 4], width: 1.0 });
    f.layout();
    assert_eq!(points.map(|p| f.winner(p)), expected);
    assert!(f.runtime.take_pointer_cancels().is_empty());
    assert_eq!(f.route(points[0], PointerAction::Release(Left)).click.unwrap().button, f.top);
    assert_eq!(f.counts(), [1, 0]);
    f.image().alpha_hit_threshold = None;
    f.layout();
    assert_eq!(points.map(|p| f.winner(p)), [f.top; 5]);
}

#[test]
fn canvas_sprite_swap_keeps_authored_alpha_hit_through_hover_press_and_cancel() {
    use me_scene::{CanvasSpriteRef, CanvasSpriteSlots, SelectableTransition};
    use me_ui::SelectableVisualState;
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let slot = |slice_id| Some(CanvasSpriteRef { path: "replacement".into(), slice_id, ..Default::default() });
    let mut button = f.world.get_mut::<UiButton>(f.top).unwrap();
    button.transition = SelectableTransition::SpriteSwap;
    button.sprites = CanvasSpriteSlots { hovered: slot(1), focused: slot(2), pressed: slot(3), ..Default::default() };
    f.layout();
    let opaque = [5.0, 25.0];
    let hole = [15.0, 25.0];
    f.route(opaque, PointerAction::Move);
    let slice = |f: &Fixture| f.runtime.draw_commands(&f.world, |_, _, _| Some(sprite(QuadFilter::Nearest)))
        .into_iter().find(|cmd| cmd.entity == f.top).unwrap().debug_source().sprite_slice_id;
    assert_eq!(f.runtime.selectable_visual_state(&f.world, f.top), SelectableVisualState::Hovered);
    assert_eq!(slice(&f), 1);
    assert_eq!(f.winner(hole), f.under);
    f.route(opaque, PointerAction::Press(Left));
    assert_eq!(slice(&f), 3);
    f.route(opaque, PointerAction::Cancel);
    assert_ne!(slice(&f), 3);
    assert_eq!(f.counts(), [0, 0]);
    assert_eq!(f.winner(opaque), f.top);
    assert_eq!(f.winner(hole), f.under);
}

#[test]
fn image_alpha_hit_tiled_tail_and_quad_limit_match_draw_geometry() {
    let mut f = Fixture::new(SpriteDrawMode::Tiled, [9.5, 5.0]);
    f.layout();
    let points = [1.5, 2.5, 3.5, 4.0, 5.5, 7.5, 8.25].map(|x| [x, 2.5]);
    assert_eq!(points.map(|p| f.winner(p)), [f.under, f.top, f.top, f.under, f.top, f.under, f.top]);
    assert_eq!(points.map(|p| f.probe(p).alpha.unwrap()), [0.0, EQUAL, 1.0, 0.0, EQUAL, 0.0, EQUAL]);
    f.image().sprite_path = "linear".into();
    f.layout();
    for (x, expected, winner) in [(3.875, 1.0, f.top), (8.375, 112.0 / 255.0, f.under)] {
        assert!((f.probe([x, 2.5]).alpha.unwrap() - expected).abs() < 1e-6);
        assert_eq!(f.winner([x, 2.5]), winner);
    }
    let commands = f.runtime.draw_commands(&f.world, |_, _, _| Some(sprite(QuadFilter::Linear)));
    let tail = commands.iter().find(|c| c.entity == f.top && c.rect.x == 27.0 && c.rect.y == 21.0).unwrap();
    assert_eq!(tail.rect.width, 1.5);
    assert!(matches!(tail.primitive, CanvasPrimitive::SpriteTile { source: [1.0, 1.0, 2.5, 4.0], sample: [1.0, 1.0, 4.0, 4.0], .. }));

    let mut f = Fixture::new(SpriteDrawMode::Tiled, [200.0; 2]);
    f.layout();
    let points = [34.0, 100.0, 166.0].map(|x| [x, 100.0]);
    assert_eq!(points.map(|p| f.winner(p)), [f.under, f.top, f.top]);
    assert_eq!(points.map(|p| f.probe(p).alpha.unwrap()), [0.0, EQUAL, 1.0]);
    let commands = f.runtime.draw_commands(&f.world, |_, _, _| Some(sprite(QuadFilter::Nearest)));
    assert_eq!(commands.iter().filter(|c| c.entity == f.top).count(), 9);
}

#[test]
fn image_alpha_hit_sliced_edges_and_folded_center() {
    let mut f = Fixture::new(SpriteDrawMode::Sliced, [11.0, 5.0]);
    f.layout();
    let points = [0.0, 1.0, 2.5, 5.5, 8.5, 10.0, 10.5].map(|x| [x, 2.5]);
    assert_eq!(points.map(|p| f.winner(p)), [f.top, f.under, f.under, f.top, f.top, f.under, f.under]);
    assert_eq!(points.map(|p| f.probe(p).alpha.unwrap()), [1.0, 0.0, 0.0, EQUAL, 1.0, 0.0, 0.0]);
    for point in [[11.0, 2.5], [0.0, 5.0]] {
        let probe = f.probe(point);
        assert_eq!((probe.alpha, probe.failure), (Some(0.0), Some(CanvasImageAlphaHitFailure::OutsideRect)));
    }
    f.world.get_mut::<RectTransform>(f.top).unwrap().size_delta[0] = 1.5;
    f.layout();
    let points = [[0.375, 2.5], [0.75, 2.5], [1.125, 2.5]];
    assert_eq!(points.map(|p| f.winner(p)), [f.top, f.under, f.under]);
    assert_eq!(points.map(|p| f.probe(p).alpha.unwrap()), [1.0, 0.0, 0.0]);
}

#[test]
fn image_alpha_hit_aspect_fit_pixel_alignment_and_projected_local_points() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0, 70.0]);
    f.image().preserve_aspect = true;
    f.layout();
    assert_eq!([5.0, 10.0, 59.5, 60.0].map(|y| f.winner([25.0, y])), [f.under, f.top, f.top, f.under]);
    assert_eq!(f.probe([25.0, 5.0]).failure, Some(CanvasImageAlphaHitFailure::OutsideImage));

    f.world.get_mut::<UiCanvas>(f.canvas).unwrap().pixel_perfect = true;
    f.world.get_mut::<RectTransform>(f.top).unwrap().anchored_position[0] += 0.4;
    f.layout();
    let draw = f.runtime.draw_commands(&f.world, |_, _, _| Some(sprite(QuadFilter::Nearest)));
    let rect = draw.iter().find(|command| command.entity == f.top).unwrap().rect;
    assert_eq!((rect.x, rect.y), (20.0, 30.0));
    assert_eq!(f.winner([25.0, 10.0]), f.top);

    f.world.get_mut::<RectTransform>(f.top).unwrap().rotation_degrees = 30.0;
    f.layout();
    let frame = f.frame();
    let window = |local| frame.view().unwrap().viewport.target_to_window(frame.project_local(f.top, local).unwrap()).unwrap();
    let point = [25.0, -25.0];
    assert_eq!(frame.image_alpha_hit_probe(f.top, window(point)).unwrap().alpha, Some(EQUAL));
    assert_eq!(frame.hit_test_detail(window(point)).unwrap().entity, f.top);
    assert_eq!(frame.image_alpha_hit_probe(f.top, window([15.0, -25.0])).unwrap().failure, Some(CanvasImageAlphaHitFailure::Transparent));
}

#[test]
fn image_alpha_hit_preserves_independent_controls_and_ancestor_masks() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let hole = [15.0, 25.0];
    let child = f.world.spawn((ParentEntity(f.top), rect(10.0, 20.0, 10.0, 10.0), UiImage::default(), UiButton::default())).id();
    f.layout();
    assert_eq!(f.winner(hole), child);
    f.world.despawn(child);

    f.world.entity_mut(f.top).insert(UiInputField::default());
    f.layout();
    assert_eq!(f.frame().hit_test_detail(Fixture::window(hole)).unwrap().input, Some(f.top));
    f.route(hole, PointerAction::Press(Left));
    f.route(hole, PointerAction::Release(Left));
    assert_eq!(f.runtime.focused_input(), Some(f.top));
    f.world.entity_mut(f.top).remove::<UiInputField>();

    f.image().sprite_path = "clear".into();
    f.world.entity_mut(f.top).insert((UiText { text: "<link=info>Info</link>".into(), font_size: 12.0, rich_text: true, ..Default::default() }, UiTextLinks::default()));
    f.layout();
    let segment = f.frame().text_link_segments(f.top)[0].rect;
    let link = [segment.x + segment.width * 0.5 - ORIGIN[0], segment.y + segment.height * 0.5 - ORIGIN[1]];
    assert_eq!(f.probe(link).alpha, Some(0.0));
    assert_eq!(f.frame().hit_test_text_link(Fixture::window(link)).unwrap().0.entity, f.top);
    f.route(link, PointerAction::Press(Left));
    let click = f.route(link, PointerAction::Release(Left));
    assert_eq!(click.link_click.unwrap().link_id, "info");
    assert!(click.click.is_none());
    f.world.entity_mut(f.top).remove::<(UiText, UiTextLinks)>();

    f.image().sprite_path = "point".into();
    f.image().alpha_hit_threshold = Some(ABOVE);
    f.world.entity_mut(f.top).insert(UiMask { alpha_cutoff: EQUAL, ..Default::default() });
    let child = f.world.spawn((ParentEntity(f.top), rect(20.0, 20.0, 10.0, 10.0), UiImage::default(), UiButton::default())).id();
    f.layout();
    let equal = [25.0, 25.0];
    assert_eq!(f.probe(equal).failure, Some(CanvasImageAlphaHitFailure::BelowThreshold));
    assert_eq!(f.winner(equal), child);
    f.world.despawn(child);
    f.layout();
    assert_eq!(f.winner(equal), f.under);
    f.world.entity_mut(f.top).remove::<UiMask>();

    f.image().color[3] = 0.0;
    f.world.entity_mut(f.top).insert(CanvasGroup { alpha: 0.0, ..Default::default() });
    f.layout();
    assert_eq!(f.winner([5.0, 25.0]), f.top);
    f.world.entity_mut(f.top).insert(CanvasGroup { blocks_raycasts: false, ..Default::default() });
    f.layout();
    assert_eq!(f.winner([5.0, 25.0]), f.under);
    f.world.entity_mut(f.top).remove::<CanvasGroup>();
    f.image().draw_mode = SpriteDrawMode::Filled;
    f.layout();
    assert_eq!(f.winner(hole), f.top);
    f.image().draw_mode = SpriteDrawMode::Simple;
    f.layout();
    assert_eq!(f.winner(hole), f.under);
}

#[test]
fn image_alpha_hit_applies_ancestor_clips_before_sampling() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let parent = f.world.spawn((ParentEntity(f.canvas), SiblingIndex(1), rect(ORIGIN[0], ORIGIN[1], 50.0, 50.0))).id();
    f.world.entity_mut(f.top).insert((ParentEntity(parent), rect(0.0, 0.0, 50.0, 50.0)));
    let point = [5.0, 25.0];
    f.layout();
    assert_eq!(f.winner(point), f.top);

    f.world.entity_mut(parent).insert(RectMask2D { padding: [10.0, 0.0, 0.0, 0.0], ..Default::default() });
    f.layout();
    assert_eq!(f.winner(point), f.under);
    assert_eq!((f.probe(point).alpha, f.probe(point).failure), (None, Some(CanvasImageAlphaHitFailure::Clipped)));

    f.world.entity_mut(parent).remove::<RectMask2D>();
    f.world.entity_mut(parent).insert((UiMask { alpha_cutoff: EQUAL, ..Default::default() },
        UiImage { sprite_path: "point".into(), raycast_target: false, ..Default::default() }));
    f.world.get_mut::<RectTransform>(parent).unwrap().anchored_position[0] -= 10.0;
    f.world.get_mut::<RectTransform>(f.top).unwrap().anchored_position[0] += 10.0;
    f.layout();
    assert_eq!(f.winner(point), f.under);
    assert_eq!((f.probe(point).alpha, f.probe(point).failure), (None, Some(CanvasImageAlphaHitFailure::Clipped)));
}

#[test]
fn image_alpha_hit_changes_refresh_pressed_state_without_cancel_or_release_retarget() {
    let position = [25.0, 25.0];
    for change in ["threshold", "clear", "bad-slice", "missing", ""] {
        for recover in [false, true] {
            let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
            f.layout();
            let first = f.route(position, PointerAction::Press(Left));
            assert_eq!(first.capture.unwrap().entity, f.top);
            assert_eq!(f.runtime.button_state(f.top, true), ButtonState::Pressed);
            if change == "threshold" { f.image().alpha_hit_threshold = Some(ABOVE); }
            else { f.image().sprite_path = change.into(); }
            f.layout();
            assert_eq!(f.runtime.button_state(f.top, true), ButtonState::Normal);
            assert_eq!(f.winner(position), f.under);
            assert!(f.runtime.take_pointer_cancels().is_empty());
            if recover {
                f.image().alpha_hit_threshold = Some(EQUAL);
                f.image().sprite_path = "point".into();
                f.layout();
                assert_eq!(f.runtime.button_state(f.top, true), ButtonState::Pressed);
            }
            let release = f.route(position, PointerAction::Release(Left));
            assert_eq!(release.capture, first.capture);
            assert_eq!(release.click.is_some(), recover);
            assert_eq!(f.counts(), [u32::from(recover), 0]);
            assert!(f.runtime.take_pointer_cancels().is_empty());
            if !recover {
                f.route(position, PointerAction::Press(Left));
                f.route(position, PointerAction::Release(Left));
                assert_eq!(f.counts(), [0, 1]);
            } else {
                assert!(f.route(position, PointerAction::Release(Left)).click.is_none());
                assert_eq!(f.counts(), [1, 0]);
            }
        }
    }
}

#[test]
fn image_alpha_hit_true_ancestor_mask_loss_still_cancels_once() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let parent = f.world.spawn((ParentEntity(f.canvas), SiblingIndex(1), rect(ORIGIN[0], ORIGIN[1], 50.0, 50.0),
        UiImage { sprite_path: "point".into(), raycast_target: false, ..Default::default() }, UiMask::default())).id();
    f.world.entity_mut(f.top).insert((ParentEntity(parent), rect(0.0, 0.0, 50.0, 50.0)));
    let point = [25.0, 25.0];
    f.layout();
    assert_eq!(f.route(point, PointerAction::Press(Left)).capture.unwrap().entity, f.top);
    f.world.get_mut::<UiImage>(parent).unwrap().sprite_path = "missing-mask".into();
    f.layout();
    let events = f.runtime.take_pointer_cancels();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].receiver.unwrap().entity, f.top);
    assert_eq!(events[0].cancel_reason, Some(CanvasCancelReason::ReceiverInvalid));
    f.layout();
    assert!(f.runtime.take_pointer_cancels().is_empty());
    assert!(f.route(point, PointerAction::Release(Left)).click.is_none());
    assert_eq!(f.counts(), [0, 0]);
}

#[test]
fn image_alpha_hit_scroll_capture_survives_missing_source() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let viewport = f.world.spawn((ParentEntity(f.canvas), SiblingIndex(1), rect(ORIGIN[0], ORIGIN[1], 50.0, 50.0), RectMask2D::default())).id();
    let content = f.world.spawn((ParentEntity(viewport), rect(0.0, 0.0, 50.0, 120.0))).id();
    f.world.entity_mut(viewport).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
    f.world.entity_mut(f.top).insert((ParentEntity(content), rect(0.0, 0.0, 50.0, 50.0)));
    f.layout();
    let point = [25.0, 30.0];
    assert_eq!(f.route(point, PointerAction::Press(Left)).capture.unwrap().entity, f.top);
    assert_eq!(f.route([25.0, 22.0], PointerAction::Move).capture.unwrap().entity, viewport);
    let cancels = f.runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::ScrollCapture));
    let before = f.runtime.scroll_status(&f.world, viewport).unwrap().normalized_position[1];
    f.image().sprite_path = "bad-slice".into();
    f.layout();
    assert_eq!(f.route([15.0, 12.0], PointerAction::Move).capture.unwrap().entity, viewport);
    assert!(f.runtime.scroll_status(&f.world, viewport).unwrap().normalized_position[1] < before);
    assert!(f.route([15.0, 12.0], PointerAction::Release(Left)).click.is_none());
    assert!(f.runtime.take_pointer_cancels().is_empty());
    assert_eq!(f.counts(), [0, 0]);
}

#[test]
fn image_alpha_hit_wheel_finds_scroll_below_a_transparent_image() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let content = f.world.spawn((ParentEntity(f.under), rect(0.0, 0.0, 50.0, 120.0))).id();
    f.world.entity_mut(f.under).insert((RectMask2D::default(), ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() }));
    f.layout();
    let mut wheel = |x| f.runtime.route_wheel(&mut f.world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID,
        position: Fixture::window([x, 25.0]), delta: CanvasWheelDelta::Lines([0.0, -1.0]), shift: false, time: 1 });
    assert!(!wheel(5.0).consumed);
    assert!(wheel(15.0).consumed);
}

#[test]
fn image_alpha_hit_source_and_threshold_diagnostics_deduplicate() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    f.image().alpha_hit_threshold = Some(f32::NAN);
    f.image().sprite_path = "bad-slice".into();
    f.layout();
    let probe = f.probe([25.0, 25.0]);
    assert_eq!(probe.threshold, 0.05);
    assert_eq!(probe.failure, Some(CanvasImageAlphaHitFailure::Source(CanvasImageAlphaSourceIssue::InvalidSlice)));
    assert!(probe.alpha.is_none() && probe.sampling.is_none());
    assert_eq!(f.frame().image_alpha_source(f.top).unwrap().unwrap_err(), CanvasImageAlphaSourceIssue::InvalidSlice);
    let issues = f.runtime.take_control_diagnostics();
    assert_eq!(issues.iter().map(|d| (d.view_id, d.entity, d.issue)).collect::<Vec<_>>(), [
        (0, f.top, CanvasControlIssue::InvalidImageAlphaThreshold),
        (0, f.top, CanvasControlIssue::ImageAlphaUnavailable(CanvasImageAlphaSourceIssue::InvalidSlice)),
    ]);
    f.layout();
    assert!(f.runtime.take_control_diagnostics().is_empty());
    f.runtime.layout_frame(&mut f.world, CanvasView::new(1, CanvasViewport::from_target(256, 256, 1.0), None));
    let issues = f.runtime.take_control_diagnostics();
    assert_eq!(issues.len(), 2);
    assert!(issues.iter().all(|d| d.view_id == 1 && d.entity == f.top));
    f.layout();
    assert!(f.runtime.take_control_diagnostics().is_empty());
    f.image().sprite_path = "point".into();
    f.layout();
    assert!(f.frame().image_alpha_source(f.top).unwrap().is_ok());
    assert!(f.probe([25.0, 25.0]).failure.is_none());
}

#[test]
fn image_alpha_hit_snapshot_changes_with_the_next_layout() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    let point = [25.0, 25.0];
    f.layout();
    f.route(point, PointerAction::Press(Left));
    publish(&mut f.world.resource_mut::<CanvasMaskAssets>(), "point", [0; 5], SpriteFilterMode::Linear, 4);
    assert_eq!((f.probe(point).version, f.probe(point).alpha), (Some(1), Some(EQUAL)));
    f.layout();
    assert_eq!((f.probe(point).version, f.probe(point).alpha, f.probe(point).filter), (Some(4), Some(0.0), Some(SpriteFilterMode::Linear)));
    assert_eq!(f.runtime.button_state(f.top, true), ButtonState::Normal);
    assert!(f.runtime.take_pointer_cancels().is_empty());
    assert!(f.route(point, PointerAction::Release(Left)).click.is_none());
    assert_eq!(f.counts(), [0, 0]);
}

#[test]
fn raycast_padding_changes_only_hit_edges_and_routes_outside_clicks_to_the_parent_button() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    f.image().alpha_hit_threshold = None;
    f.layout();
    let original = f.frame().node(f.top).unwrap().target_rect;
    f.image().raycast_padding = [6.0, 7.0, 8.0, 9.0];
    f.layout();
    for point in [[5.0, 25.0], [25.0, 44.0], [43.0, 25.0], [25.0, 8.0]] {
        assert_eq!(f.winner(point), f.under);
    }
    assert_eq!(f.winner([25.0, 25.0]), f.top);
    f.image().raycast_padding = [25.0, 0.0, 25.0, 0.0];
    f.layout();
    assert_eq!(f.winner([25.0, 25.0]), f.under);
    f.image().raycast_padding = [-6.0, -7.0, -8.0, -9.0];
    f.layout();
    let expanded = [[-5.0, 25.0], [25.0, 56.0], [57.0, 25.0], [25.0, -8.0]];
    for point in expanded {
        let window = Fixture::window(point);
        assert_eq!(f.winner(point), f.top);
        assert!(!f.frame().window_to_local(f.top, window).unwrap().in_rect);
        assert_eq!(f.frame().hit_test_detail_touch(&f.world, window).unwrap().entity, f.top);
    }
    assert_eq!(f.frame().node(f.top).unwrap().target_rect, original);
    let draw = f.runtime.draw_commands(&f.world, |_, _, _| Some(sprite(QuadFilter::Nearest)));
    assert_eq!(draw.iter().find(|cmd| cmd.entity == f.top).unwrap().rect, original);
    f.image().raycast_target = false;
    let label = f.world.spawn((ParentEntity(f.top), rect(0.0, 0.0, 50.0, 50.0),
        UiText { raycast_target: true, raycast_padding: [-6.0, 7.0, 8.0, 9.0], ..Default::default() })).id();
    f.layout();
    assert_eq!(f.winner(expanded[0]), label);
    assert_eq!(f.winner([25.0, 44.0]), f.under);
    f.route(expanded[0], PointerAction::Press(Left));
    f.route(expanded[0], PointerAction::Release(Left));
    assert_eq!(f.counts(), [1, 0]);
    f.world.entity_mut(f.top).insert(CanvasGroup { blocks_raycasts: false, ..Default::default() });
    f.layout();
    assert!(f.frame().hit_test(Fixture::window(expanded[0])).is_none());
}

#[test]
fn raycast_padding_obeys_alpha_mask_and_clip_in_local_space() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    f.image().raycast_padding = [6.0, 0.0, -9.0, 0.0];
    f.layout();
    assert_eq!(f.probe([5.0, 25.0]).failure, Some(CanvasImageAlphaHitFailure::OutsideRect));
    assert_eq!(f.probe([15.0, 25.0]).failure, Some(CanvasImageAlphaHitFailure::Transparent));
    assert_eq!(f.probe([55.0, 25.0]).failure, Some(CanvasImageAlphaHitFailure::OutsideImage));
    assert!(f.frame().hit_test(Fixture::window([55.0, 25.0])).is_none());
    f.image().alpha_hit_threshold = None;
    f.world.get_mut::<RectTransform>(f.top).unwrap().rotation_degrees = 30.0;
    f.layout();
    let projected = |local| {
        let frame = f.frame();
        frame.view().unwrap().viewport.target_to_window(frame.project_local(f.top, local).unwrap()).unwrap()
    };
    assert_eq!(f.frame().hit_test(projected([52.0, -25.0])).unwrap().entity, f.top);
    assert!(f.frame().hit_test(projected([3.0, -25.0])).is_none_or(|hit| hit.entity != f.top));

    let parent = f.world.spawn((ParentEntity(f.canvas), SiblingIndex(1), rect(20.0, 20.0, 50.0, 50.0))).id();
    f.world.entity_mut(f.top).insert((ParentEntity(parent), rect(20.0, 0.0, 20.0, 50.0)));
    f.image().raycast_padding = [-18.0, 0.0, 0.0, 0.0];
    f.layout();
    assert_eq!(f.winner([5.0, 25.0]), f.top);
    f.world.entity_mut(parent).insert(RectMask2D { padding: [10.0, 0.0, 0.0, 0.0], ..Default::default() });
    f.layout();
    assert_eq!(f.winner([5.0, 25.0]), f.under);
    f.world.entity_mut(parent).remove::<RectMask2D>();
    f.world.entity_mut(parent).insert((UiMask { alpha_cutoff: EQUAL, ..Default::default() },
        UiImage { sprite_path: "point".into(), raycast_target: false, ..Default::default() }));
    f.layout();
    assert_eq!(f.winner([5.0, 25.0]), f.top);
    assert_eq!(f.winner([15.0, 25.0]), f.under);
}

#[test]
fn raycast_padding_keeps_text_and_image_candidates_independent() {
    let mut f = Fixture::new(SpriteDrawMode::Simple, [50.0; 2]);
    f.image().raycast_padding = [0.0, 0.0, 30.0, 0.0];
    f.world.entity_mut(f.top).insert(UiText { raycast_target: true, raycast_padding: [28.0, 0.0, -7.0, 0.0], ..Default::default() });
    f.layout();
    assert_eq!([5.0, 15.0, 25.0, 35.0, 55.0].map(|x| f.winner([x, 25.0])), [f.top, f.under, f.under, f.top, f.top]);
    f.image().raycast_target = false;
    f.world.entity_mut(f.top).insert((UiText { text: "<link=info>Info</link>".into(), font_size: 12.0, rich_text: true, ..Default::default() }, UiTextLinks::default()));
    f.layout();
    let r = f.frame().text_link_segments(f.top)[0].rect;
    let point = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    assert!(f.frame().hit_test_text_link(point).is_some());
    f.world.get_mut::<UiText>(f.top).unwrap().raycast_padding = [26.0, 0.0, 26.0, 0.0];
    f.layout();
    assert!(f.frame().hit_test_text_link(point).is_none());
    assert_eq!(f.frame().hit_test(point).unwrap().entity, f.under);
}

#[test]
fn sliced_tiled_hollow_alpha_hits_follow_scaled_snapped_and_rotated_borders() {
    let mut f = Fixture::new(SpriteDrawMode::Sliced, [11.0, 9.0]);
    f.image().fill_center = false;
    f.image().pixels_per_unit_multiplier = 0.5;
    f.world.get_mut::<UiCanvas>(f.canvas).unwrap().pixel_perfect = true;
    for mode in [SpriteDrawMode::Sliced, SpriteDrawMode::Tiled] {
        f.image().draw_mode = mode;
        for rotation in [0.0, 30.0] {
            f.world.get_mut::<RectTransform>(f.top).unwrap().rotation_degrees = rotation;
            f.layout();
            let frame = f.frame();
            for (point, expected) in [([1.5, -4.5], None), ([2.5, -4.5], Some(CanvasImageAlphaHitFailure::OutsideImage))] {
                let window = frame.view().unwrap().viewport.target_to_window(frame.project_local(f.top, point).unwrap()).unwrap();
                let probe = frame.image_alpha_hit_probe(f.top, window).unwrap();
                assert_eq!(probe.failure, expected, "{mode:?}, rotation {rotation}");
                assert_eq!(probe.alpha, Some(if expected.is_none() { 1.0 } else { 0.0 }));
            }
        }
    }
    f.world.get_mut::<RectTransform>(f.top).unwrap().rotation_degrees = 0.0;
    for value in [1.0, f32::NAN, f32::INFINITY, 0.0, -2.0, 101.0] {
        f.image().pixels_per_unit_multiplier = value;
        f.layout();
        assert_eq!(f.winner([0.5, 4.5]), f.top);
        assert_eq!(f.winner([1.5, 4.5]), f.under);
    }
    f.image().alpha_hit_threshold = None;
    f.layout();
    assert_eq!(f.winner([5.5, 4.5]), f.top);
}
