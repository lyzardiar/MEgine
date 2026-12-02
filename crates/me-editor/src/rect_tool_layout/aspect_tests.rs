use super::*;
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter};

const LOCK: &str = "scene_view::aspect_locked";
const RESIZE: &str = "scene_view::rect_resize";
const PARENT: &str = "scene_view::aspect_parent_stroke";
const RECOVER: &str = "scene_view::rect_recover";

fn fixture(mode: Mode) -> (SceneToolTest, Entity) {
    let mut test = SceneToolTest::new(LayoutGroupKind::Horizontal(LinearLayout::default()), LayoutPadding::default());
    test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap().enabled = false;
    let child = test.children[0];
    test.app.world.entity_mut(child).insert(AspectRatioFitter { mode, aspect_ratio: 2.0 });
    test.select(child);
    (test, child)
}

fn count(tree: &UiTree, name: &str) -> usize { tree.iter().filter(|(_, node)| node.name == name).count() }

fn text(tree: &UiTree, expected: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected))
}

fn tool_at(test: &mut SceneToolTest, point: Vec2) -> Option<RectHandle> {
    match begin(&mut test.app, &test.state, point.to_array(), VP) {
        Some(RectDrag::Ui { handle, .. }) => Some(handle),
        _ => None,
    }
}

fn marker(tree: &UiTree, name: &str) -> Vec2 {
    let p = tree.iter().find(|(_, node)| node.name == name).unwrap().1.computed_rect;
    Vec2::new(p.x + p.width * 0.5, p.y + p.height * 0.5)
}

#[test]
fn aspect_scene_single_axis_draws_and_picks_only_the_input_axis() {
    for (mode, axis) in [(Mode::WidthControlsHeight, 0), (Mode::HeightControlsWidth, 1)] {
        let (mut test, child) = fixture(mode);
        let initial = test.rect(child);
        let (x, y) = if axis == 0 { (1, 0) } else { (0, 1) };
        for distance in [5.0, 12.0] {
            test.state.cam_distance = distance;
            let tree = test.tree();
            assert_eq!((count(&tree, RESIZE), count(&tree, LOCK)), (2, 2));
            for (_, lock) in tree.iter().filter(|(_, node)| node.name == LOCK) {
                assert!(lock.style.hit_test_transparent);
                assert_eq!(lock.style.corner_radius, 0.0);
                assert!(lock.children.iter().all(|&id| tree.get(id).unwrap().style.hit_test_transparent));
                let p = lock.computed_rect;
                let lock_center = Vec2::new(p.x + p.width * 0.5, p.y + p.height * 0.5);
                assert_eq!(tool_at(&mut test, lock_center), None);
            }
            let input_edge = test.point(child, x, y);
            assert_eq!(tool_at(&mut test, input_edge), Some(RectHandle::Resize(x, y)));
            let corner = test.point(child, 1, 1);
            assert!(!matches!(tool_at(&mut test, corner), Some(RectHandle::Resize(..))));
        }
        let point = test.point(child, x, y);
        assert_eq!(test.press(point), Some(RectHandle::Resize(x, y)));
        test.controls.modifiers = winit::keyboard::ModifiersState::SHIFT;
        let end = test.point_offset(child, x, y, Vec2::new(12.0 * f32::from(x), 12.0 * f32::from(y)));
        test.drag_to(end);
        let live = test.rect(child);
        assert!((live.size_delta[axis] - initial.size_delta[axis] - 12.0).abs() < 0.001);
        assert_eq!(live.size_delta[1 - axis], initial.size_delta[1 - axis]);
        assert_eq!(live.anchored_position[1 - axis], initial.anchored_position[1 - axis]);
        let size = test.frame().aspect_fit_status(child).unwrap().unscrolled_rect.size();
        assert!((size.x - size.y * 2.0).abs() < 0.001);
        assert_eq!(test.undo_len(), 0);
        test.button(end, ElementState::Released);
        assert_eq!(test.undo_len(), 1);
        assert_eq!(test.state.undo(&mut test.app).as_deref(), Some("Rect Tool"));
        assert_eq!(test.rect(child), initial);
    }
}

