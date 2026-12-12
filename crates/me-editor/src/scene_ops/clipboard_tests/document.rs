use super::*;
use crate::scene_leave::{self, Action};
use me_ecs::{SceneRecordId, SiblingIndex};
use me_physics::{FixedJoint3D, RuntimeBodyBinding as Body};
use me_scene::{AnimationPlayer2D, RuntimeAnimationTarget2D as Target};

fn editor() -> (me_project::StagingDir, EditorState, App) {
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    std::fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir_all(assets.join("scenes")).unwrap();
    let mut state = EditorState::for_project(project.path().to_owned(), assets);
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    (project, state, app)
}

fn leave(action: Action, choice: &str, state: &mut EditorState, app: &mut App) {
    scene_leave::request(action, state, app, None);
    assert_eq!(state.active_modal, crate::state::ActiveModal::SceneLeave);
    scene_leave::command(choice, state, app, None);
}

#[test]
fn clipboard_document_cut_keeps_internal_links_but_never_rebinds_a_namesake() {
    let (_project, mut state, mut app) = editor();
    let external = |app: &mut App| app.world.spawn((
        LocalTransform::IDENTITY, SceneRecordId(704), SceneName("Same name".into()), RigidBody3D::default(),
    )).id();
    let target = external(&mut app);
    let binding = Body::Entity { entity: target, stable_id: 704 };
    let root = app.world.spawn((
        LocalTransform::IDENTITY, SceneName("Group".into()), RigidBody3D::default(),
        FixedJoint3D { connected_body: binding, ..Default::default() },
    )).id();
    let child = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SceneName("Inside".into()))).id();
    let mut player = AnimationPlayer2D::default();
    player.set_binding(1, Some(Target::bind(child)));
    player.set_binding(2, Some(Target::Entity { entity: target, stable_id: 704 }));
    app.world.entity_mut(root).insert(player);
    state.select_entity(Some(root), &app);
    state.cut_selected_entity(&mut app);
    assert!(app.world.get_entity(root).is_err() && state.scene_dirty);

    let bad = state.assets_root.join("scenes/Bad.mscene.ron");
    std::fs::write(&bad, b"broken").unwrap();
    for (action, choice) in [(Action::New2d, "SceneLeaveCancel"), (Action::Open(bad), "SceneLeaveDiscard")] {
        leave(action, choice, &mut state, &mut app);
        assert!(state.scene_dirty);
        state.paste_entity(false, &mut app);
        let pasted = state.selected.unwrap();
        assert_eq!(app.world.get::<FixedJoint3D>(pasted).unwrap().connected_body, binding);
        assert_eq!(app.world.get::<AnimationPlayer2D>(pasted).unwrap().bindings()[&2],
            Target::Entity { entity: target, stable_id: 704 });
        assert_eq!(state.undo(&mut app).as_deref(), Some("paste_entity"));
        assert!(state.scene_dirty);
    }

    leave(Action::New2d, "SceneLeaveDiscard", &mut state, &mut app);
    assert!(!state.scene_dirty);
    let impostor = external(&mut app);
    assert_ne!(impostor, target);
    let check = |app: &App, pasted| {
        assert_eq!(app.world.get::<FixedJoint3D>(pasted).unwrap().connected_body, Body::Missing(704));
        let slots = app.world.get::<AnimationPlayer2D>(pasted).unwrap().bindings();
        assert_eq!(slots[&2], Target::Missing(704));
        let inside = slots[&1].target(&app.world).unwrap();
        assert_eq!(app.world.get::<ParentEntity>(inside).unwrap().0, pasted);
        assert_eq!(app.world.get::<SceneName>(inside).unwrap().0, "Inside");
    };
    state.paste_entity(false, &mut app);
    let pasted = state.selected.unwrap();
    check(&app, pasted);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get_entity(pasted).is_err());
    assert!(app.world.get_entity(impostor).is_ok());
    state.redo(&mut app).unwrap();
    let redone = named(&mut app, "Group_Paste");
    check(&app, redone);
}

#[test]
fn clipboard_document_cross_scene_particle_slot_cannot_target_an_unrelated_record() {
    use me_vfx::{ParticleSubEmitterSlot2D as Slot, ParticleSubEmitterTarget2D, ParticleSystem2D};
    let (_project, mut state, mut app) = editor();
    let target = || (LocalTransform::IDENTITY, SceneRecordId(704), ParticleSystem2D { trigger_only: true, ..Default::default() });
    app.world.spawn(target());
    let mut emitter = ParticleSystem2D::default();
    emitter.sub_emitters.on_collision = Some(Slot::new(ParticleSubEmitterTarget2D::Entity(704)));
    let root = app.world.spawn((LocalTransform::IDENTITY, emitter)).id();
    state.select_entity(Some(root), &app);
    state.copy_selected_entity(&mut app);
    assert!(state.copied_entity.is_some());
    state.new_2d_scene(&mut app);
    let unrelated = app.world.spawn(target()).id();
    state.select_entity(Some(unrelated), &app);
    let before = me_scene::scene_preorder(&mut app.world);
    state.paste_entity(false, &mut app);
    assert_eq!(me_scene::scene_preorder(&mut app.world), before);
    assert_eq!(state.selected, Some(unrelated));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!state.scene_dirty);
}

