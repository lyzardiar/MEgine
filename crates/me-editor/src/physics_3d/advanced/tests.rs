use super::*;
use super::super::{command, commit_field, projection, verification::{layout_at, visible_hit}};
use crate::{control_actions::handle_unity_command, selection::Selection, state::OpenMenu, workspace::find_rect};
use me_base::Vec3;
use me_ecs::{LocalTransform, spatial_bvh::Ray3};
use me_physics::{BodyKind, CharacterController3D, Collider3D, ColliderGeometry3D, RigidBody3D};
use me_scene::{SceneName, TransactionLog};
use me_render::ColliderOutlineShape3D;

fn spawn(app: &mut App, name: &str, kind: BodyKind, x: f32) -> Entity {
    app.world.spawn((SceneName(name.into()), LocalTransform { translation: [x, 0.0, 0.0], ..LocalTransform::IDENTITY },
        RigidBody3D { kind, ..Default::default() }, Collider3D::default())).id()
}

fn undo_len(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn use_shape(state: &mut EditorState, app: &mut App, shape: &str) {
    assert!(handle_unity_command("ColShapePickBtn", state, app, None));
    assert_eq!(state.open_menu, OpenMenu::ColliderShapePick);
    assert!(handle_unity_command(shape, state, app, None));
}

fn edit(state: &mut EditorState, app: &mut App, id: &str, value: &str) {
    assert!(command(id, state, app));
    assert_eq!(state.numeric_field.as_deref(), Some(id));
    state.numeric_draft = value.into();
    assert!(commit_field(state, app, true));
}

#[test]
fn physics_3d_advanced_controller_selection_and_history() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let a = spawn(&mut app, "Walker A", BodyKind::KinematicPosition, 0.0);
    let b = spawn(&mut app, "Walker B", BodyKind::KinematicPosition, 2.0);
    let blocked = spawn(&mut app, "Dynamic", BodyKind::Dynamic, 4.0);
    state.select_entities(Selection::group(vec![a, blocked]), &app);
    state.open_menu = OpenMenu::Component;
    assert!(handle_unity_command(ADD, &mut state, &mut app, None));
    assert_eq!(undo_len(&app), 0);
    assert!(app.world.get::<CharacterController3D>(a).is_none());

    state.close_menus();
    state.select_entities(Selection::group(vec![a, b]), &app);
    state.open_menu = OpenMenu::Component;
    assert!(handle_unity_command(ADD, &mut state, &mut app, None));
    assert_eq!(undo_len(&app), 1);
    for entity in [a, b] { assert_eq!(app.world.get::<CharacterController3D>(entity), Some(&CharacterController3D::default())); }
    state.close_menus();
    use_shape(&mut state, &mut app, "ColShape_Compound");
    assert_eq!(undo_len(&app), 1);
    app.world.get_mut::<CharacterController3D>(b).unwrap().up = [0.0, 0.5, 1.0];
    edit(&mut state, &mut app, "Input_P3Controller_up_X", "2");
    for (entity, y, z) in [(a, 1.0, 0.0), (b, 0.5, 1.0)] {
        assert_eq!(app.world.get::<CharacterController3D>(entity).unwrap().up, [2.0, y, z]);
    }
    assert_eq!(undo_len(&app), 2);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<CharacterController3D>(b).unwrap().up, [0.0, 0.5, 1.0]);
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<CharacterController3D>(b).unwrap().up, [2.0, 0.5, 1.0]);

    state.locked_entities.insert(b.to_bits());
    assert!(command("Toggle_P3Controller_enabled", &mut state, &mut app));
    assert!(command("Input_P3Controller_up_X", &mut state, &mut app));
    assert!(state.numeric_field.is_none());
    assert!(app.world.get::<CharacterController3D>(a).unwrap().enabled);
    assert_eq!(undo_len(&app), 2);
}

