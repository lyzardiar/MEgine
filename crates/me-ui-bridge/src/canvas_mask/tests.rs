use crate::{ButtonState, CanvasCancelReason, CanvasImeEvent, CanvasMaskAssets, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime,
    CanvasSprite, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};
use super::CanvasIssue;
use me_ecs::{Entity, ParentEntity, SiblingIndex, World};
use me_gpu::QuadFilter;
use me_platform::MouseButton::Left;
use me_scene::{CanvasScaleMode, CanvasScaler, DropdownOption, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, ScrollRect,
    UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiMask};

const SOLID: [f32; 2] = [30.0, 30.0];
const HOLE: [f32; 2] = [61.0, 30.0];

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y],
        size_delta: [w, h], ..Default::default() }
}

fn mask() -> UiMask { UiMask { show_mask_graphic: false, ..Default::default() } }

fn image(path: &str) -> UiImage { UiImage { sprite_path: path.into(), ..Default::default() } }

struct Fixture {
    world: World,
    runtime: CanvasRuntime,
    canvas: Entity,
    under: Entity,
    host: Entity,
}

impl Fixture {
    fn new() -> Self {
        let mut world = World::new();
        let mut assets = CanvasMaskAssets::default();
        assets.insert_probe("ring", CanvasSprite { texture_size: [3, 1], rect_px: [0, 0, 3, 1], filter: QuadFilter::Nearest, ..Default::default() }, &[255, 0, 128]);
        assets.insert_probe("flat", CanvasSprite::default(), &[255]);
        world.insert_resource(assets);
        let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let under = world.spawn((ParentEntity(canvas), SiblingIndex(0), rect(20.0, 20.0, 90.0, 60.0), UiImage::default(), UiButton::default())).id();
        let host = world.spawn((ParentEntity(canvas), SiblingIndex(1), rect(20.0, 20.0, 90.0, 60.0), image("ring"), mask())).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        Self { world, runtime, canvas, under, host }
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, CanvasViewport::from_target(160, 140, 1.0)); }

    fn route(&mut self, point: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(point), action, time: 1 })
    }

    fn wheel(&mut self, position: [f32; 2]) -> bool {
        self.runtime.route_wheel(&mut self.world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position,
            delta: CanvasWheelDelta::Lines([0.0, -1.0]), shift: false, time: 1 }).consumed
    }

    fn winner(&self, point: [f32; 2]) -> Entity { self.runtime.frame().hit_test_detail(point).unwrap().entity }

    fn assert_cancel(&mut self, receiver: Entity, reason: CanvasCancelReason) {
        let events = self.runtime.take_pointer_cancels();
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].receiver.unwrap().entity, receiver);
        assert_eq!(events[0].cancel_reason, Some(reason));
    }
}

#[test]
fn mask_publication_validation_rejects_resident_invalid_alpha_and_recovers() {
    let mut f = Fixture::new();
    let sprite = CanvasSprite { texture_size: [3, 1], rect_px: [0, 0, 3, 1], ..Default::default() };
    let child = f.world.spawn((ParentEntity(f.host), rect(0.0, 0.0, 90.0, 60.0), UiImage::default())).id();
    f.world.resource_mut::<CanvasMaskAssets>().insert_probe("bad", sprite, &[255, 255]);
    f.world.get_mut::<UiImage>(f.host).unwrap().sprite_path = "bad".into();
    assert!(f.world.resource::<CanvasMaskAssets>().sprite(None, "bad", 0).is_some());
    assert!(!CanvasMaskAssets::valid_mask_source(&f.world, f.world.get::<UiImage>(f.host).unwrap()));
    f.layout();
    assert_eq!(f.runtime.take_diagnostics()[0].reason, CanvasIssue::MissingMaskSprite);
    assert_eq!(f.winner(SOLID), f.under);
    f.world.resource_mut::<CanvasMaskAssets>().insert_probe("bad", sprite, &[255; 3]);
    assert!(CanvasMaskAssets::valid_mask_source(&f.world, f.world.get::<UiImage>(f.host).unwrap()));
    f.layout();
    assert_eq!(f.winner(SOLID), child);
    assert!(f.runtime.take_diagnostics().is_empty());
}

#[test]
fn canvas_sprite_swap_preserves_mask_source_and_replaces_visible_graphic() {
    use me_scene::{CanvasSpriteRef, CanvasSpriteSlots, SelectableTransition};
    let mut f = Fixture::new();
    f.world.get_mut::<UiMask>(f.host).unwrap().show_mask_graphic = true;
    f.world.entity_mut(f.host).insert(UiButton { transition: SelectableTransition::SpriteSwap,
        sprites: CanvasSpriteSlots { normal: Some(CanvasSpriteRef { path: "flat".into(), slice_id: 5, ..Default::default() }), ..Default::default() },
        ..Default::default() });
    f.layout();
    let node = f.runtime.frame().node(f.host).unwrap();
    assert_eq!(f.runtime.frame().masks.source(node).unwrap().sprite.rect_px, [0, 0, 3, 1]);
    assert_eq!(f.winner(HOLE), f.under);
    let replacement = CanvasSprite { texture_size: [4, 4], rect_px: [1, 1, 2, 2], ..Default::default() };
    let commands = f.runtime.draw_commands(&f.world, |_, path, slice| (path == "flat" && slice == 5).then_some(replacement));
    let image = commands.iter().find(|cmd| cmd.entity == f.host).unwrap();
    assert_eq!(image.debug_source().sprite_slice_id, 5);
    assert!(matches!(image.primitive, crate::CanvasPrimitive::Sprite(sprite) if sprite == replacement));
}

