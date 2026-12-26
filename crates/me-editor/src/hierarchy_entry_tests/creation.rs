use super::*;

fn redo_created(editor: &mut Editor, name: &str) -> Entity {
    let history = editor.history();
    editor.key(KeyCode::KeyY, Mods::CONTROL);
    assert_eq!(editor.history(), history + 1);
    editor.named(name).unwrap_or_else(|| panic!("Redo did not recreate {name}"))
}

#[test]
fn game_object_entry_creation_submenus_author_primitives_lights_audio_cameras_and_ui() {
    let mut editor = Editor::new();
    for (id, mesh_id) in [
        ("CreateCubeBtn", 0), ("CreateSphereBtn", 1), ("CreateCapsuleBtn", 3),
        ("CreateCylinderBtn", 4), ("CreatePlaneBtn", 2), ("CreateQuadBtn", 5),
    ] {
        let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
        let submenu = editor.branch(&menu, "go-3d");
        editor.click(&submenu, id, MouseButton::Left);
        let entity = editor.selected();
        assert_eq!(editor.parent(entity), None, "{id}");
        assert_eq!(editor.app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, mesh_id, "{id}");
        assert_eq!(editor.history(), 1, "{id}");
        let name = editor.app.world.get::<SceneName>(entity).unwrap().0.clone();
        editor.undo();
        assert!(editor.app.world.get_entity(entity).is_err(), "{id}");
        let restored = redo_created(&mut editor, &name);
        assert_eq!(editor.app.world.get::<MeshRenderer>(restored).unwrap().mesh_id, mesh_id, "{id}");
        editor.undo();
    }

    let components: [(&str, &str, fn(&App, Entity) -> bool); 6] = [
        ("go-2d", "CreateSpriteBtn", |app, entity| app.world.get::<SpriteRenderer>(entity).is_some()),
        ("go-light", "CreateDirLightBtn", |app, entity| app.world.get::<DirectionalLight>(entity).is_some()),
        ("go-light", "CreateLightBtn", |app, entity| app.world.get::<PointLight>(entity).is_some()),
        ("go-light", "CreateSpotLightBtn", |app, entity| app.world.get::<SpotLight>(entity).is_some()),
        ("go-audio", "CreateAudioBtn", |app, entity| app.world.get::<me_audio::AudioSource>(entity).is_some()),
        ("go-audio", "CreateAudioListenerBtn", |app, entity| app.world.get::<me_audio::AudioListener>(entity).is_some()),
    ];
    editor.state.cam_target = Vec3::new(8.25, -5.5, 2.0);
    for (branch, id, present) in components {
        editor.select(None);
        let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
        let submenu = editor.branch(&menu, branch);
        editor.click(&submenu, id, MouseButton::Left);
        let entity = editor.selected();
        assert!(present(&editor.app, entity), "{id}");
        assert_eq!(editor.parent(entity), None, "{id}");
        assert_eq!(editor.history(), 1, "{id}");
        if id == "CreateSpriteBtn" {
            let sprite = editor.app.world.get::<SpriteRenderer>(entity).unwrap();
            assert!(sprite.sprite_guid.is_none() && sprite.sprite_path.is_empty());
            near(editor.app.world.get::<LocalTransform>(entity).unwrap().translation_vec(),
                Vec3::new(editor.state.cam_target.x, editor.state.cam_target.y, 0.0));
        }
        let name = editor.app.world.get::<SceneName>(entity).unwrap().0.clone();
        editor.undo();
        assert!(editor.app.world.get_entity(entity).is_err(), "{id}");
        let restored = redo_created(&mut editor, &name);
        assert!(present(&editor.app, restored), "{id}");
        editor.undo();
    }

    let owner = editor.node("Sound owner", None, 0);
    for (branch, parent, position) in [("go-audio", None, editor.state.cam_target), ("audio", Some(owner), Vec3::ZERO)] {
        editor.select(Some(owner));
        let menu = if parent.is_some() { editor.hierarchy(owner) } else { editor.top(OpenMenu::GameObject, "Menu_GameObject") };
        let submenu = editor.branch(&menu, branch);
        editor.click(&submenu, "CreateAudioBtn", MouseButton::Left);
        let audio = editor.selected();
        assert_eq!(editor.parent(audio), parent);
        near(editor.app.world.get::<LocalTransform>(audio).unwrap().translation_vec(), position);
        assert!(editor.app.world.get::<me_audio::AudioSource>(audio).is_some());
        assert_eq!(editor.history(), 1);
        let name = editor.app.world.get::<SceneName>(audio).unwrap().0.clone();
        editor.undo();
        assert!(editor.app.world.get_entity(audio).is_err());
        let restored = redo_created(&mut editor, &name);
        assert_eq!(editor.parent(restored), parent);
        near(editor.app.world.get::<LocalTransform>(restored).unwrap().translation_vec(), position);
        editor.undo();
    }

    for (id, projection) in [
        ("CreateCameraBtn", CameraProjection::Perspective),
        ("CreateCamera2DBtn", CameraProjection::Orthographic),
    ] {
        let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
        let submenu = editor.branch(&menu, "go-camera");
        editor.click(&submenu, id, MouseButton::Left);
        let entity = editor.selected();
        let camera = *editor.app.world.get::<Camera3D>(entity).unwrap();
        assert_eq!(camera.projection, projection, "{id}");
        if projection == CameraProjection::Perspective {
            assert!(!camera.active);
        }
        assert_eq!(editor.parent(entity), None, "{id}");
        let name = editor.app.world.get::<SceneName>(entity).unwrap().0.clone();
        editor.undo();
        assert!(editor.app.world.get_entity(entity).is_err(), "{id}");
        let restored = redo_created(&mut editor, &name);
        assert_eq!(editor.app.world.get::<Camera3D>(restored), Some(&camera));
        editor.undo();
    }

    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    let submenu = editor.branch(&menu, "go-ui");
    editor.click(&submenu, "CreateUiRawImageBtn", MouseButton::Left);
    let image = editor.selected();
    let canvas = editor.parent(image).unwrap();
    assert!(editor.app.world.get::<me_scene::UiCanvas>(canvas).is_some());
    assert!(editor.app.world.get::<me_scene::UiRawImage>(image).unwrap().texture.is_empty());
    assert!(editor.app.world.get::<me_scene::RectTransform>(image).is_some());
    editor.key(KeyCode::KeyS, Mods::CONTROL);
    let scene = editor.state.active_scene_path.clone().expect("Saved Raw Image scene");
    assert!(scene.starts_with(&editor.state.assets_root));
    editor.state.open_scene_document(&scene, &mut editor.app).unwrap();
    let restored = editor.named("Raw Image").unwrap();
    assert!(editor.app.world.get::<me_scene::UiRawImage>(restored).unwrap().texture.is_empty());
    let restored_canvas = editor.parent(restored).unwrap();
    assert!(editor.app.world.get::<me_scene::UiCanvas>(restored_canvas).is_some());

    // Remove the original Canvas from the test scene before checking auto-creation.
    let menu = editor.hierarchy(restored_canvas);
    editor.click(&menu, "HierDelBtn", MouseButton::Left);
    assert!(editor.app.world.get_entity(restored_canvas).is_err());
    assert!(editor.app.world.get_entity(restored).is_err());

    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    let submenu = editor.branch(&menu, "go-ui");
    editor.click(&submenu, "CreateUiButtonBtn", MouseButton::Left);
    let button = editor.selected();
    let canvas = editor.parent(button).unwrap();
    assert!(editor.app.world.get::<me_scene::UiCanvas>(canvas).is_some());
    let children = editor.children(button);
    assert_eq!(children.len(), 1);
    assert!(editor.app.world.get::<me_scene::UiButton>(button).is_some());
    assert_eq!(editor.app.world.get::<me_scene::UiText>(children[0]).unwrap().text, "Button");
    editor.undo();
    assert!(editor.app.world.get_entity(button).is_err());
    assert!(editor.app.world.get_entity(children[0]).is_err());
    assert!(editor.app.world.get_entity(canvas).is_err());
}

