use bevy_ecs::prelude::*;
use me_app::{App, CorePlugin};
use me_ecs::{LocalTransform, ParentEntity, SiblingIndex, WorldTransform};
use me_render::{Camera3D, ExtractedScene, RenderPlugin};
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter, CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, GridLayout,
    LayoutGroupKind, LayoutPadding, LinearLayout, RectMask2D, RectTransform, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup, UiText};
use me_ui_bridge::{CanvasAspectFitIssue as Issue, CanvasFrame, CanvasLayoutAxisSource as Source, CanvasRuntime, CanvasView, CanvasViewport};

const RATIO: f32 = 16.0 / 9.0;

fn viewport() -> CanvasViewport { CanvasViewport::from_target(800, 600, 1.0) }

fn rect(size_delta: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.0; 2], size_delta, ..Default::default() }
}

fn fixture(world: &mut World) -> (Entity, Entity) {
    let root = world.spawn((UiCanvas { pixel_perfect: false, ..Default::default() }, CanvasScaler {
        scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default()
    })).id();
    let parent = world.spawn((ParentEntity(root), rect([400.0, 300.0]))).id();
    (root, parent)
}

fn aspect(mode: Mode) -> AspectRatioFitter { AspectRatioFitter { mode, aspect_ratio: RATIO } }
fn fitter(horizontal_fit: ContentFitMode, vertical_fit: ContentFitMode) -> ContentSizeFitter { ContentSizeFitter { enabled: true, horizontal_fit, vertical_fit } }

fn check_rect(frame: &CanvasFrame, entity: Entity, expected: [f32; 4]) {
    let status = frame.aspect_fit_status(entity).unwrap();
    let r = status.unscrolled_rect;
    assert_eq!(frame.unscrolled_layout_rect(entity), Some(r));
    assert_eq!([0, 1].map(|axis| frame.layout_axis(entity, axis).unwrap().source), status.size_sources);
    for (actual, expected) in [r.min[0], r.min[1], r.size().x, r.size().y].into_iter().zip(expected) {
        assert!((actual - expected).abs() <= 0.001, "{status:?}, expected {expected}, got {actual}");
    }
}

#[test]
fn width_drives_height_at_the_authored_pivot_after_stretch() {
    let mut world = World::new();
    let (root, parent) = fixture(&mut world);
    let authored = RectTransform { anchored_position: [160.0, 150.0], pivot: [0.25, 0.75], rotation_degrees: 27.0, ..rect([320.0, 90.0]) };
    let child = world.spawn((ParentEntity(parent), authored, aspect(Mode::WidthControlsHeight))).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [80.0, 15.0, 320.0, 180.0]);
    let status = frame.aspect_fit_status(child).unwrap();
    assert_eq!((status.canvas, status.entity, status.parent, status.mode), (root, child, Some(parent), Mode::WidthControlsHeight));
    assert_eq!(status.size_sources, [Source::AuthoredRect, Source::AspectRatioFitter]);
    assert_eq!(status.position_sources, [Source::AuthoredRect; 2]);
    assert_eq!(frame.project_local(child, [0.0; 2]), frame.project_local(parent, [160.0, 150.0]));
    assert_eq!(world.get::<RectTransform>(child), Some(&authored));

    let stretched = RectTransform { anchor_max: [1.0, 0.0], anchored_position: [60.0, 150.0], size_delta: [-80.0, 90.0], ..authored };
    world.entity_mut(child).insert(stretched);
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [80.0, 15.0, 320.0, 180.0]);
    world.get_mut::<RectTransform>(parent).unwrap().size_delta[0] = 480.0;
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [80.0, -18.75, 400.0, 225.0]);
    assert_eq!(world.get::<RectTransform>(child), Some(&stretched));
}

#[test]
fn height_drives_width_before_text_wrap_and_recovers_after_height_dependency() {
    let mut world = World::new();
    let (_, parent) = fixture(&mut world);
    let authored = RectTransform { anchored_position: [160.0, 150.0], pivot: [0.25, 0.75], ..rect([160.0, 180.0]) };
    let child = world.spawn((ParentEntity(parent), authored, aspect(Mode::HeightControlsWidth), UiText {
        text: "Calm waves roll past quiet shores as ocean winds chase white clouds.".into(), wrap: true, font_size: 16.0, ..Default::default()
    })).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [80.0, 15.0, 320.0, 180.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().size_sources, [Source::AspectRatioFitter, Source::AuthoredRect]);
    let wide = frame.text_intrinsic(child).unwrap();
    world.entity_mut(child).insert(fitter(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize));
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, viewport());
        let text = frame.text_intrinsic(child).unwrap();
        assert!(text.line_count > wide.line_count);
        check_rect(frame, child, [120.0, 150.0 - text.preferred_height * 0.75, 160.0, text.preferred_height]);
        assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectHeightDependency { entity: child, source: Source::SelfFitter }));
    }
    world.entity_mut(child).remove::<ContentSizeFitter>();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [80.0, 15.0, 320.0, 180.0]);
    assert_eq!(frame.text_intrinsic(child), Some(wide));
    assert_eq!(world.get::<RectTransform>(child), Some(&authored));
}

