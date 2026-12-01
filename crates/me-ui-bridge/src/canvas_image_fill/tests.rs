use super::*;
use crate::{CanvasRuntime, CanvasViewport};
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, ImageFillConfig, ImageFillMethod, SpriteDrawMode};
use me_ecs::ParentEntity;
use me_gpu::QuadFilter;
use me_platform::MouseButton;
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas};
use me_ui::pointer::PointerAction;

const RAW: UiRect = UiRect { x: 10.1, y: 20.51, width: 98.49, height: 60.49 };
const CLIP: UiRect = UiRect { x: 80.0, y: 26.0, width: 20.0, height: 50.0 };

#[test]
fn image_fill_bar_crops_slice_uv_and_snaps_only_after_aspect() {
    let image = UiImage { preserve_aspect: true, corner_radius: 8.0,
        fill: ImageFillConfig { method: ImageFillMethod::Horizontal, origin: 1, amount: 0.375, clockwise: false }, ..Default::default() };
    let sprite = CanvasSprite { rect_px: [16, 64, 32, 8], texture_size: [128; 2], filter: QuadFilter::Linear,
        border: [100.0; 4], ..Default::default() };
    let draw = filled_image(&image, Some(sprite), true, RAW, CLIP, true).unwrap();
    assert_eq!(draw.rect, UiRect { x: 71.875, y: 38.0, width: 37.125, height: 25.0 });
    assert_eq!(draw.clip, UiRect { x: 80.0, y: 38.0, width: 20.0, height: 25.0 });
    assert!(draw.sectors.is_none());
    let CanvasPrimitive::SpriteTile { sprite, source, sample } = draw.primitive else { panic!("expected one tile"); };
    assert_eq!(source, [20.0, 0.0, 32.0, 8.0]);
    assert_eq!(sample, [0.0, 0.0, 32.0, 8.0]);
    assert_eq!(sprite.uv_for_source(source), [36.0 / 128.0, 64.0 / 128.0, 48.0 / 128.0, 72.0 / 128.0]);
    assert_eq!(sprite.uv_clamp(sample), [16.5 / 128.0, 64.5 / 128.0, 47.5 / 128.0, 71.5 / 128.0]);
}

#[test]
fn image_fill_missing_bar_anchors_checkerboard_to_full_frame_and_recovers() {
    let image = UiImage { corner_radius: 8.0, fill: ImageFillConfig { method: ImageFillMethod::Vertical, origin: 1, amount: 0.375, clockwise: false }, ..Default::default() };
    let full_rect = UiRect { x: 30.0, y: 20.0, width: 240.0, height: 80.0 };
    let invalid = CanvasSprite { rect_px: [16, 64, 0, 8], ..Default::default() };
    let bar_rect = UiRect { height: 30.0, ..full_rect };
    for sprite in [None, Some(invalid)] {
        let missing = filled_image(&image, sprite, true, full_rect, full_rect, false).unwrap();
        assert_eq!(missing.rect, full_rect);
        assert_eq!(missing.clip, bar_rect);
        assert!(matches!(missing.primitive, CanvasPrimitive::MissingSprite));
        assert!(missing.sectors.is_none());
    }
    let sprite = CanvasSprite { rect_px: [16, 64, 32, 8], texture_size: [128; 2], ..Default::default() };
    let restored = filled_image(&image, Some(sprite), true, full_rect, full_rect, false).unwrap();
    assert_eq!(restored.rect, bar_rect);
    assert!(matches!(restored.primitive, CanvasPrimitive::SpriteTile { source: [0.0, 0.0, 32.0, 3.0], .. }));
    let solid = filled_image(&image, None, false, full_rect, full_rect, false).unwrap();
    assert_eq!(solid.rect, bar_rect);
    assert!(matches!(solid.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
    let invalid_rect = UiRect { width: f32::INFINITY, ..full_rect };
    assert!(filled_image(&image, None, false, invalid_rect, full_rect, false).is_none());
}

#[test]
fn image_fill_zero_retains_button_hit_and_full_uses_one_quad_command() {
    let mut world = World::new();
    let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let tl = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], ..Default::default() };
    let parent = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [20.0, -20.0], size_delta: [160.0, 80.0], ..tl },
        UiImage { clip_children: true, raycast_target: false, ..Default::default() })).id();
    let guid = AssetGuid::from_hash(b"fill");
    let entity = world.spawn((ParentEntity(parent), RectTransform { size_delta: [240.0, 80.0], ..tl }, UiButton::default(),
        UiImage { sprite_guid: Some(guid), sprite_slice_id: 42, draw_mode: SpriteDrawMode::Filled,
            fill: ImageFillConfig { amount: 0.0, ..ImageFillConfig::DEFAULT }, ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(400, 200, 1.0));

    assert!(runtime.draw_commands(&world, |_, _, _| None).iter().all(|command| command.entity != entity));
    for point in [[21.0, 21.0], [179.0, 99.0], [100.0, 60.0]] {
        assert_eq!(runtime.frame().hit_test(point).unwrap().entity, entity);
        assert!(runtime.handle_pointer(&mut world, Some(point), PointerAction::Press(MouseButton::Left)).is_none());
        assert!(runtime.handle_pointer(&mut world, Some(point), PointerAction::Release(MouseButton::Left)).is_some());
    }
    assert!(runtime.frame().hit_test([200.0, 60.0]).is_none());

    world.get_mut::<UiImage>(entity).unwrap().fill.amount = 1.0;
    let sprite = CanvasSprite { rect_px: [16, 64, 32, 8], texture_size: [128; 2], border: [100.0; 4], ..Default::default() };
    let full = runtime.draw_commands(&world, |asset, _, slice| { assert_eq!((asset, slice), (Some(guid), 42)); Some(sprite) });
    let full: Vec<_> = full.iter().filter(|draw| draw.entity == entity).collect();
    assert_eq!(full.len(), 1);
    assert!(matches!(full[0].primitive, CanvasPrimitive::Sprite(_)) && !full[0].projected && full[0].sectors.is_none());
    assert_eq!((full[0].rect.width, full[0].clip.width), (240.0, 160.0));

    world.get_mut::<UiImage>(entity).unwrap().fill.amount = 0.75;
    let missing = runtime.draw_commands(&world, |_, _, _| None);
    let draw = missing.iter().find(|draw| draw.entity == entity).unwrap();
    assert!(matches!(draw.primitive, CanvasPrimitive::MissingSprite));
    assert_eq!(draw.sectors.as_ref().unwrap().iter().count(), 3);
    assert_eq!(draw.clip.width, 160.0);
    assert_eq!(runtime.frame().hit_test([179.0, 99.0]).unwrap().entity, entity);
}
