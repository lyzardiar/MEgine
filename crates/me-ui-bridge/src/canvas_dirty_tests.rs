//! Performance benchmarks and correctness regressions for Wave 2B dirty tracking
//! and commercial UI runtime capabilities (`UiProgressBar`, `Elastic`, `flip_x/y`,
//! `extra_clicks`, `ConstantPhysicalSize`).

use crate::{
    CanvasFrame, CanvasRuntime, CanvasViewport, GameUiBridgePlugin, canvas_layout_for_scaler,
    elastic_rubber_band, sync_progress_bars,
};
use bevy_ecs::prelude::*;
use me_app::App;
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SiblingIndex};
use me_scene::{
    ButtonClickBinding, CanvasGroup, CanvasScaleMode, CanvasScaler, LayoutGroupKind,
    LinearLayout, ProgressBarDirection, RectTransform, RuntimeCanvasEntityBinding, SceneName,
    ScrollMovementType, ScrollRect, UiButton, UiCanvas, UiImage, UiLayoutGroup, UiProgressBar,
    UiText,
};
use std::time::Instant;

fn bench_world() -> (World, Entity, Vec<Entity>, Vec<Entity>) {
    let mut world = World::new();
    let mut non_ui = Vec::with_capacity(10_000);
    for i in 0..10_000 {
        let e = world
            .spawn((
                SceneName(format!("Prop_{i}")),
                LocalTransform::from_translation(me_base::Vec3::new(i as f32, 0.0, 0.0)),
                SceneActive(true),
            ))
            .id();
        non_ui.push(e);
    }

    let canvas = world
        .spawn((
            UiCanvas::default(),
            CanvasScaler {
                scale_mode: CanvasScaleMode::ScaleWithScreenSize,
                reference_resolution: [1280.0, 720.0],
                match_width_or_height: 0.5,
                ..Default::default()
            },
        ))
        .id();
    let container = world
        .spawn((
            ParentEntity(canvas),
            RectTransform {
                size_delta: [1000.0, 600.0],
                ..Default::default()
            },
            CanvasGroup {
                alpha: 0.95,
                interactable: true,
                blocks_raycasts: true,
                ignore_parent_groups: false,
            },
            UiLayoutGroup {
                kind: LayoutGroupKind::Vertical(LinearLayout::default()),
                ..Default::default()
            },
        ))
        .id();

    let mut ui_nodes = Vec::with_capacity(200);
    for i in 0..200 {
        let e = world
            .spawn((
                ParentEntity(container),
                SiblingIndex(i as u32),
                RectTransform {
                    size_delta: [240.0, 24.0],
                    ..Default::default()
                },
                UiImage {
                    color: [0.2, 0.3, 0.4, 1.0],
                    ..Default::default()
                },
                UiText {
                    text: format!("Row {i}"),
                    font_size: 16.0,
                    ..Default::default()
                },
                UiProgressBar {
                    value: (i % 100) as f32 / 100.0,
                    display_value: (i % 100) as f32 / 100.0,
                    ..Default::default()
                },
            ))
            .id();
        ui_nodes.push(e);
    }
    (world, canvas, non_ui, ui_nodes)
}

