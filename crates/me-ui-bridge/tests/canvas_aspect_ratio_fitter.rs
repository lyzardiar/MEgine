use bevy_ecs::prelude::*;
use me_app::{App, CorePlugin};
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, SiblingIndex, WorldTransform};
use me_render::{Camera3D, ExtractedScene, RenderPlugin};
use me_scene::{
    AspectRatioFitMode as Mode, AspectRatioFitter, CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, LayoutGroupKind,
    LinearLayout, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, ScrollMovementType, ScrollRect, UiCanvas, UiImage, UiLayoutElement,
    UiLayoutGroup, UiText,
};
use me_ui::{UiRect, rect_layout::CanvasRect};
use me_ui_bridge::{
    CanvasAspectFitIssue as Issue, CanvasFrame, CanvasLayoutAxisSource as Source, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelDelta,
    CanvasWheelSample, MOUSE_POINTER_ID,
};

const RATIO: f32 = 16.0 / 9.0;
const EPSILON: f32 = 0.001;
const FILL: [f32; 4] = [69.0 / 255.0, 184.0 / 255.0, 106.0 / 255.0, 1.0];
const BACKGROUND: [f32; 4] = [24.0 / 255.0, 32.0 / 255.0, 40.0 / 255.0, 1.0];
const PARAGRAPH: &str = "Calm waves roll past quiet shores as ocean winds chase white clouds.";

fn viewport(width: u32, height: u32) -> CanvasViewport {
    CanvasViewport::from_target(width, height, 1.0)
}

fn overlay(world: &mut World) -> Entity {
    world
        .spawn((
            UiCanvas { pixel_perfect: false, ..Default::default() },
            CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: [800.0, 600.0], ..Default::default() },
        ))
        .id()
}

fn rect(position: [f32; 2], size: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.0; 2], anchored_position: position, size_delta: size, ..Default::default() }
}

fn top_left(position: [f32; 2], size: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], ..rect(position, size) }
}

fn aspect(mode: Mode) -> AspectRatioFitter {
    AspectRatioFitter { mode, aspect_ratio: RATIO }
}

fn fit(horizontal_fit: ContentFitMode, vertical_fit: ContentFitMode) -> ContentSizeFitter {
    ContentSizeFitter { enabled: true, horizontal_fit, vertical_fit }
}

struct Probe {
    world: World,
    runtime: CanvasRuntime,
    parent: Entity,
    child: Entity,
}

impl Probe {
    fn new(mode: Mode, size: [f32; 2]) -> Self {
        let mut world = World::new();
        let root = overlay(&mut world);
        let parent = world
            .spawn((ParentEntity(root), rect([180.0, 120.0], [400.0, 300.0]), UiImage { color: BACKGROUND, raycast_target: false, ..Default::default() }))
            .id();
        let child = world
            .spawn((
                ParentEntity(parent),
                RectTransform { pivot: [0.25, 0.75], ..rect([160.0, 150.0], size) },
                aspect(mode),
                UiImage { color: FILL, raycast_target: true, ..Default::default() },
                SiblingIndex(0),
            ))
            .id();
        Self { world, runtime: CanvasRuntime::default(), parent, child }
    }

    fn layout(&mut self) -> &CanvasFrame {
        self.runtime.layout_frame(&mut self.world, viewport(800, 600))
    }

    fn author(&self) -> RectTransform {
        *self.world.get::<RectTransform>(self.child).unwrap()
    }

    fn assert_fill_draw(&self, point: [f32; 2], drawn: bool) {
        let commands = self.runtime.draw_commands(&self.world, |_, _, _| None);
        let image = commands.iter().find(|command| command.entity == self.child && command.is_image_source()).unwrap();
        assert_eq!(image.color, FILL);
        assert_eq!(contains(image.rect, point) && contains(image.clip, point), drawn, "{point:?} vs {image:?}");
    }
}

fn contains(rect: UiRect, [x, y]: [f32; 2]) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

