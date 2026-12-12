use super::*;
use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
use me_render::{CameraFollow2D, CameraProjection, CameraStack2D, ExtractedScene};
use me_scene::TransactionLog;

fn fixture() -> (EditorState, App, Entity) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), me_project::asset_mount(&root));
    let mut app = crate::build_editor_shell_app(true);
    let camera = Camera3D { active: true, projection: CameraProjection::Orthographic, orthographic_size: 3.0, ..Default::default() };
    let owner = app.world.spawn((SceneRecordId(1), LocalTransform::IDENTITY, WorldTransform::IDENTITY, camera)).id();
    state.select_entity(Some(owner), &app);
    state.virtual_camera.owner = Some(owner);
    (state, app, owner)
}

fn button(state: &EditorState, app: &App, owner: Entity, name: &str) -> bool {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorTest", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
    build(&mut tree, app, state, root, owner, 200.0);
    let id = format!("{PREFIX}{name}");
    tree.iter().any(|(_, node)| node.name == id && matches!(node.kind, WidgetKind::Button { .. }))
}

fn active_camera(app: &mut App) -> Option<Entity> {
    app.tick_edit_only();
    app.world.resource::<ExtractedScene>().active_camera
}

#[test]
fn sole_screen_camera_keeps_its_output_and_rig_has_independent_history() {
    let (mut state, mut app, owner) = fixture();
    assert_eq!(active_camera(&mut app), Some(owner));
    assert!(!button(&state, &app, owner, "AddCamera"));
    activate(&mut state, &mut app, owner, "AddCamera", 0.0);
    assert!(app.world.get::<VirtualCamera2D>(owner).is_none());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);

    app.world.entity_mut(owner).insert(CameraStack2D::default());
    assert!(button(&state, &app, owner, "AddRig"));
    activate(&mut state, &mut app, owner, "AddRig", 0.0);
    let rig = *app.world.get::<VirtualCameraRig2D>(owner).unwrap();
    assert_eq!(active_camera(&mut app), Some(owner));
    assert_eq!(camera::main_base(&app.world), Some(owner));
    activate(&mut state, &mut app, owner, "RigEnabled", 0.0);
    assert!(!app.world.get::<VirtualCameraRig2D>(owner).unwrap().enabled);
    assert_eq!(camera::main_base(&app.world), Some(owner));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<VirtualCameraRig2D>(owner), Some(&rig));

    assert!(button(&state, &app, owner, "RemoveRig"));
    state.locked_entities.insert(owner.to_bits());
    assert!(!button(&state, &app, owner, "RemoveRig"));
    activate(&mut state, &mut app, owner, "RemoveRig", 0.0);
    assert_eq!(app.world.get::<VirtualCameraRig2D>(owner), Some(&rig));
    state.locked_entities.clear();
    activate(&mut state, &mut app, owner, "RemoveRig", 0.0);
    assert!(app.world.get::<VirtualCameraRig2D>(owner).is_none());
    assert!(app.world.get::<CameraStack2D>(owner).is_some());
    assert_eq!(active_camera(&mut app), Some(owner));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<VirtualCameraRig2D>(owner), Some(&rig));
    state.redo(&mut app).unwrap();
    assert!(app.world.get::<VirtualCameraRig2D>(owner).is_none());
}

#[test]
fn legacy_mixed_camera_recovers_on_disable_or_remove_without_losing_follow() {
    let (mut state, mut app, owner) = fixture();
    let legacy = VirtualCamera2D { priority: 8, orthographic_size: 14.0, ..Default::default() };
    app.world.entity_mut(owner).insert((legacy, CameraFollow2D::default(), CameraStack2D::default()));
    assert_eq!(active_camera(&mut app), None);
    assert_eq!(camera::main_base(&app.world), None);
    assert!(button(&state, &app, owner, "RemoveCamera"));
    activate(&mut state, &mut app, owner, "CameraEnabled", 0.0);
    assert!(!app.world.get::<VirtualCamera2D>(owner).unwrap().enabled);
    assert_eq!(active_camera(&mut app), Some(owner));
    assert_eq!(camera::main_base(&app.world), Some(owner));
    state.undo(&mut app).unwrap();
    assert_eq!(active_camera(&mut app), None);
    activate(&mut state, &mut app, owner, "RemoveCamera", 0.0);
    assert!(app.world.get::<VirtualCamera2D>(owner).is_none());
    assert!(app.world.get::<CameraFollow2D>(owner).is_some());
    assert_eq!(active_camera(&mut app), Some(owner));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<VirtualCamera2D>(owner), Some(&legacy));
    state.redo(&mut app).unwrap();
    assert_eq!(active_camera(&mut app), Some(owner));
}
