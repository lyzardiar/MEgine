use super::*;
use crate::controls::{ActiveDrag, EditorInputController};
use crate::rect_tool_projection::rect_point;
use me_scene::{CanvasScaleMode, CanvasScaler, GridLayout, LayoutGroupKind, LayoutPadding, LinearLayout, SceneName, SiblingIndex, TransactionLog, UiImage, UiLayoutGroup};
use winit::event::{ElementState, MouseButton};

#[path = "aspect_tests.rs"]
mod aspect_tests;

const VP: UiRect = UiRect { x: 0.0, y: 0.0, width: 640.0, height: 360.0 };

#[test]
fn canvas_content_fit_scene_only_resizes_authored_axis() {
    use me_scene::{ContentFitMode, ContentSizeFitter, UiLayoutElement};
    let mut test = SceneToolTest::new(LayoutGroupKind::Vertical(LinearLayout::default()), LayoutPadding::default());
    test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap().enabled = false;
    let child = test.children[0];
    test.app.world.entity_mut(child).insert((
        ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() },
        UiLayoutElement { preferred_height: Some(90.0), ..Default::default() },
    ));
    let mut authored = test.rect(child);
    authored.pivot[1] = 1.0;
    test.app.world.entity_mut(child).insert(authored);
    test.select(child);
    let tree = test.tree();
    let count = |name| tree.iter().filter(|(_, node)| node.name == name).count();
    assert_eq!(count("scene_view::rect_resize"), 2);
    assert_eq!(count("scene_view::fit_locked"), 2);
    assert_eq!(count("scene_view::fit_arrow"), 1);
    assert_eq!(count("scene_view::rect_pivot"), 1);
    assert_eq!(count("scene_view::rect_rotate"), 1);
    for (_, node) in tree.iter().filter(|(_, node)| node.name == "scene_view::fit_locked") {
        assert_eq!([node.computed_rect.width, node.computed_rect.height, node.style.corner_radius], [6.0, 6.0, 0.0]);
    }
    let arrow = tree.iter().find(|(_, node)| node.name == "scene_view::fit_arrow").unwrap().1;
    assert!(!arrow.children.is_empty());
    for &child in &arrow.children {
        let stroke = tree.get(child).unwrap();
        assert_eq!((stroke.style.corner_radius, stroke.style.fill_color), (0.0, pk::IC_CANVAS));
    }
    let bottom = test.point(child, 0, -1);
    assert_eq!(test.press(bottom), None);
    test.button(bottom, ElementState::Released);
    test.select(child);
    let center = test.point(child, 0, 0);
    assert_eq!(test.press(center), Some(RectHandle::Move));
    test.button(center, ElementState::Released);
    test.select(child);
    let right = tree.iter().filter(|(_, node)| node.name == "scene_view::rect_resize").map(|(_, node)| node.computed_rect)
        .max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let right = Vec2::new(right.x + right.width * 0.5, right.y + right.height * 0.5);
    assert_eq!(test.press(right), Some(RectHandle::Resize(1, 0)));
    test.controls.modifiers = winit::keyboard::ModifiersState::SHIFT;
    test.button(right + Vec2::new(12.0, 0.0), ElementState::Released);
    let next = test.rect(child);
    assert!(next.size_delta[0] > authored.size_delta[0]);
    assert_eq!(next.size_delta[1], authored.size_delta[1]);
}

struct SceneToolTest {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    group: Entity,
    children: [Entity; 3],
}

impl SceneToolTest {
    fn new(kind: LayoutGroupKind, padding: LayoutPadding) -> Self {
        let mut state = EditorState::default();
        state.scene_is_2d = true;
        state.show_grid = false;
        state.cam_distance = 12.0;
        let mut app = crate::build_editor_app(true);
        let canvas = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let group = app.world.spawn((ParentEntity(canvas), SceneName("Test Layout".into()),
            RectTransform { size_delta: [300.0, 160.0], ..Default::default() },
            UiLayoutGroup { kind, padding, ..Default::default() })).id();
        let children = std::array::from_fn(|i| {
            app.world.spawn((ParentEntity(group), SiblingIndex(i as u32),
                RectTransform { anchored_position: [11.0, 13.0], size_delta: [60.0, 50.0], ..Default::default() }, UiImage::default())).id()
        });
        app.tick_edit_only();
        Self { app, state, controls: EditorInputController::default(), group, children }
    }