fn near<const N: usize>(actual: [f32; N], expected: [f32; N]) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!((a - e).abs() <= EPSILON, "{actual:?} vs {expected:?}");
    }
}

fn local_rect(rect: CanvasRect) -> [f32; 4] {
    [rect.min[0], rect.min[1], rect.size().x, rect.size().y]
}

fn screen_rect(rect: UiRect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn report_layout(frame: &CanvasFrame, entity: Entity) {
    let status = frame.aspect_fit_status(entity).unwrap();
    let view = frame.view().unwrap().id;
    let effective = frame.effective_layout_rect(entity).unwrap();
    let target = frame.node(entity).unwrap().target_rect;
    println!(
        "frame view={view} entity={entity:?} mode={:?} size={:?} position={:?} issue={:?} unscrolled={:?} effective={:?} target={:?}",
        status.mode, status.size_sources, status.position_sources, status.issue, local_rect(status.unscrolled_rect), local_rect(effective), screen_rect(target),
    );
}

fn assert_layout(frame: &CanvasFrame, entity: Entity, expected: [f32; 4], sources: [Source; 2]) {
    report_layout(frame, entity);
    near(local_rect(frame.unscrolled_layout_rect(entity).unwrap()), expected);
    let status = frame.aspect_fit_status(entity).unwrap();
    assert_eq!((status.entity, status.canvas), (entity, frame.node(entity).unwrap().canvas));
    near(local_rect(status.unscrolled_rect), expected);
    assert_eq!(status.size_sources, sources);
    let position = if frame.layout_driver(entity).is_some() {
        Source::ParentGroup
    } else if sources == [Source::AspectRatioFitter; 2] {
        Source::AspectRatioFitter
    } else {
        Source::AuthoredRect
    };
    assert_eq!(status.position_sources, [position; 2]);
    if sources.contains(&Source::AspectRatioFitter) {
        assert_eq!(status.issue, None);
    }
    for (axis, source) in sources.into_iter().enumerate() {
        let actual = frame.layout_axis(entity, axis).unwrap();
        assert_eq!(actual.source, source, "axis {axis} on {entity:?}: {actual:?}");
        assert_eq!(actual.parent, status.parent);
        near([actual.final_size], [expected[axis + 2]]);
    }
}

fn assert_issue(frame: &CanvasFrame, entity: Entity, issue: Option<Issue>) {
    assert_eq!(frame.aspect_fit_status(entity).unwrap().issue, issue);
}

fn pick(frame: &CanvasFrame, point: [f32; 2]) -> Option<Entity> {
    frame.hit_test_detail(point).map(|hit| hit.entity)
}

fn parent_point(frame: &CanvasFrame, parent: Entity, point: [f32; 2]) -> [f32; 2] {
    frame.project_local(parent, point).unwrap()
}

#[test]
fn ar01_width_controls_height_preserves_the_pivot_and_reads_stretched_width_in_the_same_frame() {
    let mut probe = Probe::new(Mode::WidthControlsHeight, [320.0, 90.0]);
    let child = probe.child;
    let authored = probe.author();
    let frame = probe.layout();
    assert_layout(frame, child, [80.0, 15.0, 320.0, 180.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().mode, Mode::WidthControlsHeight);
    assert_eq!(probe.author(), authored);

    probe.world.entity_mut(child).insert(RectTransform { anchor_max: [1.0, 0.0], size_delta: [-80.0, 90.0], ..authored });
    let stretching = probe.author();
    // The stretched anchor point adds pivot.x * parent_width to authored x.
    assert_layout(probe.layout(), child, [180.0, 15.0, 320.0, 180.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
    probe.world.get_mut::<RectTransform>(probe.parent).unwrap().size_delta[0] = 480.0;
    let frame = probe.layout();
    assert_layout(frame, child, [180.0, -18.75, 400.0, 225.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
    assert_eq!(probe.author(), stretching);
}

#[test]
fn ar02_height_controls_width_wraps_using_the_current_width_and_rejects_late_input_height() {
    let mut probe = Probe::new(Mode::None, [160.0, 180.0]);
    let child = probe.child;
    let authored = probe.author();
    probe.world.entity_mut(child).insert(UiText { text: PARAGRAPH.into(), font_size: 16.0, line_height_scale: 1.25, wrap: true, ..Default::default() });
    let frame = probe.layout();
    assert_layout(frame, child, [120.0, 15.0, 160.0, 180.0], [Source::AuthoredRect; 2]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().mode, Mode::None);
    assert_issue(frame, child, None);
    let narrow = frame.text_intrinsic(child).unwrap();
    probe.world.entity_mut(child).insert(aspect(Mode::HeightControlsWidth));
    let frame = probe.layout();
    assert_layout(frame, child, [80.0, 15.0, 320.0, 180.0], [Source::AspectRatioFitter, Source::AuthoredRect]);
    let wide = frame.text_intrinsic(child).unwrap();
    assert!(narrow.line_count > wide.line_count && wide.line_count > 0, "{narrow:?} vs {wide:?}");
    assert_eq!(probe.author(), authored);

    probe.world.entity_mut(child).insert(fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize));
    for _ in 0..2 {
        let frame = probe.layout();
        assert_layout(
            frame,
            child,
            [120.0, 150.0 - narrow.preferred_height * 0.75, 160.0, narrow.preferred_height],
            [Source::AuthoredRect, Source::SelfFitter],
        );
        assert_eq!(frame.text_intrinsic(child), Some(narrow));
        assert_issue(frame, child, Some(Issue::AspectHeightDependency { entity: child, source: Source::SelfFitter }));
    }
    probe.world.entity_mut(child).remove::<ContentSizeFitter>();
    let frame = probe.layout();
    assert_layout(frame, child, [80.0, 15.0, 320.0, 180.0], [Source::AspectRatioFitter, Source::AuthoredRect]);
    assert_eq!(frame.text_intrinsic(child), Some(wide));
    assert_eq!(probe.author(), authored);
}

#[test]
fn ar03_fit_in_parent_centers_ignores_authored_anchors_and_scales_only_on_projection() {
    let mut probe = Probe::new(Mode::FitInParent, [320.0, 90.0]);
    let (parent, child) = (probe.parent, probe.child);
    let frame = probe.layout();
    assert_layout(frame, child, [0.0, 37.5, 400.0, 225.0], [Source::AspectRatioFitter; 2]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().mode, Mode::FitInParent);
    let outside = parent_point(frame, parent, [200.0, 20.0]);
    let inside = parent_point(frame, parent, [200.0, 150.0]);
    assert_eq!((pick(frame, outside), pick(frame, inside)), (None, Some(child)));
    probe.assert_fill_draw(outside, false);
    probe.assert_fill_draw(inside, true);

    let new_author = RectTransform { anchor_min: [0.25, 0.2], anchor_max: [0.7, 0.8], anchored_position: [-91.0, 32.0], ..probe.author() };
    probe.world.entity_mut(child).insert(new_author);
    probe.world.get_mut::<RectTransform>(parent).unwrap().size_delta = [300.0, 400.0];
    assert_layout(probe.layout(), child, [0.0, 115.625, 300.0, 168.75], [Source::AspectRatioFitter; 2]);
    assert_eq!(probe.author(), new_author);

    probe.world.get_mut::<RectTransform>(parent).unwrap().size_delta = [400.0, 300.0];
    let frame = probe.runtime.layout_frame(&mut probe.world, viewport(400, 300));
    assert_layout(frame, child, [0.0, 37.5, 400.0, 225.0], [Source::AspectRatioFitter; 2]);
    let projected = frame.node(child).unwrap().target_rect;
    near([projected.width, projected.height], [200.0, 112.5]);
}

#[test]
fn ar04_envelope_parent_preserves_overflow_until_the_parent_clip_is_enabled() {
    let mut probe = Probe::new(Mode::EnvelopeParent, [320.0, 90.0]);
    let (parent, child) = (probe.parent, probe.child);
    let frame = probe.layout();
    assert_layout(frame, child, [-66.66667, 0.0, 533.3333, 300.0], [Source::AspectRatioFitter; 2]);
    assert_eq!(frame.aspect_fit_status(child).unwrap().mode, Mode::EnvelopeParent);
    let outside = parent_point(frame, parent, [-20.0, 150.0]);
    let inside = parent_point(frame, parent, [200.0, 150.0]);
    assert_eq!(pick(frame, outside), Some(child));
    probe.assert_fill_draw(outside, true);

    probe.world.entity_mut(parent).insert(RectMask2D::default());
    let frame = probe.layout();
    assert_layout(frame, child, [-66.66667, 0.0, 533.3333, 300.0], [Source::AspectRatioFitter; 2]);
    let parent_screen = frame.node(parent).unwrap().target_rect;
    near(screen_rect(frame.clipped_screen_rect(child).unwrap()), screen_rect(parent_screen));
    assert_eq!((pick(frame, outside), pick(frame, inside)), (None, Some(child)));
    assert_eq!(pick(frame, [parent_screen.x + parent_screen.width, inside[1]]), None);
    probe.assert_fill_draw(outside, false);
    probe.assert_fill_draw(inside, true);

    probe.world.get_mut::<RectTransform>(parent).unwrap().size_delta = [300.0, 400.0];
    assert_layout(probe.layout(), child, [-205.55556, 0.0, 711.1111, 400.0], [Source::AspectRatioFitter; 2]);
}

fn group(control_x: bool, control_y: bool) -> UiLayoutGroup {
    UiLayoutGroup {
        kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 12.0, child_control_width: control_x, child_control_height: control_y, ..Default::default() }),
        ..Default::default()
    }
}

fn assert_slot(frame: &CanvasFrame, entity: Entity, parent: Entity, control_axes: [bool; 2], slot: [f32; 4]) {
    let driver = frame.layout_driver(entity).unwrap();
    assert_eq!((driver.parent, driver.control_axes), (parent, control_axes));
    near(local_rect(frame.layout_slot(entity).unwrap()), slot);
}

#[test]
fn ar05_group_uses_aspect_height_for_sibling_spacing_and_wins_when_it_owns_y() {
    let mut probe = Probe::new(Mode::WidthControlsHeight, [320.0, 90.0]);
    let (parent, child) = (probe.parent, probe.child);
    let authored = probe.author();
    probe.world.entity_mut(parent).insert(group(true, false));
    probe.world.entity_mut(child).insert(UiLayoutElement { preferred_width: Some(320.0), preferred_height: Some(96.0), ..Default::default() });
    let sibling = probe.world.spawn((ParentEntity(parent), SiblingIndex(1), rect([0.0; 2], [50.0, 30.0]))).id();
    let frame = probe.layout();
    let applied = [0.0, 120.0, 320.0, 180.0];
    assert_slot(frame, child, parent, [true, false], applied);
    assert_layout(frame, child, applied, [Source::ParentGroup, Source::AspectRatioFitter]);
    assert_slot(frame, sibling, parent, [true, false], [0.0, 78.0, 50.0, 30.0]);
    let canvas = frame.node(child).unwrap().canvas;
    let view_id = frame.view().unwrap().id;
    probe.world.entity_mut(canvas).insert(SceneRecordId(10));
    probe.world.entity_mut(child).insert(SceneRecordId(51));
    assert!(probe.runtime.take_aspect_fit_diagnostics().is_empty());

    probe.world.entity_mut(parent).insert(group(true, true));
    let issue = Issue::AspectAxisConflict { sources: [None, Some(Source::ParentGroup)] };
    for first in [true, false] {
        let frame = probe.layout();
        let conflict = [0.0, 204.0, 320.0, 96.0];
        assert_slot(frame, child, parent, [true, true], conflict);
        assert_layout(frame, child, conflict, [Source::ParentGroup; 2]);
        assert_slot(frame, sibling, parent, [true, true], [0.0, 162.0, 50.0, 30.0]);
        assert_issue(frame, child, Some(issue));
        let diagnostics = probe.runtime.take_aspect_fit_diagnostics();
        assert_eq!(diagnostics.len(), usize::from(first), "{diagnostics:?}");
        if let Some(reported) = diagnostics.first() {
            assert_eq!((reported.view_id, reported.canvas, reported.entity), (view_id, canvas, child));
            assert_eq!((reported.canvas_id, reported.entity_id), (10, 51));
            assert_eq!((reported.mode, reported.issue), (Mode::WidthControlsHeight, issue));
        }
    }
    probe.world.entity_mut(parent).insert(group(true, false));
    let frame = probe.layout();
    assert_slot(frame, child, parent, [true, false], applied);
    assert_layout(frame, child, applied, [Source::ParentGroup, Source::AspectRatioFitter]);
    assert_slot(frame, sibling, parent, [true, false], [0.0, 78.0, 50.0, 30.0]);
    assert_issue(frame, child, None);
    assert!(probe.runtime.take_aspect_fit_diagnostics().is_empty());
    assert_eq!(probe.author(), authored);

    probe.world.entity_mut(parent).insert(group(true, true));
    let frame = probe.layout();
    assert_layout(frame, child, [0.0, 204.0, 320.0, 96.0], [Source::ParentGroup; 2]);
    assert_issue(frame, child, Some(issue));
    let diagnostics = probe.runtime.take_aspect_fit_diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].issue, issue);
}

#[test]
fn ar05_content_fitter_owns_output_y_but_its_input_x_can_drive_aspect() {
    let mut probe = Probe::new(Mode::WidthControlsHeight, [160.0, 90.0]);
    let child = probe.child;
    let authored = probe.author();
    probe.world.entity_mut(child).insert((
        fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize),
        UiLayoutElement { preferred_width: Some(320.0), preferred_height: Some(72.0), ..Default::default() },
    ));
    for _ in 0..2 {
        let frame = probe.layout();
        assert_layout(frame, child, [120.0, 96.0, 160.0, 72.0], [Source::AuthoredRect, Source::SelfFitter]);
        assert_issue(frame, child, Some(Issue::AspectAxisConflict { sources: [None, Some(Source::SelfFitter)] }));
    }
    probe.world.entity_mut(child).insert(fit(ContentFitMode::PreferredSize, ContentFitMode::Unconstrained));
    let frame = probe.layout();
    assert_layout(frame, child, [80.0, 15.0, 320.0, 180.0], [Source::SelfFitter, Source::AspectRatioFitter]);
    assert_issue(frame, child, None);
    assert_eq!(probe.author(), authored);
}

