use crate::{ButtonState, CanvasHit, CanvasPrimitive, CanvasRuntime, CanvasSprite, CanvasViewport, PointerAction};
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, SpriteDrawMode};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal};
use me_gpu::QuadFilter;
use me_platform::MouseButton::{Left, Right};
use me_render::SpriteRenderer;
use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, RectTransform, SceneName, UiButton, UiCanvas, UiImage, UiText};
use me_script::{ScriptHost, ScriptVm};
use me_ui::UiRect;

fn fill() -> RectTransform {
    RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() }
}

fn click(runtime: &mut CanvasRuntime, world: &mut World, point: [f32; 2]) -> Option<crate::CanvasClick> {
    assert!(runtime.handle_pointer(world, Some(point), PointerAction::Press(Left)).is_none());
    runtime.handle_pointer(world, Some(point), PointerAction::Release(Left))
}

#[test]
fn frame_layout_preserves_canvas_hierarchy_clip_and_draw_order_at_two_resolutions() {
    let mut world = World::new();
    let upper = world.spawn(UiCanvas { sorting_order: 2, ..Default::default() }).id();
    let lower = world.spawn(UiCanvas::default()).id();
    let blocked = world.spawn((ParentEntity(lower), SceneActive(false))).id();
    let hidden = world.spawn((ParentEntity(blocked), UiCanvas::default(), UiImage::default())).id();
    let panel = world.spawn((ParentEntity(lower), SiblingIndex(0), RectTransform { size_delta: [320.0, 180.0], ..Default::default() }, UiImage { clip_children: true, ..Default::default() })).id();
    let text = world.spawn((ParentEntity(panel), RectTransform { size_delta: [480.0, 120.0], ..Default::default() }, UiText { raycast_target: true, ..Default::default() })).id();
    let guid = AssetGuid::from_hash(b"badge");
    let sprite = world.spawn((
        ParentEntity(upper),
        SiblingIndex(0),
        SiblingOrdinal(1),
        RectTransform { anchor_min: [1.0, 1.0], anchor_max: [1.0, 1.0], pivot: [1.0, 1.0], size_delta: [100.0, 100.0], ..Default::default() },
        UiImage { sprite_guid: Some(guid), sprite_path: "badge.png".into(), preserve_aspect: true, raycast_target: false, ..Default::default() },
    )).id();
    let first = world.spawn((ParentEntity(upper), SiblingIndex(0), SiblingOrdinal(0), UiImage { raycast_target: false, ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    for [width, height] in [[1280, 720], [1024, 768]] {
        let viewport = CanvasViewport {
            window_slot: UiRect { x: 20.0, y: 30.0, width: width as f32, height: height as f32 },
            target_size: [width * 5 / 4, height * 5 / 4],
            dpi_scale: 1.0,
        };
        let frame = runtime.layout_frame(&mut world, viewport);
        assert!(frame.node(hidden).is_none());
        assert_eq!(frame.node(text).unwrap().clip, Some(frame.node(panel).unwrap().target_rect));
        assert_eq!(frame.hit_test([20.0 + width as f32 * 0.5, 30.0 + height as f32 * 0.5]), Some(CanvasHit { entity: text, button: None }));
        let scale = frame.layout(lower).unwrap().scale_factor;
        assert_eq!(frame.hit_test([20.0 + width as f32 * 0.5 + 190.0 * scale, 30.0 + height as f32 * 0.5]), None);
        assert_eq!(frame.hit_test([19.0, 60.0]), None);
        let commands = runtime.draw_commands(&world, |asset, path, slice| {
            assert_eq!(asset, Some(guid));
            assert_eq!(path, "badge.png");
            assert_eq!(slice, 0);
            Some(CanvasSprite { texture: 4, texture_size: [128, 64], rect_px: [0, 0, 128, 64], filter: QuadFilter::Nearest, ..Default::default() })
        });
        assert_eq!(commands.iter().map(|draw| draw.entity).collect::<Vec<_>>(), [panel, text, first, sprite]);
        assert!(matches!(commands[1].primitive, CanvasPrimitive::Text { .. }));
        assert!(matches!(commands[3].primitive, CanvasPrimitive::Sprite(CanvasSprite { filter: QuadFilter::Nearest, .. })));
        assert!((commands[3].rect.width - 2.0 * commands[3].rect.height).abs() <= 2.0);
        assert_eq!(commands[3].rect.x + commands[3].rect.width, viewport.target_size[0] as f32);
        let unresolved = runtime.draw_commands(&world, |_, _, _| None);
        assert!(matches!(unresolved[2].primitive, CanvasPrimitive::Solid { .. }));
        assert!(matches!(unresolved[3].primitive, CanvasPrimitive::MissingSprite));
        assert_eq!(unresolved[3].rect, runtime.frame().node(sprite).unwrap().target_rect);
    }
}

#[test]
fn tiled_canvas_keeps_atlas_tail_uv_and_phase_under_clipping() {
    let mut world = World::new();
    let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let top_left = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], ..Default::default() };
    let parent = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [200.0, -120.0], size_delta: [28.0, 19.0], ..top_left }, UiImage { clip_children: true, ..Default::default() })).id();
    let guid = AssetGuid::from_hash(b"slice");
    let image = world.spawn((ParentEntity(parent), RectTransform { size_delta: [31.0, 21.0], ..top_left }, UiImage {
        sprite_guid: Some(guid), sprite_slice_id: 3, preserve_aspect: true, draw_mode: SpriteDrawMode::Tiled, ..Default::default()
    })).id();
    let viewport = CanvasViewport::from_target(360, 240, 1.0);
    let mut runtime = CanvasRuntime::default();
    let resolve = |asset, _: &str, slice| {
        assert_eq!(asset, Some(guid));
        assert_eq!(slice, 3);
        Some(CanvasSprite { texture: 2, texture_size: [128, 128], rect_px: [32, 16, 16, 12], border: [2.0, 3.0, 4.0, 1.0], ..Default::default() })
    };
    runtime.layout_frame(&mut world, viewport);
    let commands = runtime.draw_commands(&world, resolve);
    let tail = commands.iter().find(|c| c.entity == image && c.rect.x == 222.0 && c.rect.y == 137.0).unwrap();
    assert_eq!([tail.rect.width, tail.rect.height], [5.0, 1.0]);
    let CanvasPrimitive::SpriteTile { sprite, source, sample } = tail.primitive else { panic!("expected a tiled command") };
    assert_eq!(source, [2.0, 1.0, 7.0, 2.0]);
    assert_eq!(sample, [2.0, 1.0, 12.0, 9.0]);
    assert_eq!(sprite.uv_for_source(source), [34.0 / 128.0, 17.0 / 128.0, 39.0 / 128.0, 18.0 / 128.0]);
    assert_eq!(sprite.uv_clamp(sample), [34.5 / 128.0, 17.5 / 128.0, 43.5 / 128.0, 24.5 / 128.0]);
    assert_eq!(tail.clip.width, 28.0);
    assert_eq!(runtime.frame().hit_test([225.0, 137.0]).unwrap().entity, image);
    assert_eq!(runtime.frame().hit_test([229.0, 137.0]), None);
    let tail_rect = tail.rect;
    world.get_mut::<UiImage>(parent).unwrap().clip_children = false;
    runtime.layout_frame(&mut world, viewport);
    let unclipped = runtime.draw_commands(&world, resolve);
    assert_eq!(unclipped.iter().filter(|c| c.entity == image).count(), 25);
    let other = unclipped.iter().find(|c| c.entity == image && c.rect == tail_rect).unwrap();
    assert!(matches!(other.primitive, CanvasPrimitive::SpriteTile { source: other_source, sample: other_sample, .. } if other_source == source && other_sample == sample));
}