    fn tree(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
            width: Some(VP.width), height: Some(VP.height), clip_children: true, ..Default::default()
        });
        tree.set_root(root);
        draw(&mut tree, root, &mut self.app, &self.state, [VP.width, VP.height]);
        tree.compute_layout(VP.width, VP.height);
        rect_tool_layout::finalize_strokes(&mut tree);
        tree
    }

    fn frame(&mut self) -> CanvasFrame { viewport_frame(&mut self.app, VP, &self.state) }

    fn point(&mut self, entity: Entity, x: i8, y: i8) -> Vec2 {
        self.point_offset(entity, x, y, Vec2::ZERO)
    }

    fn point_offset(&mut self, entity: Entity, x: i8, y: i8, offset: Vec2) -> Vec2 {
        let frame = self.frame();
        let local = Vec2::from_array(rect_point(frame.node(entity).unwrap().local_rect, x, y));
        node_point(&frame, entity, (local + offset).to_array(), None).unwrap()
    }

    fn rect(&self, entity: Entity) -> RectTransform { *self.app.world.get::<RectTransform>(entity).unwrap() }

    fn select(&mut self, entity: Entity) { self.state.select_entity(Some(entity), &self.app); }

    fn drag_to(&mut self, point: Vec2) {
        let tree = self.tree();
        self.controls.handle_cursor_moved(point.x, point.y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, point: Vec2, action: ElementState) {
        self.drag_to(point);
        let tree = self.tree();
        self.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, None);
    }

    fn press(&mut self, point: Vec2) -> Option<RectHandle> {
        self.button(point, ElementState::Pressed);
        match self.controls.active_drag {
            Some(ActiveDrag::Rect(RectDrag::Ui { handle, .. })) => Some(handle),
            _ => None,
        }
    }

    fn undo_len(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

fn nested_scaled_rect() -> (SceneToolTest, Entity) {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout::default()), LayoutPadding::default());
    test.state.cam_distance = 7.5;
    test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap().enabled = false;
    test.app.world.get_mut::<RectTransform>(test.group).unwrap().rotation_degrees = -15.0;
    test.app.world.entity_mut(test.group).insert(LocalTransform { scale: [1.25, 0.75, 1.0], ..Default::default() });
    let child = test.children[0];
    test.app.world.entity_mut(child).insert((
        RectTransform { anchor_min: [0.45; 2], anchor_max: [0.55; 2], size_delta: [64.0, 48.0],
            pivot: [0.35, 0.6], anchored_position: [2.0, -3.0], rotation_degrees: 30.0 },
        LocalTransform { scale: [-1.2, 1.5, 3.0], ..Default::default() },
    ));
    test.select(child);
    (test, child)
}

#[test]
fn scene_rect_scaled_resize_tracks_mouse_keeps_opposite_corner_and_undoes() {
    let (mut test, child) = nested_scaled_rect();
    let initial = test.rect(child);
    let opposite = test.point(child, -1, -1);
    let start = test.point(child, 1, 1);
    let end = test.point_offset(child, 1, 1, Vec2::new(10.0, -6.0));
    assert_eq!(test.press(start), Some(RectHandle::Resize(1, 1)));
    test.button(end, ElementState::Released);
    let resized = test.rect(child);
    assert!(Vec2::from_array(resized.size_delta).distance(Vec2::new(74.0, 42.0)) < 0.01);
    assert!(test.point(child, 1, 1).distance(end) < 0.1);
    assert!(test.point(child, -1, -1).distance(opposite) < 0.1);
    assert_eq!(test.undo_len(), 1);
    assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(child), initial);
    assert_eq!(test.state.redo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(child), resized);
    assert_eq!(test.app.world.get::<LocalTransform>(child).unwrap().scale, [-1.2, 1.5, 3.0]);
}

