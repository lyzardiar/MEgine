use super::{ActiveModal, Editor, Path, PathBuf, SceneName, SceneRenderer, fs};
use crate::state::FocusPanel;
use me_ecs::Entity;
use me_gpu::wgpu;
use me_render::{Camera3D, CameraProjection, DirectionalLight, ExtractedScene, MeshRenderer, PointLight};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_sample_file(editor: &Editor, relative: &str) -> PathBuf {
    let target = editor.state.project_root.join(relative);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::copy(repository().join(relative), &target)
        .unwrap_or_else(|error| panic!("copy sample {relative}: {error}"));
    target
}

fn named_entity(editor: &mut Editor, name: &str) -> Entity {
    editor.app.world.query::<(Entity, &SceneName)>()
        .iter(&editor.app.world)
        .find_map(|(entity, label)| (label.0 == name).then_some(entity))
        .unwrap_or_else(|| panic!("missing scene entity {name}"))
}

fn click_sample(editor: &mut Editor, id: &str, renderer: Option<&mut SceneRenderer>) {
    editor.click("Menu_File");
    editor.click("MenuSub_file-samples");
    editor.click_with_renderer(id, renderer);
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave, "{id}");
}

fn choose_sample(editor: &mut Editor, id: &str, mut renderer: Option<&mut SceneRenderer>) {
    let previous_path = editor.state.active_scene_path.clone();
    let previous_title = editor.state.active_scene_name.clone();
    let draft = editor.state.selected;
    let undo_depth = editor.history();

    click_sample(editor, id, renderer.as_deref_mut());
    editor.click("SceneLeaveCancel");
    assert_eq!(editor.state.active_modal, ActiveModal::None, "{id}");
    assert_eq!(editor.state.active_scene_path, previous_path, "{id}");
    assert_eq!(editor.state.active_scene_name, previous_title, "{id}");
    assert_eq!(editor.state.selected, draft, "{id}");
    assert_eq!(editor.history(), undo_depth, "{id}");
    assert!(editor.state.scene_dirty, "{id}");

    click_sample(editor, id, renderer.as_deref_mut());
    editor.click_with_renderer("SceneLeaveDiscard", renderer);
    assert_eq!(editor.state.active_modal, ActiveModal::None, "{id}");
    assert!(!editor.state.scene_dirty, "{id}");
    assert_eq!(editor.history(), 0, "{id}");
    assert!(editor.app.world.get_entity(draft.unwrap()).is_err(), "{id}");
}

fn open_scene_picker(editor: &mut Editor, query: &str) {
    editor.click("Menu_File");
    editor.click("OpenSceneBtn");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneOpen);
    editor.input.handle_ime_commit(query, &mut editor.state);
}

