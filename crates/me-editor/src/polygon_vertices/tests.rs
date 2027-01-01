use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use me_base::Vec3;
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiStyle, WidgetKind};
use winit::keyboard::KeyCode;

const VIEW: UiRect = UiRect { x: 0.0, y: 0.0, width: 800.0, height: 480.0 };
const U: [[f32; 2]; 8] = [[0., 0.], [4., 0.], [4., 4.], [3., 4.], [3., 1.], [1., 1.], [1., 4.], [0., 4.]];

struct Editor { app: App, state: EditorState, input: EditorInputController, entity: Entity }

impl Editor {
    fn new(points: &[[f32; 2]]) -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        state.cam_target = Vec3::new(2.0, 2.0, 0.0);
        state.cam_distance = 12.0;
        let entity = app.world.spawn((SceneName("PolygonProbe".into()), Collider2D {
            shape: ColliderShape2D::Polygon { vertices: points.to_vec() }, ..Default::default()
        })).id();
        state.select_entity(Some(entity), &app);
        assert!(toggle(&mut state, &app, entity));
        Self { app, state, input: EditorInputController::default(), entity }
    }

    fn scene(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle {
            width: Some(VIEW.width), height: Some(VIEW.height), clip_children: true, ..Default::default()
        });
        tree.set_root(root);
        draw(&mut tree, root, &self.app, &self.state, [VIEW.width, VIEW.height], false);
        tree.compute_layout(VIEW.width, VIEW.height);
        crate::rect_tool_layout::finalize_strokes(&mut tree);
        tree
    }

    fn motion(&mut self, tree: &UiTree, point: [f32; 2]) {
        self.input.handle_cursor_moved(point[0], point[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, event: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, event, tree, &mut self.state, &mut self.app, None);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }

    fn model(&self) -> PolygonSnapshot { snapshot(&self.state, &self.app, VIEW).unwrap() }
    fn status(&self) -> InspectorStatus { inspector_status(&self.state, &self.app, self.entity).unwrap() }
    fn points(&self) -> &[[f32; 2]] { path_slices(self.app.world.get::<Collider2D>(self.entity).unwrap()).unwrap()[0] }
    fn history(&self) -> (usize, usize, bool) {
        let history = self.app.world.resource::<TransactionLog>();
        (history.undo_len(), history.redo_len(), self.state.scene_dirty)
    }
    fn world_point(&self, point: [f32; 2]) -> [f32; 2] { screen_at(&self.state, Vec2::from_array(point).extend(0.0), VIEW).to_array() }

    fn begin(&mut self, tree: &UiTree, id: HandleId) {
        let point = self.model().handles.iter().find(|h| h.id == id).unwrap().screen;
        self.motion(tree, point);
        assert_eq!(self.model().hovered, Some(id));
        self.button(tree, ElementState::Pressed);
        assert!(self.input.active_drag.is_none(), "polygon handle must precede transform Gizmo");
        assert_eq!(self.state.selected, Some(self.entity));
    }
}

fn assert_point(actual: [f32; 2], expected: [f32; 2]) {
    assert!(Vec2::from_array(actual).distance(expected.into()) <= 1e-4, "{actual:?} vs {expected:?}");
}

fn assert_intersection(tree: &UiTree, [x, y]: [f32; 2], indices: [&str; 2]) {
    let strokes: Vec<_> = tree.iter().filter(|(_, n)| n.name == "scene_view::polygon_error_intersection").map(|(_, n)| n).collect();
    assert!(strokes.iter().all(|n| n.style.hit_test_transparent));
    for [dx, dy] in [[0., 0.], [-4., -4.], [4., 4.], [-4., 4.], [4., -4.]] {
        assert!(strokes.iter().any(|n| n.computed_rect.contains(x + dx, y + dy)), "missing cross sample at {x}+{dx}, {y}+{dy}");
    }
    let mut labels: Vec<_> = tree.iter().filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } if n.name == "scene_view::polygon_label"
            && text.strip_prefix('E').is_some_and(|index| !index.is_empty() && index.bytes().all(|ch| ch.is_ascii_digit())) => Some(text.as_str()),
        _ => None,
    }).collect();
    labels.sort_unstable();
    assert_eq!(labels, indices);
}

fn assert_no_intersection(tree: &UiTree) {
    assert!(!tree.iter().any(|(_, n)| matches!(n.name.as_str(), "scene_view::polygon_error_intersection" | "scene_view::polygon_intersection_backdrop")));
}