#[test]
fn clipboard_document_snapshot_pose_and_order_survive_repeated_pastes_and_redo() {
    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    let parent = app.world.spawn((
        LocalTransform { translation: [10.0, 2.0, 1.0], scale: [2.0; 3], ..LocalTransform::IDENTITY },
        SiblingIndex(19),
    )).id();
    let local = LocalTransform { translation: [2.0, 3.0, 4.0], ..LocalTransform::IDENTITY };
    let child = app.world.spawn((local, SceneName("Part".into()), ParentEntity(parent), SiblingIndex(0))).id();
    let last = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), SiblingIndex(12))).id();
    state.select_entity(Some(child), &app);
    state.copy_selected_entity(&mut app);
    app.world.get_mut::<LocalTransform>(parent).unwrap().translation[0] = 30.0;

    state.duplicate_selected(&mut app);
    let duplicate = state.selected.unwrap();
    assert_eq!(crate::canvas_ops::siblings(&app.world, Some(parent)), [child, last, duplicate]);
    state.select_entity(Some(parent), &app);
    state.paste_entity(true, &mut app);
    let nested = state.selected.unwrap();
    assert_eq!(app.world.get::<LocalTransform>(nested), Some(&local));
    assert_eq!(crate::canvas_ops::siblings(&app.world, Some(parent)), [child, last, duplicate, nested]);

    let before = crate::canvas_ops::siblings(&app.world, None);
    state.paste_entity(false, &mut app);
    let pasted = state.selected.unwrap();
    let check = |app: &App, entity| {
        let tr = app.world.get::<LocalTransform>(entity).unwrap();
        assert_eq!(tr.translation, [14.8, 8.0, 9.0]);
        assert_eq!(tr.scale, [2.0; 3]);
        assert!(app.world.get::<ParentEntity>(entity).is_none());
    };
    check(&app, pasted);
    assert_eq!(crate::canvas_ops::siblings(&app.world, None).last(), Some(&pasted));
    state.undo(&mut app).unwrap();
    assert_eq!(crate::canvas_ops::siblings(&app.world, None), before);
    state.redo(&mut app).unwrap();
    let roots = crate::canvas_ops::siblings(&app.world, None);
    assert_eq!(&roots[..roots.len() - 1], &before[..]);
    check(&app, *roots.last().unwrap());
}

#[test]
fn clipboard_document_linked_copy_keeps_local_overrides_after_undo_redo_and_reopen() {
    let (project, mut state, mut app) = editor();
    let data = r#"(
        schema_version: 25, name: "Widget", entities: [(
            stable_id: 10, name: "Widget", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        )],
    )"#;
    let source = me_asset::create_prefab_asset(project.path(), "assets/Widget.prefab.ron", data.as_bytes()).unwrap();
    state.open_asset(&source.path, &mut app, None);
    let original = state.selected.unwrap();
    let before = app.world.get::<PrefabInstanceNode>(original).unwrap().clone();
    let parent = app.world.spawn(LocalTransform {
        rotation: [0.0, 0.0, 1.0, 0.0], scale: [2.0; 3], ..LocalTransform::IDENTITY
    }).id();
    app.world.entity_mut(original).insert(ParentEntity(parent));
    let name = &app.world.get::<SceneName>(original).unwrap().0;
    let duplicate_name = format!("{name}_Copy");
    let pasted_name = format!("{name}_Paste");
    state.copy_selected_entity(&mut app);
    state.duplicate_selected(&mut app);
    state.paste_entity(false, &mut app);
    let pasted = state.selected.unwrap();
    let check = |app: &App, entity| {
        let link = app.world.get::<PrefabInstanceNode>(entity).unwrap();
        assert_eq!(link.instance_root, entity);
        assert_ne!(link.instance_root_id, before.instance_root_id);
        assert_eq!(link.source, before.source);
        for key in ["name", "transform.rotation", "transform.scale"] {
            assert!(link.overridden_fields.contains(key), "{key}");
        }
        let pose = app.world.get::<LocalTransform>(entity).unwrap();
        assert_eq!(pose.scale, [2.0; 3]);
        assert_eq!(pose.rotation[2].abs(), 1.0);
    };
    check(&app, pasted);
    state.undo(&mut app).unwrap();
    assert!(app.world.get_entity(pasted).is_err());
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<PrefabInstanceNode>(original), Some(&before));
    let scene = capture_scene_document(&mut app.world, "Copies");
    let path = state.assets_root.join("scenes/Copies.mscene.ron");
    me_scene::save_scene_ron(&path, &scene).unwrap();
    state.open_scene_document(&path, &mut app).unwrap();
    let pasted = named(&mut app, &pasted_name);
    check(&app, pasted);
    let duplicate = named(&mut app, &duplicate_name);
    let link = app.world.get::<PrefabInstanceNode>(duplicate).unwrap();
    assert!(link.overridden_fields.contains("name"));
    assert_eq!(app.world.get::<LocalTransform>(duplicate).unwrap().scale, [1.0; 3]);
    assert_eq!(std::fs::read_to_string(source.path).unwrap(), data);
}
