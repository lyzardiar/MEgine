use super::*;
use crate::canvas_scrollbar_input::CanvasScrollbarChangeSource;
use accesskit::Orientation;
use me_scene::{ScrollRect, ScrollbarAxis, UiScrollbar};

struct ScrollbarFixture {
    world: World,
    runtime: CanvasRuntime,
    a11y: CanvasA11y,
    canvas: Entity,
    scroll: Entity,
    content: Entity,
    bar: Entity,
    handle: Entity,
}

impl ScrollbarFixture {
    fn new() -> Self {
        let mut world = World::new();
        let canvas = canvas(&mut world, 0);
        let scroll = world.spawn((ParentEntity(canvas), rect(40.0, 40.0, 100.0, 100.0), RectMask2D::default(),
            UiButton { interactable: false, ..Default::default() }, SceneName("Scroll target".into()))).id();
        let content = world.spawn((ParentEntity(scroll), rect(0.0, 0.0, 400.0, 400.0))).id();
        world.entity_mut(scroll).insert(ScrollRect { horizontal: true, viewport: Binding::bind(scroll), content: Binding::bind(content), ..Default::default() });
        let (bar, handle) = scrollbar(&mut world, canvas, scroll, ScrollbarAxis::Vertical, "Vertical");
        label(&mut world, bar, 1, "Vertical position", 1.0);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        let mut fixture = Self { world, runtime, a11y: CanvasA11y::default(), canvas, scroll, content, bar, handle };
        fixture.layout();
        fixture
    }

    fn layout(&mut self) {
        self.runtime.layout_frame(&mut self.world, CanvasView::new(3, CanvasViewport::from_target(400, 300, 1.0), None));
        self.sync();
    }

    fn sync(&mut self) { self.a11y.sync(&self.runtime, &self.world, LIVE); }

    fn node(&self, name: &str) -> (NodeId, &Node) {
        self.a11y.snapshot().nodes.iter().find(|(_, node)| node.label() == Some(name)).map(|(id, node)| (*id, node)).unwrap()
    }

    fn prepare(&self, id: u64, data: f64) -> Result<CanvasA11yRequest, CanvasA11yPrepareError> {
        self.request(id, Action::SetValue, num(data))
    }

    fn request(&self, id: u64, action: Action, data: Option<ActionData>) -> Result<CanvasA11yRequest, CanvasA11yPrepareError> {
        self.a11y.gate().prepare(id, ActionRequest {
            action, target_tree: TreeId::ROOT, target_node: self.node("Vertical position").0, data,
        })
    }

    fn dispatch(&mut self, request: CanvasA11yRequest) -> CanvasA11yDispatch {
        self.a11y.dispatch(&mut self.runtime, &mut self.world, request)
    }

    fn tab(&mut self) {
        self.runtime.route_nav_input(&mut self.world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], keys_just_released: vec![KeyCode::Tab], ..Default::default() });
        self.sync();
    }
}

fn scrollbar(world: &mut World, canvas: Entity, target: Entity, axis: ScrollbarAxis, name: &str) -> (Entity, Entity) {
    let geometry = match axis { ScrollbarAxis::Horizontal => rect(40.0, 160.0, 200.0, 24.0), ScrollbarAxis::Vertical => rect(260.0, 40.0, 24.0, 200.0) };
    let bar = world.spawn((ParentEntity(canvas), geometry, SceneName(name.into()), UiImage::default())).id();
    // A control placed on the handle must still be presentation-only.
    let handle = world.spawn((ParentEntity(bar), rect(0.0, 0.0, 24.0, 24.0), UiImage::default(), UiButton::default(), SceneName("Handle".into()))).id();
    world.entity_mut(bar).insert(UiScrollbar { axis, handle_rect: Binding::bind(handle), scroll_rect: Binding::bind(target), ..Default::default() });
    (bar, handle)
}