#[test]
fn game_object_entry_scene_submenus_use_ground_and_preserve_camera_defaults() {
    let mut editor = Editor::new();
    editor.state.scene_is_2d = false;
    editor.state.scene_is_iso = false;
    editor.state.cam_pitch = -0.43;
    editor.state.cam_yaw = 0.19;
    editor.state.cam_target = Vec3::new(10.0, 0.0, 4.0);
    editor.state.show_gizmos = false;

    let scene_menu = |editor: &mut Editor| {
        let tree = editor.tree();
        editor.click(&tree, "scene_view", MouseButton::Right);
        assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
        editor.tree()
    };
    for (id, mesh_id) in [("CreateSphereBtn", 1), ("CreateCapsuleBtn", 3), ("CreateCylinderBtn", 4), ("CreateQuadBtn", 5)] {
        let menu = scene_menu(&mut editor);
        let ground = editor.state.scene_ctx_ground.expect("Ground hit from the Scene camera");
        let submenu = editor.branch(&menu, "scene-create");
        editor.click(&submenu, id, MouseButton::Left);
        let entity = editor.selected();
        assert_eq!(editor.app.world.get::<MeshRenderer>(entity).unwrap().mesh_id, mesh_id);
        let trans = editor.app.world.get::<LocalTransform>(entity).unwrap().translation_vec();
        let (lower, _) = me_render::builtin_mesh_aabb(mesh_id);
        near(trans + Vec3::Y * lower[1], ground);
        let name = editor.app.world.get::<SceneName>(entity).unwrap().0.clone();
        editor.undo();
        let restored = redo_created(&mut editor, &name);
        near(editor.app.world.get::<LocalTransform>(restored).unwrap().translation_vec(), trans);
        editor.undo();
    }

    editor.state.scene_is_2d = true;
    editor.state.cam_target = Vec3::new(48.0, -33.0, 0.0);
    let menu = scene_menu(&mut editor);
    assert!(editor.state.scene_ctx_point_2d.unwrap().length() > 40.0);
    let submenu = editor.branch(&menu, "scene-create");
    editor.click(&submenu, "MenuNestedSub_go-camera", MouseButton::Left);
    let submenu = editor.tree();
    editor.click(&submenu, "CreateCamera2DBtn", MouseButton::Left);
    let entity = editor.selected();
    let expected = *editor.app.world.get::<Camera3D>(entity).unwrap();
    assert_eq!(expected.projection, CameraProjection::Orthographic);
    assert_eq!(expected.orthographic_size, 5.0);
    assert_eq!(editor.app.world.get::<LocalTransform>(entity).unwrap().translation, [0.0, 0.0, 10.0]);
    assert!(editor.app.world.get::<me_audio::AudioListener>(entity).is_none());
    editor.undo();
    let restored = redo_created(&mut editor, "Camera 2D");
    assert_eq!(editor.app.world.get::<Camera3D>(restored), Some(&expected));
}

