//! Static checks for the native Inspector layout and editor pointer transaction path.

use super::{begin_field, begin_one_way_drag, cancel_one_way_for_play, commit_field, finish_one_way_drag, handle_command, navigate_focus, register_focus};
use crate::state::{EditorState, FocusPanel};
use crate::workspace::find_rect;
use me_ecs::LocalTransform;
use me_physics::{Collider2D, OneWayPlatform2D};
use me_scene::TransactionLog;
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

#[test]
fn one_way_inspector_uses_narrow_rows_and_scrolls_to_keyboard_focus() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.focus_panel = FocusPanel::Inspector;
    let entity = app.world.spawn((LocalTransform::default(), OneWayPlatform2D::default(), Collider2D { is_sensor: true, ..Default::default() })).id();
    state.select_entity(Some(entity), &app);
    for width in [200.0, 220.0, 259.0, 260.0, 299.0, 300.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(180.0), clip_children: true, ..Default::default() });
        tree.set_root(root);
        let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), absolute_pos: Some([0.0, 0.0]), ..Default::default() });
        tree.add_child(root, content);
        super::build_inspector(&mut tree, &app, &state, content, entity, width);
        tree.compute_layout(width, 180.0);
        let rect = |id| find_rect(&tree, id).unwrap_or_else(|| panic!("Missing {id} at {width} px"));
        let (x, y) = (rect("CanvasEdit_P2_OneWayUp_0"), rect("CanvasEdit_P2_OneWayUp_1"));
        let (arc, number) = (rect("Slider_P2OneWayArc"), rect("CanvasEdit_P2_OneWayArc_0"));
        let (up, down, left, right) = (rect("P2OneWayPreset_Up"), rect("P2OneWayPreset_Down"), rect("P2OneWayPreset_Left"), rect("P2OneWayPreset_Right"));
        let fix = rect("P2OneWayConvertSolidBtn");
        for r in [x, y, arc, number, up, down, left, right, fix] {
            assert!(r.x >= 0.0 && r.x + r.width <= width && r.width > 0.0, "{width} px: {r:?}");
        }
        assert_eq!(y.y > x.y, width < 220.0);
        assert_eq!(number.y > arc.y, width < 260.0);
        assert_eq!(left.y > up.y, width < 260.0);
        for r in [up, down, left, right] {
            assert!(r.height >= 22.0 && (width >= 260.0 || r.width >= 84.0), "{width} px: {r:?}");
        }
        assert_eq!(fix.height, 24.0);
        assert!(rect("P2FoldCollider").y < rect("P2FoldOneWay").y);
        assert!(tree.iter().any(|(_, node)| node.name == "P2OneWayPreset_Up::lbl"));
        if width == 200.0 {
            register_focus(&mut tree, &app, &state);
            state.physics_ui.keyboard_target = Some("P2OneWayMenu".into());
            assert!(navigate_focus(KeyCode::Tab, false, &mut state, &mut app));
            assert_eq!(state.physics_ui.keyboard_target.as_deref(), Some("P2OneWayConvertSolidBtn"));
            assert!(state.insp_scroll > 0.0);
        }
    }
}