#[test]
fn scene_rect_scaled_split_anchor_pivot_preserves_four_corners_and_move_uses_parent_axes() {
    let (mut test, child) = nested_scaled_rect();
    let points = |test: &mut SceneToolTest| [(-1, -1), (-1, 1), (1, 1), (1, -1)].map(|(x, y)| test.point(child, x, y));
    let before = points(&mut test);
    let frame = test.frame();
    let size = frame.node(child).unwrap().local_rect.size();
    let fraction = Vec2::new(0.12, -0.18);
    let start = node_point(&frame, child, [0.0; 2], None).unwrap();
    let end = node_point(&frame, child, (size * fraction).to_array(), None).unwrap();
    assert_eq!(test.press(start), Some(RectHandle::Pivot));
    test.button(end, ElementState::Released);
    let rect = test.rect(child);
    assert!(Vec2::from_array(rect.pivot).distance(Vec2::new(0.35, 0.6) + fraction) < 0.001);
    assert!(before.into_iter().zip(points(&mut test)).all(|(a, b)| a.distance(b) < 0.1));
    assert!(node_point(&test.frame(), child, [0.0; 2], None).unwrap().distance(end) < 0.1);

    let frame = test.frame();
    let grab = node_point(&frame, child, [18.0, 12.0], None).unwrap();
    let parent_start = Vec2::from_array(frame.window_to_parent(child, grab.to_array()).unwrap());
    let movement = Vec2::new(8.0, -12.0);
    let target = node_point(&frame, test.group, (parent_start + movement).to_array(), None).unwrap();
    assert_eq!(test.press(grab), Some(RectHandle::Move));
    test.button(target, ElementState::Released);
    let moved = test.rect(child);
    assert!((Vec2::from_array(moved.anchored_position) - Vec2::from_array(rect.anchored_position)).distance(movement) < 0.01);
    assert_eq!(RectTransform { anchored_position: rect.anchored_position, ..moved }, rect);
}

#[test]
fn scene_rect_scaled_rotated_edge_snaps_to_parent_guide() {
    let (mut test, child) = nested_scaled_rect();
    test.app.world.get_mut::<RectTransform>(child).unwrap().anchored_position[1] = 30.0;
    let fixed = test.point(child, -1, 0);
    let start = test.point(child, 1, 0);
    let step = test.point_offset(child, 1, 0, Vec2::X * 10.0);
    let frame = test.frame();
    let parent_point = |p: Vec2| Vec2::from_array(frame.window_to_parent(child, p.to_array()).unwrap());
    let origin = parent_point(start);
    let along = parent_point(step) - origin;
    // Stop three parent units short of its center guide along the rotated edge axis.
    let near = origin + along * ((-3.0 - origin.x) / along.x);
    let end = node_point(&frame, test.group, near.to_array(), None).unwrap();
    assert_eq!(test.press(start), Some(RectHandle::Resize(1, 0)));
    test.controls.modifiers = winit::keyboard::ModifiersState::CONTROL;
    test.button(end, ElementState::Released);
    let result = parent_point(test.point(child, 1, 0));
    assert!(result.x.abs() < 0.01, "snapped parent point {result:?}");
    assert!(test.point(child, -1, 0).distance(fixed) < 0.1);
    assert_eq!(test.undo_len(), 1);
}

