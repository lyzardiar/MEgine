use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use me_base::Vec3;
use me_base::spline_shape_2d::{sample_spline_segments_2d, spline_crossing_point_2d};
use me_scene::TransactionLog;
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const VIEW: UiRect = UiRect { x: 0.0, y: 0.0, width: 800.0, height: 480.0 };
const ROOT: &str = "scene_view";

struct Editor { app: App, state: EditorState, input: EditorInputController, entity: Entity, _project: ScratchProject }

struct ScratchProject { base: PathBuf, root: PathBuf }

impl ScratchProject {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let base = workspace.join("tmp/docs-artifacts");
        std::fs::create_dir_all(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let root = base.join(format!("sprite-shape-gizmo-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(root.join("assets")).unwrap();
        Self { base, root }
    }
}

impl Drop for ScratchProject {
    fn drop(&mut self) {
        if let Ok(resolved) = self.root.canonicalize() && resolved.parent() == Some(self.base.as_path()) {
            std::fs::remove_dir_all(resolved).unwrap();
        }
    }
}

impl Editor {
    fn new(shape: SpriteShape2D) -> Self {
        let mut app = crate::build_editor_app(true);
        let project = ScratchProject::new();
        let mut state = EditorState::for_project(project.root.clone(), project.root.join("assets"));
        state.new_2d_scene(&mut app);
        state.cam_target = Vec3::ZERO;
        let entity = app.world.spawn((me_scene::SceneName("Spline Probe".into()), shape)).id();
        app.tick_edit_only();
        state.select_entity(Some(entity), &app);
        state.scene_dirty = false;
        Self { app, state, entity, input: EditorInputController::default(), _project: project }
    }

    fn view(&self, view_id: u32) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn(ROOT, WidgetKind::ViewportSlot { view_id, title: ROOT.into() }, UiStyle {
            width: Some(VIEW.width), height: Some(VIEW.height), clip_children: true, ..Default::default()
        });
        tree.set_root(root);
        draw(&mut tree, root, &self.app, &self.state, [VIEW.width, VIEW.height]);
        tree.compute_layout(VIEW.width, VIEW.height);
        crate::rect_tool_layout::finalize_strokes(&mut tree);
        tree
    }

    fn point(&self, point: [f32; 2]) -> [f32; 2] { screen_at(&self.state, Vec2::from_array(point).extend(0.0), VIEW).to_array() }
    fn at(&mut self, tree: &UiTree, point: [f32; 2]) {
        let [x, y] = self.point(point);
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, button: MouseButton, event: ElementState) {
        self.input.handle_mouse_button(button, event, tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn history(&self) -> (usize, usize, bool) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len(), self.state.scene_dirty)
    }

    fn shape(&self) -> &SpriteShape2D { self.app.world.get(self.entity).unwrap() }
    fn start(&mut self, tree: &UiTree, point: [f32; 2]) {
        self.at(tree, point);
        self.button(tree, MouseButton::Left, ElementState::Pressed);
        assert!(dragging(&self.state));
        assert!(self.input.active_drag.is_none());
    }
}

#[test]
fn hit_priority_tangents_and_seam() {
    let cursor = Vec2::ZERO;
    let mut handles = Handles { tangents: vec![(Handle::Right(0), Vec2::new(6.0, 0.0))],
        points: vec![(Handle::Point(1), Vec2::new(6.5, 0.0))], midpoints: vec![(Handle::Mid(2), cursor)] };
    assert_eq!(handles.hit(cursor), Some(Handle::Right(0)));
    handles.tangents[0].1.x = 6.01;
    assert_eq!(handles.hit(cursor), Some(Handle::Point(1)));
    handles.points[0].1.x = 6.51;
    assert_eq!(handles.hit(cursor), Some(Handle::Mid(2)));

    let mut shape = SpriteShape2D::default();
    let point = &mut shape.control_points[0];
    point.mode = SplineTangentMode::Continuous;
    point.left_tangent = [-0.5, 0.0];
    point.right_tangent = [0.04, 0.0];
    let anchor = point.position;
    let tangent = [anchor[0] + 0.04, anchor[1]];
    let mut ed = Editor::new(shape.clone());
    let tree = ed.view(0);
    for (name, width) in [("seam_outer", 12.0), ("seam_inner", 10.0), ("tangent", 7.0), ("point", 8.0)] {
        let node = tree.iter().find(|(_, node)| node.name == format!("scene_view::sprite_shape_{name}")).unwrap().1;
        assert_eq!(node.style.width, Some(width));
        assert!(node.style.hit_test_transparent);
        if width <= 8.0 { assert_eq!(node.style.corner_radius, 0.0); }
    }
    assert!(ed.view(2).iter().all(|(_, node)| !node.name.contains("sprite_shape")));
    ed.start(&tree, tangent);
    ed.at(&tree, [anchor[0] + 0.6, anchor[1] + 0.8]);
    let point = ed.shape().control_points[0];
    assert!(Vec2::from(point.left_tangent).distance(Vec2::new(-0.3, -0.4)) < 1e-5);
    assert!(Vec2::from(point.right_tangent).distance(Vec2::new(0.6, 0.8)) < 1e-5);
    ed.input.modifiers = ModifiersState::ALT;
    ed.at(&tree, [anchor[0] + 0.7, anchor[1] + 0.8]);
    ed.input.modifiers = ModifiersState::empty();
    ed.button(&tree, MouseButton::Left, ElementState::Released);
    let broken = ed.shape().control_points[0];
    assert_eq!(broken.mode, SplineTangentMode::Broken);
    assert_eq!(broken.left_tangent, point.left_tangent);
    assert!(set_mode(&mut ed.state, &mut ed.app, ed.entity, 0, SplineTangentMode::Linear));
    assert!(set_mode(&mut ed.state, &mut ed.app, ed.entity, 0, SplineTangentMode::Broken));
    assert_eq!(ed.shape().control_points[0], broken);
}

#[test]
fn equivalent_subdivision_and_point_count_guards() {
    let mut shape = SpriteShape2D::default();
    let points = &mut shape.control_points;
    points[0].mode = SplineTangentMode::Broken;
    points[0].right_tangent = [0.25, -0.5];
    points[1].mode = SplineTangentMode::Continuous;
    points[1].left_tangent = [-0.5, -0.25];
    points[1].right_tangent = [0.25, 0.5];
    let curve = spline_segment_2d(&points[0], &points[1]);
    let adjacent = spline_segment_2d(&points[1], &points[2]);
    let midpoint = curve.split_at_midpoint()[0].control_points[3].as_vec2().to_array();
    let mut ed = Editor::new(shape);
    let tree = ed.view(0);
    ed.at(&tree, midpoint);
    ed.button(&tree, MouseButton::Left, ElementState::Pressed);
    ed.button(&tree, MouseButton::Left, ElementState::Released);
    assert_eq!(ed.history(), (1, 0, true));
    assert_eq!(selected_point(&ed.state, &ed.app, ed.entity), Some(1));
    let points = &ed.shape().control_points;
    for (segment, expected) in curve.split_at_midpoint().into_iter().enumerate().chain([(2, adjacent)]) {
        let actual = spline_segment_2d(&points[segment], &points[segment + 1]);
        for (a, b) in actual.control_points.into_iter().zip(expected.control_points) { assert!(a.distance(b) < 1e-6); }
    }
    let mut max_points = SpriteShape2D::default();
    max_points.control_points = (0..64).map(|i| SplineControlPoint2D {
        position: Vec2::from_angle(i as f32 * std::f32::consts::TAU / 64.0).to_array(), ..Default::default()
    }).collect();
    let mut max = Editor::new(max_points);
    assert!(max.view(0).iter().all(|(_, node)| !node.name.contains("midpoint")));
    assert!(!insert_midpoint(&mut max.state, &mut max.app, max.entity, 0));
    assert_eq!(max.history(), (0, 0, false));

    let mut triangle = SpriteShape2D::default();
    triangle.control_points.pop();
    let mut ed = Editor::new(triangle.clone());
    for (focus, key) in [(FocusPanel::Scene, KeyCode::Delete), (FocusPanel::Inspector, KeyCode::Backspace)] {
        ed.state.focus_panel = focus;
        ed.key(key);
        assert_eq!(ed.shape(), &triangle);
        assert_eq!(ed.history(), (0, 0, false));
        assert_eq!(ed.state.status_message, "SpriteShape2D requires at least 3 control points");
    }
    let tree = ed.view(0);
    assert!(select(&mut ed.state, &ed.app, ed.entity, None));
    assert!(set_editing(&mut ed.state, &ed.app, ed.entity, true));
    ed.key(KeyCode::Delete);
    assert_eq!(ed.shape(), &triangle);
    ed.at(&tree, triangle.control_points[0].position);
    ed.input.modifiers = ModifiersState::CONTROL;
    ed.button(&tree, MouseButton::Right, ElementState::Pressed);
    assert_eq!(ed.history(), (0, 0, false));
}

#[test]
fn cancellation_release_and_cross_delete_history() {
    let original = SpriteShape2D::default();
    let from = original.control_points[0].position;
    let target = [from[0] - 0.35, from[1] - 0.2];
    let mut ed = Editor::new(original.clone());
    let tree = ed.view(0);
    ed.start(&tree, from);
    ed.button(&tree, MouseButton::Left, ElementState::Released);
    assert_eq!(ed.history(), (0, 0, false));
    for mode in 0..4 {
        ed.start(&tree, from);
        ed.at(&tree, target);
        assert_ne!(ed.shape(), &original);
        assert_eq!(ed.history(), (0, 0, false));
        match mode {
            0 => ed.key(KeyCode::Escape),
            1 => ed.button(&tree, MouseButton::Right, ElementState::Pressed),
            2 => {
                ed.input.modifiers = ModifiersState::CONTROL;
                ed.key(KeyCode::KeyZ);
                ed.input.modifiers = ModifiersState::empty();
            }
            _ => ed.input.handle_window_focus_lost(&mut ed.state, &mut ed.app),
        }
        ed.button(&tree, MouseButton::Left, ElementState::Released);
        assert!(!dragging(&ed.state));
        assert_eq!(ed.shape(), &original);
        assert_eq!(ed.history(), (0, 0, false));
    }
    ed.start(&tree, from);
    ed.at(&tree, target);
    ed.button(&tree, MouseButton::Left, ElementState::Released);
    let edited = ed.shape().clone();
    assert_ne!(edited, original);
    assert_eq!(ed.history(), (1, 0, true));
    ed.start(&tree, edited.control_points[0].position);
    ed.at(&tree, [target[0] - 0.5, target[1] - 0.2]);
    ed.input.modifiers = ModifiersState::CONTROL;
    ed.key(KeyCode::KeyZ);
    ed.input.modifiers = ModifiersState::empty();
    assert_eq!(ed.shape(), &edited);
    assert_eq!(ed.history(), (1, 0, true));
    let deleted = ed.entity;
    ed.state.delete_selected(&mut ed.app);
    assert!(ed.app.world.get_entity(deleted).is_err());
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("delete_entity"));
    ed.entity = ed.app.world.query_filtered::<Entity, me_ecs::With<SpriteShape2D>>().single(&ed.app.world).unwrap();
    assert_ne!(ed.entity, deleted);
    assert_eq!(ed.shape(), &edited);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Edit SpriteShape2D"));
    assert_eq!(ed.shape(), &original);
}