#[test]
fn file_open_distinguishes_imported_sun_temple_from_same_named_documents() {
    let mut editor = Editor::dirty();
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).expect("importing ORCA scenes requires a GPU device");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let imported = copy_sample_file(&editor, "assets/orca-suntemple/scenes/Main.mscene");
    let editable = imported.with_extension("mscene.ron");
    fs::copy(repository().join("crates/me-scene/tests/fixtures/sun-temple-v2.ron"), &editable).unwrap();
    let binary = imported.with_extension("mscene.bin");
    me_scene::format::save_scene_bin(&binary, &crate::canvas_ops::new_2d_template()).unwrap();
    copy_sample_file(&editor, "assets/orca-suntemple/scenes/Exterior.mscene");
    copy_sample_file(&editor, "assets/orca-suntemple/Models/suntemple_m41.glb");
    copy_sample_file(&editor, "assets/orca-suntemple/Textures/kloofendal_48d_partly_cloudy_puresky_2k.hdr");
    let root = imported.parent().unwrap().parent().unwrap().to_owned();
    editor.state = crate::state::EditorState::for_project(root.clone(), root);
    editor.app = crate::build_editor_app(true);
    editor.state.new_2d_scene(&mut editor.app);
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let original = fs::read(&imported).unwrap();
    let draft = (editor.state.selected, editor.history());
    editor.state.refresh_assets();

    open_scene_picker(&mut editor, "scenes/Main.mscene");
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 880.0, 640.0);
    for (row, suffix) in [" [Imported]", ".bin", ".ron"].into_iter().enumerate() {
        let id = format!("SceneOpenRow{row}::lbl");
        let node = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
        assert!(matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == &format!("scenes/Main.mscene{suffix}")));
    }
    editor.click_with_renderer("SceneOpenRow0", Some(&mut renderer));
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    editor.click("SceneLeaveCancel");
    assert!(editor.state.scene_dirty);
    assert_eq!((editor.state.selected, editor.history()), draft);

    open_scene_picker(&mut editor, "scenes/Main.mscene.bin");
    editor.click_with_renderer("SceneOpenConfirm", Some(&mut renderer));
    editor.click_with_renderer("SceneLeaveDiscard", Some(&mut renderer));
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&binary));

    open_scene_picker(&mut editor, "scenes/Main.mscene.ron");
    editor.click_with_renderer("SceneOpenConfirm", Some(&mut renderer));
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&editable));
    let sun = named_entity(&mut editor, "MediterraneanSun");
    assert_eq!(editor.app.world.get::<DirectionalLight>(sun).unwrap().intensity, 3.5);

    open_scene_picker(&mut editor, "scenes/Main.mscene");
    editor.click_with_renderer("SceneOpenRow0", Some(&mut renderer));
    assert_eq!(editor.state.active_scene_name, "UE4 Sun Temple (Rotunda Interior)");
    assert!(editor.state.active_scene_path.is_none() && !editor.state.scene_dirty);
    let sun = named_entity(&mut editor, "Temple Sun");
    assert_eq!(editor.app.world.get::<DirectionalLight>(sun).unwrap().intensity, 5.5);
    assert_eq!((editor.state.tools.ambient_intensity, editor.state.tools.ibl_intensity), (0.5, 0.85));
    assert!(matches!(&editor.state.scene_environment_hdr, crate::scene_ops::EnvironmentHdr::Legacy { .. }));
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![editable, binary]);

    open_scene_picker(&mut editor, "scenes/Exterior.mscene");
    editor.click_with_renderer("SceneOpenConfirm", Some(&mut renderer));
    assert_eq!(editor.state.active_scene_name, "UE4 Sun Temple (Exterior)");
    assert_eq!(editor.state.tools.exposure_ev, -0.22);
    assert!(matches!(&editor.state.scene_environment_hdr, crate::scene_ops::EnvironmentHdr::Legacy { .. }));
    assert_eq!(fs::read(&imported).unwrap(), original);
}

#[test]
fn file_open_saves_imported_copy_without_reusing_the_selected_path() {
    use winit::keyboard::{KeyCode, ModifiersState};

    for remove_target in [false, true] {
        let mut editor = Editor::dirty();
        let folder = editor.state.assets_root.join("scenes");
        let source = folder.join("Imported.mscene");
        let target = folder.join("Imported.mscene.ron");
        let copy = folder.join("Imported_2.mscene.ron");
        fs::write(&source, b"legacy").unwrap();
        me_scene::format::save_scene_ron(&target, &crate::canvas_ops::new_2d_template()).unwrap();
        let target_bytes = fs::read(&target).unwrap();
        editor.state.active_scene_name = "Imported: Lobby".into();
        editor.state.scene_document.legacy_scene_source = Some(source.clone());
        editor.state.refresh_assets();

        open_scene_picker(&mut editor, "Imported.mscene.ron");
        editor.click("SceneOpenRow0");
        assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
        assert!(!copy.exists());
        if remove_target { fs::remove_file(&target).unwrap(); }
        editor.click("SceneLeaveSave");
        assert_eq!(editor.state.active_modal, ActiveModal::None);
        assert!(!editor.state.scene_dirty);
        assert_eq!(fs::read(&source).unwrap(), b"legacy");
        let copy_meta = me_asset::AssetMeta::sidecar_path(&copy);
        let meta_bytes = fs::read(&copy_meta).unwrap();
        assert_eq!(me_scene::format::load_scene_ron(&copy).unwrap().name, "Imported: Lobby");
        assert!(editor.state.scene_document.legacy_scene_source.is_none());

        if remove_target {
            assert_eq!(editor.state.active_scene_path.as_ref(), Some(&copy));
            assert!(editor.state.console_logs.iter().any(|entry| entry.level == "ERR"
                && entry.message.starts_with("Open ") && entry.message.contains("Imported.mscene.ron")));
            let saved = me_scene::format::load_scene_ron(&copy).unwrap();
            editor.state.spawn_gameobject("empty", None, &mut editor.app);
            editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
            assert_eq!(editor.state.active_modal, ActiveModal::None);
            assert!(!editor.state.scene_dirty && !target.exists());
            assert_eq!(fs::read(&source).unwrap(), b"legacy");
            assert_eq!(fs::read(&copy_meta).unwrap(), meta_bytes);
            assert_eq!(me_scene::format::load_scene_ron(&copy).unwrap().entities.len(), saved.entities.len() + 1);
        } else {
            assert_eq!(editor.state.active_scene_path.as_ref(), Some(&target));
            assert_eq!(fs::read(&target).unwrap(), target_bytes);
        }
    }
}