#[test]
fn one_way_fields_only_commit_valid_changes_and_cancel_live_drags() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = app.world.spawn(LocalTransform::default()).id();
    state.select_entity(Some(entity), &app);
    let undo_len = |app: &me_app::App| app.world.resource::<TransactionLog>().undo_len();
    let get = |app: &me_app::App| *app.world.get::<OneWayPlatform2D>(entity).unwrap();
    assert!(handle_command("P2Add_OneWayPlatform2D", &mut state, &mut app));
    assert!(handle_command("P2Add_OneWayPlatform2D", &mut state, &mut app));
    assert!(handle_command("P2OneWayPreset_Up", &mut state, &mut app));
    assert_eq!(undo_len(&app), 1);
    assert!(handle_command("P2OneWayAddBoxColBtn", &mut state, &mut app));
    assert!(handle_command("P2OneWayAddBoxColBtn", &mut state, &mut app));
    assert_eq!(app.world.get::<Collider2D>(entity), Some(&Collider2D::default()));
    assert_eq!(undo_len(&app), 2);

    assert!(begin_field("CanvasEdit_P2_OneWayUp_0", &mut state, &app));
    state.numeric_draft = "3".into();
    assert!(begin_field("CanvasEdit_P2_OneWayUp_1", &mut state, &app));
    state.numeric_draft = "4".into();
    assert!(commit_field(&mut state, &mut app, true));
    assert_eq!(get(&app).local_up, [0.6, 0.8]);
    assert_eq!(undo_len(&app), 3);

    assert!(begin_field("CanvasEdit_P2_OneWayUp_0", &mut state, &app));
    state.numeric_draft = "0".into();
    assert!(begin_field("CanvasEdit_P2_OneWayUp_1", &mut state, &app));
    state.numeric_draft = "0".into();
    assert!(commit_field(&mut state, &mut app, true));
    assert_eq!(state.physics_ui.draft.as_ref().unwrap().error, Some((1, "Local Up cannot be zero")));
    cancel_one_way_for_play(&mut state, &mut app);
    assert!(state.physics_ui.draft.is_none());

    let rect = UiRect { x: 0.0, y: 0.0, width: 179.0, height: 24.0 };
    state.scene_dirty = false;
    let drag = begin_one_way_drag("Slider_P2OneWayArc", rect, 119.0, &mut state, &mut app).unwrap();
    drag.update(89.0, &state, &mut app);
    assert_eq!(get(&app).surface_arc_deg, 90.0);
    cancel_one_way_for_play(&mut state, &mut app);
    assert_eq!(get(&app).surface_arc_deg, 120.0);
    assert_eq!(undo_len(&app), 3);
    assert!(!state.scene_dirty);

    let drag = begin_one_way_drag("Slider_P2OneWayArc", rect, 119.0, &mut state, &mut app).unwrap();
    drag.update(89.0, &state, &mut app);
    assert!(finish_one_way_drag(&mut state, &mut app, true));
    assert_eq!(undo_len(&app), 4);
    assert_eq!(get(&app).surface_arc_deg, 90.0);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(get(&app).surface_arc_deg, 120.0);

    let before_create = undo_len(&app);
    assert!(handle_command("Menu_Create2DOneWayPlatform", &mut state, &mut app));
    let created = state.selected.unwrap();
    assert_ne!(created, entity);
    assert!(state.scene_is_2d);
    assert_eq!(app.world.get::<LocalTransform>(created).unwrap().scale, [4.0, 0.4, 1.0]);
    assert_eq!(app.world.get::<me_physics::RigidBody2D>(created).unwrap().kind, me_physics::BodyKind::Fixed);
    assert_eq!(*app.world.get::<OneWayPlatform2D>(created).unwrap(), OneWayPlatform2D::default());
    assert_eq!(app.world.get::<Collider2D>(created).unwrap().friction, 0.8);
    assert_eq!(undo_len(&app), before_create + 1);
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get_entity(created).is_err());
}


#[test]
fn one_way_scene_segments_keep_pixel_dimensions_and_style() {
    use me_base::{Mat4, Vec2};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = true;
    state.show_gizmos = true;
    let entity = app.world.spawn((Collider2D::default(), OneWayPlatform2D::default())).id();
    state.selected = Some(entity);
    let segments = |app: &mut me_app::App, state: &EditorState| super::one_way_segments(app, state, Vec2::new(200.0, 100.0), Mat4::IDENTITY);
    let solid = segments(&mut app, &state);
    assert_eq!(solid.len(), 22);
    assert!(solid.iter().all(|s| s.entity == entity && !s.dashed));
    assert_eq!(solid[0].start.distance(solid[0].end), 16.0);
    assert_eq!(solid[1].end - solid[1].start, Vec2::new(0.0, -36.0));
    assert_eq!(solid[1].width, 2.0);
    assert!((solid[2].start.distance(solid[2].end) - 7.0).abs() < 1e-4);
    assert!((solid[4].start.distance(solid[4].end) - 26.0).abs() < 1e-4);

    app.world.get_mut::<Collider2D>(entity).unwrap().is_sensor = true;
    assert!(segments(&mut app, &state).iter().all(|s| s.dashed && s.color == crate::theme_ext::pk::WARN));
    app.world.get_mut::<OneWayPlatform2D>(entity).unwrap().enabled = false;
    assert!(segments(&mut app, &state).iter().all(|s| s.dashed && s.color == crate::theme_ext::pk::MUTED));
    state.selected = None;
    assert!(segments(&mut app, &state).is_empty());
    state.selected = Some(entity);
    state.scene_is_2d = false;
    assert!(segments(&mut app, &state).is_empty());
}