#[test]
fn a11y_scrollbar_axis_adjusts_once_and_links_only_published_target() {
    let mut f = ScrollbarFixture::new();
    let (horizontal, _) = scrollbar(&mut f.world, f.canvas, f.scroll, ScrollbarAxis::Horizontal, "Horizontal position");
    f.layout();
    assert!(f.runtime.set_scrollbar_progress(&mut f.world, horizontal, 0.25, CanvasScrollbarChangeSource::Keyboard));
    assert_eq!(f.runtime.take_scrollbar_changes().len(), 1);
    f.sync();
    let target_id = f.node("Scroll target").0;
    let (bar_id, node) = f.node("Vertical position");
    assert_eq!(node.role(), Role::ScrollBar);
    assert_eq!(node.orientation(), Some(Orientation::Vertical));
    assert_eq!(f.node("Horizontal position").1.orientation(), Some(Orientation::Horizontal));
    assert_eq!((node.min_numeric_value(), node.max_numeric_value(), node.numeric_value()), (Some(0.0), Some(100.0), Some(0.0)));
    assert_eq!(node.controls(), [target_id]);
    assert!(!node.is_disabled() && node.supports_action(Action::SetValue));
    assert!(!f.runtime.frame().focusable(&f.world, f.handle));
    assert!(f.a11y.snapshot().nodes.iter().all(|(_, node)| node.label() != Some("Handle")));

    let before = f.runtime.scroll_status(&f.world, f.scroll).unwrap();
    assert!((before.normalized_position[0] - 0.25).abs() <= 1e-5);
    assert_eq!(f.prepare(1, f64::NAN).err(), Some(CanvasA11yPrepareError::InvalidData));
    let request = f.prepare(1, 50.0).unwrap();
    assert_eq!(f.dispatch(request.clone()), CanvasA11yDispatch::Applied);
    assert_eq!(f.dispatch(request), CanvasA11yDispatch::Duplicate);
    f.sync();
    let after = f.runtime.scroll_status(&f.world, f.scroll).unwrap();
    assert_eq!(after.normalized_position, [before.normalized_position[0], 0.5]);
    assert_eq!(after.offset[0], before.offset[0]);
    assert!((after.offset[1] - 150.0).abs() <= 0.01);
    assert_eq!(f.runtime.frame().scrollbar_status(horizontal).unwrap().progress, before.normalized_position[0]);
    let (id, node) = f.node("Vertical position");
    assert_eq!(id, bar_id);
    assert_eq!((node.numeric_value(), node.value()), (Some(50.0), Some("50%")));
    let changes = f.runtime.take_scrollbar_changes();
    assert_eq!(changes.len(), 1);
    let change = changes[0];
    assert_eq!((change.stable_id, change.axis, change.old_progress, change.new_progress, change.source),
        (f.scroll.to_bits(), ScrollbarAxis::Vertical, 0.0, 0.5, CanvasScrollbarChangeSource::Accessibility));
    let request = f.prepare(2, 50.0).unwrap();
    assert_eq!(f.dispatch(request), CanvasA11yDispatch::NoChange);
    assert!(f.runtime.take_scrollbar_changes().is_empty());
    for (id, action, expected) in [(3, Action::Increment, 0.6), (4, Action::Decrement, 0.5)] {
        let request = f.request(id, action, None).unwrap();
        assert_eq!(f.dispatch(request), CanvasA11yDispatch::Applied);
        let changes = f.runtime.take_scrollbar_changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].axis, ScrollbarAxis::Vertical);
        assert!((changes[0].new_progress - expected).abs() <= 1e-5);
    }

    f.world.entity_mut(f.scroll).remove::<UiButton>();
    f.layout();
    assert!(f.node("Vertical position").1.controls().is_empty());
    assert_eq!(f.node("Vertical position").1.numeric_value(), Some(50.0));
}

#[test]
fn a11y_scrollbar_clears_focus_when_disabled_broken_or_without_travel() {
    let mut f = ScrollbarFixture::new();
    let id = f.node("Vertical position").0;
    f.tab();
    assert_eq!(f.runtime.focused_entity(), Some(f.bar));
    assert_eq!(f.a11y.snapshot().focus, Some(id));
    f.tab();
    assert_eq!(f.runtime.focused_entity(), Some(f.bar));

    let pending = f.prepare(1, 50.0).unwrap();
    f.world.get_mut::<UiScrollbar>(f.bar).unwrap().interactable = false;
    assert_eq!(f.dispatch(pending), CanvasA11yDispatch::Blocked);
    f.layout();
    assert_eq!(f.runtime.focused_entity(), None);
    assert_eq!(f.a11y.snapshot().focus, None);
    assert!(f.node("Vertical position").1.is_disabled());
    assert_eq!(f.prepare(2, 50.0).err(), Some(CanvasA11yPrepareError::Unsupported));
    f.tab();
    assert_eq!(f.runtime.focused_entity(), None);

    f.world.get_mut::<UiScrollbar>(f.bar).unwrap().interactable = true;
    f.layout();
    f.tab();
    assert_eq!(f.runtime.focused_entity(), Some(f.bar));
    f.world.get_mut::<RectTransform>(f.content).unwrap().size_delta[1] = 80.0;
    f.layout();
    assert_eq!(f.runtime.focused_entity(), None);
    let (_, node) = f.node("Vertical position");
    assert!(node.is_disabled() && !node.supports_action(Action::Increment));
    assert_eq!(node.numeric_value(), Some(0.0));

    f.world.get_mut::<RectTransform>(f.content).unwrap().size_delta[1] = 400.0;
    f.layout();
    assert_eq!(f.a11y.snapshot().focus, None);
    f.tab();
    assert_eq!(f.runtime.focused_entity(), Some(f.bar));
    let pending = f.prepare(3, 50.0).unwrap();
    f.world.entity_mut(f.scroll).insert(SceneActive(false));
    assert_eq!(f.dispatch(pending), CanvasA11yDispatch::Blocked);
    f.layout();
    assert_eq!(f.runtime.focused_entity(), None);
    assert_eq!(f.a11y.snapshot().focus, None);
    let (_, node) = f.node("Vertical position");
    assert!(node.is_disabled() && node.is_read_only() && node.controls().is_empty());
    assert_eq!(f.prepare(4, 50.0).err(), Some(CanvasA11yPrepareError::Unsupported));
    assert!(f.runtime.take_scrollbar_changes().is_empty());
}
