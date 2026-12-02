use bevy_ecs::prelude::World;
use me_ecs::{ParentEntity, SceneRecordId};
use me_scene::{AspectRatioFitMode, AspectRatioFitter, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, SceneName, ScrollRect, UiCanvas, UiImage, UiText};
use me_ui::UiRect;
use me_ui_bridge::{CanvasLayoutAxisSource as Source, CanvasRuntime, CanvasViewport, CanvasWheelSample, MOUSE_POINTER_ID,
    canvas_aspect_ratio_probe::AspectRatioProbe, canvas_replay::CanvasEvent};
use std::path::Path;

fn parse(source: &str) -> Result<AspectRatioProbe, String> {
    AspectRatioProbe::parse(source, Path::new("probe.ron"))
}

fn rect(anchor: [f32; 2], size_delta: [f32; 2], anchored_position: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: anchor, anchor_max: anchor, pivot: anchor, anchored_position, size_delta, ..Default::default() }
}

fn near<const N: usize>(actual: [f32; N], expected: [f32; N]) {
    assert!(actual.into_iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() < 0.001), "{actual:?} vs {expected:?}");
}

#[test]
fn validates_the_full_script_before_replay() {
    let probe = parse(r#"AspectRatioProbe(frames: [(id: "a", input: "[Move(12., 34.), Frame([StepMs(16), Wheel(12., 34., 0., -7.5)])]")])"#).unwrap();
    assert!(matches!(probe.frames[0].input.as_slice(), [CanvasEvent::Pointer(..), CanvasEvent::StepMs(16), CanvasEvent::Wheel { .. }]));
    for (source, expected) in [
        (r#"AspectRatioProbe(frames: [(id: "a"), (id: "a")])"#, "duplicate frame ID"),
        (r#"AspectRatioProbe(frames: [(id: "a", input: "[Unknown(1)]")])"#, "frame \"a\" input"),
        (r#"AspectRatioProbe(frames: [(id: "a", input: "[Dpi(0.0)]")])"#, "requires a finite positive DPI scale"),
        (r#"AspectRatioProbe(frames: [(id: "a", before: [Spawn("first")])])"#, "Spawn"),
        (r#"AspectRatioProbe(frames: [(id: "a", points: [(id: "p", target: (NaN, 0.0))])])"#, "invalid or duplicate point"),
    ] {
        let error = parse(source).err().expect("invalid script was accepted");
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn failed_target_resolution_leaves_before_edits_unapplied() {
    let mut world = World::new();
    let child = world.spawn((SceneName("child".into()), RectTransform::default())).id();
    world.spawn(SceneName("duplicate".into()));
    world.spawn(SceneName("duplicate".into()));
    for (target, expected) in [("absent", "unknown fixture node"), ("duplicate", "ambiguous fixture node"), ("child", "requires AspectRatioFitter")] {
        let source = format!(r#"AspectRatioProbe(frames: [(id: "first", before: [SizeDelta("child", (320., 90.)), AspectRatio("{target}", 2.)])])"#);
        let probe = parse(&source).unwrap();
        let error = probe.frames[0].apply_before(&mut world).unwrap_err();
        assert!(error.contains(expected) && error.contains("first") && error.contains("#2"), "{error}");
        assert_eq!(*world.get::<RectTransform>(child).unwrap(), RectTransform::default());
    }
}

#[test]
fn samples_finished_scroll_geometry_hits_and_identity_in_target_pixels() {
    let probe = parse(r#"AspectRatioProbe(frames: [
        (id: "scroll", input: "[Wheel(80., 130., 0., -7.5)]", nodes: ["content"], scroll: ["scroll"]),
        (id: "resize", before: [SizeDelta("content", (320., 90.))], nodes: ["content", "tail", "label"], scroll: ["scroll"], capture: true,
            points: [(id: "inside", target: (80., 178.)), (id: "outside", target: (80., 198.))]),
        (id: "invalid", before: [AspectRatio("content", NaN)], nodes: ["content"]),
    ])"#).unwrap();
    let mut world = World::new();
    world.spawn_empty(); // Runtime entity handles and authored record IDs differ.
    let root = world.spawn((SceneName("root".into()), SceneRecordId(103), UiCanvas { pixel_perfect: false, ..Default::default() },
        CanvasScaler { reference_resolution: [800.0, 600.0], ..Default::default() })).id();
    let top_left = [0.0, 1.0];
    let owner = world.spawn((SceneName("scroll".into()), SceneRecordId(104), ParentEntity(root), rect(top_left, [640.0, 100.0], [60.0, -90.0]),
        RectMask2D::default(), UiImage::default())).id();
    let fitter = AspectRatioFitter { mode: AspectRatioFitMode::WidthControlsHeight, aspect_ratio: 16.0 / 9.0 };
    let content = world.spawn((SceneName("content".into()), SceneRecordId(105), ParentEntity(owner), rect(top_left, [640.0, 90.0], [0.0; 2]), fitter)).id();
    let tail = world.spawn((SceneName("tail".into()), SceneRecordId(106), ParentEntity(content), rect([0.0; 2], [100.0, 32.0], [10.0, -12.0]),
        UiImage::default())).id();
    world.spawn((SceneName("label".into()), ParentEntity(root), rect([0.0; 2], [100.0, 70.0], [0.0; 2]), UiText { text: "Two\nlines".into(), ..Default::default() }));
    let binding = RuntimeCanvasEntityBinding::bind_in_world(&world, content);
    world.entity_mut(owner).insert(ScrollRect { content: binding, ..Default::default() });

    let view = CanvasViewport { window_slot: UiRect { x: 20., y: 40., width: 400., height: 300. }, ..CanvasViewport::from_target(800, 600, 1.0) };
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, view);
    let CanvasEvent::Wheel { position, delta, shift } = probe.frames[0].input[0] else { panic!("expected shared wheel event"); };
    let position = view.target_to_window(position).unwrap();
    assert!(runtime.route_wheel(&mut world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time: 1 }).consumed);
    let first = probe.frames[0].sample(&world, &runtime).unwrap();
    assert_eq!(first.scroll[0].state.as_ref().unwrap().offset, [0., 180.]);
    assert_eq!(first.scroll[0].state.as_ref().unwrap().overflow, [0., 260.]);

    let resize = &probe.frames[1];
    resize.apply_before(&mut world).unwrap();
    assert_eq!(resize.sample(&world, &runtime).unwrap().nodes[0].unscrolled_rect, first.nodes[0].unscrolled_rect);
    runtime.layout_frame(&mut world, view);
    let sample = resize.sample(&world, &runtime).unwrap();
    assert_eq!(sample.nodes[0].unscrolled_rect, Some([0., -180., 320., 180.]));
    assert_eq!(sample.nodes[0].effective_rect, Some([0., -100., 320., 180.]));
    assert_eq!(sample.nodes[0].size_sources, Some([Source::AuthoredRect, Source::AspectRatioFitter]));
    assert_eq!(sample.nodes[0].position_sources, Some([Source::AuthoredRect; 2]));
    near(sample.nodes[1].target_rect.unwrap(), [70., 170., 100., 32.]);
    assert!(sample.nodes[1].target_quad.is_some());
    near(sample.nodes[1].clipped_target_rect.unwrap(), [70., 170., 100., 20.]);
    assert_eq!(sample.nodes[2].text_line_count, Some(2));
    assert_eq!(sample.points[0].hit.as_ref().unwrap().node.record_id, Some(106));
    assert_eq!(runtime.frame().hit_test(view.target_to_window([80., 178.]).unwrap()).unwrap().entity, tail);
    assert!(sample.points[1].hit.is_none());
    assert_eq!(sample.scroll[0].state.as_ref().unwrap().offset, [0., 80.]);
    assert_eq!(sample.scroll[0].state.as_ref().unwrap().overflow, [0., 80.]);
    let report = serde_json::to_value(sample).unwrap();
    assert_eq!(report["id"], "resize");
    assert_eq!(report["capture"], true);
    assert_eq!(report["points"][0]["id"], "inside");
    assert_eq!(report["nodes"][0]["node"]["record_id"], 105);

    let invalid = &probe.frames[2];
    invalid.apply_before(&mut world).unwrap();
    runtime.layout_frame(&mut world, view);
    let report = serde_json::to_value(invalid.sample(&world, &runtime).unwrap()).unwrap();
    assert_eq!(report["nodes"][0]["issue"]["kind"], "InvalidAspectRatio");
    assert_eq!(report["nodes"][0]["aspect_ratio_bits"], f32::NAN.to_bits());
}