#[test]
fn steady_state_rebuild_hits_cache_and_tracks_ui_vs_non_ui_edits() {
    let (mut world, _canvas, non_ui, ui_nodes) = bench_world();
    let viewport = CanvasViewport::from_target(1280, 720, 1.0);
    let mut frame = CanvasFrame::default();

    let cold_start = Instant::now();
    frame.rebuild(&mut world, viewport.into(), None);
    let cold_us = cold_start.elapsed().as_micros();

    let hot_start = Instant::now();
    for _ in 0..99 {
        frame.rebuild(&mut world, viewport.into(), None);
    }
    let hot_total_us = hot_start.elapsed().as_micros();
    let hot_avg_us = hot_total_us as f64 / 99.0;

    let perf = frame.perf_metrics();
    assert_eq!(perf.rebuild_count, 1);
    assert_eq!(perf.cache_hit_count, 99);
    assert_eq!(frame.frame_generation(), 1);
    eprintln!(
        "Wave2B CanvasFrame bench (10k 3D + 200 UI): cold={cold_us}us hot_99_total={hot_total_us}us hot_avg={hot_avg_us:.2}us"
    );

    // Mutating a non-UI 3D entity must NOT invalidate the UI frame cache.
    world.get_mut::<LocalTransform>(non_ui[5000]).unwrap().translation[1] += 3.0;
    frame.rebuild(&mut world, viewport.into(), None);
    assert_eq!(frame.perf_metrics().rebuild_count, 1);
    assert_eq!(frame.perf_metrics().cache_hit_count, 100);

    // Mutating any UI component or hierarchy input must trigger an immediate rebuild.
    let mut expected_rebuilds = 1u64;
    let mut assert_rebuilt = |world: &mut World, frame: &mut CanvasFrame| {
        expected_rebuilds += 1;
        frame.rebuild(world, viewport.into(), None);
        assert_eq!(frame.perf_metrics().rebuild_count, expected_rebuilds);
        assert_eq!(frame.frame_generation(), expected_rebuilds);
    };

    world.get_mut::<RectTransform>(ui_nodes[0]).unwrap().size_delta[0] = 280.0;
    assert_rebuilt(&mut world, &mut frame);

    world.get_mut::<UiText>(ui_nodes[1]).unwrap().text = "Updated".into();
    assert_rebuilt(&mut world, &mut frame);

    world.get_mut::<UiImage>(ui_nodes[2]).unwrap().flip_x = true;
    assert_rebuilt(&mut world, &mut frame);

    world.get_mut::<UiProgressBar>(ui_nodes[3]).unwrap().value = 0.75;
    assert_rebuilt(&mut world, &mut frame);

    world.entity_mut(ui_nodes[4]).insert(ParentEntity(ui_nodes[5]));
    assert_rebuilt(&mut world, &mut frame);

    world.get_mut::<SiblingIndex>(ui_nodes[6]).unwrap().0 = 999;
    assert_rebuilt(&mut world, &mut frame);

    world.entity_mut(ui_nodes[7]).insert(SceneActive(false));
    assert_rebuilt(&mut world, &mut frame);

    world.entity_mut(ui_nodes[8]).remove::<UiImage>();
    assert_rebuilt(&mut world, &mut frame);

    world.despawn(ui_nodes[9]);
    assert_rebuilt(&mut world, &mut frame);

    world.entity_mut(ui_nodes[10]).insert(UiButton::default());
    assert_rebuilt(&mut world, &mut frame);
    world.get_mut::<UiButton>(ui_nodes[10]).unwrap().interactable = false;
    assert_rebuilt(&mut world, &mut frame);
}

#[test]
fn progress_bar_sync_and_plugin_registration() {
    let mut app = App::new();
    app.add_plugin(GameUiBridgePlugin);
    assert!(app.world.component_id::<UiProgressBar>().is_some());

    let fill = app
        .world
        .spawn((
            RectTransform::default(),
            UiImage {
                color: [1.0; 4],
                ..Default::default()
            },
        ))
        .id();
    let label = app
        .world
        .spawn((
            RectTransform::default(),
            UiText {
                text: String::new(),
                ..Default::default()
            },
        ))
        .id();
    let bar = app
        .world
        .spawn(UiProgressBar {
            enabled: true,
            min_value: 0.0,
            max_value: 100.0,
            value: 60.0,
            display_value: 20.0,
            smooth_speed: 80.0,
            direction: ProgressBarDirection::LeftToRight,
            fill_color: [0.1, 0.8, 0.3, 1.0],
            fill_rect: RuntimeCanvasEntityBinding::bind(fill),
            label_text: RuntimeCanvasEntityBinding::bind(label),
            label_format: "{percent}%".into(),
            ..Default::default()
        })
        .id();

    assert!(sync_progress_bars(&mut app.world, 0.25));
    let rect = app.world.get::<RectTransform>(fill).unwrap();
    assert!((rect.anchor_max[0] - 0.4).abs() < 1e-5);
    assert_eq!(app.world.get::<UiText>(label).unwrap().text, "60%");

    // Reaching target converges and stops mutating on subsequent ticks.
    assert!(sync_progress_bars(&mut app.world, 1.0));
    assert!(!sync_progress_bars(&mut app.world, 0.5));

    // Radial360 switches fill image to Filled mode.
    app.world.get_mut::<UiProgressBar>(bar).unwrap().direction = ProgressBarDirection::Radial360;
    assert!(sync_progress_bars(&mut app.world, 0.0));
    let img = app.world.get::<UiImage>(fill).unwrap();
    assert_eq!(img.draw_mode, me_base::SpriteDrawMode::Filled);
    assert!((img.fill.amount - 0.6).abs() < 1e-5);
}