#[test]
fn scene_rect_zero_scale_cancels_live_mouse_preview() {
    let (mut test, child) = nested_scaled_rect();
    let original = test.rect(child);
    let start = test.point(child, 1, 0);
    let end = test.point_offset(child, 1, 0, Vec2::new(12.0, 0.0));
    assert_eq!(test.press(start), Some(RectHandle::Resize(1, 0)));
    test.drag_to(end);
    assert_ne!(test.rect(child), original);
    test.app.world.get_mut::<LocalTransform>(child).unwrap().scale[0] = 0.0;
    let tree = test.tree();
    assert!(test.controls.refresh_rect_drag(&test.state, &mut test.app, &tree));
    assert_eq!(test.rect(child), original);
    assert!(test.controls.active_drag.is_none());
    assert_eq!(test.undo_len(), 0);
    assert!(!tree.iter().any(|(_, n)| n.name == "scene_view::rect_resize"));
    assert_eq!(test.app.world.get::<LocalTransform>(child).unwrap().scale, [0.0, 1.5, 3.0]);
}

#[test]
fn scene_layout_axis_permissions_match_display_and_real_mouse_events() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout::default()), LayoutPadding::default());
    test.state.cam_distance = 5.0;
    let child = test.children[0];
    let authored = test.rect(child);
    let settings = [
        ([true, true], true, 0), ([false, true], true, 2), ([true, false], true, 2), ([false, false], true, 8), ([true, true], false, 8),
    ];
    for (axes, enabled, count) in settings {
        *test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap() = UiLayoutGroup {
            enabled, kind: LayoutGroupKind::Horizontal(LinearLayout { child_control_width: axes[0], child_control_height: axes[1], ..Default::default() }),
            ..Default::default()
        };
        test.select(child);
        let tree = test.tree();
        let names = |name| tree.iter().filter(|(_, node)| node.name == name).count();
        assert_eq!(names("scene_view::rect_resize"), count);
        assert_eq!(names("scene_view::layout::locked"), if enabled && axes == [true; 2] { 4 } else { 0 });
        assert_eq!(names("scene_view::rect_pivot"), 1);
        assert_eq!(names("scene_view::rect_rotate"), 1);
        for (x, y) in HANDLES {
            test.select(child);
            let point = test.point(child, x, y);
            let expected = if !enabled || (x == 0 || !axes[0]) && (y == 0 || !axes[1]) {
                Some(RectHandle::Resize(x, y))
            } else { None };
            assert_eq!(test.press(point), expected, "axes {axes:?}, handle {x},{y}");
            if expected.is_none() { test.drag_to(point + Vec2::new(9.0, 9.0)); }
            test.button(point, ElementState::Released);
            assert_eq!(test.rect(child), authored);
        }
        test.select(child);
        let interior = test.point(child, -1, 0).lerp(test.point(child, 0, 0), 0.5);
        assert_eq!(test.press(interior), (!enabled).then_some(RectHandle::Move));
        test.button(interior, ElementState::Released);
        for (name, handle) in [("scene_view::rect_pivot", RectHandle::Pivot), ("scene_view::rect_rotate", RectHandle::Rotate)] {
            let p = tree.iter().find(|(_, node)| node.name == name).unwrap().1.computed_rect;
            let p = Vec2::new(p.x + p.width * 0.5, p.y + p.height * 0.5);
            assert_eq!(test.press(p), Some(handle));
            test.button(p, ElementState::Released);
        }
        let frame = test.frame();
        assert_eq!(frame.layout_driver(child).is_some(), enabled);
        if !enabled {
            let node = frame.node(child).unwrap();
            assert_eq!(node.logical_rect, me_ui_bridge::rect_spec(&authored).solve(node.parent_rect));
        }
    }
    assert_eq!(test.undo_len(), 0);
}