#[test]
fn precise_crossing_and_undoable_recovery() {
    let mut ed = Editor::new(SpriteShape2D::default());
    let original = ed.shape().clone();
    let mut crossing = original.clone();
    crossing.control_points.swap(1, 2);
    assert!(commit(&mut ed.state, &mut ed.app, ed.entity, crossing.clone()));
    assert_eq!(diagnose(&ed.state, &ed.app, ed.entity), Some(SplineShapeError::SelfIntersecting { first_segment: 0, second_segment: 2 }));
    let samples = sample_spline_segments_2d(&crossing.control_points, crossing.spline_detail_tolerance).unwrap();
    assert_eq!(spline_crossing_point_2d(&samples), Some(Vec2::ZERO.as_dvec2()));
    let tree = ed.view(0);
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::sprite_shape_stroke::crossing" && node.style.fill_color == crate::theme_ext::pk::ERR));
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::sprite_shape_stroke::dim"));
    let marker = tree.iter().find(|(_, node)| node.name == "scene_view::sprite_shape_crossing").unwrap().1;
    let [x, y] = ed.point([0.0, 0.0]);
    assert_eq!((marker.computed_rect.x + 7.0, marker.computed_rect.y + 7.0), (x, y));
    assert!(can_untangle(&ed.state, &ed.app, ed.entity));
    assert!(recover(&mut ed.state, &mut ed.app, ed.entity, Recovery::UntangleCrossing));
    assert_eq!(ed.shape(), &original);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.shape(), &crossing);
    assert!(recover(&mut ed.state, &mut ed.app, ed.entity, Recovery::RevertLastValid));
    assert_eq!(ed.shape(), &original);
}

