use super::*;
use crate::{
    control_actions::handle_unity_command,
    controls::EditorInputController,
    controls_ctx::{dispatch_right_click, find_named_rect},
    state::{FocusPanel, OpenMenu},
};
use me_ecs::{LocalTransform, SceneRecordId};
use me_render::{DirectionalLight, PointLight, SpotLight};
use me_scene::{PrefabAsset, PrefabSourceRef, TransactionLog};
use me_ui::{UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};

fn press(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn copy(state: &mut EditorState, app: &mut App, entity: Entity, menu: &str) {
    state.select_entity(Some(entity), app);
    press(state, app, menu);
    press(state, app, "CompCtx_Copy");
    state.close_menus();
}

fn enabled(state: &EditorState, app: &App) -> Result<String, String> {
    let MenuEntry::Item {
        id,
        label,
        shortcut,
        enabled,
        ..
    } = entry(state, app)
    else {
        unreachable!()
    };
    assert_eq!(label, "Paste Component As New");
    if enabled { Ok(id) } else { Err(shortcut) }
}

fn history(app: &App) -> usize {
    app.world.resource::<TransactionLog>().undo_len()
}

#[test]
fn paste_as_new_batch_rechecks_late_conflicts_and_skips_existing_cameras() {
    use crate::selection::Selection;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let value = Camera3D { active: true, orthographic_size: 13.25, projection: CameraProjection::Orthographic, ..Default::default() };
    let source = app.world.spawn((LocalTransform::IDENTITY, value)).id();
    let existing = app.world.spawn((LocalTransform::IDENTITY, Camera3D::default())).id();
    let [a, b] = [0, 1].map(|_| app.world.spawn(LocalTransform::IDENTITY).id());
    copy(&mut state, &mut app, source, "CompMenu_Camera");
    state.select_entities(Selection::group(vec![a, existing, b]), &app);
    let before = history(&app);
    press(&mut state, &mut app, "CompMenu_Transform");
    assert_eq!(batch_kind(&state, &app), Some(CompKind::Camera));
    app.world.entity_mut(b).insert(TransientSceneEntity);
    press(&mut state, &mut app, "CompCtx_PasteNew");
    assert_eq!(history(&app), before);
    for e in [a, b] { assert!(app.world.get::<Camera3D>(e).is_none()); }
    app.world.entity_mut(b).remove::<TransientSceneEntity>();
    press(&mut state, &mut app, "CompMenu_Transform");
    press(&mut state, &mut app, "CompCtx_PasteNew");
    assert_eq!(history(&app), before + 1);
    assert_eq!(app.world.get::<Camera3D>(existing), Some(&Camera3D::default()));
    for e in [a, b] { assert_eq!(app.world.get::<Camera3D>(e), Some(&Camera3D { active: false, ..value })); }
    state.undo(&mut app).unwrap();
    for e in [a, b] { assert!(app.world.get::<Camera3D>(e).is_none()); }
    assert_eq!(app.world.get::<Camera3D>(existing), Some(&Camera3D::default()));
}

#[test]
fn paste_as_new_transform_context_click_adds_inactive_camera_and_saves_undo_redo() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let source = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            Camera3D {
                projection: CameraProjection::Orthographic,
                orthographic_size: 8.25,
                clear_color: [0.3, 0.4, 0.8, 1.0],
                active: true,
                ..Default::default()
            },
        ))
        .id();
    let owner = app
        .world
        .spawn((LocalTransform::IDENTITY, SceneRecordId(16_101)))
        .id();
    copy(&mut state, &mut app, source, "CompMenu_Camera");
    state.select_entity(Some(owner), &app);
    state.focus_panel = FocusPanel::Inspector;

    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 660.0, 760.0);
    tree.set_root(root);
    tree.compute_layout(660.0, 760.0);
    let transform = find_named_rect(&tree, "Fold_Transform").unwrap();
    let at = [
        transform.x + transform.width * 0.5,
        transform.y + transform.height * 0.5,
    ];
    dispatch_right_click(at, "Fold_Transform", &tree, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::CompContext);
    let command_id = enabled(&state, &app).unwrap();
    crate::menus::attach_active_popover(&mut tree, root, &mut app, &state, 660.0, 760.0);
    tree.compute_layout(660.0, 760.0);
    let row = find_named_rect(&tree, &command_id).unwrap();
    assert!(
        tree.iter()
            .any(|(_, node)| node.name == command_id
                && matches!(node.kind, WidgetKind::Button { .. }))
    );
    let mut input = EditorInputController::default();
    input.cursor_px = [row.x + row.width * 0.5, row.y + row.height * 0.5];
    let count = history(&app);
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );

    let camera = *app.world.get::<Camera3D>(source).unwrap();
    let expected = Camera3D {
        active: false,
        ..camera
    };
    assert_eq!(app.world.get::<Camera3D>(owner), Some(&expected));
    assert_eq!(history(&app), count + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Paste Camera As New"));
    assert!(app.world.get::<Camera3D>(owner).is_none());
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<Camera3D>(owner), Some(&expected));
    assert_eq!(app.world.get::<Camera3D>(source), Some(&camera));

    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/pasteasnew/checks");
    std::fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let path = stage.path().join("camera.mscene.ron");
    let document = me_scene::capture_scene_document(&mut app.world, "Camera");
    me_scene::save_scene_ron(&path, &document).unwrap();
    let loaded = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(
        loaded
            .entities
            .iter()
            .find(|record| record.stable_id == 16_101)
            .unwrap()
            .camera,
        Some(expected)
    );
}

