use super::*;
use crate::{CanvasAspectFitIssue, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample};
use me_ecs::ParentEntity;
use me_scene::{AspectRatioFitMode, AspectRatioFitter, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, UiCanvas, UiImage, UiScrollbar};

fn rect([x, y]: [f32; 2], size_delta: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta, anchored_position: [x, -y], ..Default::default() }
}

struct Fixture {
    world: World,
    root: Entity,
    scroll: Entity,
    content: Entity,
    tail: Entity,
    runtime: CanvasRuntime,
}

impl Fixture {
    fn new(movement_type: ScrollMovementType) -> Self {
        let mut world = World::new();
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let scroll = world.spawn((ParentEntity(root), rect([30.0, 40.0], [640.0, 100.0]), RectMask2D::default(), UiImage { raycast_target: true, ..Default::default() })).id();
        let content = world.spawn((ParentEntity(scroll), rect([0.0; 2], [640.0, 360.0]))).id();
        let tail = world.spawn((ParentEntity(content), RectTransform { anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.0; 2],
            size_delta: [300.0, 20.0], ..Default::default() }, UiImage { raycast_target: true, ..Default::default() })).id();
        world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), movement_type, ..Default::default() });
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        Self { world, root, scroll, content, tail, runtime }
    }

    fn add_mirror(&mut self, x: f32) -> Entity {
        let bar = self.world.spawn((ParentEntity(self.root), rect([x, 40.0], [20.0, 200.0]))).id();
        let handle = self.world.spawn((ParentEntity(bar), rect([0.0; 2], [20.0; 2]), UiImage::default())).id();
        self.world.entity_mut(bar).insert(UiScrollbar { handle_rect: RuntimeCanvasEntityBinding::bind(handle),
            scroll_rect: RuntimeCanvasEntityBinding::bind(self.scroll), ..Default::default() });
        bar
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, CanvasViewport::from_target(800, 600, 1.0)); }

    fn status(&self) -> crate::CanvasScrollStatus { self.runtime.scroll_status(&self.world, self.scroll).unwrap() }

    fn scroll_to_180(&mut self) {
        let result = self.runtime.route_wheel(&mut self.world, CanvasWheelSample { pointer_id: 0, position: [60.0, 70.0],
            delta: CanvasWheelDelta::Lines([0.0, -7.5]), shift: false, time: 1 });
        assert_eq!(result.scroll.unwrap().offset[1], 180.0);
        self.runtime.take_scrollbar_changes();
    }

    fn enable_aspect(&mut self, entity: Entity, ratio: f32) {
        self.world.entity_mut(entity).insert(AspectRatioFitter { mode: AspectRatioFitMode::WidthControlsHeight, aspect_ratio: ratio });
    }
}

#[test]
fn aspect_scroll_ar06_clamps_and_reuses_projected_clip_hit_and_mirror_geometry() {
    let mut fixture = Fixture::new(ScrollMovementType::Clamped);
    let mirrors = [fixture.add_mirror(700.0), fixture.add_mirror(730.0)];
    fixture.enable_aspect(fixture.content, 16.0 / 9.0);
    fixture.layout();
    assert_eq!((fixture.status().content_size[1], fixture.status().overflow[1]), (360.0, 260.0));
    fixture.scroll_to_180();
    fixture.world.get_mut::<RectTransform>(fixture.content).unwrap().size_delta[0] = 320.0;
    let authored = *fixture.world.get::<RectTransform>(fixture.content).unwrap();
    fixture.layout();
    let status = fixture.status();
    assert_eq!((status.content_size, status.overflow, status.offset), ([320.0, 180.0], [0.0, 80.0], [0.0, 80.0]));
    assert_eq!(fixture.world.get::<RectTransform>(fixture.content), Some(&authored));
    let frame = fixture.runtime.frame();
    let tail = frame.node(fixture.tail).unwrap();
    assert_eq!(frame.hit_test([60.0, 130.0]).unwrap().entity, fixture.tail);
    assert_eq!(frame.hit_test([60.0, 145.0]), None);
    assert_eq!(tail.clip, Some(frame.node(fixture.scroll).unwrap().target_rect));
    let draws = fixture.runtime.draw_commands(&fixture.world, |_, _, _| None);
    assert_eq!(draws.iter().find(|draw| draw.entity == fixture.tail).unwrap().rect, tail.target_rect);
    let unscrolled = frame.unscrolled_layout_rect(fixture.content).unwrap();
    assert_eq!(frame.aspect_fit_status(fixture.content).unwrap().unscrolled_rect, unscrolled);
    let placed = frame.effective_layout_rect(fixture.content).unwrap();
    assert_eq!(placed.size(), unscrolled.size());
    assert_eq!(placed.max[1] - unscrolled.max[1], 80.0);
    for bar in mirrors {
        let scrollbar = frame.scrollbar_status(bar).unwrap();
        assert_eq!((scrollbar.progress, scrollbar.size, scrollbar.overflow), (1.0, 100.0 / 180.0, 80.0));
    }
    assert!(fixture.runtime.take_scrollbar_changes().is_empty());
}

