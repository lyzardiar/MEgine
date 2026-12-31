use super::*;
use me_physics::{Collider3D, PhysicsEvents3D, PhysicsWorld3D, RigidBody3D, SceneLayer};
use me_render::{Light2D, SpriteRenderer};

#[test]
fn ragdoll_3d_editor_steps_while_paused_and_restarts_after_stop() {
    use me_anim::{Joint, JointPose, Skeleton, SkinMatrices};
    use me_base::Mat4;
    use me_physics::RagdollMode;
    use me_scene::{Ragdoll3D, RagdollRuntime3D};

    let skeleton = Skeleton { joints: vec![
        Joint { name: "pelvis".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose::default() },
        Joint { name: "spine".into(), parent: Some(0), inverse_bind_matrix: Mat4::from_translation(Vec3::NEG_Y),
            rest_pose: JointPose { translation: Vec3::Y, ..Default::default() } },
    ] };
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let authored = Ragdoll3D { start_as_ragdoll: true, ..Default::default() };
    let actor = app.world.spawn((SceneName("Ragdoll Actor".into()), LocalTransform::from_translation(Vec3::Y * 2.0),
        authored.clone(), skeleton.clone())).id();
    state.select_entity(Some(actor), &app);
    app.tick_edit_only();
    assert!(app.world.get::<RagdollRuntime3D>(actor).is_none());

    state.enter_play_mode(&mut app);
    assert!(state.is_playing);
    assert!(app.world.get::<RagdollRuntime3D>(actor).is_none());
    state.step_play_frame(&mut app);
    assert!(state.is_paused);
    let runtime = app.world.get::<RagdollRuntime3D>(actor).unwrap();
    assert_eq!((runtime.mode, runtime.body_count), (RagdollMode::Ragdoll, 2));
    let handle = runtime.handle.unwrap();
    let root_pose = |app: &App| app.world.get::<SkinMatrices>(actor).unwrap().model_space[0];
    let paused_pose = root_pose(&app);
    app.tick_edit_only();
    assert_eq!(root_pose(&app), paused_pose);

    state.exit_play_mode(&mut app);
    let restored = state.selected.expect("Stop restored the selected ragdoll actor");
    assert_eq!(app.world.get::<Ragdoll3D>(restored), Some(&authored));
    assert!(app.world.get::<RagdollRuntime3D>(restored).is_none());
    assert!(app.world.resource::<PhysicsWorld3D>().ragdoll_definition(handle).is_none());

    // The test skeleton is runtime data. Production scenes reassemble it from the model.
    app.world.entity_mut(restored).insert(skeleton);
    state.enter_play_mode(&mut app);
    state.step_play_frame(&mut app);
    let runtime = app.world.get::<RagdollRuntime3D>(restored).unwrap();
    assert_eq!((runtime.mode, runtime.body_count), (RagdollMode::Ragdoll, 2));
}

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

