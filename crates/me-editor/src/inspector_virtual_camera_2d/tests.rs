use super::*;
use me_ecs::{LocalTransform, SceneActive, SceneRecordId, WorldTransform};
use me_render::{CameraFollow2D, CameraProjection, CameraStack2D, ExtractedScene, RuntimeEntityBinding as Binding, VirtualCamera2D};
use me_scene::SceneName;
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

fn click_control(state: &mut EditorState, app: &mut App, owner: Entity, name: &str) {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorTest", WidgetKind::Panel, UiStyle { width: Some(320.0), ..Default::default() });
    tree.set_root(root);
    build(&mut tree, app, state, root, owner, 320.0);
    tree.compute_layout(320.0, 1600.0);
    let rect = crate::workspace::find_rect(&tree, &format!("{PREFIX}{name}")).expect("preview control");
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert!(pointer(&tree, point, winit::event::MouseButton::Left, winit::event::ElementState::Pressed, state, app));
    pointer(&tree, point, winit::event::MouseButton::Left, winit::event::ElementState::Released, state, app);
}

fn active_camera(app: &mut App) -> Option<Entity> {
    app.tick_edit_only();
    app.world.resource::<ExtractedScene>().active_camera
}

#[test]
fn first_collapse_keeps_the_rig_switch_and_tab_reaches_both_legacy_components() {
    let (mut state, mut app, owner) = fixture();
    state.focus_panel = FocusPanel::Inspector;
    app.world.entity_mut(owner).insert((CameraStack2D::default(), VirtualCameraRig2D::default(), VirtualCamera2D::default()));
    reset(&mut state);
    set_folded(&mut state, owner, true);
    assert!(!button(&state, &app, owner, "RemoveRig"));
    assert_eq!(state.virtual_camera.order.borrow().as_slice(), ["Virtual2D_Fold", "Virtual2D_RigEnabled"]);
    click_control(&mut state, &mut app, owner, "Fold");
    assert!(button(&state, &app, owner, "RemoveRig"));
    assert_eq!(focus_id(&state), Some("Virtual2D_Fold"));
    for (shift, expected) in [(false, "Virtual2D_RigEnabled"), (false, "Virtual2D_CameraEnabled"), (true, "Virtual2D_RigEnabled")] {
        assert!(key(&mut state, &mut app, Some(KeyCode::Tab), None, false, shift, false));
        assert_eq!(focus_id(&state), Some(expected));
    }
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
}

#[test]
fn sole_screen_camera_keeps_its_output_and_rig_has_independent_history() {
    let (mut state, mut app, owner) = fixture();
    state.focus_panel = FocusPanel::Inspector;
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

#[test]
fn virtual_camera_preview_uses_selected_endpoints_and_clamps_single_steps() {
    let (mut state, mut app, owner) = fixture();
    let target_a = app.world.spawn((SceneRecordId(121), SceneName("Target A".into()), SceneActive(true),
        LocalTransform::from_translation(me_base::Vec3::new(2.0, 3.0, 0.0)), WorldTransform::IDENTITY)).id();
    let target_b = app.world.spawn((SceneRecordId(122), SceneName("Target B".into()), SceneActive(true),
        LocalTransform::from_translation(me_base::Vec3::new(8.0, 9.0, 0.0)), WorldTransform::IDENTITY)).id();
    let camera_a = app.world.spawn((SceneRecordId(123), SceneName("Virtual A".into()), SceneActive(true),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY, VirtualCamera2D { priority: 1, orthographic_size: 4.0, ..Default::default() },
        CameraFollow2D { target: Binding::Entity { entity: target_a, stable_id: 121 }, offset: [1.0, 0.0], ..Default::default() })).id();
    let camera_b = app.world.spawn((SceneRecordId(124), SceneName("Virtual B".into()), SceneActive(true),
        LocalTransform::IDENTITY, WorldTransform::IDENTITY, VirtualCamera2D { priority: 2, orthographic_size: 8.0, ..Default::default() },
        CameraFollow2D { target: Binding::Entity { entity: target_b, stable_id: 122 }, offset: [0.0, -1.0], ..Default::default() })).id();
    let binding_a = Binding::Entity { entity: camera_a, stable_id: 123 };
    let binding_b = Binding::Entity { entity: camera_b, stable_id: 124 };
    app.world.entity_mut(owner).insert((CameraStack2D::default(), VirtualCameraRig2D {
        enabled: true, cameras: [binding_a, binding_b], blend_ticks: 4,
    }));

    click_control(&mut state, &mut app, owner, "Preview");
    assert_eq!(preview_view(&app, &state), Some((owner, [3.0, 3.0, 4.0])));
    click_control(&mut state, &mut app, owner, "Next");
    assert_eq!(state.virtual_camera.preview.unwrap().ticks, 1);
    assert_eq!(preview_view(&app, &state), Some((owner, [4.25, 4.25, 5.0])));

    click_control(&mut state, &mut app, owner, "Previous");
    assert_eq!(state.virtual_camera.preview.unwrap().ticks, 0);
    for _ in 0..4 { click_control(&mut state, &mut app, owner, "Next"); }
    assert_eq!(state.virtual_camera.preview.unwrap().ticks, 4);
    assert_eq!(preview_view(&app, &state), Some((owner, [8.0, 8.0, 8.0])));
    assert!(!button(&state, &app, owner, "Next"));
    activate(&mut state, &mut app, owner, "Next", 0.0);
    assert_eq!(state.virtual_camera.preview.unwrap().ticks, 4);

    state.is_playing = true;
    assert_eq!(preview_view(&app, &state), None);
    assert_eq!(app.world.get::<VirtualCameraRig2D>(owner).unwrap().blend_ticks, 4);
}