#[test]
fn physics_3d_advanced_shape_transactions_and_projection() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.show_gizmos = true;
    let a = spawn(&mut app, "Compound", BodyKind::Fixed, 0.0);
    let b = spawn(&mut app, "Hull", BodyKind::Fixed, 2.0);
    let dynamic = spawn(&mut app, "Dynamic", BodyKind::Dynamic, -2.0);
    state.select_entity(Some(dynamic), &app);
    use_shape(&mut state, &mut app, "ColShape_TriMesh");
    assert!(app.world.get::<ColliderGeometry3D>(dynamic).is_none());
    assert_eq!(undo_len(&app), 0);

    state.select_entity(Some(a), &app);
    use_shape(&mut state, &mut app, "ColShape_Compound");
    edit(&mut state, &mut app, "Input_P3Geometry_Translation_0_X", "1.25");
    let collider = app.world.get::<ColliderGeometry3D>(a).unwrap().clone();
    assert!(matches!(&collider, ColliderGeometry3D::Compound { parts } if parts[0].translation == [1.25, 0.0, 0.0]));
    assert_eq!(undo_len(&app), 2);
    edit(&mut state, &mut app, "Input_P3Geometry_Extents_0_X", "-2");
    assert!(state.physics_3d_ui.advanced_draft.as_ref().is_some_and(|draft| draft.error));
    assert_eq!(app.world.get::<ColliderGeometry3D>(a), Some(&collider));
    assert!(cancel(&mut state));

    let outlines = projection::scene_outlines(&app, &state);
    assert!(outlines.iter().any(|outline| outline.selected && matches!(outline.shape, ColliderOutlineShape3D::Segment { .. })));
    let ray = Ray3 { origin: Vec3::new(1.25, 0.0, 3.0), direction: Vec3::NEG_Z };
    assert_eq!(projection::pick_geometry(&app, &state, ray, 10.0).map(|hit| hit.entity), Some(a));
    assert!(projection::pick_geometry(&app, &state, ray, 1.0).is_none());
    state.hidden_entities.insert(a.to_bits());
    assert!(projection::pick_geometry(&app, &state, ray, 10.0).is_none());
    state.hidden_entities.clear();

    state.select_entity(Some(b), &app);
    use_shape(&mut state, &mut app, "ColShape_ConvexHull");
    state.select_entities(Selection::group(vec![a, b]), &app);
    assert!(command("Input_P3Geometry_Translation_0_X", &mut state, &mut app));
    assert!(state.numeric_field.is_none());
    use_shape(&mut state, &mut app, "ColShape_TriMesh");
    assert_eq!(undo_len(&app), 4);
    for entity in [a, b] { assert!(matches!(app.world.get::<ColliderGeometry3D>(entity), Some(ColliderGeometry3D::TriMesh { .. }))); }
    edit(&mut state, &mut app, "Input_P3Geometry_Triangle_0_Z", "99");
    assert_eq!(undo_len(&app), 4);
    assert!(cancel(&mut state));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<ColliderGeometry3D>(a), Some(&collider));
    assert!(matches!(app.world.get::<ColliderGeometry3D>(b), Some(ColliderGeometry3D::ConvexHull { .. })));
    state.redo(&mut app).unwrap();
    use_shape(&mut state, &mut app, "ColShape_Sphere");
    assert!([a, b].iter().all(|&entity| app.world.get::<ColliderGeometry3D>(entity).is_none()));
}

#[test]
fn physics_3d_advanced_native_controls_at_both_widths() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let a = spawn(&mut app, "Walker", BodyKind::KinematicPosition, 0.0);
    app.world.entity_mut(a).insert(CharacterController3D::default());
    state.select_entity(Some(a), &app);
    state.focus_panel = FocusPanel::Inspector;
    use_shape(&mut state, &mut app, "ColShape_ConvexHull");
    state.fold_rigidbody = true;
    for width in [200.0, 368.0] {
        for (id, narrow, wide) in [
            ("ColShapePickBtn", 150.0, 140.0),
            ("Input_P3Geometry_Point_0_X", 150.0, 80.0),
            ("Input_P3Controller_up_Z", 150.0, 80.0),
            ("Toggle_P3Controller_slide", 12.0, 12.0),
        ] {
            state.insp_scroll = 0.0;
            let tree = layout_at(&app, &state, false, width);
            let bounds = find_rect(&tree, "InspectorBody").unwrap();
            let control = find_rect(&tree, id).unwrap_or_else(|| panic!("{id} is missing at {width}px"));
            state.insp_scroll = (control.y - bounds.y - bounds.height * 0.5).max(0.0);
            let tree = layout_at(&app, &state, false, width);
            visible_hit(&tree, bounds, id, if width < 240.0 { narrow } else { wide }).unwrap();
        }
    }
}

#[test]
fn physics_3d_compound_quaternion_axes_fit_at_both_widths() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let entity = spawn(&mut app, "Compound", BodyKind::Fixed, 0.0);
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Inspector;
    use_shape(&mut state, &mut app, "ColShape_Compound");
    state.fold_rigidbody = true;

    for (width, min_hit_width) in [(200.0, 150.0), (368.0, 74.0)] {
        state.insp_scroll = 0.0;
        let tree = layout_at(&app, &state, false, width);
        let bounds = find_rect(&tree, "InspectorBody").unwrap();
        let w = find_rect(&tree, "Input_P3Geometry_Rotation_0_W").unwrap();
        state.insp_scroll = (w.y - bounds.y - bounds.height * 0.5).max(0.0);
        let tree = layout_at(&app, &state, false, width);
        let bounds = find_rect(&tree, "InspectorBody").unwrap();
        let mut previous: Option<me_ui::UiRect> = None;
        for (axis, expected) in [("X", "0"), ("Y", "0"), ("Z", "0"), ("W", "1")] {
            let id = format!("Input_P3Geometry_Rotation_0_{axis}");
            let field = visible_hit(&tree, bounds, &id, min_hit_width).unwrap();
            if let Some(previous) = previous {
                if width < 240.0 { assert!(previous.y + previous.height <= field.y + 0.01); }
                else { assert!(previous.x + previous.width <= field.x + 0.01); }
            }
            previous = Some(field);

            let mut right = field.x;
            for (suffix, expected) in [("axis", axis), ("value", expected)] {
                let name = format!("{id}::{suffix}");
                let (_, label) = tree.iter().find(|(_, node)| node.name == name).unwrap();
                let WidgetKind::Label { text, font_size } = &label.kind else { panic!("{name} is not a label") };
                let rect = label.computed_rect;
                assert_eq!(text, expected);
                assert!(rect.width >= kit::measure(text, *font_size, label.style.font), "{name} clips at {width}px: {rect:?}");
                assert!(rect.x + 0.01 >= right && rect.x + rect.width <= field.x + field.width + 0.01, "{name} overlaps at {width}px: {rect:?}");
                right = rect.x + rect.width;
            }
        }
    }
}
