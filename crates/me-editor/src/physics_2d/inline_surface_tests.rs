use super::*;
use crate::state::EditorState;
use me_ecs::LocalTransform;
use me_physics::Collider2D;
use me_scene::TransactionLog;
use me_ui::UiTree;

#[test]
fn collider_surface_fields_commit_and_undo_inline_values() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((LocalTransform::IDENTITY, Collider2D::default())).id();
    state.select_entity(Some(owner), &app);
    state.canvas_fields_folded.insert("P2FoldSurface".into());
    let inspector = |app: &me_app::App| {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, app, &state, 360.0, 600.0);
        tree.set_root(root);
        tree.compute_layout(360.0, 600.0);
        tree
    };
    let fixed = inspector(&app);
    assert!(fixed.iter().any(|(_, node)| node.name == "P2Readonly::P2_Density_0"));
    app.world.entity_mut(owner).insert(me_physics::RigidBody2D::default());
    let tree = inspector(&app);
    for id in ["CanvasEdit_P2_Friction_0", "CanvasEdit_P2_Restitution_0", "CanvasEdit_P2_Density_0"] {
        assert!(tree.iter().any(|(_, node)| node.name == id), "missing inline Surface field {id}");
    }
    let before = app.world.resource::<TransactionLog>().undo_len();
    assert!(begin_field("CanvasEdit_P2_Friction_0", &mut state, &app));
    state.numeric_draft = "0.75".into();
    assert!(commit_field(&mut state, &mut app, true));
    assert_eq!(app.world.get::<Collider2D>(owner).unwrap().friction, 0.75);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<Collider2D>(owner).unwrap().friction, 0.5);
}
