use super::*;
use me_app::Time;
use me_base::Vec2;
use me_physics::{PhysicsWorld2D, QueryFilter2D};
use me_scene::SceneName;

mod async_data;

#[test]
fn desktop_physics_layers_reject_invalid_config_before_script_session() {
    use me_project::physics_layers::PHYSICS_LAYERS_PATH;
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    std::fs::create_dir(root.join("ProjectSettings")).unwrap();
    std::fs::write(root.join(PHYSICS_LAYERS_PATH), "(schema_version:2)").unwrap();
    let mut app = new_player_app(true);
    let before = app.world.get_resource::<me_physics::PhysicsLayerMatrix>().copied();
    let error = begin_player_session(&mut app, root, Some("must-not-start.js".into())).unwrap_err();
    assert!(error.contains("PhysicsLayers.ron"), "{error}");
    assert_eq!(app.world.get_resource::<me_physics::PhysicsLayerMatrix>().copied(), before);
    assert!(!app.world.contains_resource::<me_script::ScriptAssetSources>());
}

#[test]
fn desktop_player_switches_v114_package_scenes_transactionally() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::{Project, ProjectManifest, ProjectSceneEntry, StagingDir};
    use me_scene::scene_switch::{SceneChangeKind, begin, read_target, target_entities};
    use me_script::{SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions};
    use std::fs;

    const START: &str = "assets/scenes/Start.mscene.bin";
    const NEXT: &str = "assets/scenes/Next.mscene.bin";
    let mut world = me_ecs::World::new();
    world.spawn((SceneName("CurrentRig".into()), LocalTransform::IDENTITY));
    let scene_bytes = me_scene::format::encode_scene_bin(&me_scene::capture_scene_document(&mut world, "CurrentRig")).unwrap();
    let legacy = scene_bytes.as_slice();
    assert!(legacy.starts_with(me_scene::format::SCENE_BIN_MAGIC));
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    let scenes = [START, NEXT].into_iter().map(|path| {
        fs::write(root.join(path), legacy).unwrap();
        let meta = AssetMeta::for_path(path, ImporterKind::Scene);
        meta.write(&root.join(path)).unwrap();
        ProjectSceneEntry { guid: meta.guid, path: path.into(), enabled: true }
    }).collect();
    let manifest = ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION, name: "Legacy Player".into(), engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: START.into(), script_entry: String::new(), scenes: Some(scenes),
    };
    me_project::atomic_ron(&root.join(me_project::PROJECT_FILE), &manifest, true).unwrap();
    let mut layers = me_project::physics_layers::ProjectPhysicsLayers::default();
    layers.set_pair(true, 1, 31, false);
    layers.set_pair(false, 3, 3, false);
    fs::create_dir(root.join("ProjectSettings")).unwrap();
    me_project::atomic_ron(&root.join(me_project::physics_layers::PHYSICS_LAYERS_PATH), &layers, true).unwrap();
    let expected = me_physics::PhysicsLayerMatrix { layers_2d: layers.layers_2d, layers_3d: layers.layers_3d };
    let project = Project::open(root).unwrap();
    let mut app = load_app(&project.root, Some(Path::new(START)), true).unwrap();
    let main = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "CurrentRig").unwrap().0;
    let scripts = ScriptSessionOptions::player(&project.root, None).with_adapter(me_scene::SceneScriptHost);
    begin(&mut app.world, project.scene_list().unwrap().catalog, START, scripts, 0);
    begin_player_session(&mut app, &project.root, None).unwrap();
    assert_eq!(app.world.resource::<me_physics::PhysicsLayerMatrix>(), &expected);
    assert!(read_target(&project.root, Path::new(NEXT)).is_ok());

    let request = |world: &mut me_ecs::World, target| assert!(world.resource_mut::<SceneSwitchQueue>().request(target));
    let assert_unchanged = |world: &me_ecs::World, code| {
        let queue = world.resource::<SceneSwitchQueue>();
        let error = queue.last_error.as_ref().unwrap();
        assert_eq!(error.code, code, "{error}");
        assert_eq!(queue.current.path, START);
        assert!(queue.additive.is_none() && world.get_entity(main).is_ok());
    };
    fs::remove_file(root.join(NEXT)).unwrap();
    request(&mut app.world, SceneSwitchTarget::Index(1));
    assert_eq!(scene_switch::advance_with(&mut app.world, |_, _| panic!("missing scene reached preflight")), None);
    assert_unchanged(&app.world, "SceneFileMissing");
    fs::write(root.join(NEXT), &legacy[..legacy.len() / 2]).unwrap();
    request(&mut app.world, SceneSwitchTarget::AdditiveIndex(1));
    assert_eq!(scene_switch::advance_with(&mut app.world, |_, _| panic!("corrupt scene reached preflight")), None);
    assert_unchanged(&app.world, "SceneCorruptOrUnsupported");
    fs::write(root.join(NEXT), legacy).unwrap();
    request(&mut app.world, SceneSwitchTarget::AdditiveIndex(1));
    assert_eq!(scene_switch::advance_with(&mut app.world, |_, _| Err("injected host preflight failure".into())), None);
    assert_unchanged(&app.world, "SceneCorruptOrUnsupported");
    request(&mut app.world, SceneSwitchTarget::AdditiveIndex(1));
    assert_eq!(scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(SceneChangeKind::AdditiveLoad));
    assert_eq!(target_entities(&mut app.world).len(), 2);
    assert!(app.world.get_entity(main).is_ok());
    assert!(app.world.resource::<SceneSwitchQueue>().additive.is_some());
    assert_eq!(app.world.resource::<me_physics::PhysicsLayerMatrix>(), &expected);
    request(&mut app.world, SceneSwitchTarget::Index(1));
    assert_eq!(scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(SceneChangeKind::Single));
    assert_eq!(target_entities(&mut app.world).len(), 1);
    assert!(app.world.get_entity(main).is_err());
    let queue = app.world.resource::<SceneSwitchQueue>();
    assert_eq!(queue.current.path, NEXT);
    assert!(queue.additive.is_none() && queue.last_error.is_none());
    assert_eq!(app.world.resource::<me_physics::PhysicsLayerMatrix>(), &expected);
    end_player_session(&mut app);
}