#[test]
fn ar05_parent_modes_fall_back_as_a_pair_for_group_placement_and_late_parent_height() {
    for (mode, recovered) in [(Mode::FitInParent, [0.0, 37.5, 400.0, 225.0]), (Mode::EnvelopeParent, [-66.66667, 0.0, 533.3333, 300.0])] {
        let mut probe = Probe::new(mode, [320.0, 90.0]);
        let (parent, child) = (probe.parent, probe.child);
        let authored = probe.author();
        probe.world.entity_mut(parent).insert(group(false, false));
        for _ in 0..2 {
            let frame = probe.layout();
            assert_slot(frame, child, parent, [false; 2], [0.0, 210.0, 320.0, 90.0]);
            assert_layout(frame, child, [0.0, 210.0, 320.0, 90.0], [Source::AuthoredRect; 2]);
            assert_issue(frame, child, Some(Issue::AspectParentPlacementConflict));
        }
        probe.world.entity_mut(child).insert(UiLayoutElement { ignore_layout: true, ..Default::default() });
        let frame = probe.layout();
        assert_layout(frame, child, recovered, [Source::AspectRatioFitter; 2]);
        assert!(frame.layout_driver(child).is_none());
        assert_issue(frame, child, None);

        probe.world.entity_mut(parent).insert((
            fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize),
            UiLayoutElement { preferred_height: Some(300.0), ..Default::default() },
        ));
        for _ in 0..2 {
            let frame = probe.layout();
            assert_eq!(frame.layout_axis(parent, 1).unwrap().source, Source::SelfFitter);
            assert_layout(frame, child, [80.0, 82.5, 320.0, 90.0], [Source::AuthoredRect; 2]);
            assert_issue(frame, child, Some(Issue::AspectHeightDependency { entity: parent, source: Source::SelfFitter }));
        }
        probe.world.entity_mut(parent).remove::<ContentSizeFitter>();
        let frame = probe.layout();
        assert_layout(frame, child, recovered, [Source::AspectRatioFitter; 2]);
        assert_issue(frame, child, None);
        assert_eq!(probe.author(), authored);
    }
}