#[test]
fn parent_modes_center_before_rotation_and_use_current_parent_size_and_clip() {
    let mut world = World::new();
    let (_, parent) = fixture(&mut world);
    let child = world.spawn((ParentEntity(parent), RectTransform { pivot: [0.25, 0.75], ..rect([50.0; 2]) }, aspect(Mode::FitInParent), UiImage::default())).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 37.5, 400.0, 225.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().position_sources, [Source::AspectRatioFitter; 2]);
    assert!(frame.hit_test_detail([200.0, 450.0]).is_some_and(|hit| hit.entity == child));
    assert!(frame.hit_test_detail([200.0, 580.0]).is_none());

    let authored = RectTransform { anchor_min: [0.2; 2], anchor_max: [0.8; 2], anchored_position: [-40.0, 99.0], rotation_degrees: 35.0, ..*world.get::<RectTransform>(child).unwrap() };
    world.entity_mut(child).insert(authored);
    world.get_mut::<RectTransform>(parent).unwrap().size_delta = [300.0, 400.0];
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 115.625, 300.0, 168.75]);
    assert_eq!(frame.project_local(child, [0.0; 2]), frame.project_local(parent, [75.0, 242.1875]));
    assert_eq!(world.get::<RectTransform>(child), Some(&authored));

    world.get_mut::<RectTransform>(child).unwrap().rotation_degrees = 0.0;
    world.entity_mut(child).insert(aspect(Mode::EnvelopeParent));
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [-205.55556, 0.0, 711.1111, 400.0]);
    world.get_mut::<RectTransform>(parent).unwrap().size_delta = [400.0, 300.0];
    world.get_mut::<RectTransform>(parent).unwrap().anchored_position[0] = 100.0;
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [-66.66667, 0.0, 533.3333, 300.0]);
    assert!(frame.hit_test_detail([80.0, 450.0]).is_some_and(|hit| hit.entity == child));
    world.entity_mut(parent).insert(RectMask2D::default());
    let frame = runtime.layout_frame(&mut world, viewport());
    assert!(frame.hit_test_detail([80.0, 450.0]).is_none());
    assert!(frame.hit_test_detail([300.0, 450.0]).is_some_and(|hit| hit.entity == child));
}

#[test]
fn linear_group_slots_use_derived_extent_without_changing_intrinsics() {
    let mut world = World::new();
    let (_, parent) = fixture(&mut world);
    let group = |x, y| UiLayoutGroup { kind: LayoutGroupKind::Vertical(LinearLayout {
        child_control_width: x, child_control_height: y, spacing: 10.0, ..Default::default()
    }), ..Default::default() };
    world.entity_mut(parent).insert(group(true, false));
    let child = world.spawn((ParentEntity(parent), SiblingIndex(0), rect([160.0, 90.0]), aspect(Mode::WidthControlsHeight), UiLayoutElement {
        preferred_width: Some(320.0), preferred_height: Some(96.0), min_height: Some(72.0), ..Default::default()
    })).id();
    let next = world.spawn((ParentEntity(parent), SiblingIndex(1), rect([40.0; 2]))).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 120.0, 320.0, 180.0]);
    assert_eq!(frame.layout_slot(next).unwrap().max[1], 110.0);
    assert_eq!(frame.layout_axis(parent, 1).unwrap().preferred_size, 140.0);
    let axis = frame.layout_axis(child, 1).unwrap();
    assert_eq!((axis.min_size, axis.preferred_size), (72.0, 96.0));
    let status = frame.aspect_fit_status(child).unwrap();
    assert_eq!(status.size_sources, [Source::ParentGroup, Source::AspectRatioFitter]);
    assert_eq!(status.position_sources, [Source::ParentGroup; 2]);

    world.entity_mut(parent).insert(group(true, true));
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, viewport());
        check_rect(frame, child, [0.0, 204.0, 320.0, 96.0]);
        assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectAxisConflict { sources: [None, Some(Source::ParentGroup)] }));
    }
    world.get_mut::<UiLayoutElement>(child).unwrap().ignore_layout = true;
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [0.0, 0.0, 160.0, 90.0]);
    world.get_mut::<UiLayoutElement>(child).unwrap().ignore_layout = false;
    world.entity_mut(parent).insert(group(true, false));
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [0.0, 120.0, 320.0, 180.0]);
    world.entity_mut(child).insert(fitter(ContentFitMode::Unconstrained, ContentFitMode::MinSize));
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 228.0, 320.0, 72.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectAxisConflict { sources: [None, Some(Source::SelfFitter)] }));
    world.entity_mut(child).insert(fitter(ContentFitMode::PreferredSize, ContentFitMode::Unconstrained));
    world.entity_mut(parent).insert(group(false, false));
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 120.0, 320.0, 180.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().size_sources, [Source::SelfFitter, Source::AspectRatioFitter]);

    world.entity_mut(child).remove::<ContentSizeFitter>().insert(aspect(Mode::FitInParent));
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 210.0, 160.0, 90.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectParentPlacementConflict));
    world.get_mut::<UiLayoutElement>(child).unwrap().ignore_layout = true;
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [0.0, 37.5, 400.0, 225.0]);
}