#[test]
fn physics_material_3d_binding_drives_rapier_and_restores_inline_surface() {
    use crate::inspector_components::physics_3d::{self, material};
    use me_physics::ColliderMaterial3D;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/E24").join(format!("material-{}", std::process::id()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let path = root.join("assets/Ice.physmat.ron");
    let scene = root.join("assets/Test.mscene.ron");
    let binary = root.join("assets/Test.mscene.bin");
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.project_root = root.clone();
    state.assets_root = root.join("assets");
    state.current_dir = state.assets_root.clone();
    let inline = Collider3D { friction: 0.25, restitution: 0.15, density: 1.25, ..Default::default() };
    let first = app.world.spawn((SceneName("Ice floor".into()), inline)).id();
    let second = app.world.spawn((SceneName("Ice ball".into()), RigidBody3D::default(), inline)).id();
    state.select_entity(Some(first), &app);
    state.fold_collider = false;
    state.canvas_fields_folded.insert("Fold_Phys3dSurface");
    let tree = physics_3d::verification::layout(&app, &state, false);
    let bounds = crate::workspace::find_rect(&tree, "InspectorBody").unwrap();
    let picker = crate::workspace::find_rect(&tree, material::PICK).unwrap();
    state.insp_scroll = (picker.y - bounds.y - bounds.height * 0.5).max(0.0);
    let tree = physics_3d::verification::layout(&app, &state, false);
    physics_3d::verification::visible_hit(&tree, bounds, material::PICK, 140.0).unwrap();

    assert!(me_scene::physics_material_3d::load(&root, "../Ice.physmat.ron").is_err());
    std::fs::write(&path, "(dynamic_friction: -1.0, static_friction: 0.4, bounciness: 1.2)").unwrap();
    state.scene_dirty = false;
    assert!(material::drop_asset(&mut state, &mut app, material::PICK, &path));
    assert!(app.world.get::<ColliderMaterial3D>(first).is_none() && !state.scene_dirty);
    std::fs::write(&path, "(dynamic_friction: 0.01, static_friction: 0.4, bounciness: 0.9)").unwrap();
    assert!(material::drop_asset(&mut state, &mut app, material::PICK, &path));
    assert!(state.scene_dirty);
    let binding = app.world.get::<ColliderMaterial3D>(first).unwrap().clone();
    assert_eq!(binding.path, "assets/Ice.physmat.ron");
    assert_eq!(binding.effective().unwrap().dynamic_friction, 0.01);
    assert_eq!(app.world.get::<Collider3D>(first), Some(&inline));
    state.select_entity(Some(second), &app);
    state.refresh_assets();
    let index = state.asset_index.iter().position(|item| item.path == path).unwrap();
    assert!(physics_3d::command(material::PICK, &mut state, &mut app));
    let choice = format!("Btn_Col3dMaterialSet_{}_{index}", state.asset_index_revision);
    let tree = physics_3d::verification::layout(&app, &state, false);
    assert!(crate::workspace::find_rect(&tree, &choice).is_some());
    assert!(physics_3d::command(&choice, &mut state, &mut app));
    assert_eq!(app.world.get::<ColliderMaterial3D>(second), Some(&binding));

    let document = capture_scene_document(&mut app.world, "Ice");
    me_scene::save_scene_ron(&scene, &document).unwrap();
    let loaded = me_scene::load_scene_ron(&scene).unwrap();
    assert_eq!(loaded.entities.iter().filter(|e| e.collider_material_3d.as_ref() == Some(&binding)).count(), 2);
    me_scene::save_scene_bin(&binary, &loaded).unwrap();
    let cooked = me_scene::load_scene_bin(&binary).unwrap();
    let mut restored = me_ecs::World::new();
    restore_scene_snapshot(&mut restored, &cooked);
    assert_eq!(restored.query::<&ColliderMaterial3D>().iter(&restored).filter(|m| **m == binding).count(), 2);

    // Both references must observe the source edit before the very first simulation step.
    std::fs::write(&path, "(dynamic_friction: 0.03, static_friction: 0.7, bounciness: 0.85)").unwrap();
    state.enter_play_mode(&mut app);
    assert!(physics_3d::command("Btn_Col3dMaterialClear", &mut state, &mut app));
    for entity in [first, second] {
        let physics = app.world.resource::<PhysicsWorld3D>();
        let actual = &physics.collider_set[physics.collider_handle(entity).unwrap()];
        assert_eq!((actual.friction(), actual.restitution()), (0.03, 0.85));
        assert_eq!(app.world.get::<Collider3D>(entity), Some(&inline));
        assert!(app.world.get::<ColliderMaterial3D>(entity).is_some());
    }
    state.exit_play_mode(&mut app);
    let selected = state.selected.unwrap();
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_none());
    assert!(state.redo(&mut app).is_some());
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_some());
    assert!(physics_3d::command("Btn_Col3dMaterialClear", &mut state, &mut app));
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_none());
    assert!(state.undo(&mut app).is_some());
    state.context_comp = Some(crate::state::CompKind::Collider);
    assert!(physics_3d::command("CompCtx_Reset", &mut state, &mut app));
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_none());
    assert_eq!(app.world.get::<Collider3D>(selected), Some(&Collider3D::default()));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<Collider3D>(selected), Some(&inline));
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_some());
    state.context_comp = Some(crate::state::CompKind::Collider);
    assert!(physics_3d::command("CompCtx_Remove", &mut state, &mut app));
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_none());
    assert!(state.undo(&mut app).is_some());
    assert!(app.world.get::<ColliderMaterial3D>(selected).is_some());
    std::fs::remove_file(&path).unwrap();
    state.enter_play_mode(&mut app);
    let physics = app.world.resource::<PhysicsWorld3D>();
    let actual = &physics.collider_set[physics.collider_handle(selected).unwrap()];
    assert_eq!((actual.friction(), actual.restitution()), (inline.friction, inline.restitution));
    assert_eq!(app.world.get::<ColliderMaterial3D>(selected).unwrap().resolved, None);
    state.exit_play_mode(&mut app);
    for file in [&scene, &binary] { std::fs::remove_file(file).unwrap(); }
}