#[test]
fn polygon_vertices_pc06_real_route_draft_transaction_and_invalid_rollback() {
    let mut editor = Editor::new(&U);
    let tree = editor.scene();
    assert_no_intersection(&tree);
    let before = editor.history();
    editor.begin(&tree, HandleId::Vertex(5));
    assert_eq!(editor.status().selected, Some(5));
    for y in [1.2, 1.5] {
        editor.motion(&tree, editor.world_point([1.0, y]));
        assert_point(editor.model().vertices[5], [1.0, y]);
        assert_eq!(editor.points(), U);
        assert_eq!(editor.history(), before);
    }
    editor.button(&tree, ElementState::Released);
    assert_point(editor.points()[5], [1.0, 1.5]);
    let committed = editor.points().to_vec();
    assert_eq!(editor.history(), (before.0 + 1, 0, true));
    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([1.0, 1.8]));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Move Polygon Vertex"));
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.points(), U);
    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([1.0, 1.3]));
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Move Polygon Vertex"));
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.points(), committed);

    let before = editor.history();
    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([5.0, 2.0]));
    let error = VertexError::Polygon(PolygonError::IntersectingEdges { edges: [1, 4] });
    assert_eq!(editor.model().error, Some(error));
    assert_eq!(editor.points(), committed);
    let invalid = editor.scene();
    assert!(invalid.iter().any(|(_, n)| n.name == "scene_view::polygon_error_edge" && n.style.hit_test_transparent));
    let crossing = editor.world_point([4.0, 1.5]);
    assert_intersection(&invalid, crossing, ["E1", "E4"]);
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.history(), before);
    assert_eq!(editor.model().vertices, committed);
    let rejected = editor.model().rejected.unwrap();
    assert_eq!(rejected.error, error);
    assert_point(rejected.vertices[5], [5.0, 2.0]);
    assert!(editor.status().messages.iter().any(|text| text == RESTORED));
    assert_intersection(&editor.scene(), crossing, ["E1", "E4"]);

    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([1.0, 1.7]));
    assert_no_intersection(&editor.scene());
    editor.motion(&tree, editor.world_point(committed[5]));
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.history(), before);
}

#[test]
fn polygon_vertices_pc03_repairs_authored_indices_and_hides_degenerate_handles() {
    let mut editor = Editor::new(&[[0., 0.], [2., 2.], [0., 2.], [2., 0.]]);
    let tree = editor.scene();
    assert_eq!(editor.status().error, Some(VertexError::Polygon(PolygonError::IntersectingEdges { edges: [0, 2] })));
    assert_intersection(&tree, editor.world_point([1.0, 1.0]), ["E0", "E2"]);
    assert!(editor.status().active && editor.status().can_toggle);
    editor.begin(&tree, HandleId::Vertex(1));
    editor.motion(&tree, editor.world_point([-1., 1.]));
    editor.button(&tree, ElementState::Released);
    assert_point(editor.points()[1], [-1., 1.]);
    assert!(editor.status().error.is_none());
    assert_no_intersection(&editor.scene());
    assert_eq!(editor.history().0, 1);
    editor.app.world.get_mut::<me_ecs::LocalTransform>(editor.entity).unwrap().scale[0] = 0.0;
    let model = editor.model();
    assert!(model.mapping_degenerate && model.handles.is_empty());
    assert!(editor.status().messages.iter().any(|text| text == DEGENERATE));
    editor.app.world.get_mut::<me_ecs::LocalTransform>(editor.entity).unwrap().scale[0] = 1.0;
    assert!(!editor.model().handles.is_empty());
}

#[test]
fn polygon_vertices_insertion_delete_and_limits_use_author_order() {
    let mut editor = Editor::new(&U);
    let tree = editor.scene();
    editor.begin(&tree, HandleId::Midpoint(7));
    assert_eq!(editor.points()[..8], U);
    assert_eq!(editor.points()[8], [0.0, 2.0]);
    assert_eq!(editor.model().selected, Some(8));
    assert_eq!(editor.history().0, 1);
    editor.button(&tree, ElementState::Released);
    editor.key(KeyCode::Delete);
    assert_eq!(editor.points(), U);
    assert_eq!(editor.history().0, 2);

    let mut minimum = Editor::new(&[[0., 0.], [2., 0.], [0., 2.]]);
    let tree = minimum.scene();
    minimum.begin(&tree, HandleId::Vertex(1));
    minimum.button(&tree, ElementState::Released);
    let before = minimum.history();
    minimum.key(KeyCode::Delete);
    assert_eq!(minimum.history(), before);
    assert_eq!(minimum.points().len(), 3);
    assert_eq!(minimum.state.status_message, MINIMUM);

    let ring: Vec<_> = (0..64).map(|i| (Vec2::from_angle(i as f32 * std::f32::consts::TAU / 64.0) + 2.0).to_array()).collect();
    let maximum = Editor::new(&ring);
    assert_eq!(maximum.status().vertex_count, 64);
    assert!(maximum.status().messages.iter().any(|text| text == MAXIMUM));
    assert_eq!(maximum.model().handles.len(), 64);
    assert!(maximum.model().handles.iter().all(|h| matches!(h.id, HandleId::Vertex(_))));
}

