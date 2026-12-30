use super::*;
use me_scene::TransientSceneEntity;
use me_script::model::{ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use serde_json::Value;

#[test]
fn snapshot_exposes_only_bounded_details_of_the_attached_object() {
    let mut app = App::new();
    let mut state = EditorState::default();
    state.project_root = "PRIVATE_PROJECT_ROOT".into();
    state.active_scene_path = Some("PRIVATE_SCENE_PATH".into());
    let mut slots: Vec<_> = (1..=SCRIPT_LIMIT as u32 + 1).map(|slot_id| ScriptSlot {
        slot_id,
        script_path: format!(r"C:\PRIVATE_SCRIPT_DIRECTORY\Script{slot_id}.ts"),
        ..Default::default()
    }).collect();
    slots[0].fields.push(ScriptFieldEntry { name: "PRIVATE_FIELD".into(), value: ScriptFieldValue::Str("PRIVATE_CREDENTIAL".into()) });
    let entity = app.world.spawn((
        SceneName(format!("Attached\n{}", "测".repeat(NAME_LIMIT))),
        LocalTransform::IDENTITY,
        SceneRecordId(123),
        ScriptComponents::from_slots(slots, 18),
    )).id();
    state.selected = Some(app.world.spawn((SceneName("PRIVATE_OTHER_OBJECT".into()), LocalTransform::IDENTITY)).id());

    let snapshot = ObjectSnapshot::capture(&state, &app, entity).unwrap();
    let source: Value = serde_json::from_str(&snapshot.source).unwrap();
    assert_eq!(snapshot.entity, entity);
    assert_eq!(source["name"].as_str().unwrap().chars().count(), NAME_LIMIT + 1);
    assert_eq!(source["scene_record_id"], "123");
    assert_eq!(source["local_transform"]["rotation_xyzw"], json!([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(source["component_types"], json!(["LocalTransform", "ScriptComponents"]));
    assert_eq!(source["scripts"][0], json!({"name": "Script1.ts", "enabled": true}));
    assert_eq!(source["scripts"].as_array().unwrap().len(), SCRIPT_LIMIT);
    assert_eq!(source["omitted_script_count"], 1);
    assert!(!snapshot.source.contains("PRIVATE_"));
    assert!(!snapshot.label.contains('\n'));
    assert!(snapshot.source.len() < 16 * 1024);
    assert!(snapshot.validate(&state, &app).is_ok());
}

#[test]
fn choices_distinguish_duplicate_names_and_exclude_non_scene_entities() {
    let mut app = App::new();
    let state = EditorState::default();
    let same = |name: &str| (SceneName(name.to_owned()), LocalTransform::IDENTITY);
    let later = app.world.spawn(same("重命名对象")).id();
    let long_name = "同名中文场景对象".repeat(20);
    let first = app.world.spawn(same(&long_name)).id();
    let second = app.world.spawn(same(&long_name)).id();
    let transient = app.world.spawn((SceneName("Runtime".into()), LocalTransform::IDENTITY, TransientSceneEntity)).id();
    let without_transform = app.world.spawn(SceneName("Outside".into())).id();

    let entries = choices(&app);
    let mut duplicates = [first, second];
    duplicates.sort_unstable_by_key(|entity| entity.to_bits());
    assert_eq!(entries.iter().map(|entry| entry.0).collect::<Vec<_>>(), [duplicates[0], duplicates[1], later]);
    let clipped = |label: &str| label.chars().take(12).collect::<String>();
    assert_ne!(clipped(&entries[0].1), clipped(&entries[1].1));
    let name = bounded_name(&long_name, "Unnamed object");
    for (entity, label) in &entries[..2] {
        assert_eq!(*label, format!("#{} {name}", entity.index()));
        let snapshot = ObjectSnapshot::capture(&state, &app, *entity).unwrap();
        assert_eq!(&snapshot.label, label);
        let source: Value = serde_json::from_str(&snapshot.source).unwrap();
        assert_eq!(source["name"], name.as_str());
        assert_eq!(source["entity_id"], format!("{:016x}", entity.to_bits()));
    }
    assert!(ObjectSnapshot::capture(&state, &app, transient).is_err());
    assert!(ObjectSnapshot::capture(&state, &app, without_transform).is_err());
}

#[test]
fn validates_object_changes_and_rejects_a_replacement() {
    let mut app = App::new();
    let state = EditorState::default();
    let entity = app.world.spawn((SceneName("Hero".into()), LocalTransform::IDENTITY)).id();
    let other = app.world.spawn(LocalTransform::IDENTITY).id();
    let before = ObjectSnapshot::capture(&state, &app, entity).unwrap();

    app.world.get_mut::<LocalTransform>(other).unwrap().translation[0] = 5.0;
    assert!(before.validate(&state, &app).is_ok());
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = 5.0;
    assert!(before.validate(&state, &app).is_err());
    let before = ObjectSnapshot::capture(&state, &app, entity).unwrap();
    app.world.entity_mut(entity).insert(ParentEntity(other));
    assert!(before.validate(&state, &app).is_err());
    let before = ObjectSnapshot::capture(&state, &app, entity).unwrap();
    app.world.despawn(entity);
    let replacement = app.world.spawn((SceneName("Hero".into()), LocalTransform::IDENTITY)).id();
    assert_ne!(entity, replacement);
    assert!(before.validate(&state, &app).is_err());
}

#[test]
fn validates_project_scene_and_world_identity() {
    let mut app = App::new();
    let mut state = EditorState::default();
    state.project_root = "FirstProject".into();
    state.active_scene_path = Some("Scenes/First.mscene.ron".into());
    let entity = app.world.spawn(LocalTransform::IDENTITY).id();
    let snapshot = ObjectSnapshot::capture(&state, &app, entity).unwrap();
    state.active_scene_path = Some("Scenes/Second.mscene.ron".into());
    assert!(snapshot.validate(&state, &app).is_err());
    state.active_scene_path = Some("Scenes/First.mscene.ron".into());
    state.project_root = "SecondProject".into();
    assert!(snapshot.validate(&state, &app).is_err());
    state.project_root = "FirstProject".into();
    state.is_playing = true;
    assert!(snapshot.validate(&state, &app).is_err());
    state.is_playing = false;
    assert!(snapshot.validate(&state, &App::new()).is_err());
}