#[test]
fn localizes_foldback_and_single_segment_loop() {
    let linear = |p| SplineControlPoint2D { position: p, ..Default::default() };
    let mut fold = SpriteShape2D::default();
    fold.control_points = [[0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 2.0], [0.0, 2.0]].map(linear).to_vec();
    let samples = sample_spline_segments_2d(&fold.control_points, fold.spline_detail_tolerance).unwrap();
    assert_eq!(spline_crossing_point_2d(&samples), Some(Vec2::new(2.0, 0.0).as_dvec2()));
    let mut looped = SpriteShape2D::default();
    looped.control_points = [[0.0, 0.0], [4.0, 0.0], [4.0, -2.0], [0.0, -2.0]].map(linear).to_vec();
    looped.control_points[0].mode = SplineTangentMode::Broken;
    looped.control_points[0].right_tangent = [8.0, 8.0];
    looped.control_points[1].mode = SplineTangentMode::Broken;
    looped.control_points[1].left_tangent = [-8.0, 8.0];
    let mut ed = Editor::new(looped.clone());
    assert_eq!(diagnose(&ed.state, &ed.app, ed.entity), Some(SplineShapeError::SelfIntersecting { first_segment: 0, second_segment: 0 }));
    let samples = sample_spline_segments_2d(&looped.control_points, looped.spline_detail_tolerance).unwrap();
    let point = spline_crossing_point_2d(&samples).unwrap();
    assert!(point.distance(Vec2::new(2.0, 2.4).as_dvec2()) < 0.05);
    assert!(recover(&mut ed.state, &mut ed.app, ed.entity, Recovery::UntangleCrossing));
    assert_eq!(diagnose(&ed.state, &ed.app, ed.entity), None);
    assert_eq!(ed.history(), (1, 0, true));
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.shape(), &looped);
}