#[test]
fn paste_as_new_does_not_redirect_stale_commands_or_replace_conflicting_components() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let source = app
        .world
        .spawn((LocalTransform::IDENTITY, SpotLight::default()))
        .id();
    let a = app.world.spawn(LocalTransform::IDENTITY).id();
    let b = app.world.spawn(LocalTransform::IDENTITY).id();
    copy(&mut state, &mut app, source, "CompMenu_SpotLight");
    state.select_entity(Some(a), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    let old = enabled(&state, &app).unwrap();
    state.select_entity(Some(b), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    let current = enabled(&state, &app).unwrap();
    let n = history(&app);
    press(&mut state, &mut app, &old);
    state.locked_entities.insert(b.to_bits());
    assert_eq!(enabled(&state, &app).unwrap_err(), "GameObject is locked");
    press(&mut state, &mut app, &current);
    state.locked_entities.remove(&b.to_bits());
    state.is_playing = true;
    press(&mut state, &mut app, &current);
    state.is_playing = false;
    let kept = PointLight::default();
    app.world.entity_mut(b).insert(kept);
    assert_eq!(enabled(&state, &app).unwrap_err(), "Already has a light");
    press(&mut state, &mut app, &current);
    assert_eq!(app.world.get::<PointLight>(b).unwrap().range, kept.range);
    assert!(app.world.get::<SpotLight>(a).is_none() && app.world.get::<SpotLight>(b).is_none());

    app.world.entity_mut(b).remove::<PointLight>();
    copy(&mut state, &mut app, b, "CompMenu_Transform");
    press(&mut state, &mut app, "CompMenu_Transform");
    assert!(
        enabled(&state, &app)
            .unwrap_err()
            .contains("already has a Transform")
    );
    press(&mut state, &mut app, &current);
    assert_eq!(history(&app), n);
    assert!(app.world.get::<SpotLight>(b).is_none());
}

#[test]
fn paste_as_new_renderer_across_projects_rebinds_all_slots_in_one_edit() {
    use me_scene::{MeshTextureRef, MeshTextureRefs};
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer { mesh_id: 4, albedo_tex: 11, normal_tex: 16, orm_tex: 27, emissive_tex: 35, ..Default::default() };
    let refs = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: None, path: "assets/base.png".into() }),
        normal: Some(MeshTextureRef { guid: None, path: "assets/normal.png".into() }),
        orm: Some(MeshTextureRef { guid: None, path: "assets/orm.png".into() }),
        emission: Some(MeshTextureRef { guid: None, path: "assets/emission.png".into() }),
    };
    let source = app.world.spawn((LocalTransform::IDENTITY, mesh, refs.clone())).id();
    let owner = app.world.spawn(LocalTransform::IDENTITY).id();
    copy(&mut state, &mut app, source, "CompMenu_MeshRenderer");
    state.project_root.push("destination");
    state.select_entity(Some(owner), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    let id = enabled(&state, &app).unwrap();
    let count = history(&app);
    press(&mut state, &mut app, &id);
    assert_eq!(history(&app), count + 1);
    let expected = MeshRenderer { albedo_tex: 0, normal_tex: 0, orm_tex: 0, emissive_tex: 0, ..mesh };
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&expected));
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<MeshRenderer>(owner).is_none());
    assert!(app.world.get::<MeshTextureRefs>(owner).is_none());
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&expected));
    assert_eq!(app.world.get::<MeshTextureRefs>(owner), Some(&refs));
}

