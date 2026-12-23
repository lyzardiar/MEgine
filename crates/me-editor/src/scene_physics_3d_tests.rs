use super::*;
use me_physics::{Collider3D, PhysicsEvents3D, PhysicsWorld3D, RigidBody3D, SceneLayer};
use me_render::{Light2D, SpriteRenderer};

#[test]
fn physics_3d_editor_play_stop_restores_authorship_and_undo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let local = LocalTransform::from_translation(Vec3::new(0.0, 2.0, 0.0));
    let sprite = SpriteRenderer { normal_scale: 1.75, ..Default::default() };
    let light = Light2D { height: 2.5, ..Default::default() };
    let actor = app.world.spawn((SceneName("3D Actor".into()), local, sprite.clone(), light.clone())).id();
    let sensor = app.world.spawn((SceneName("3D Sensor".into()), local, SceneLayer(31), Collider3D { is_sensor: true, ..Default::default() })).id();
    let body = RigidBody3D { linear_velocity: [0.0, 0.25, 0.0], ..Default::default() };
    let collider = Collider3D { collision_mask: 1 << 31, ..Default::default() };
    let gravity = PhysicsSettings3D { gravity: [0.5, -3.0, 1.0] };
    let bits = actor.to_bits();
    state.select_entity(Some(actor), &app);
    state.commit_tx(&mut app, TransactionBatch { label: "Author 3D physics".into(), ops: vec![
        SceneOp::SetRigidBody3D { entity_bits: bits, body: Some(body) },
        SceneOp::SetCollider3D { entity_bits: bits, collider: Some(collider) },
        SceneOp::SetSceneLayer { entity_bits: bits, layer: 31 },
        SceneOp::SetPhysicsSettings3D(gravity),
    ] }).unwrap();
    state.scene_dirty = false;

    state.enter_play_mode(&mut app);
    let physics = app.world.resource::<PhysicsWorld3D>();
    assert!(physics.body_handle(actor).is_some() && physics.collider_handle(sensor).is_some());
    let hit = physics.raycast(Vec3::new(0.0, 4.0, 0.0), Vec3::NEG_Y, 10.0).unwrap();
    assert_eq!(hit.entity, Some(actor));
    assert_eq!(app.world.resource::<Time>().frame_count, 0);
    assert!(app.world.resource::<PhysicsEvents3D>().ordered.is_empty());

    state.step_play_frame(&mut app);
    assert!(!app.world.resource::<PhysicsEvents3D>().ordered.is_empty());
    app.world.get_mut::<SpriteRenderer>(actor).unwrap().normal_scale = 0.25;
    app.world.get_mut::<Light2D>(actor).unwrap().height = 0.5;
    assert!(app.world.despawn(actor));
    assert!(app.world.despawn(sensor));
    me_physics::set_physics_settings_3d(&mut app.world, PhysicsSettings3D { gravity: [5.0; 3] });
    state.exit_play_mode(&mut app);

    let restored = state.selected.expect("Stop restored the selected scene object");
    assert_eq!(app.world.get::<LocalTransform>(restored), Some(&local));
    assert_eq!(app.world.get::<RigidBody3D>(restored), Some(&body));
    assert_eq!(app.world.get::<Collider3D>(restored), Some(&collider));
    assert_eq!(app.world.get::<SpriteRenderer>(restored), Some(&sprite));
    assert_eq!(app.world.get::<Light2D>(restored), Some(&light));
    assert_eq!(app.world.get::<SceneLayer>(restored), Some(&SceneLayer(31)));
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), gravity);
    let physics = app.world.resource::<PhysicsWorld3D>();
    assert_eq!(physics.gravity, Vec3::from_array(gravity.gravity));
    assert!(physics.rigid_body_set.is_empty() && physics.collider_set.is_empty());
    assert!(app.world.resource::<PhysicsEvents3D>().ordered.is_empty());
    assert!(!state.scene_dirty);

    assert_eq!(state.undo(&mut app).as_deref(), Some("Author 3D physics"));
    assert!(app.world.get::<RigidBody3D>(restored).is_none());
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), PhysicsSettings3D::default());
    assert_eq!(state.redo(&mut app).as_deref(), Some("Author 3D physics"));
    assert_eq!(app.world.get::<Collider3D>(restored), Some(&collider));
    assert_eq!(*app.world.resource::<PhysicsSettings3D>(), gravity);
}