#[test]
fn aspect_scroll_diagnostics_are_deduped_per_view_and_rearm_after_recovery() {
    let mut fixture = Fixture::new(ScrollMovementType::Clamped);
    fixture.world.entity_mut(fixture.content).insert(me_ecs::SceneRecordId(73));
    fixture.enable_aspect(fixture.content, f32::NAN);
    let viewport = CanvasViewport::from_target(800, 600, 1.0);
    for (view_id, count) in [(1, 1), (1, 0), (2, 1), (1, 0)] {
        fixture.runtime.layout_frame(&mut fixture.world, CanvasView::new(view_id, viewport, None));
        let diagnostics = fixture.runtime.take_aspect_fit_diagnostics();
        assert_eq!(diagnostics.len(), count);
        if let Some(diagnostic) = diagnostics.first() {
            assert_eq!((diagnostic.view_id, diagnostic.entity_id, diagnostic.issue), (view_id, 73, CanvasAspectFitIssue::InvalidAspectRatio));
        }
    }
    let mut auxiliary = CanvasRuntime::default();
    auxiliary.prepare_visual_subpass(fixture.runtime.frame());
    auxiliary.layout_frame(&mut fixture.world, CanvasView::new(1, viewport, None));
    assert!(auxiliary.take_aspect_fit_diagnostics().is_empty());
    fixture.enable_aspect(fixture.content, 16.0 / 9.0);
    fixture.runtime.layout_frame(&mut fixture.world, CanvasView::new(1, viewport, None));
    assert!(fixture.runtime.take_aspect_fit_diagnostics().is_empty());
    fixture.enable_aspect(fixture.content, 0.0);
    fixture.runtime.layout_frame(&mut fixture.world, CanvasView::new(1, viewport, None));
    assert_eq!(fixture.runtime.take_aspect_fit_diagnostics().len(), 1);
}

#[test]
fn aspect_scroll_transitions_keep_offsets_and_later_plain_resize_keeps_progress() {
    for movement in [ScrollMovementType::Clamped, ScrollMovementType::Unrestricted] {
        let mut fixture = Fixture::new(movement);
        let bar = fixture.add_mirror(700.0);
        fixture.layout();
        fixture.scroll_to_180();
        fixture.enable_aspect(fixture.scroll, 3.2);
        fixture.layout();
        let expected = if movement == ScrollMovementType::Clamped { 160.0 } else { 180.0 };
        assert_eq!((fixture.status().viewport_size[1], fixture.status().offset[1]), (200.0, expected));
        fixture.world.get_mut::<AspectRatioFitter>(fixture.scroll).unwrap().mode = AspectRatioFitMode::None;
        fixture.layout();
        assert_eq!((fixture.status().viewport_size[1], fixture.status().offset[1]), (100.0, expected));
        if movement == ScrollMovementType::Clamped {
            let progress = fixture.runtime.frame().scrollbar_status(bar).unwrap().progress;
            fixture.world.get_mut::<RectTransform>(fixture.content).unwrap().size_delta[1] = 230.0;
            fixture.layout();
            assert!((fixture.runtime.frame().scrollbar_status(bar).unwrap().progress - progress).abs() < 1e-6);
            assert_eq!(fixture.status().offset[1], expected * 0.5);
        }
        assert!(fixture.runtime.take_scrollbar_changes().is_empty());
    }
}