#[test]
fn paste_as_new_prefab_addition_replays_and_mesh_source_refs_are_rejected() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer {
        mesh_id: 4,
        albedo_tex: 17,
        ..Default::default()
    };
    let source = app.world.spawn((LocalTransform::IDENTITY, mesh)).id();
    let base = app
        .world
        .spawn((LocalTransform::IDENTITY, SceneRecordId(16_102)))
        .id();
    let record = me_scene::capture_scene_document(&mut app.world, "Fixture")
        .entities
        .into_iter()
        .find(|record| record.stable_id == 16_102)
        .unwrap();
    let prefab = PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Fixture".into(),
        entities: vec![record],
    };
    let reference = PrefabSourceRef {
        guid: None,
        path: "assets/Fixture.prefab.ron".into(),
    };
    let owner = me_scene::instantiate_linked_prefab(
        &mut app.world,
        &prefab,
        reference,
        me_base::Vec3::ZERO,
    )
    .unwrap()[0];
    copy(&mut state, &mut app, source, "CompMenu_MeshRenderer");
    state.select_entity(Some(owner), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    assert!(enabled(&state, &app).unwrap_err().contains("texture slots"));

    copy(&mut state, &mut app, source, "CompMenu_MeshFilter");
    state.select_entity(Some(owner), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    let command = enabled(&state, &app).unwrap();
    let n = history(&app);
    press(&mut state, &mut app, &command);
    assert_eq!(history(&app), n + 1);
    let expected = MeshRenderer {
        mesh_id: 4,
        ..Default::default()
    };
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&expected));
    let patch = app
        .world
        .get::<PrefabInstanceNode>(owner)
        .unwrap()
        .overridden_fields
        .clone();
    assert!(
        patch
            .iter()
            .any(|field| field == "mesh" || field.starts_with("mesh."))
    );
    assert_eq!(app.world.get::<MeshRenderer>(source), Some(&mesh));
    press(&mut state, &mut app, &command);
    assert_eq!(history(&app), n + 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<MeshRenderer>(owner).is_none());
    assert!(
        app.world
            .get::<PrefabInstanceNode>(owner)
            .unwrap()
            .overridden_fields
            .is_empty()
    );
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(owner), Some(&expected));
    assert_eq!(
        app.world
            .get::<PrefabInstanceNode>(owner)
            .unwrap()
            .overridden_fields,
        patch
    );

    app.world.entity_mut(source).insert(StaticMesh3D {
        model_guid: None,
        model_path: "assets/missing.gltf".into(),
    });
    copy(&mut state, &mut app, source, "CompMenu_MeshFilter");
    state.select_entity(Some(base), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    assert!(enabled(&state, &app).unwrap_err().contains("built-in"));
    assert!(app.world.get::<MeshRenderer>(base).is_none());
}

