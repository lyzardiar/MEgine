use super::*;
use me_audio::{AudioListener, AudioSource};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};

fn check_components(app: &App, entity: Entity, kind: &str) {
    let world = &app.world;
    assert_eq!(world.get::<me_scene::SceneTag>(entity).unwrap().0, "EditorCreated");
    match kind {
        "camera" => assert!(!world.get::<Camera3D>(entity).unwrap().active),
        "dir_light" => assert!(world.get::<DirectionalLight>(entity).is_some()),
        "audio_source" => {
            let source = world.get::<AudioSource>(entity).unwrap();
            assert_eq!(source.clip, me_audio::AudioClipRef::BuiltIn("chime".into()));
            assert!(source.clip_id.is_empty());
            assert_eq!(audio::actions::source(app, entity).unwrap().clip, audio::Clip::BuiltIn("chime"));
        }
        "audio_listener" => assert!(world.get::<AudioListener>(entity).unwrap().enabled),
        "physics_box" => {
            assert!(world.get::<RigidBody3D>(entity).is_some());
            assert!(world.get::<Collider3D>(entity).is_some());
            assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, 0);
        }
        "point_light" => assert_eq!(world.get::<PointLight>(entity).unwrap().range, 14.0),
        "spot_light" => assert!(world.get::<SpotLight>(entity).is_some()),
        "cube" => assert_eq!(world.get::<MeshRenderer>(entity).unwrap().mesh_id, 0),
        _ => unreachable!(),
    }
}

#[test]
fn gameobject_creation_replays_components_and_rebinds_later_edits() {
    for (kind, prefix, command) in [
        ("camera", "Camera", Some("CreateCameraBtn")),
        ("dir_light", "DirectionalLight", Some("CreateDirLightBtn")),
        ("audio_listener", "AudioListener", Some("CreateAudioListenerBtn")),
        ("audio_source", "AudioSource", None),
        ("physics_box", "PhysicsCube", None),
        ("point_light", "PointLight", Some("CreateLightBtn")),
        ("spot_light", "SpotLight", Some("CreateSpotLightBtn")),
        ("cube", "Cube", Some("CreateCubeBtn")),
    ] {
        let mut app = crate::build_editor_shell_app(true);
        app.world.remove_non_send::<audio::Host>();
        let mut state = EditorState::default();
        let occupied = app.world.spawn(LocalTransform::IDENTITY).id();
        let count = app.world.entities().len();
        let occupied_name = format!("{prefix}_{count}");
        app.world.entity_mut(occupied).insert(SceneName(occupied_name.clone()));
        if let Some(id) = command {
            assert!(crate::control_actions::handle_unity_command(id, &mut state, &mut app, None));
        } else {
            state.spawn_gameobject(kind, None, &mut app);
        }
        let first = state.selected.unwrap();
        let expected_name = format!("{prefix}_{}", count + 1);
        assert_eq!(app.world.get::<SceneName>(first).unwrap().0, expected_name);
        check_components(&app, first, kind);
        let pose = *app.world.get::<LocalTransform>(first).unwrap();
        capture_scene_document(&mut app.world, "Authoring");
        let stable = scene_record_id(&app.world, first).unwrap();
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        state.commit_tx(&mut app, TransactionBatch {
            label: "Rename created object".into(),
            ops: vec![SceneOp::SetName { entity_bits: first.to_bits(), name: "Renamed".into() }],
        }).unwrap();
        assert!(state.undo(&mut app).is_some());
        assert!(state.undo(&mut app).is_some());
        assert!(app.world.get_entity(first).is_err());
        assert!(state.redo(&mut app).is_some());
        let restored = app.world.query::<(Entity, &SceneName)>().iter(&app.world)
            .find(|(_, name)| name.0 == expected_name).unwrap().0;
        assert_ne!(first, restored);
        assert_eq!(scene_record_id(&app.world, restored), Some(stable));
        assert_eq!(app.world.get::<LocalTransform>(restored), Some(&pose));
        check_components(&app, restored, kind);
        assert!(state.redo(&mut app).is_some());
        assert_eq!(app.world.get::<SceneName>(restored).unwrap().0, "Renamed");
        assert_eq!(app.world.get::<SceneName>(occupied).unwrap().0, occupied_name);
    }
}