#[test]
fn pst_native_cooked_scene_replays_particle_state() {
    use me_script::{ScriptComponents, ScriptHost, ScriptSlot};
    use me_vfx::{ParticleBurst, ParticleSystem2D};
    use std::fs;

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_f1cc7f3b/task_03335691");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let script = "assets/pst.js";
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(root.join(script), r#"
        function read(ctx, hook) {
            const state = ME.getParticleState2D(ctx.entity);
            const expected = JSON.stringify(state);
            if (state) state.particleCount = 999;
            const copy = ME.getParticleState2D(ctx.entity);
            if (expected !== JSON.stringify(copy)) throw Error('state changed');
            ctx.log.info(hook + ':' + (copy ? [copy.particleCount, +copy.isPlaying, +copy.isPaused] : 'null'));
        }
        export default {
            onAwake(ctx) { read(ctx, 'awake'); },
            onFixedUpdate(ctx) { read(ctx, 'fixed'); },
            onUpdate(ctx) { read(ctx, 'frame'); },
        };
    "#).unwrap();
    let meta = me_asset::AssetMeta::for_path(script, me_asset::ImporterKind::Script);
    meta.write(&root.join(script)).unwrap();
    let mut world = me_ecs::World::new();
    world.spawn((SceneName("Emitter".into()), LocalTransform::IDENTITY,
        ParticleSystem2D { duration: 0.25, lifetime: [0.25; 2], looping: false, rate_per_second: 0.0,
            bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default() },
        ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: script.into(), script_guid: Some(meta.guid), ..Default::default() }], 2)));
    let scene_file = root.join("pst.mscene.bin");
    me_scene::save_scene_bin(&scene_file, &me_scene::capture_scene_document(&mut world, "PST")).unwrap();
    let mut app = load_app(root, Some(&scene_file), true).unwrap();
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    begin_player_session(&mut app, root, None).unwrap();
    app.tick(0.0);
    app.world.resource_mut::<Time>().fixed_accumulator = 0.125;
    app.tick(0.25);
    app.tick(0.0);
    let logs: Vec<_> = app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|log| log.message).collect();
    assert_eq!(logs, ["awake:null", "frame:0,1,0", "fixed:0,1,0", "fixed:2,1,0", "fixed:2,1,0", "frame:0,0,0", "frame:0,0,0"]);
    end_player_session(&mut app);
}