#[test]
fn image_mask_ninth_layer_and_missing_binding_fail_closed_then_recover() {
    let mut f = Fixture::new();
    let mut layers = vec![f.host];
    for _ in 1..9 {
        layers.push(f.world.spawn((ParentEntity(*layers.last().unwrap()), rect(0.0, 0.0, 90.0, 60.0), image("flat"), mask())).id());
    }
    let ninth = layers[8];
    let leaf = f.world.spawn((ParentEntity(ninth), rect(0.0, 0.0, 90.0, 60.0), UiImage::default(), UiButton::default())).id();
    let sibling = f.world.spawn((ParentEntity(f.canvas), rect(118.0, 20.0, 30.0, 60.0), image("flat"), mask())).id();
    f.layout();
    assert_eq!(f.winner(SOLID), layers[7]);
    assert!(f.runtime.frame().node(leaf).unwrap().clipped_out);
    assert_eq!(f.runtime.frame().node(sibling).unwrap().stencil_depth(), 1);
    let issues = f.runtime.take_diagnostics();
    assert_eq!(issues.iter().map(|issue| (issue.entity, issue.reason)).collect::<Vec<_>>(), [(ninth, CanvasIssue::MaskDepthExceeded)]);
    f.layout();
    assert!(f.runtime.take_diagnostics().is_empty());

    f.world.get_mut::<UiMask>(layers[3]).unwrap().enabled = false;
    f.layout();
    assert_eq!(f.winner(SOLID), leaf);
    assert_eq!(f.runtime.frame().node(leaf).unwrap().stencil_depth(), 8);
    f.world.get_mut::<UiImage>(ninth).unwrap().sprite_slice_id = 9999;
    f.layout();
    assert!(f.runtime.frame().node(leaf).unwrap().clipped_out);
    assert_eq!(f.runtime.take_diagnostics()[0].reason, CanvasIssue::MissingMaskSprite);
    f.world.entity_mut(ninth).remove::<UiImage>();
    f.layout();
    assert_eq!(f.runtime.take_diagnostics()[0].reason, CanvasIssue::MissingMaskImage);
    f.world.entity_mut(ninth).insert(image("flat"));
    f.layout();
    assert_eq!(f.winner(SOLID), leaf);
}

#[test]
fn image_mask_hole_passes_host_and_child_and_release_does_not_click_either() {
    let mut f = Fixture::new();
    let child = f.world.spawn((ParentEntity(f.host), rect(0.0, 0.0, 90.0, 30.0), UiImage::default(), UiButton::default())).id();
    f.world.get_mut::<UiImage>(f.host).unwrap().color[3] = 0.0;
    f.layout();
    assert_eq!([f.winner(SOLID), f.winner(HOLE), f.winner([32.0, 72.0]), f.winner([62.0, 72.0])], [child, f.under, f.host, f.under]);
    f.route(SOLID, PointerAction::Press(Left));
    assert_eq!(f.runtime.button_state(child, true), ButtonState::Pressed);
    f.route(HOLE, PointerAction::Move);
    assert_eq!(f.runtime.button_state(child, true), ButtonState::Normal);
    f.route(SOLID, PointerAction::Move);
    assert_eq!(f.runtime.button_state(child, true), ButtonState::Pressed);
    assert!(f.route(HOLE, PointerAction::Release(Left)).click.is_none());
    assert_eq!([f.runtime.click_count(child), f.runtime.click_count(f.under)], [0, 0]);
    assert!(f.runtime.take_pointer_cancels().is_empty());

    let soft = [98.0, 30.0];
    assert_eq!(f.winner(soft), child);
    f.route(soft, PointerAction::Press(Left));
    f.world.get_mut::<UiMask>(f.host).unwrap().alpha_cutoff = 0.75;
    f.layout();
    assert_eq!(f.runtime.button_state(child, true), ButtonState::Normal);
    assert_eq!(f.winner(soft), f.under);
    assert!(f.route(soft, PointerAction::Release(Left)).click.is_none());
    assert!(f.runtime.take_pointer_cancels().is_empty());
}

#[test]
fn image_mask_rotated_aspect_fit_uses_paint_inverse() {
    let mut f = Fixture::new();
    f.world.get_mut::<UiImage>(f.host).unwrap().preserve_aspect = true;
    f.world.get_mut::<RectTransform>(f.host).unwrap().rotation_degrees = -30.0;
    f.layout();
    let frame = f.runtime.frame();
    let at = |local| frame.project_local(f.host, local).unwrap();
    for (local, passes) in [([12.0, -30.0], true), ([45.0, -30.0], false), ([12.0, -5.0], false)] {
        let point = frame.window_to_local(f.host, at(local)).unwrap();
        assert!(point.in_rect);
        assert_eq!(point.in_clip, passes);
    }
}