#[test]
fn game_object_entry_read_only_creation_commands_are_disabled_during_play() {
    let mut editor = Editor::new();
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    let submenu = editor.branch(&menu, "go-audio");
    assert!(!has(&submenu, "CreateAudioBtn"));
    assert!(!has(&submenu, "CreateAudioListenerBtn"));
    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    let submenu = editor.branch(&menu, "go-camera");
    assert!(!has(&submenu, "CreateCameraBtn"));
    assert!(has(&submenu, "CreateCamera2DBtn"));
    assert!(crate::control_actions::handle_unity_command("CreateCameraBtn", &mut editor.state, &mut editor.app, None));
    assert_eq!(editor.history(), 0);
}

#[test]
fn hierarchy_context_creation_rejects_an_old_scene_popup() {
    let mut editor = Editor::new();
    let owner = editor.node("Owner", None, 0);
    let tree = editor.tree();
    editor.click(&tree, "scene_view", MouseButton::Right);
    assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
    let menu = editor.tree();
    let stale = editor.branch(&menu, "scene-create");
    let menu = editor.hierarchy(owner);
    let current = editor.branch(&menu, "3d-object");

    editor.click(&stale, "CreateCubeBtn", MouseButton::Left);
    assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    assert_eq!(editor.selected(), owner);
    assert_eq!(editor.history(), 0);

    editor.click(&current, "CreateCubeBtn", MouseButton::Left);
    assert_eq!(editor.parent(editor.selected()), Some(owner));
    assert_eq!(editor.history(), 1);
}