#[test]
fn file_open_rechecks_imported_scene_after_leave_without_stopping_play_on_failure() {
    let mut editor = Editor::dirty();
    let path = editor.state.assets_root.join("scenes/Main.mscene");
    fs::write(&path, br#"{"world":{"entities":[]}}"#).unwrap();
    editor.state.refresh_assets();
    editor.state.enter_play_mode_with(&mut editor.app, |_, _, _| Ok(()));
    let runtime = editor.app.world.spawn((SceneName("Play-only entity".into()),)).id();
    let history = editor.history();
    for (replacement, error) in [
        (Some(b"{".as_slice()), "Invalid scene JSON"),
        (Some(br#"{"world":{"entities":[{"name":"External","components":{"MeshRenderer":{"mesh":"Assets/../Other.glb"}}}]}}"#.as_slice()), "InvalidRelativePath"),
        (None, "Open "),
    ] {
        open_scene_picker(&mut editor, "scenes/Main.mscene");
        editor.click("SceneOpenRow0");
        assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
        if let Some(bytes) = replacement { fs::write(&path, bytes).unwrap(); }
        else { fs::remove_file(&path).unwrap(); }
        editor.click("SceneLeaveDiscard");
        assert!(editor.state.is_playing && editor.state.play_restore.pre_play_dirty);
        assert!(editor.app.world.get::<SceneName>(runtime).is_some());
        assert_eq!(editor.history(), history);
        assert!(editor.state.scene_document.recent_scenes.paths.is_empty());
        assert!(editor.state.console_logs.iter().any(|entry| entry.level == "ERR" && entry.message.contains(error)));
    }
}

#[test]
fn file_open_rejects_invalid_targets_before_stopping_play_or_resetting_mixer() {
    use me_project::audio_mixer::{MixerGroupId, SceneLoadMixerPolicy};
    let mut editor = Editor::dirty();
    let scenes = editor.state.assets_root.join("scenes");
    let native = scenes.join("Duplicate.mscene.ron");
    let legacy = scenes.join("Corrupt.mscene");
    let mut document = crate::canvas_ops::new_2d_template();
    document.entities.push(document.entities[0].clone());
    fs::write(&native, ron::to_string(&document).unwrap()).unwrap();
    fs::write(&legacy, b"{").unwrap();
    editor.state.refresh_assets();
    editor.state.scene_dirty = false;
    editor.state.enter_play_mode_with(&mut editor.app, |_, _, _| Ok(()));
    assert!(editor.state.is_playing && !editor.state.play_restore.pre_play_dirty);
    let runtime = editor.app.world.spawn((SceneName("Play-only entity".into()),)).id();
    assert!(editor.state.mixer.add_snapshot().unwrap());
    let snapshot = editor.state.mixer.selected;
    editor.state.mixer.asset.scene_load_policy = SceneLoadMixerPolicy::ResetToStartupSnapshot;
    editor.state.mixer.solo.insert(MixerGroupId::MUSIC);

    for (path, pending_refresh, expected_error) in [
        (&native, false, "duplicate scene entity ID"),
        (&native, true, "duplicate scene entity ID"),
        (&legacy, true, "Invalid scene JSON"),
    ] {
        if pending_refresh { editor.state.reload_prefab_sources(&mut editor.app); }
        open_scene_picker(&mut editor, path.file_name().unwrap().to_str().unwrap());
        let log_count = editor.state.console_logs.len();
        editor.click("SceneOpenRow0");
        assert_eq!(editor.state.active_modal, ActiveModal::None);
        assert!(editor.state.is_playing);
        assert_eq!(editor.state.pending_prefab_reload, pending_refresh);
        assert!(editor.app.world.get::<SceneName>(runtime).is_some());
        assert_eq!(editor.state.mixer.selected, snapshot);
        assert!(editor.state.mixer.solo.contains(&MixerGroupId::MUSIC));
        assert!(editor.state.scene_document.recent_scenes.paths.is_empty());
        assert!(editor.state.console_logs.iter().skip(log_count).any(|entry| {
            entry.level == "ERR" && entry.message.contains(expected_error) && entry.message.contains(path.file_name().unwrap().to_str().unwrap())
        }));
    }

    document.entities.pop();
    fs::write(&native, ron::to_string(&document).unwrap()).unwrap();
    open_scene_picker(&mut editor, "Duplicate.mscene.ron");
    editor.click("SceneOpenRow0");
    assert!(!editor.state.is_playing);
    assert!(!editor.state.pending_prefab_reload);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&native));
}

#[test]
fn file_new_2d_scene_creates_an_unsaved_orthographic_scene_and_saves_in_assets_scenes() {
    let mut editor = Editor::dirty();
    editor.state.reset_default_scene(&mut editor.app);
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let old_title = editor.state.active_scene_name.clone();
    let draft = editor.state.selected.unwrap();
    let undo_depth = editor.history();

    for choice in ["SceneLeaveCancel", "SceneLeaveDiscard"] {
        editor.click("Menu_File");
        editor.click("New2DSceneBtn");
        assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
        assert_eq!(editor.state.active_scene_name, old_title);
        assert_eq!(editor.state.selected, Some(draft));
        assert!(!editor.state.scene_is_2d);
        assert_eq!(editor.history(), undo_depth);
        editor.click(choice);
        assert_eq!(editor.state.active_modal, ActiveModal::None);
    }

    let output = editor.state.assets_root.join("scenes/NewScene2D.mscene.ron");
    assert_eq!(editor.state.active_scene_name, "NewScene2D.mscene.ron");
    assert!(editor.state.active_scene_path.is_none() && !output.exists());
    assert!(editor.state.scene_is_2d && editor.state.rect_tool && !editor.state.scene_is_iso);
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.history(), 0);
    assert!(editor.app.world.get_entity(draft).is_err());

    let camera = named_entity(&mut editor, "Main Camera 2D");
    let component = editor.app.world.get::<Camera3D>(camera).unwrap();
    assert_eq!(component.projection, CameraProjection::Orthographic);
    assert_eq!(editor.state.selected, Some(camera));
    assert_eq!(editor.app.world.resource::<ExtractedScene>().active_camera, Some(camera));
    assert!(editor.app.world.get::<me_audio::AudioListener>(camera).is_some());

    let other_folder = editor.state.assets_root.join("Other");
    fs::create_dir_all(&other_folder).unwrap();
    editor.state.open_folder(other_folder.clone());
    editor.click("Menu_File");
    editor.click("SaveSceneBtn");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&output));
    assert!(me_asset::AssetMeta::sidecar_path(&output).is_file());
    assert!(!other_folder.join("NewScene2D.mscene.ron").exists());
    let saved = me_scene::load_scene_ron(&output).unwrap();
    assert_eq!(saved.name, "NewScene2D");
    assert_eq!(saved.entities.len(), 1);
    assert_eq!(saved.entities[0].name, "Main Camera 2D");
    assert_eq!(saved.entities[0].camera.as_ref().unwrap().projection, CameraProjection::Orthographic);
}