#[test]
fn shared_preview_keeps_owner_and_preserves_last_committed_valid_contour() {
    let mut ed = Editor::new(SpriteShape2D::default());
    let original = ed.shape().clone();
    let other = ed.app.world.spawn(SpriteShape2D::default()).id();
    let mut draft = original.clone();
    draft.control_points[0].position[0] -= 0.5;
    assert!(begin(&mut ed.state, &ed.app, ed.entity));
    assert!(!preview(&mut ed.state, &mut ed.app, other, draft.clone()));
    assert!(preview(&mut ed.state, &mut ed.app, ed.entity, draft.clone()));
    assert_eq!(diagnose(&ed.state, &ed.app, ed.entity), None);
    assert_eq!(ed.history(), (0, 0, false));
    assert!(finish(&mut ed.state, &mut ed.app, false));
    let mut crossing = original.clone();
    crossing.control_points.swap(1, 2);
    assert!(commit(&mut ed.state, &mut ed.app, ed.entity, crossing));
    assert!(recover(&mut ed.state, &mut ed.app, ed.entity, Recovery::RevertLastValid));
    assert_eq!(ed.shape(), &original);
    assert!(begin(&mut ed.state, &ed.app, ed.entity));
    assert!(preview(&mut ed.state, &mut ed.app, ed.entity, draft.clone()));
    assert!(finish(&mut ed.state, &mut ed.app, true));
    assert!(!finish(&mut ed.state, &mut ed.app, true));
    assert_eq!(ed.shape(), &draft);
    assert_eq!(ed.history(), (3, 0, true));
}

#[test]
fn play_discards_preview_and_stop_rebinds_selection_and_history() {
    let mut ed = Editor::new(SpriteShape2D::default());
    let mut shape = ed.shape().clone();
    shape.order_in_layer = 3;
    assert!(commit(&mut ed.state, &mut ed.app, ed.entity, shape.clone()));
    let tree = ed.view(0);
    let [x, y] = shape.control_points[2].position;
    ed.start(&tree, [x, y]);
    ed.at(&tree, [x + 0.25, y + 0.2]);
    ed.state.enter_play_mode_with(&mut ed.app, |_, _, _| Ok(()));
    assert!(ed.state.is_playing && !dragging(&ed.state));
    assert_eq!(ed.shape(), &shape);
    assert!(ed.view(0).iter().all(|(_, node)| !node.name.contains("sprite_shape")));
    ed.app.world.get_mut::<SpriteShape2D>(ed.entity).unwrap().order_in_layer = 9;
    ed.state.exit_play_mode(&mut ed.app);
    ed.entity = ed.state.selected.unwrap();
    assert_eq!(ed.shape(), &shape);
    assert_eq!(ed.history(), (1, 0, true));
    assert_eq!(selected_point(&ed.state, &ed.app, ed.entity), Some(2));
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.shape(), &SpriteShape2D::default());
}