#[test]
fn preparation_follows_stretch_and_stops_at_width_dependent_or_grouped_heights() {
    let mut world = World::new();
    let (_, parent) = fixture(&mut world);
    let stretched = world.spawn((ParentEntity(parent), RectTransform { anchor_max: [0.0, 0.5], ..rect([200.0, -30.0]) })).id();
    let fill = world.spawn((ParentEntity(stretched), rect([60.0; 2]), aspect(Mode::FitInParent))).id();
    let child = world.spawn((ParentEntity(stretched), RectTransform { anchor_max: [0.0, 1.0], ..rect([30.0, -20.0]) }, aspect(Mode::HeightControlsWidth))).id();
    let fixed = world.spawn((ParentEntity(stretched), rect([30.0, 45.0]), aspect(Mode::HeightControlsWidth))).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, fill, [0.0, 3.75, 200.0, 112.5]);
    check_rect(frame, child, [0.0, 0.0, 177.77778, 100.0]);

    world.entity_mut(parent).insert(aspect(Mode::WidthControlsHeight));
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, viewport());
        check_rect(frame, fill, [0.0, 0.0, 60.0, 60.0]);
        check_rect(frame, child, [0.0, 0.0, 30.0, 62.5]);
        check_rect(frame, fixed, [0.0, 0.0, 80.0, 45.0]);
        for entity in [fill, child] {
            assert_eq!(frame.aspect_fit_status(entity).unwrap().issue, Some(Issue::AspectHeightDependency { entity: parent, source: Source::AspectRatioFitter }));
        }
    }
    world.entity_mut(parent).remove::<AspectRatioFitter>();
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [0.0, 0.0, 177.77778, 100.0]);

    world.entity_mut(stretched).insert(UiLayoutGroup { padding: LayoutPadding { top: 10.0, ..Default::default() }, kind: LayoutGroupKind::Horizontal(LinearLayout {
        child_control_width: false, ..Default::default()
    }), ..Default::default() });
    let frame = runtime.layout_frame(&mut world, viewport());
    assert_eq!(frame.aspect_fit_status(fixed).unwrap().issue, Some(Issue::AspectHeightDependency { entity: fixed, source: Source::ParentGroup }));
    assert_eq!(frame.aspect_fit_status(fixed).unwrap().size_sources, [Source::AuthoredRect, Source::ParentGroup]);
    world.get_mut::<UiLayoutGroup>(stretched).unwrap().kind = LayoutGroupKind::Horizontal(LinearLayout {
        child_control_width: false, child_control_height: false, spacing: 10.0, ..Default::default()
    });
    let frame = runtime.layout_frame(&mut world, viewport());
    let status = frame.aspect_fit_status(fixed).unwrap();
    assert_eq!(status.size_sources, [Source::AspectRatioFitter, Source::AuthoredRect]);
    assert_eq!(status.position_sources, [Source::ParentGroup; 2]);
    assert!((status.unscrolled_rect.size().x - 80.0).abs() <= 0.001);
}

#[test]
fn own_grid_uses_the_fitted_width_for_child_placement_and_height_measurement() {
    let mut world = World::new();
    let (_, parent) = fixture(&mut world);
    let grid = world.spawn((ParentEntity(parent), rect([100.0, 90.0]), aspect(Mode::HeightControlsWidth), UiLayoutGroup {
        kind: LayoutGroupKind::Grid(GridLayout { cell_size: [50.0, 20.0], ..Default::default() }), ..Default::default()
    })).id();
    for i in 0..5 { world.spawn((ParentEntity(grid), SiblingIndex(i), rect([20.0; 2]))); }
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, grid, [0.0, 0.0, 160.0, 90.0]);
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([3, 2]));
    assert_eq!(frame.layout_axis(grid, 1).unwrap().preferred_size, 40.0);
}