#[test]
fn file_sample_menu_opens_canvas_and_physics_documents() {
    let mut editor = Editor::dirty();
    crate::headless_canvas::copy_fixture(
        &repository().join("assets/canvas-2d-mvp"),
        &editor.state.assets_root.join("canvas-2d-mvp"),
    ).unwrap();
    let canvas_path = editor.state.project_root.join(crate::scene_document::CANVAS_SAMPLE);
    choose_sample(&mut editor, "LoadCanvas2DMvpBtn", None);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&canvas_path));
    assert!(editor.state.scene_is_2d);
    assert_eq!(editor.selected(), "Main Camera 2D");
    let canvas = named_entity(&mut editor, "HUD_Canvas");
    let button = named_entity(&mut editor, "BottomCenter_SwapBtn");
    assert!(editor.app.world.get::<me_scene::UiCanvas>(canvas).is_some());
    assert!(editor.app.world.get::<me_scene::UiButton>(button).is_some());

    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let physics_path = copy_sample_file(&editor, crate::physics_2d::SAMPLE);
    choose_sample(&mut editor, "LoadPhysics2DMvpBtn", None);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&physics_path));
    assert!(editor.state.scene_is_2d && !editor.state.rect_tool);
    assert_eq!(editor.state.focus_panel, FocusPanel::Scene);
    assert!(editor.state.dock.is_tab_active("scene_view"));
    assert_eq!(editor.selected(), "MainCamera2D");
    let body = named_entity(&mut editor, "Dynamic_Crate");
    let sensor = named_entity(&mut editor, "Sensor_DropGate");
    assert_eq!(
        editor.app.world.get::<me_physics::RigidBody2D>(body).unwrap().kind,
        me_physics::BodyKind::Dynamic,
    );
    assert!(editor.app.world.get::<me_physics::Collider2D>(sensor).unwrap().is_sensor);
}