#[test]
fn scene_layout_child_resize_changes_only_open_size_and_reflows_before_commit() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout { child_control_width: false, ..Default::default() }), LayoutPadding::default());
    let [child, sibling, _] = test.children;
    let authored = test.rect(child);
    let original_sibling = test.rect(sibling);
    let old_slot = test.frame().layout_slot(sibling).unwrap();
    test.select(child);
    let start = test.point(child, 1, 0);
    assert_eq!(test.press(start), Some(RectHandle::Resize(1, 0)));
    let end = test.point_offset(child, 1, 0, Vec2::new(20.0, -27.0));
    test.drag_to(end);
    let live = test.rect(child);
    assert_eq!(RectTransform { size_delta: authored.size_delta, ..live }, authored);
    assert!((live.size_delta[0] - 80.0).abs() < 0.001 && live.size_delta[1] == 50.0);
    assert_eq!(test.rect(sibling), original_sibling);
    assert!((test.frame().layout_slot(sibling).unwrap().min[0] - old_slot.min[0] - 20.0).abs() < 0.001);
    assert_eq!(test.undo_len(), 0);
    assert!(!test.state.scene_dirty);
    test.button(end, ElementState::Released);
    assert_eq!(test.undo_len(), 1);
    assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(child), authored);
    assert_eq!(test.frame().layout_slot(sibling), Some(old_slot));
    assert_eq!(test.state.redo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(child), live);
}

#[test]
fn scene_layout_grid_container_drag_reflows_and_commits_only_parent_rect() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Grid(GridLayout { cell_size: [80.0, 50.0], spacing: [10.0, 10.0], ..Default::default() }),
        LayoutPadding { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 });
    let group = test.group;
    let authored = test.rect(group);
    let children = test.children.map(|entity| test.rect(entity));
    test.select(group);
    let tree = test.tree();
    assert!(tree.iter().any(|(_, node)| node.name == format!("scene_view::layout::{}", group.to_bits()) && node.style.corner_radius == 9.0));
    assert!(tree.iter().any(|(_, node)| node.style.fill_color == [pk::IC_CANVAS[0], pk::IC_CANVAS[1], pk::IC_CANVAS[2], 0.35] && node.style.height == Some(1.0)));
    assert_eq!(test.frame().layout_group_info(group).unwrap().grid, Some([3, 1]));
    let start = test.point(group, 1, 0);
    assert_eq!(test.press(start), Some(RectHandle::Resize(1, 0)));
    let end = test.point_offset(group, 1, 0, Vec2::new(-100.0, 0.0));
    test.drag_to(end);
    assert_eq!(test.frame().layout_group_info(group).unwrap().grid, Some([2, 2]));
    let [width, height] = test.rect(group).size_delta;
    assert!((width - 200.0).abs() < 0.001 && height == 160.0);
    assert_eq!(test.children.map(|entity| test.rect(entity)), children);
    assert_eq!(test.undo_len(), 0);
    assert!(!test.state.scene_dirty);
    test.button(end, ElementState::Released);
    assert_eq!(test.undo_len(), 1);
    assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(group), authored);
    assert_eq!(test.children.map(|entity| test.rect(entity)), children);
    assert_eq!(test.frame().layout_group_info(group).unwrap().grid, Some([3, 1]));
    test.state.show_gizmos = false;
    assert!(!test.tree().iter().any(|(_, node)| node.name.contains("::layout::")));
    assert_eq!(test.press(start), None);
}

#[test]
fn scene_layout_reverse_keeps_hierarchy_pick_priority() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout::default()), LayoutPadding::default());
    let [first, second, third] = test.children;
    test.app.world.entity_mut(third).insert(me_scene::SceneActive(false));
    for entity in [first, second] {
        let mut rect = test.app.world.get_mut::<RectTransform>(entity).unwrap();
        rect.size_delta = [60.0, 60.0];
        rect.rotation_degrees = 45.0;
    }
    let initial = test.frame();
    let left = node_point(&initial, first, [0.0; 2], None).unwrap();
    let right = node_point(&initial, second, [0.0; 2], None).unwrap();
    let overlap = left.midpoint(right).to_array();
    assert_eq!(pick(&mut test.app, &test.state, overlap, VP), Some(second));
    test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap().kind =
        LayoutGroupKind::Horizontal(LinearLayout { reverse_arrangement: true, ..Default::default() });
    let reversed = test.frame();
    assert_eq!(node_point(&reversed, first, [0.0; 2], None), Some(right));
    assert_eq!(node_point(&reversed, second, [0.0; 2], None), Some(left));
    assert_eq!(pick(&mut test.app, &test.state, overlap, VP), Some(second));
    test.app.world.entity_mut(first).insert(SiblingIndex(3));
    assert_eq!(pick(&mut test.app, &test.state, overlap, VP), Some(first));
}