#[test]
fn numeric_rejection_and_zero_rectangles_preserve_the_same_frame_baseline() {
    let mut world = World::new();
    let (root, parent) = fixture(&mut world);
    let child = world.spawn((ParentEntity(parent), rect([320.0, 90.0]), aspect(Mode::WidthControlsHeight), UiImage::default())).id();
    world.entity_mut(root).insert(aspect(Mode::EnvelopeParent));
    let mut runtime = CanvasRuntime::default();
    for ratio in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE] {
        world.get_mut::<AspectRatioFitter>(child).unwrap().aspect_ratio = ratio;
        let frame = runtime.layout_frame(&mut world, viewport());
        check_rect(frame, child, [0.0, 0.0, 320.0, 90.0]);
        let issue = if ratio == f32::MIN_POSITIVE { Issue::AspectSizeOutOfRange { axes: [false, true] } } else { Issue::InvalidAspectRatio };
        assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(issue));
        check_rect(frame, root, [0.0, 0.0, 800.0, 600.0]);
        assert_eq!(frame.aspect_fit_status(root).unwrap().issue, Some(Issue::UnsupportedScreenCanvasRoot));
    }
    world.get_mut::<AspectRatioFitter>(child).unwrap().aspect_ratio = f32::MAX;
    world.get_mut::<RectTransform>(child).unwrap().size_delta[0] = f32::from_bits(1);
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 0.0, f32::from_bits(1), 90.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectSizeOutOfRange { axes: [false, true] }));
    world.entity_mut(child).insert(aspect(Mode::WidthControlsHeight));
    world.get_mut::<RectTransform>(child).unwrap().size_delta[0] = 0.0;
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0; 4]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().issue, None);
    assert!(frame.hit_test_detail([0.0, 599.0]).is_none());
    assert!(runtime.draw_commands(&world, |_, _, _| None).iter().all(|draw| draw.entity != child));

    world.entity_mut(child).insert(AspectRatioFitter { mode: Mode::EnvelopeParent, aspect_ratio: f32::MAX });
    let frame = runtime.layout_frame(&mut world, viewport());
    check_rect(frame, child, [0.0, 0.0, 0.0, 90.0]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().issue, Some(Issue::AspectSizeOutOfRange { axes: [true; 2] }));
    world.entity_mut(child).insert(aspect(Mode::EnvelopeParent));
    world.get_mut::<RectTransform>(parent).unwrap().size_delta[1] = 0.0;
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [200.0, 0.0, 0.0, 0.0]);
    world.get_mut::<RectTransform>(parent).unwrap().size_delta[1] = 300.0;
    check_rect(runtime.layout_frame(&mut world, viewport()), child, [-66.66667, 0.0, 533.3333, 300.0]);
}

#[test]
fn world_root_single_axis_uses_its_local_pivot_and_has_no_parent_frame() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D::default(), WorldTransform::default(), LocalTransform { translation: [0.0, 0.0, 10.0], ..Default::default() }));
    let root = app.world.spawn((UiCanvas { render_mode: CanvasRenderMode::WorldSpace, ..Default::default() },
        RectTransform { pivot: [0.25, 0.75], ..rect([320.0, 90.0]) }, aspect(Mode::WidthControlsHeight))).id();
    app.tick(0.0);
    let view = CanvasView::from_extracted(0, viewport(), app.world.resource::<ExtractedScene>(), 4096);
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut app.world, view);
    check_rect(frame, root, [-80.0, -135.0, 320.0, 180.0]);
    assert_eq!(frame.layout(root).unwrap().logical_size, [320.0, 180.0]);
    assert_eq!(frame.aspect_fit_status(root).unwrap().parent, None);

    app.world.entity_mut(root).insert(aspect(Mode::FitInParent));
    let frame = runtime.layout_frame(&mut app.world, view);
    check_rect(frame, root, [-80.0, -67.5, 320.0, 90.0]);
    assert_eq!(frame.aspect_fit_status(root).unwrap().issue, Some(Issue::AspectParentBoundsUnavailable));

    app.world.entity_mut(root).insert(aspect(Mode::HeightControlsWidth));
    app.world.get_mut::<RectTransform>(root).unwrap().size_delta[1] = 0.0;
    let frame = runtime.layout_frame(&mut app.world, view);
    check_rect(frame, root, [0.0; 4]);
    assert_eq!(frame.aspect_fit_status(root).unwrap().issue, None);
}