#[test]
fn aspect_scene_parent_bounds_lock_edges_and_movement_keep_pivot_and_rotation() {
    let (mut test, child) = fixture(Mode::FitInParent);
    test.app.world.get_mut::<RectTransform>(child).unwrap().pivot = [0.25, 0.75];
    for (mode, relation) in [(Mode::FitInParent, "Fits inside parent"), (Mode::EnvelopeParent, "Covers parent")] {
        test.app.world.get_mut::<AspectRatioFitter>(child).unwrap().mode = mode;
        let tree = test.tree();
        assert_eq!((count(&tree, RESIZE), count(&tree, LOCK)), (0, 4));
        assert!(text(&tree, relation) && text(&tree, "Position driven by Aspect Ratio Fitter"));
        assert!(count(&tree, PARENT) > 4);
        assert!(tree.iter().filter(|(_, node)| node.name == PARENT).all(|(_, node)| node.style.hit_test_transparent));
        for (x, y) in HANDLES.into_iter().chain([(0, 0)]) {
            let p = test.point(child, x, y);
            assert_eq!(tool_at(&mut test, p), None, "{mode:?}, {x},{y}");
        }
        assert_eq!(tool_at(&mut test, marker(&tree, "scene_view::rect_pivot")), Some(RectHandle::Pivot));
        assert_eq!(tool_at(&mut test, marker(&tree, "scene_view::rect_rotate")), Some(RectHandle::Rotate));
    }
    let tree = test.tree();
    let pivot = marker(&tree, "scene_view::rect_pivot");
    let initial = test.rect(child);
    assert_eq!(test.press(pivot), Some(RectHandle::Pivot));
    test.button(pivot + Vec2::new(9.0, -9.0), ElementState::Released);
    let live = test.rect(child);
    assert_ne!(live.pivot, initial.pivot);
    assert_eq!(RectTransform { pivot: initial.pivot, ..live }, initial);
}

#[test]
fn aspect_scene_live_conflict_cancels_preview_and_first_recovery_frame_restores_handles() {
    let (mut test, child) = fixture(Mode::WidthControlsHeight);
    let initial = test.rect(child);
    let point = test.point(child, 1, 0);
    let end = test.point_offset(child, 1, 0, Vec2::new(10.0, 0.0));
    for release_without_cursor_event in [false, true] {
        assert_eq!(test.press(point), Some(RectHandle::Resize(1, 0)));
        test.drag_to(end);
        assert_ne!(test.rect(child), initial);
        *test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap() = UiLayoutGroup {
            kind: LayoutGroupKind::Horizontal(LinearLayout { child_control_width: true, child_control_height: true, ..Default::default() }), ..Default::default()
        };
        let tree = test.tree();
        assert_eq!((count(&tree, RESIZE), count(&tree, LOCK), count(&tree, PARENT)), (0, 0, 0));
        assert!(text(&tree, "Aspect inactive") && text(&tree, "Height driven by Layout Group"));
        if release_without_cursor_event {
            test.controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut test.state, &mut test.app, None);
        } else {
            assert!(test.controls.refresh_rect_drag(&test.state, &mut test.app, &tree));
        }
        assert!(test.controls.active_drag.is_none());
        assert_eq!(test.rect(child), initial);
        assert_eq!(test.undo_len(), 0);
        test.app.world.get_mut::<UiLayoutGroup>(test.group).unwrap().enabled = false;
        let recovered = test.tree();
        assert_eq!((count(&recovered, RESIZE), count(&recovered, LOCK)), (2, 2));
        assert!(!text(&recovered, "Aspect inactive"));
        assert_eq!(tool_at(&mut test, point), Some(RectHandle::Resize(1, 0)));
    }
}

#[test]
fn aspect_scene_zero_size_recovery_only_writes_an_authored_axis() {
    let (mut test, child) = fixture(Mode::WidthControlsHeight);
    test.app.world.get_mut::<RectTransform>(child).unwrap().size_delta[0] = 0.0;
    let tree = test.tree();
    assert_eq!((count(&tree, LOCK), count(&tree, RESIZE), count(&tree, RECOVER)), (1, 0, 1));
    assert!(text(&tree, "Zero size"));
    let point = marker(&tree, RECOVER);
    assert_eq!(test.press(point), Some(RectHandle::Recover([true, false])));
    test.button(point + Vec2::new(11.0, -17.0), ElementState::Released);
    assert!(test.rect(child).size_delta[0] > 0.0);
    assert_eq!(test.rect(child).size_delta[1], 50.0);
    assert_eq!(count(&test.tree(), LOCK), 2);

    test.app.world.get_mut::<AspectRatioFitter>(child).unwrap().mode = Mode::FitInParent;
    test.app.world.get_mut::<RectTransform>(test.group).unwrap().size_delta[0] = 0.0;
    let tree = test.tree();
    assert_eq!((count(&tree, LOCK), count(&tree, RESIZE), count(&tree, RECOVER)), (1, 0, 0));
    assert!(text(&tree, "Zero size"));

    test.app.world.get_mut::<AspectRatioFitter>(child).unwrap().aspect_ratio = f32::NAN;
    let tree = test.tree();
    assert_eq!((count(&tree, LOCK), count(&tree, RESIZE), count(&tree, PARENT)), (0, 8, 0));
    assert!(text(&tree, "Ratio must be finite and greater than 0."));
}