#[test]
fn skinning_3d_build_app_rejects_active_missing_model_before_scripts() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let mut world = me_ecs::World::new();
    world.spawn((LocalTransform::IDENTITY, me_render::SkinnedMesh3D { model_path: "assets/Missing.glb".into(), ..Default::default() }));
    let scene = me_scene::capture_scene_document(&mut world, "Missing");
    let path = stage.path().join("Missing.mscene.bin");
    me_scene::save_scene_bin(&path, &scene).unwrap();
    let error = build_app(stage.path(), Some(&path), Some("unreachable.js".into())).err().unwrap();
    assert!(error.contains("ModelMissing") && error.contains("Missing.glb"), "{error}");
}

#[test]
fn typescript_fixture_runs_four_uninstrumented_player_frames() {
    const SCENE: &str = "assets/script-debugger-mvp/scenes/Main.mscene.ron";
    const MOVER: &str = "assets/script-debugger-mvp/Scripts/DebugMover.ts";
    const HELPER: &str = "assets/script-debugger-mvp/Scripts/MathHelper.js";
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = stage.path();
    for asset in [SCENE, MOVER, HELPER] {
        let relative = Path::new(asset);
        std::fs::create_dir_all(project.join(relative.parent().unwrap())).unwrap();
        std::fs::copy(source.join(asset), project.join(asset)).unwrap();
        std::fs::copy(source.join(format!("{asset}.meta")), project.join(format!("{asset}.meta"))).unwrap();
    }
    std::fs::copy(source.join("assets/script-debugger-mvp/meproject.ron"), project.join(me_project::PROJECT_FILE)).unwrap();
    let manifest = Project::open(project).unwrap();
    let scene = manifest.scene(None, Role::Player, false).unwrap();
    let mut app = build_app(&manifest.root, Some(&scene.absolute), Some(manifest.manifest.script_entry)).unwrap();
    let actor = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "DebugActor").unwrap().0;
    let hud = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).find(|(_, name)| name.0 == "HudStatusText").unwrap().0;
    assert_eq!(app.world.get::<me_scene::UiText>(hud).unwrap().text, "TS:Edit");
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [-2.0, 0.0, 0.0]);
    for frame in 1..=4 {
        app.tick_fixed_once();
        assert_eq!(app.world.get::<me_scene::UiText>(hud).unwrap().text, format!("TS:F{frame}:D0.25"));
        assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [-2.0 + 0.25 * frame as f32, 0.0, 0.0]);
    }
    assert!(app.world.non_send_mut::<me_script::ScriptHost>().drain_logs().is_empty());
    let cache = std::fs::read_dir(project.join("Library/Cache/scripts")).unwrap();
    let js = cache.map(|entry| entry.unwrap().path()).find(|path| path.extension().is_some_and(|ext| ext == "mjs")).unwrap();
    assert!(!std::fs::read_to_string(js).unwrap().contains("__me_hit"));
    me_script::end_play_session(&mut app.world);
}

#[test]
fn loaded_scene_is_queryable_before_first_tick() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scene = Path::new("assets/physics-2d-mvp/scenes/Main.mscene.ron");
    let app = build_app(&project, Some(scene), None).unwrap();
    let time = app.world.resource::<Time>();
    assert_eq!((time.frame_count, time.fixed_steps_this_frame, time.fixed_accumulator), (0, 0, 0.0));
    let hits = app.world.resource::<PhysicsWorld2D>().raycast_all(Vec2::new(-3.0, 4.5), Vec2::NEG_Y, 10.0, true, QueryFilter2D::default());
    let names: Vec<_> = hits.iter().map(|hit| app.world.get::<SceneName>(hit.entity).unwrap().0.as_str()).collect();
    assert_eq!(names, ["Dynamic_Crate", "Static_Floor"]);
    assert!((hits[0].toi - 1.0).abs() < 1e-5);
}