#[test]
fn pointer_capture_honors_label_passthrough_disabled_blocking_and_reset() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let button = world.spawn((ParentEntity(canvas), SiblingIndex(0), UiImage::default(), UiButton::default())).id();
    let label = world.spawn((ParentEntity(button), fill(), UiText::default())).id();
    let blocker = world.spawn((ParentEntity(canvas), SiblingIndex(1), SceneActive(false), UiImage::default(), UiButton { interactable: false, ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(1280, 720, 1.0);
    let inside = [640.0, 360.0];
    let outside = [50.0, 50.0];
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(runtime.frame().hit_test(inside), Some(CanvasHit { entity: button, button: Some(button) }));
    assert!(runtime.handle_pointer(&mut world, Some(inside), PointerAction::Move).is_none());
    assert_eq!(runtime.button_state(button, true), ButtonState::Hovered);
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Press(Left));
    assert_eq!(runtime.button_state(button, true), ButtonState::Pressed);
    let commands = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(commands.iter().find(|draw| draw.entity == button).unwrap().color, UiButton::default().pressed_color);
    runtime.handle_pointer(&mut world, Some(outside), PointerAction::Move);
    assert_eq!(runtime.button_state(button, true), ButtonState::Normal);
    assert!(runtime.handle_pointer(&mut world, Some(outside), PointerAction::Release(Left)).is_none());
    runtime.handle_pointer(&mut world, Some(outside), PointerAction::Press(Left));
    assert!(runtime.handle_pointer(&mut world, Some(inside), PointerAction::Release(Left)).is_none());
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Press(Left));
    runtime.handle_pointer(&mut world, Some(outside), PointerAction::Move);
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Move);
    assert_eq!(runtime.button_state(button, true), ButtonState::Pressed);
    assert_eq!(runtime.handle_pointer(&mut world, Some(inside), PointerAction::Release(Left)).unwrap().count, 1);
    world.get_mut::<UiText>(label).unwrap().raycast_target = true;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(runtime.frame().hit_test(inside), Some(CanvasHit { entity: label, button: Some(button) }));
    assert_eq!(click(&mut runtime, &mut world, inside).unwrap().count, 2);
    world.get_mut::<SceneActive>(blocker).unwrap().0 = true;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(runtime.frame().hit_test(inside), Some(CanvasHit { entity: blocker, button: Some(blocker) }));
    assert_eq!(runtime.button_state(blocker, false), ButtonState::Disabled);
    let commands = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(commands.iter().find(|draw| draw.entity == blocker).unwrap().color, UiButton::default().disabled_color);
    assert!(click(&mut runtime, &mut world, inside).is_none());
    world.get_mut::<SceneActive>(blocker).unwrap().0 = false;
    runtime.layout_frame(&mut world, viewport);
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Press(Left));
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Press(Right));
    assert_eq!(runtime.button_state(button, true), ButtonState::Normal);
    assert!(runtime.handle_pointer(&mut world, Some(inside), PointerAction::Release(Left)).is_none());
    runtime.handle_pointer(&mut world, Some(inside), PointerAction::Press(Left));
    runtime.cancel_pointer();
    assert!(runtime.handle_pointer(&mut world, Some(inside), PointerAction::Release(Left)).is_none());
    assert_eq!(click(&mut runtime, &mut world, inside).unwrap().count, 3);
    runtime.reset_interaction();
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(click(&mut runtime, &mut world, inside).unwrap().count, 1);
}