#[test]
fn ar06_width_resize_updates_fitted_scroll_bounds_draw_and_hits_on_the_first_frame() {
    for (movement, offset, visible_y, exterior_y) in [(ScrollMovementType::Clamped, 80.0, 178.0, 198.0), (ScrollMovementType::Unrestricted, 180.0, 96.0, 78.0)]
    {
        let mut world = World::new();
        let root = overlay(&mut world);
        let view = viewport(800, 600);
        let scroll = world
            .spawn((
                ParentEntity(root),
                top_left([60.0, -90.0], [640.0, 100.0]),
                RectMask2D::default(),
                UiImage { color: BACKGROUND, raycast_target: true, ..Default::default() },
            ))
            .id();
        let content = world.spawn((ParentEntity(scroll), top_left([0.0; 2], [640.0, 90.0]), aspect(Mode::WidthControlsHeight))).id();
        // Straddle the bottom clipping boundary so both sides can use the same draw quad.
        let tail =
            world.spawn((ParentEntity(content), rect([10.0, -12.0], [100.0, 32.0]), UiImage { color: FILL, raycast_target: true, ..Default::default() })).id();
        world.entity_mut(scroll).insert(ScrollRect {
            content: Binding::bind(content),
            movement_type: movement,
            scroll_sensitivity: 24.0,
            ..Default::default()
        });
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        let frame = runtime.layout_frame(&mut world, view);
        assert_layout(frame, content, [0.0, -360.0, 640.0, 360.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
        let initial = runtime.scroll_status(&world, scroll).unwrap();
        assert!(initial.fitted);
        near(initial.viewport_size, [640.0, 100.0]);
        near(initial.overflow, [0.0, 260.0]);
        near(initial.offset, [0.0, 0.0]);
        let wheel = runtime.route_wheel(
            &mut world,
            CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position: [80.0, 130.0], delta: CanvasWheelDelta::Lines([0.0, -7.5]), shift: false, time: 1 },
        );
        assert!(wheel.consumed && wheel.layout_changed);
        near(wheel.scroll.unwrap().offset, [0.0, 180.0]);
        assert_layout(runtime.frame(), content, [0.0, -360.0, 640.0, 360.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
        near(local_rect(runtime.frame().effective_layout_rect(content).unwrap()), [0.0, -180.0, 640.0, 360.0]);

        world.get_mut::<RectTransform>(content).unwrap().size_delta[0] = 320.0;
        let frame = runtime.layout_frame(&mut world, view);
        assert_layout(frame, content, [0.0, -180.0, 320.0, 180.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
        near(local_rect(frame.effective_layout_rect(content).unwrap()), [0.0, -180.0 + offset, 320.0, 180.0]);
        near(screen_rect(frame.node(content).unwrap().target_rect), [60.0, 90.0 - offset, 320.0, 180.0]);
        let inside = [80.0, visible_y];
        let outside = [80.0, exterior_y];
        assert_eq!(pick(frame, inside), Some(tail));
        assert_ne!(pick(frame, outside), Some(tail));
        assert!(contains(frame.clipped_screen_rect(tail).unwrap(), inside));
        assert!(contains(frame.node(tail).unwrap().target_rect, outside));
        let status = runtime.scroll_status(&world, scroll).unwrap();
        assert!(status.fitted);
        near(status.overflow, [0.0, 80.0]);
        near(status.offset, [0.0, offset]);
        println!("scroll movement={movement:?} overflow={:?} offset={:?}", status.overflow, status.offset);
        let draws = runtime.draw_commands(&world, |_, _, _| None);
        let draw = draws.iter().find(|draw| draw.entity == tail && draw.is_image_source()).unwrap();
        assert_eq!(draw.color, FILL);
        assert!(contains(draw.rect, inside) && contains(draw.clip, inside) && !contains(draw.clip, outside));
        assert_eq!(*world.get::<RectTransform>(content).unwrap(), top_left([0.0; 2], [320.0, 90.0]));
    }
}

#[test]
fn ar07_invalid_or_unrepresentable_ratio_preserves_the_baseline_and_recovers_in_one_frame() {
    let mut probe = Probe::new(Mode::WidthControlsHeight, [320.0, 90.0]);
    let child = probe.child;
    let authored = probe.author();
    for ratio in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE] {
        probe.world.get_mut::<AspectRatioFitter>(child).unwrap().aspect_ratio = ratio;
        let frame = probe.layout();
        assert_layout(frame, child, [80.0, 82.5, 320.0, 90.0], [Source::AuthoredRect; 2]);
        let issue = if ratio == f32::MIN_POSITIVE { Issue::AspectSizeOutOfRange { axes: [false, true] } } else { Issue::InvalidAspectRatio };
        assert_issue(frame, child, Some(issue));
        assert_eq!(probe.author(), authored);
        assert_eq!(probe.world.get::<AspectRatioFitter>(child).unwrap().aspect_ratio.to_bits(), ratio.to_bits());
        probe.world.entity_mut(child).insert(aspect(Mode::WidthControlsHeight));
        let frame = probe.layout();
        assert_layout(frame, child, [80.0, 15.0, 320.0, 180.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
        assert_issue(frame, child, None);
    }

    // Positive multiplication in f64 can round down to zero when converted to the frame's f32 geometry.
    let tiny_height = f32::MIN_POSITIVE;
    probe
        .world
        .entity_mut(child)
        .insert((rect([0.0; 2], [160.0, tiny_height]), AspectRatioFitter { mode: Mode::HeightControlsWidth, aspect_ratio: f32::from_bits(1) }));
    let frame = probe.layout();
    assert_layout(frame, child, [0.0, 0.0, 160.0, tiny_height], [Source::AuthoredRect; 2]);
    assert!(frame.layout_axis(child, 1).unwrap().final_size > 0.0);
    assert_issue(frame, child, Some(Issue::AspectSizeOutOfRange { axes: [true, false] }));
}

#[test]
fn ar07_legitimate_zero_dimensions_are_not_painted_or_hit() {
    for (mode, size, parent_size, collapsed, sources) in [
        (Mode::WidthControlsHeight, [0.0, 90.0], [400.0, 300.0], [160.0, 150.0, 0.0, 0.0], [Source::AuthoredRect, Source::AspectRatioFitter]),
        (Mode::HeightControlsWidth, [160.0, 0.0], [400.0, 300.0], [160.0, 150.0, 0.0, 0.0], [Source::AspectRatioFitter, Source::AuthoredRect]),
        (Mode::FitInParent, [320.0, 90.0], [0.0, 300.0], [0.0, 150.0, 0.0, 0.0], [Source::AspectRatioFitter; 2]),
        (Mode::EnvelopeParent, [320.0, 90.0], [400.0, 0.0], [200.0, 0.0, 0.0, 0.0], [Source::AspectRatioFitter; 2]),
    ] {
        let mut probe = Probe::new(mode, size);
        let (parent, child) = (probe.parent, probe.child);
        probe.world.get_mut::<RectTransform>(parent).unwrap().size_delta = parent_size;
        let frame = probe.layout();
        assert_layout(frame, child, collapsed, sources);
        assert_issue(frame, child, None);
        let point = parent_point(frame, parent, [collapsed[0], collapsed[1]]);
        assert_eq!(pick(frame, point), None);
        assert!(frame.clipped_screen_rect(child).is_none());
        assert!(!probe.runtime.draw_commands(&probe.world, |_, _, _| None).iter().any(|draw| draw.entity == child));

        probe.world.get_mut::<RectTransform>(parent).unwrap().size_delta = [400.0, 300.0];
        probe.world.get_mut::<RectTransform>(child).unwrap().size_delta = [320.0, 180.0];
        let frame = probe.layout();
        let expected = match mode {
            Mode::FitInParent => [0.0, 37.5, 400.0, 225.0],
            Mode::EnvelopeParent => [-66.66667, 0.0, 533.3333, 300.0],
            _ => [80.0, 15.0, 320.0, 180.0],
        };
        assert_layout(frame, child, expected, sources);
        let point = parent_point(frame, parent, [160.0, 150.0]);
        assert_eq!(pick(frame, point), Some(child));
        probe.assert_fill_draw(point, true);
    }
}

#[test]
fn ar07_screen_root_retains_viewport_while_world_root_can_fit_about_its_pivot() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D::default(), WorldTransform::default(), LocalTransform { translation: [0.0, 0.0, 10.0], ..Default::default() }));
    let root = overlay(&mut app.world);
    let authored = RectTransform { pivot: [0.25, 0.75], ..rect([0.0; 2], [320.0, 90.0]) };
    app.world.entity_mut(root).insert((authored, aspect(Mode::WidthControlsHeight)));
    app.tick(0.0);
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut app.world, viewport(800, 600));
    report_layout(frame, root);
    near(frame.layout(root).unwrap().logical_size, [800.0, 600.0]);
    for axis in 0..2 {
        assert_eq!(frame.layout_axis(root, axis).unwrap().source, Source::ScreenCanvasRoot);
    }
    assert_issue(frame, root, Some(Issue::UnsupportedScreenCanvasRoot));
    assert_eq!(frame.aspect_fit_status(root).unwrap().size_sources, [Source::ScreenCanvasRoot; 2]);
    assert_eq!(frame.aspect_fit_status(root).unwrap().position_sources, [Source::ScreenCanvasRoot; 2]);
    assert_eq!(app.world.get::<RectTransform>(root), Some(&authored));

    app.world.get_mut::<UiCanvas>(root).unwrap().render_mode = CanvasRenderMode::WorldSpace;
    let view = CanvasView::from_extracted(0, viewport(800, 600), app.world.resource::<ExtractedScene>(), 4096);
    let frame = runtime.layout_frame(&mut app.world, view);
    near(frame.layout(root).unwrap().logical_size, [320.0, 180.0]);
    near(local_rect(frame.node(root).unwrap().local_rect), [-80.0, -135.0, 320.0, 180.0]);
    assert_layout(frame, root, [-80.0, -135.0, 320.0, 180.0], [Source::AuthoredRect, Source::AspectRatioFitter]);
    assert_issue(frame, root, None);

    app.world.entity_mut(root).insert(aspect(Mode::FitInParent));
    let frame = runtime.layout_frame(&mut app.world, view);
    near(frame.layout(root).unwrap().logical_size, [320.0, 90.0]);
    assert_layout(frame, root, [-80.0, -67.5, 320.0, 90.0], [Source::AuthoredRect; 2]);
    assert_issue(frame, root, Some(Issue::AspectParentBoundsUnavailable));
    assert_eq!(app.world.get::<RectTransform>(root), Some(&authored));
}