#[test]
fn failed_file_physics_sample_reload_preserves_draft_and_view_tools() {
    let mut editor = Editor::dirty();
    let sample = copy_sample_file(&editor, crate::physics_2d::SAMPLE);
    choose_sample(&mut editor, "LoadPhysics2DMvpBtn", None);

    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.state.set_rect_tool(true);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    let draft = editor.state.selected;
    let undo_depth = editor.history();
    fs::write(&sample, b"corrupt physics scene").unwrap();

    click_sample(&mut editor, "LoadPhysics2DMvpBtn", None);
    editor.click("SceneLeaveDiscard");
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&sample));
    assert_eq!(editor.state.selected, draft);
    assert_eq!(editor.history(), undo_depth);
    assert!(editor.state.scene_dirty && editor.state.rect_tool);
    assert_eq!(editor.state.focus_panel, FocusPanel::Hierarchy);
}

struct LegacySample {
    id: &'static str,
    pack: &'static str,
    scene: &'static str,
    title: &'static str,
    mesh: &'static str,
    mesh_file: &'static str,
    key_light: &'static str,
    light_intensity: f32,
    camera_fov: f32,
}

#[test]
fn file_sample_menu_opens_each_legacy_scene_with_its_camera_mesh_and_lighting() {
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).expect("legacy sample loader requires a GPU device");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut editor = Editor::dirty();
    for sample in [
        LegacySample {
            id: "LoadPbrGalleryBtn",
            pack: "pbr-showcase",
            scene: "Main.mscene",
            title: "Khronos PBR Showcase (Gallery)",
            mesh: "Gallery_Floor",
            mesh_file: "studio_floor.glb",
            key_light: "Gallery Key Sun",
            light_intensity: 3.8,
            camera_fov: 46.0,
        },
        LegacySample {
            id: "LoadPbrCalibBtn",
            pack: "pbr-showcase",
            scene: "Calibration.mscene",
            title: "Khronos PBR Showcase (Calibration Matrix)",
            mesh: "Studio_Floor",
            mesh_file: "studio_floor.glb",
            key_light: "Studio Calibration Key",
            light_intensity: 3.2,
            camera_fov: 42.0,
        },
        LegacySample {
            id: "LoadForestMorningBtn",
            pack: "pine-forest",
            scene: "Main.mscene",
            title: "Next-Gen Pine Forest (Golden Morning)",
            mesh: "Terrain_ForestFloor",
            mesh_file: "terrain_forest_floor.glb",
            key_light: "Golden Morning Sun",
            light_intensity: 7.2,
            camera_fov: 50.0,
        },
        LegacySample {
            id: "LoadForestMistyBtn",
            pack: "pine-forest",
            scene: "Misty.mscene",
            title: "Next-Gen Pine Forest (Misty Twilight)",
            mesh: "TrailLantern_0_trail_lantern",
            mesh_file: "trail_lantern.glb",
            key_light: "Twilight Pine Moonlight",
            light_intensity: 1.35,
            camera_fov: 50.0,
        },
        LegacySample {
            id: "LoadSunTempleBtn",
            pack: "orca-suntemple",
            scene: "Main.mscene",
            title: "UE4 Sun Temple (Rotunda Interior)",
            mesh: "M_StoneCeiling_Inst",
            mesh_file: "suntemple_m41.glb",
            key_light: "Temple Sun",
            light_intensity: 5.5,
            camera_fov: 60.0,
        },
        LegacySample {
            id: "LoadSunTempleExtBtn",
            pack: "orca-suntemple",
            scene: "Exterior.mscene",
            title: "UE4 Sun Temple (Exterior)",
            mesh: "M_StoneCeiling_Inst",
            mesh_file: "suntemple_m41.glb",
            key_light: "Temple Sun",
            light_intensity: 5.5,
            camera_fov: 50.0,
        },
        LegacySample {
            id: "LoadBistroDayBtn",
            pack: "orca-bistro",
            scene: "Main.mscene",
            title: "Amazon Lumberyard Bistro (Day)",
            mesh: "LMBR_0000002_Mesh",
            mesh_file: "bistro_m000.glb",
            key_light: "Bistro Sun",
            light_intensity: 8.36,
            camera_fov: 45.0,
        },
        LegacySample {
            id: "LoadBistroNightBtn",
            pack: "orca-bistro",
            scene: "Night.mscene",
            title: "Amazon Lumberyard Bistro (Night)",
            mesh: "LMBR_0000002_Mesh",
            mesh_file: "bistro_m000.glb",
            key_light: "Bistro Sun",
            light_intensity: 0.84,
            camera_fov: 45.0,
        },
    ] {
        // The original manifests and one representative GLB per entry exercise the real
        // loader without copying the full asset packs or writing their import caches.
        let scene_path = copy_sample_file(&editor, &format!("assets/{}/scenes/{}", sample.pack, sample.scene));
        let mesh_path = format!("assets/{}/Models/{}", sample.pack, sample.mesh_file);
        copy_sample_file(&editor, &mesh_path);
        let night = sample.id == "LoadBistroNightBtn";
        let emissive_material = editor.state.assets_root.join("orca-bistro/Materials/bistro_m000_pbr.mmat");
        if night {
            fs::create_dir_all(emissive_material.parent().unwrap()).unwrap();
            fs::write(&emissive_material, r#"{"emissive":[0.25,0.5,1.0],"emissive_strength":2.0}"#).unwrap();
        }
        choose_sample(&mut editor, sample.id, Some(&mut renderer));

        assert_eq!(editor.state.active_scene_name, sample.title, "{}", sample.id);
        assert!(editor.state.active_scene_path.is_none() && !editor.state.scene_is_2d, "{}", sample.id);
        assert_eq!(editor.state.current_dir, scene_path.parent().unwrap(), "{}", sample.id);
        let camera = named_entity(&mut editor, "Main Camera");
        let camera = editor.app.world.get::<Camera3D>(camera).unwrap();
        assert_eq!(camera.projection, CameraProjection::Perspective, "{}", sample.id);
        assert_eq!(camera.fov_y_degrees, sample.camera_fov, "{}", sample.id);

        let mesh_entity = named_entity(&mut editor, sample.mesh);
        let mesh = editor.app.world.get::<MeshRenderer>(mesh_entity).unwrap();
        let source = renderer.mesh_metadata(mesh.mesh_id).and_then(|meta| meta.source_path.as_deref());
        assert_eq!(source, Some(mesh_path.as_str()), "{}", sample.id);
        if night {
            assert_eq!(mesh.emissive, [0.5, 1.0, 2.0]);
            editor.state.apply_material_to(&[mesh_entity], &emissive_material, &mut editor.app, Some(&mut renderer)).unwrap();
            assert_eq!(editor.app.world.get::<MeshRenderer>(mesh_entity).unwrap().emissive, [0.5, 1.0, 2.0]);
        }

        let light = named_entity(&mut editor, sample.key_light);
        let intensity = editor.app.world.get::<DirectionalLight>(light).unwrap().intensity;
        assert!((intensity - sample.light_intensity).abs() < 1e-4, "{}: {intensity}", sample.id);
        let view = crate::build_viewport_scene(&editor.app, &editor.state, true, 1.0);
        assert_eq!(view.env.emissive_scale, if night { 1.25 } else { 1.0 }, "{}", sample.id);
        if sample.pack == "orca-suntemple" {
            let lights = editor.app.world.query::<&PointLight>().iter(&editor.app.world).map(|light| (light.intensity, light.range)).collect::<Vec<_>>();
            assert_eq!(lights, [(10.0, 8.0); 9], "{}", sample.id);
            let env = &editor.state.tools;
            assert_eq!((env.ambient_intensity, env.ibl_intensity), (0.5, 0.85));
            assert_eq!((env.exposure_ev, env.ssao_radius), if sample.scene == "Main.mscene" { (-0.1, 0.36) } else { (-0.22, 0.42) });
        }

        editor.state.spawn_gameobject("empty", None, &mut editor.app);
    }
}