#[test]
fn scene_layout_overflow_draws_inherited_clip_and_full_selection_box() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Grid(GridLayout { cell_size: [80.0, 50.0], spacing: [10.0, 10.0], ..Default::default() }),
        LayoutPadding { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 });
    let group = test.group;
    let child = test.children[2];
    test.app.world.get_mut::<RectTransform>(group).unwrap().size_delta = [200.0, 90.0];
    test.app.world.entity_mut(group).insert(UiImage { clip_children: true, ..Default::default() });
    let clip_y = test.point(group, 0, -1).y;
    let top = test.point(child, 0, 1);
    let bottom = test.point(child, 0, -1);
    assert!(top.y < clip_y && clip_y < bottom.y);
    assert_eq!(pick(&mut test.app, &test.state, [top.x, (top.y + clip_y) * 0.5], VP), Some(child));
    assert_eq!(pick(&mut test.app, &test.state, [top.x, (bottom.y + clip_y) * 0.5], VP), None);
    test.select(child);
    let tree = test.tree();
    assert!(tree.iter().any(|(_, n)| n.style.fill_color == pk::IC_CANVAS && n.computed_rect.height == 1.0
        && (n.computed_rect.y + 0.5 - clip_y).abs() < 0.01));
    assert!(tree.iter().any(|(_, n)| n.style.fill_color == pk::RECT_OUTLINE && n.computed_rect.height == 1.5
        && (n.computed_rect.y + 0.75 - bottom.y).abs() < 0.01));
    assert_eq!(tree.iter().filter(|(_, n)| n.name == "scene_view::layout::locked").count(), 4);
    let hit = tree.hit_test(top.x, clip_y).and_then(|id| crate::controls_ctx::resolve_hit(&tree, id));
    assert_eq!(hit.map(|(name, _)| name).as_deref(), Some("scene_view"));
}

#[test]
fn scene_layout_driven_pivot_and_rotate_remain_editable() {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout::default()), LayoutPadding::default());
    let child = test.children[0];
    let authored = test.rect(child);
    test.select(child);
    let center = |tree: &UiTree, name| {
        let r = tree.iter().find(|(_, node)| node.name == name).unwrap().1.computed_rect;
        Vec2::new(r.x + r.width * 0.5, r.y + r.height * 0.5)
    };
    let tree = test.tree();
    let pivot = center(&tree, "scene_view::rect_pivot");
    assert_eq!(test.press(pivot), Some(RectHandle::Pivot));
    test.button(pivot + Vec2::new(12.0, -10.0), ElementState::Released);
    let after = test.rect(child);
    assert!(after.pivot[0] > authored.pivot[0] && after.pivot[1] > authored.pivot[1]);
    assert_eq!(after, RectTransform { pivot: after.pivot, ..authored });
    assert_eq!(test.undo_len(), 1);
    assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
    let tree = test.tree();
    let rotate = center(&tree, "scene_view::rect_rotate");
    assert_eq!(test.press(rotate), Some(RectHandle::Rotate));
    test.button(pivot + (rotate - pivot).perp(), ElementState::Released);
    let after = test.rect(child);
    assert!((after.rotation_degrees.abs() - 90.0).abs() < 1.0);
    assert_eq!(after, RectTransform { rotation_degrees: after.rotation_degrees, ..authored });
    assert_eq!(test.undo_len(), 1);
    assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
    assert_eq!(test.rect(child), authored);
}