#[test]
fn elastic_scroll_rubber_band_and_button_extra_clicks_and_constant_physical_scale() {
    // 1. Rubber-band damping decreases monotonically with overscroll.
    let d0 = elastic_rubber_band(10.0, 0.0, 200.0);
    let d1 = elastic_rubber_band(10.0, 110.0, 200.0);
    assert!((d0 - 10.0).abs() < 1e-5);
    assert!((d1 - 5.0).abs() < 1e-5);

    // 2. Elastic ScrollRect stays valid in CanvasFrame and accepts inertia velocity.
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let scroll = world
        .spawn((
            ParentEntity(canvas),
            RectTransform { size_delta: [200.0, 200.0], ..Default::default() },
            ScrollRect {
                movement_type: ScrollMovementType::Elastic,
                elasticity: 0.1,
                inertia: true,
                deceleration_rate: 0.135,
                ..Default::default()
            },
        ))
        .id();
    let mut runtime = CanvasRuntime::default();
    runtime.set_scroll_velocity(scroll, [0.0, 300.0]);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(1280, 720, 1.0));
    assert!(runtime.frame().node(scroll).is_some());

    // 3. Button multi-listener `extra_clicks` dispatches every binding.
    let a = world.spawn((SceneName("A".into()), UiText { text: "0".into(), ..Default::default() })).id();
    let b = world.spawn((SceneName("B".into()), UiText { text: "0".into(), ..Default::default() })).id();
    let btn = world
        .spawn((
            ParentEntity(canvas),
            RectTransform { size_delta: [100.0, 40.0], ..Default::default() },
            UiButton {
                on_click: ButtonClickBinding::SetText { target_name: "A".into(), template: "A:{clickCount}".into() },
                extra_clicks: vec![ButtonClickBinding::SetText { target_name: "B".into(), template: "B:{clickCount}".into() }],
                color_multiplier: 1.5,
                ..Default::default()
            },
        ))
        .id();
    let mut history = crate::canvas_actions::ButtonHistory::default();
    let (_, changed) = history.dispatch(&mut world, btn, Some(canvas));
    assert!(changed);
    assert_eq!(world.get::<UiText>(a).unwrap().text, "A:1");
    assert_eq!(world.get::<UiText>(b).unwrap().text, "B:1");

    // 4. ConstantPhysicalSize maps through scaler fields cleanly.
    let scaler = CanvasScaler {
        scale_mode: CanvasScaleMode::ConstantPhysicalSize,
        fallback_screen_dpi: 96.0,
        default_sprite_dpi: 96.0,
        scale_factor: 2.0,
        ..Default::default()
    };
    let layout = canvas_layout_for_scaler(scaler, CanvasViewport::from_target(1280, 720, 1.0));
    assert!(layout.scale_factor.is_finite() && layout.scale_factor > 0.0);
}

#[test]
fn nearest_filter_flip_uv_and_clamp_stay_valid() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let node = world
        .spawn((
            ParentEntity(canvas),
            RectTransform { size_delta: [64.0, 32.0], ..Default::default() },
            UiImage {
                sprite_path: "pixel.png".into(),
                flip_x: true,
                flip_y: true,
                ..Default::default()
            },
        ))
        .id();
    let sprite = crate::CanvasSprite {
        texture: 1,
        texture_size: [128, 128],
        rect_px: [16, 24, 32, 16],
        pixels_per_unit: 100.0,
        pivot: [0.5, 0.5],
        border: [0.0; 4],
        filter: me_gpu::QuadFilter::Nearest,
    };
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(1280, 720, 1.0));
    let Ok(gpu) = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else { return; };
    let mut atlas = me_gpu::GlyphAtlas::new(&gpu, 512);
    let mut text = me_ui::TextEngine::new();
    let mut quads = Vec::new();
    runtime.append_quads(&world, &gpu, &mut atlas, &mut text, |_, path, _| (path == "pixel.png").then_some(sprite), &mut quads);
    assert_eq!(quads.len(), 1);
    let uv = quads[0].uv_rect();
    let clamp = quads[0].uv_clamp();
    assert_eq!(uv, [32.0, 16.0, 0.0, 0.0], "flip_x + flip_y must swap Nearest texel endpoints");
    assert!(clamp[0] < clamp[2] && clamp[1] < clamp[3], "uv_clamp must remain ascending: {clamp:?}");
    assert_eq!(clamp, [0.5, 0.5, 31.5, 15.5]);
    assert!(world.get::<UiImage>(node).is_some());
}