#[test]
fn hierarchy_context_creation_rejects_a_popup_from_another_row() {
    let mut editor = Editor::new();
    let first = editor.node("First", None, 0);
    let second = editor.node("Second", None, 1);
    let menu = editor.hierarchy(first);
    let stale = editor.branch(&menu, "audio");
    let menu = editor.hierarchy(second);
    let current = editor.branch(&menu, "audio");

    editor.click(&stale, "CreateAudioBtn", MouseButton::Left);
    assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    assert_eq!(editor.selected(), second);
    assert_eq!(editor.history(), 0);

    editor.click(&current, "CreateAudioBtn", MouseButton::Left);
    assert_eq!(editor.parent(editor.selected()), Some(second));
    assert_eq!(editor.history(), 1);
}

#[test]
fn hierarchy_create_toolbar_wraps_the_current_child_and_rejects_stale_clicks() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let first = editor.node("First", Some(parent), 0);
    let second = editor.node("Second", Some(parent), 1);
    editor.select(Some(first));
    let old = editor.top(OpenMenu::Create, "Hier_Create");
    editor.key(KeyCode::ArrowDown, Mods::CONTROL);
    assert_eq!(editor.state.selected, Some(second));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    for id in ["CreateParentBtn", "CreateChildBtn"] {
        let current = editor.top(OpenMenu::Create, "Hier_Create");
        editor.click(&old, id, MouseButton::Left);
        assert_eq!(editor.state.open_menu, OpenMenu::Create);
        assert_eq!(editor.history(), 0);
        editor.click(&current, id, MouseButton::Left);
        let added = editor.selected();
        if id == "CreateParentBtn" {
            assert_eq!(editor.children(parent), [first, added]);
            assert_eq!(editor.children(added), [second]);
        } else {
            assert_eq!(editor.children(second), [added]);
        }
        editor.undo();
        assert_eq!(editor.children(parent), [first, second]);
        assert!(editor.children(second).is_empty());
        editor.select(Some(second));
    }
}

#[test]
fn hierarchy_create_timeline_director_accepts_pointer_keyboard_and_blank_context() {
    let mut editor = Editor::new();
    let owner = editor.node("Menu owner", None, 0);
    for (host, button, branch) in [
        (OpenMenu::GameObject, "Menu_GameObject", "go-anim"),
        (OpenMenu::Create, "Hier_Create", "create-anim"),
    ] {
        editor.select(Some(owner));
        let menu = editor.top(host, button);
        let submenu = editor.branch(&menu, branch);
        editor.click(&submenu, "CreateTimelineDirectorBtn", MouseButton::Left);
        let director = editor.selected();
        assert!(editor.app.world.get::<me_anim::TimelinePlayer>(director).is_some());
        assert_eq!(editor.parent(director), None);
        editor.undo();
        assert!(editor.app.world.get_entity(director).is_err());
    }
    let menu = editor.hierarchy(owner);
    let submenu = editor.branch(&menu, "anim");
    editor.click(&submenu, "CreateTimelineDirectorBtn", MouseButton::Left);
    let director = editor.selected();
    assert!(editor.app.world.get::<me_anim::TimelinePlayer>(director).is_some());
    assert_eq!(editor.parent(director), None);
    editor.undo();

    editor.select(None);
    let menu = editor.top(OpenMenu::Create, "Hier_Create");
    assert!(!has(&menu, "CreateParentBtn") && !has(&menu, "CreateChildBtn"));
    for key in [KeyCode::End, KeyCode::ArrowUp, KeyCode::ArrowRight] {
        editor.key(key, Mods::empty());
    }
    assert_eq!(editor.state.submenu_id.as_deref(), Some("create-anim"));
    assert!(has(&editor.tree(), "CreateTimelineDirectorBtn"));
    editor.key(KeyCode::Enter, Mods::empty());
    assert!(editor.app.world.get::<me_anim::TimelinePlayer>(editor.selected()).is_some());
    editor.undo();

    editor.select(Some(owner));
    let tree = editor.tree();
    let blank = center(find_rect(&tree, "HierarchySection").unwrap());
    editor.mouse(&tree, blank, MouseButton::Right);
    assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    assert_eq!(editor.state.selected, None);
    let menu = editor.tree();
    assert!(!has(&menu, "CreateParentBtn") && !has(&menu, "CreateChildBtn"));
    let submenu = editor.branch(&menu, "anim");
    editor.click(&submenu, "CreateTimelineDirectorBtn", MouseButton::Left);
    assert!(editor.app.world.get::<me_anim::TimelinePlayer>(editor.selected()).is_some());
    editor.undo();
    assert_eq!(editor.history(), 0);
}