#[test]
fn paste_as_new_plain_audio_with_builtin_clip_and_other_lights() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let audio = me_audio::AudioSource {
        clip: me_audio::AudioClipRef::BuiltIn("beep".into()),
        clip_id: "runtime-only".into(),
        play_requested: true,
        ..Default::default()
    };
    let source = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            audio.clone(),
            DirectionalLight::default(),
            PointLight::default(),
            SpotLight::default(),
        ))
        .id();
    let target = app
        .world
        .spawn((LocalTransform::IDENTITY, SceneRecordId(16_103)))
        .id();
    for (menu, label) in [
        ("CompMenu_DirLight", "Paste Directional Light As New"),
        ("CompMenu_PointLight", "Paste Point Light As New"),
        ("CompMenu_SpotLight", "Paste Spot Light As New"),
        ("CompMenu_AudioSrc", "Paste Audio Source As New"),
    ] {
        copy(&mut state, &mut app, source, menu);
        state.select_entity(Some(target), &app);
        press(&mut state, &mut app, "CompMenu_Transform");
        let command = enabled(&state, &app).unwrap();
        press(&mut state, &mut app, &command);
        assert!(state.status_message.contains(label));
        if menu == "CompMenu_AudioSrc" {
            let pasted = app.world.get::<me_audio::AudioSource>(target).unwrap();
            assert_eq!(pasted.clip, audio.clip);
            assert!(pasted.clip_id.is_empty() && !pasted.play_requested);
        }
        assert_eq!(state.undo(&mut app).as_deref(), Some(label));
        if menu == "CompMenu_AudioSrc" {
            assert!(app.world.get::<me_audio::AudioSource>(target).is_none());
            assert_eq!(state.redo(&mut app).as_deref(), Some(label));
            assert_eq!(
                app.world.get::<me_audio::AudioSource>(target).unwrap().clip,
                audio.clip
            );
            assert_eq!(state.undo(&mut app).as_deref(), Some(label));
        }
    }
    let record = me_scene::capture_scene_document(&mut app.world, "Audio")
        .entities
        .into_iter()
        .find(|record| record.stable_id == 16_103)
        .unwrap();
    let prefab = PrefabAsset {
        schema_version: me_scene::SCENE_SCHEMA_VERSION,
        name: "Audio".into(),
        entities: vec![record],
    };
    let reference = PrefabSourceRef {
        guid: None,
        path: "assets/Audio.prefab.ron".into(),
    };
    let linked = me_scene::instantiate_linked_prefab(
        &mut app.world,
        &prefab,
        reference,
        me_base::Vec3::ZERO,
    )
    .unwrap()[0];
    state.select_entity(Some(linked), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    let command = enabled(&state, &app).unwrap();
    let before = history(&app);
    press(&mut state, &mut app, &command);
    assert_eq!(history(&app), before + 1);
    let overridden = |app: &App| {
        app.world.get::<PrefabInstanceNode>(linked).unwrap()
            .overridden_fields.iter().any(|field| field == "audio_source")
    };
    assert!(overridden(&app));
    assert_eq!(app.world.get::<me_audio::AudioSource>(linked).unwrap().clip, audio.clip);
    state.undo(&mut app).unwrap();
    assert!(!overridden(&app));
    assert!(app.world.get::<me_audio::AudioSource>(linked).is_none());
    state.redo(&mut app).unwrap();
    assert!(overridden(&app));
    assert_eq!(app.world.get::<me_audio::AudioSource>(linked).unwrap().clip, audio.clip);
    state.undo(&mut app).unwrap();
    app.world.get_mut::<PrefabInstanceNode>(linked).unwrap().audio_tracked = false;
    press(&mut state, &mut app, "CompMenu_Transform");
    assert!(enabled(&state, &app).unwrap_err().contains("Prefab"));

    app.world
        .get_mut::<me_audio::AudioSource>(source)
        .unwrap()
        .clip = me_audio::AudioClipRef::BuiltIn("unavailable".into());
    copy(&mut state, &mut app, source, "CompMenu_AudioSrc");
    state.select_entity(Some(target), &app);
    press(&mut state, &mut app, "CompMenu_Transform");
    assert!(
        enabled(&state, &app)
            .unwrap_err()
            .contains("unavailable clip")
    );
    assert!(app.world.get::<me_audio::AudioSource>(target).is_none());
}