#[test]
fn polygon_vertices_hit_order_and_pointer_transparent_style_are_static() {
    let handles = [HandleSnapshot { id: HandleId::Midpoint(0), screen: [4., 0.] },
        HandleSnapshot { id: HandleId::Vertex(7), screen: [0., 0.] }, HandleSnapshot { id: HandleId::Vertex(2), screen: [0., 0.] }];
    assert_eq!(pick_handle(&handles, Vec2::new(3., 0.)), Some(HandleId::Midpoint(0)));
    assert_eq!(pick_handle(&handles, Vec2::new(2., 0.)), Some(HandleId::Vertex(2)));
    assert_eq!(pick_handle(&handles, Vec2::new(-8., 0.)), Some(HandleId::Vertex(2)));
    assert!(pick_handle(&handles, Vec2::new(-8.01, 0.)).is_none());
    let mut editor = Editor::new(&U);
    editor.state.gizmo_mode = me_render::GizmoMode::Scale;
    let tree = editor.scene();
    let at = editor.model().handles[0].screen;
    assert!(crate::gizmo_drag::try_begin_gizmo_drag(at, VIEW, &mut editor.state, &editor.app).is_none());
    editor.motion(&tree, at);
    assert!(editor.state.hovered_gizmo_axis.is_none());
    let hover = editor.scene();
    assert_eq!(crate::controls_ctx::hover_name(&hover, at[0], at[1]), "scene_view");
    for (name, size) in [("scene_view::polygon_vertex", 8.0), ("scene_view::polygon_hover_ring", 12.0)] {
        let style = &hover.iter().find(|(_, n)| n.name == name).unwrap().1.style;
        assert_eq!((style.width, style.height, style.corner_radius), (Some(size), Some(size), 0.0));
        assert!(style.hit_test_transparent);
    }
    editor.button(&hover, ElementState::Pressed);
    let selected = editor.scene();
    assert!(selected.iter().any(|(_, n)| n.name == "scene_view::polygon_selection_ring" && n.style.width == Some(14.0) && n.style.border_width == 1.0));
    assert!(selected.iter().any(|(_, n)| n.name == "scene_view::polygon_selection_inner" && n.style.width == Some(10.0)));
}

#[test]
fn polygon_vertices_canceled_capture_ignores_late_release_across_session_hooks() {
    for case in 0..8 {
        let mut editor = Editor::new(&U);
        let tree = editor.scene();
        let before = editor.history();
        editor.begin(&tree, HandleId::Vertex(5));
        editor.motion(&tree, editor.world_point([1., 1.5]));
        match case {
            0 => editor.key(KeyCode::Escape),
            1 => editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app),
            2 => editor.input.handle_window_cursor_left(&mut editor.state, &mut editor.app),
            3 => editor.state.select_entity(None, &editor.app),
            4 => editor.app.world.get_mut::<Collider2D>(editor.entity).unwrap().density = 2.0,
            5 => { assert!(editor.state.undo(&mut editor.app).is_none()); }
            6 => { assert!(editor.state.redo(&mut editor.app).is_none()); }
            _ => editor.state.reset_scene_editor_state(&mut editor.app),
        }
        editor.motion(&tree, editor.world_point([1., 1.7]));
        editor.button(&tree, ElementState::Released);
        assert!(editor.state.polygon_vertices.draft.is_none(), "case {case}");
        assert_eq!(editor.points(), U, "case {case}");
        assert_eq!(editor.history(), before, "case {case}");
        if case == 4 { assert_eq!(editor.app.world.get::<Collider2D>(editor.entity).unwrap().density, 2.0); }
    }
}

#[test]
fn polygon_vertices_play_and_pause_hide_author_handles_and_restore_history() {
    let mut editor = Editor::new(&U);
    let tree = editor.scene();
    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([1., 1.2]));
    editor.button(&tree, ElementState::Released);
    let saved = editor.points().to_vec();
    let before = editor.history();
    assert_eq!(before, (1, 0, true));
    editor.begin(&tree, HandleId::Vertex(5));
    editor.motion(&tree, editor.world_point([1., 1.5]));
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert_eq!(editor.status().locked, Some("Locked · Play"));
    assert!(!editor.status().active && !editor.status().can_toggle);
    assert!(snapshot(&editor.state, &editor.app, VIEW).is_none());
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.points(), saved);
    editor.state.is_paused = true;
    assert_eq!(editor.status().locked, Some("Locked · Paused"));
    editor.state.exit_play_mode(&mut editor.app);
    editor.entity = editor.state.selected.unwrap();
    assert_eq!(editor.points(), saved);
    assert_eq!(editor.history(), before);
    assert!(!editor.status().active && editor.status().can_toggle);
}