#[test]
fn set_text_and_toggle_active_apply_in_the_click_frame() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let label = world.spawn((SceneName("Label".into()), ParentEntity(canvas), UiText::default())).id();
    let button = world.spawn((
        ParentEntity(canvas),
        UiImage::default(),
        UiButton { on_click: ButtonClickBinding::SetText { target_name: "Label".into(), template: "Count {clickCount}".into() }, ..Default::default() },
    )).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(1280, 720, 1.0));
    assert!(click(&mut runtime, &mut world, [640.0, 360.0]).is_some());
    assert_eq!(world.get::<UiText>(label).unwrap().text, "Count 1");
    world.get_mut::<UiButton>(button).unwrap().on_click = ButtonClickBinding::ToggleEntityActive { target_name: "Label".into() };
    assert!(click(&mut runtime, &mut world, [640.0, 360.0]).is_some());
    assert!(runtime.frame().node(label).is_none());
    assert!(click(&mut runtime, &mut world, [640.0, 360.0]).is_some());
    assert!(runtime.frame().node(label).is_some());
}

#[test]
fn demo_hud_uses_saved_sprite_order_at_play_start_and_after_clicks() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let crate_sprite = world.spawn((SceneName("Sprite_Crate".into()), SpriteRenderer { order_in_layer: 2, ..Default::default() })).id();
    let authored_text = "Clicks: 0 | Crate Order: 1 (Behind)";
    let status = world.spawn((ParentEntity(canvas), SceneName("Status_CounterText".into()), UiText { text: authored_text.into(), ..Default::default() })).id();
    let button = world.spawn((
        ParentEntity(canvas),
        RectTransform { anchor_min: [0.5, 0.0], anchor_max: [0.5, 0.0], pivot: [0.5, 0.0], size_delta: [320.0, 68.0], anchored_position: [0.0, 48.0], ..Default::default() },
        UiImage::default(),
        UiButton { on_click: ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name: "Status_CounterText".into(), sprite_entity_name: "Sprite_Crate".into(), alt_order: 10 }, ..Default::default() },
    )).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(1280, 720, 1.0);
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(world.get::<UiText>(status).unwrap().text, authored_text);
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, viewport);
    for (count, order, side) in [(0, 2, "Behind"), (1, 10, "Front"), (2, 2, "Behind")] {
        if count > 0 {
            assert_eq!(click(&mut runtime, &mut world, [640.0, 666.0]), Some(crate::CanvasClick { button, count }));
        }
        assert_eq!(world.get::<SpriteRenderer>(crate_sprite).unwrap().order_in_layer, order);
        let expected = format!("Clicks: {count} | Crate Order: {order} ({side})");
        let commands = runtime.draw_commands(&world, |_, _, _| None);
        assert!(commands.iter().any(|draw| draw.entity == status && matches!(draw.primitive, CanvasPrimitive::Text { text, .. } if text == expected)));
    }
}

#[test]
fn script_click_passes_entity_halves_and_count_only_to_enabled_host() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let button = world.spawn((ParentEntity(canvas), UiImage::default(), UiButton { on_click: ButtonClickBinding::ScriptCallback { fn_name: "on button".into() }, ..Default::default() })).id();
    let mut host = ScriptHost::new().unwrap();
    host.vm.load_module("globalThis.seen = []; globalThis['on button'] = function (...args) { if (this === globalThis) seen.push(args); };").unwrap();
    world.insert_non_send(host);
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(1024, 768, 1.0));
    assert_eq!(click(&mut runtime, &mut world, [512.0, 384.0]).unwrap().count, 1);
    world.non_send_mut::<ScriptHost>().enabled = true;
    assert_eq!(click(&mut runtime, &mut world, [512.0, 384.0]).unwrap().count, 2);
    let bits = button.to_bits();
    let assert_js = format!("if (JSON.stringify(seen) !== '[[{},{},2]]') throw new Error(JSON.stringify(seen));", bits as u32, (bits >> 32) as u32);
    world.non_send_mut::<ScriptHost>().vm.load_module(&assert_js).unwrap();
}