#[test]
fn image_mask_invalid_receiver_wheel_and_scroll_capture_cancel_once() {
    let mut f = Fixture::new();
    let content = f.world.spawn((ParentEntity(f.host), rect(0.0, 0.0, 90.0, 150.0))).id();
    let child = f.world.spawn((ParentEntity(content), rect(0.0, 0.0, 90.0, 60.0), UiImage::default(), UiButton::default())).id();
    f.world.entity_mut(f.host).insert((ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() }, RectMask2D::default()));
    f.layout();
    assert!(!f.wheel(HOLE));
    f.route(SOLID, PointerAction::Press(Left));
    f.world.get_mut::<UiImage>(f.host).unwrap().sprite_path = "missing".into();
    f.layout();
    f.assert_cancel(child, CanvasCancelReason::ReceiverInvalid);
    assert_eq!(f.runtime.button_state(child, true), ButtonState::Normal);
    assert!(f.route(SOLID, PointerAction::Release(Left)).click.is_none());

    f.world.get_mut::<UiImage>(f.host).unwrap().sprite_path = "ring".into();
    f.layout();
    f.route(SOLID, PointerAction::Press(Left));
    assert!(f.wheel(SOLID));
    f.assert_cancel(child, CanvasCancelReason::Wheel);
    assert!(f.route(SOLID, PointerAction::Release(Left)).click.is_none());

    f.route(SOLID, PointerAction::Press(Left));
    f.route([30.0, 23.0], PointerAction::Move);
    f.assert_cancel(child, CanvasCancelReason::ScrollCapture);
    assert_eq!(f.runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, f.host);
    let before = f.runtime.scroll_status(&f.world, f.host).unwrap().normalized_position[1];
    f.route([61.0, 16.0], PointerAction::Move);
    assert!(f.runtime.scroll_status(&f.world, f.host).unwrap().normalized_position[1] < before);
    assert!(f.route(HOLE, PointerAction::Release(Left)).click.is_none());
    assert_eq!([f.runtime.click_count(child), f.runtime.click_count(f.under)], [0, 0]);
}

#[test]
fn image_mask_fully_transparent_receiver_clears_capture_ime_and_dropdown() {
    let mut f = Fixture::new();
    let input = f.world.spawn((ParentEntity(f.host), rect(0.0, 0.0, 28.0, 20.0), UiInputField { text: "Keep".into(), ..Default::default() })).id();
    let dropdown = f.world.spawn((ParentEntity(f.host), rect(0.0, 22.0, 28.0, 20.0), UiDropdown { options: vec![
        DropdownOption { text: "A".into(), ..Default::default() }, DropdownOption { text: "B".into(), ..Default::default() },
    ], ..Default::default() })).id();
    f.layout();
    f.route(SOLID, PointerAction::Press(Left));
    f.route(SOLID, PointerAction::Release(Left));
    assert_eq!(f.runtime.focused_input(), Some(input));
    f.runtime.route_ime(&mut f.world, CanvasImeEvent::Preedit("编辑", None), 2);
    assert!(f.runtime.input_is_composing());
    f.route(SOLID, PointerAction::Press(Left));
    f.world.get_mut::<RectTransform>(input).unwrap().anchored_position[0] = 31.0;
    f.layout();
    f.assert_cancel(input, CanvasCancelReason::ReceiverInvalid);
    assert!(!f.runtime.input_is_composing() && !f.runtime.nav_ime_request(&f.world).allowed);
    assert_eq!(f.world.get::<UiInputField>(input).unwrap().text, "Keep");
    f.route(SOLID, PointerAction::Release(Left));

    let caption = [28.0, 48.0];
    f.route(caption, PointerAction::Press(Left));
    f.route(caption, PointerAction::Release(Left));
    let popup = f.runtime.open_dropdown().unwrap();
    assert_eq!(popup.host.entity, dropdown);
    let row = popup.layout.row(1, popup.scroll_offset);
    let point = f.runtime.frame().project_plane(f.canvas, std::array::from_fn(|i| (row.min[i] + row.max[i]) * 0.5)).unwrap();
    assert!(point[1] >= 80.0);
    assert!(f.route(point, PointerAction::Press(Left)).consumed);
    assert!(f.route(point, PointerAction::Release(Left)).consumed);
    assert_eq!(f.world.get::<UiDropdown>(dropdown).unwrap().value, 1);
    f.route(caption, PointerAction::Press(Left));
    f.route(caption, PointerAction::Release(Left));
    assert!(f.runtime.open_dropdown().is_some());
    f.world.get_mut::<RectTransform>(dropdown).unwrap().anchored_position[0] = 31.0;
    f.layout();
    assert!(f.runtime.open_dropdown().is_none());
    assert_eq!(f.world.get::<UiDropdown>(dropdown).unwrap().value, 1);
}