#[test]
fn hierarchy_play_creation_menus_disable_directional_light_and_timeline_director() {
    let mut editor = Editor::new();
    editor.node("Menu owner", None, 0);
    editor.state.enter_play_mode(&mut editor.app);
    editor.key(KeyCode::Digit4, Mods::CONTROL);
    let owner = editor.named("Menu owner").unwrap();
    let history = editor.history();
    let entities = editor.app.world.entities().len();

    for (branch, id, label) in [
        ("light", "CreateDirLightBtn", "Directional Light"),
        ("anim", "CreateTimelineDirectorBtn", "Timeline Director"),
    ] {
        let menu = editor.hierarchy(owner);
        let submenu = editor.branch(&menu, branch);
        assert!(has_text(&submenu, label));
        assert!(has_text(&submenu, "Read-only while playing"));
        assert!(!has(&submenu, id));
        assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None));
    }
    for (host, button, branch) in [
        (OpenMenu::GameObject, "Menu_GameObject", "go-anim"),
        (OpenMenu::Create, "Hier_Create", "create-anim"),
    ] {
        let menu = editor.top(host, button);
        assert!(!has(&menu, "CreateParentBtn") && !has(&menu, "CreateChildBtn"));
        let submenu = editor.branch(&menu, branch);
        assert!(has_text(&submenu, "Read-only while playing"));
        assert!(!has(&submenu, "CreateTimelineDirectorBtn"));
    }
    let menu = editor.top(OpenMenu::Create, "Hier_Create");
    let submenu = editor.branch(&menu, "create-light");
    assert!(!has(&submenu, "CreateDirLightBtn"));
    assert!(has(&submenu, "CreateLightBtn") && has(&submenu, "CreateSpotLightBtn"));
    assert_eq!(editor.app.world.entities().len(), entities);
    assert_eq!(editor.history(), history);

    editor.state.close_menus();
    editor.state.exit_play_mode(&mut editor.app);
    editor.key(KeyCode::Digit4, Mods::CONTROL);
    let owner = editor.named("Menu owner").unwrap();
    let menu = editor.hierarchy(owner);
    let submenu = editor.branch(&menu, "anim");
    editor.click(&submenu, "CreateTimelineDirectorBtn", MouseButton::Left);
    assert!(editor.app.world.get::<me_anim::TimelinePlayer>(editor.selected()).is_some());
    editor.undo();
    let menu = editor.top(OpenMenu::Create, "Hier_Create");
    let submenu = editor.branch(&menu, "create-light");
    editor.click(&submenu, "CreateDirLightBtn", MouseButton::Left);
    assert!(editor.app.world.get::<DirectionalLight>(editor.selected()).is_some());
}
