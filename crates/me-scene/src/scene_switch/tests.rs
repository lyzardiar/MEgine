use super::*;
use crate::{SceneName, capture_scene_document, restore_scene_snapshot, save_scene_ron};
use me_base::{Vec2, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId};
use me_physics::{PhysicsSettings2D, PhysicsWorld2D, RigidBody2D};
use me_project::Project;
use me_script::{ScriptComponents, ScriptHost, ScriptSlot};
use me_script::model::{ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue};
use std::{cell::Cell, fs, path::PathBuf};

fn scene(project: &Path, name: &str, gravity: [f32; 2]) -> SceneAsset {
    let mut world = World::new();
    world.insert_resource(PhysicsSettings2D { gravity, ..Default::default() });
    let script_path = format!("scripts/{name}.js");
    fs::write(project.join(&script_path), format!("export default {{ onDestroy(ctx) {{ ctx.log.info({name:?}); }} }};")).unwrap();
    me_asset::AssetMeta::for_path(&script_path, me_asset::ImporterKind::Script).write(&project.join(&script_path)).unwrap();
    let root = world.spawn((LocalTransform::IDENTITY, SceneRecordId(1), SceneName(name.to_owned()), RigidBody2D::default())).id();
    let child = world.spawn((LocalTransform::from_translation(Vec3::X), SceneRecordId(2), ParentEntity(root))).id();
    let fields = vec![ScriptFieldEntry { name: "child".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(child, 2)) }];
    world.entity_mut(root).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path, fields, ..Default::default() }], 2));
    capture_scene_document(&mut world, name)
}

fn advance(world: &mut World, request: SceneSwitchTarget, expected_count: usize, fail: bool, seen: &Cell<usize>) -> Option<SceneChangeKind> {
    assert!(world.resource_mut::<SceneSwitchQueue>().request(request));
    apply_pending_with(world, |scratch, project, _, kind| {
        assert_eq!(target_entities(scratch).len(), expected_count, "{kind:?}");
        assert!(take_checked_animation_sprites(scratch, &project.join("other")).is_none());
        assert_eq!(take_checked_animation_sprites(scratch, project).is_some(), kind == SceneChangeKind::Single);
        assert!(take_checked_animation_sprites(scratch, project).is_none());
        if fail { Err("injected presentation failure".into()) } else { Ok(()) }
    }, |_, kind, _, replacement| {
        assert_eq!(replacement.is_some(), kind == SceneChangeKind::Single);
        seen.set(seen.get() + 1);
    }, |world, _, kind| {
        assert_eq!(target_entities(world).len(), expected_count, "{kind:?}");
        seen.set(seen.get() + 1);
    })
}

fn assert_error(world: &World, code: &str) {
    let error = world.resource::<SceneSwitchQueue>().last_error.as_ref().unwrap();
    assert_eq!(error.code, code, "{error}");
}

fn destroy_log(world: &mut World) -> Vec<String> {
    world.non_send_mut::<ScriptHost>().drain_logs().into_iter().map(|log| log.message).collect()
}

#[test]
fn async_completion_fault_keeps_the_slot_diagnostic_and_settled_promise() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = verify::prepare(stage.path()).unwrap().canonicalize().unwrap();
    let catalog = Project::open(&root).unwrap().scene_list().unwrap().catalog;
    let main = scene(&root, "main", [0.0, 0.0]);
    fs::write(root.join("scripts/main.js"), r#"
        export default { onAwake(ctx) {
            const load = ctx.scene.loadAsync(1, { onComplete() { throw new Error("completion fault"); } });
            load.promise.then(scene => me.log.info("settled:" + scene.name));
        }};
    "#).unwrap();
    let mut world = me_app::App::new().world;
    restore_scene_snapshot(&mut world, &main);
    let options = ScriptSessionOptions::player(&root, None).with_adapter(crate::SceneScriptHost);
    let dest = active_scene(&catalog, &catalog.resolve(&SceneAddress::Index(1)).unwrap().path);
    begin(&mut world, catalog, verify::OUTPOST, options.clone(), 0);
    me_script::begin_play_session(&mut world, options).unwrap();
    let mut queue = world.resource::<me_script::AsyncSceneLoadQueue>().clone();
    let request = queue.take_next().unwrap_or_else(|| panic!("{:?}", destroy_log(&mut world)));
    queue.push_complete(request.id, dest);
    me_script::flush_scene_load_callbacks(&mut world);
    let messages = destroy_log(&mut world);
    assert!(messages.iter().any(|message| message == "settled:Sanctum"), "{messages:?}");
    assert!(messages.iter().any(|message| message.contains("completion fault")), "{messages:?}");
}

#[test]
fn deferred_single_stages_and_publishes_on_the_activation_frame() {
    use me_script::AsyncSceneLoadQueue;
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = verify::prepare(stage.path()).unwrap().canonicalize().unwrap();
    let catalog = Project::open(&root).unwrap().scene_list().unwrap().catalog;
    let incoming = scene(&root, "incoming", [0.0, 0.0]);
    let next = catalog.resolve(&SceneAddress::Index(1)).unwrap();
    save_scene_ron(&root.join(next.load_path()), &incoming).unwrap();
    let options = ScriptSessionOptions::player(&root, None).with_adapter(crate::SceneScriptHost);
    let mut world = me_app::App::new().world;
    begin(&mut world, catalog, verify::OUTPOST, options.clone(), 0);
    me_script::begin_play_session(&mut world, options).unwrap();
    let mut queue = world.resource::<AsyncSceneLoadQueue>().clone();
    let request = queue.enqueue(SceneSwitchTarget::Index(1), false, false).unwrap();
    queue.enqueue(SceneSwitchTarget::Index(0), false, true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let wait = |world: &mut World| {
        assert_eq!(apply_pending_with(world, |_, _, _, _| panic!("early preflight"),
            |_, _, _, _| panic!("early teardown"), |_, _, _| panic!("early publication")), None);
    };
    loop {
        wait(&mut world);
        let events = queue.drain_events();
        assert!(events.iter().all(|event| event.error.is_none()), "{events:?}");
        if events.iter().any(|event| event.id == request && event.phase == "ready") { break; }
        assert!(std::time::Instant::now() < deadline, "scene did not finish reading");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    wait(&mut world);
    assert!(queue.activate(request));
    let phase = Cell::new(0);
    let changed = apply_pending_with(&mut world, |scratch, _, _, kind| {
        assert_eq!(phase.replace(1), 0);
        assert_eq!(kind, SceneChangeKind::Single);
        assert_eq!(target_entities(scratch).len(), 2);
        Ok(())
    }, |_, _, _, replacement| {
        assert!(replacement.is_some());
        assert_eq!(phase.replace(2), 1);
    }, |world, _, _| {
        assert_eq!(phase.replace(3), 2);
        assert_eq!(target_entities(world).len(), 2);
    });
    assert_eq!(changed, Some(SceneChangeKind::Single));
    assert_eq!(phase.get(), 3);
    assert!(queue.is_tearing_down());
    assert!(world.resource_mut::<AsyncSceneLoadQueue>().take_next().is_none());
    assert!(!world.resource::<AsyncSceneLoadQueue>().is_tearing_down());
}

#[test]
fn pst_07_single_scene_replacement_publishes_new_f0_after_startup() {
    use me_vfx::{ParticleBurst, ParticlePlugin2D, ParticleState2D, ParticleSystem2D, get_particle_state_2d, initialize_particle_simulation_2d};

    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_f1cc7f3b/task_03335691/single-scene");
    let root = verify::prepare(&output).unwrap().canonicalize().unwrap();
    let project = Project::open(&root).unwrap();
    let catalog = project.scene_list().unwrap().catalog;
    let mut incoming = scene(&root, "incoming", [0.0, 0.0]);
    let config = ParticleSystem2D { rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default() };
    incoming.entities.iter_mut().find(|record| record.stable_id == 1).unwrap().particle_system_2d = Some(config.clone());
    fs::write(root.join("scripts/incoming.js"), r#"
        export default { onAwake(ctx) { ctx.log.info('incoming awake:' + ME.getParticleState2D(ctx.entity)); } };
    "#).unwrap();
    let next = catalog.resolve(&SceneAddress::Index(1)).unwrap();
    save_scene_ron(&root.join(next.load_path()), &incoming).unwrap();
    let mut app = me_app::App::new();
    app.add_plugin(ParticlePlugin2D);
    let old = app.world.spawn((LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, SceneRecordId(1), config)).id();
    let options = ScriptSessionOptions::player(&root, None).with_adapter(crate::SceneScriptHost);
    begin(&mut app.world, catalog, verify::OUTPOST, options.clone(), 0);
    me_script::begin_play_session(&mut app.world, options).unwrap();
    initialize_particle_simulation_2d(&mut app.world).unwrap();
    app.tick_fixed_once();
    let state = |count| Some(ParticleState2D { particle_count: count, is_paused: false, is_playing: true });
    assert_eq!(get_particle_state_2d(&app.world, old), state(2));
    assert_eq!(advance(&mut app.world, SceneSwitchTarget::Index(1), 2, false, &Cell::new(0)), Some(SceneChangeKind::Single));
    assert_eq!(destroy_log(&mut app.world), ["incoming awake:null"]);
    let current = app.world.query_filtered::<Entity, me_ecs::With<ParticleSystem2D>>().single(&app.world).unwrap();
    assert_ne!(old, current);
    assert_eq!(get_particle_state_2d(&app.world, old), None);
    assert_eq!(get_particle_state_2d(&app.world, current), state(0));
    app.tick_fixed_once();
    assert_eq!(get_particle_state_2d(&app.world, current), state(2));
}

#[test]
fn additive_transaction_isolates_instances_and_preserves_single_atomicity() {
    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_04b4849d/unit");
    let root = verify::prepare(&output).unwrap().canonicalize().unwrap();
    let project = Project::open(&root).unwrap();
    let catalog = project.scene_list().unwrap().catalog;
    let main_scene = scene(&root, "main", [0.0, -7.0]);
    let overlay_scene = scene(&root, "overlay", [0.0, -30.0]);
    let overlay_entry = catalog.resolve(&SceneAddress::Index(1)).unwrap();
    save_scene_ron(&root.join(overlay_entry.load_path()), &overlay_scene).unwrap();
    let options = ScriptSessionOptions::player(&root, None);
    let mut world = me_app::App::new().world;
    me_physics::reset_physics_2d(&mut world, main_scene.physics_2d);
    let main = restore_scene_snapshot(&mut world, &main_scene)[&1];
    begin(&mut world, catalog, verify::OUTPOST, options.clone(), 0);
    me_script::begin_play_session(&mut world, options).unwrap();
    resources::synchronize(&mut world);
    let velocity = Vec2::new(3.0, 4.0);
    world.resource_mut::<PhysicsWorld2D>().set_body_velocity(main, velocity);
    let seen = Cell::new(0);
    let load = || SceneSwitchTarget::AdditiveIndex(1);
    assert_eq!(advance(&mut world, SceneSwitchTarget::UnloadAdditive, 0, false, &seen), None);
    assert_eq!(advance(&mut world, load(), 4, true, &seen), None);
    assert_error(&world, "SceneCorruptOrUnsupported");
    assert_eq!(target_entities(&mut world).len(), 2);
    assert_eq!(seen.get(), 0);
    assert_eq!(advance(&mut world, load(), 4, false, &seen), Some(SceneChangeKind::AdditiveLoad));
    let overlay = |world: &mut World| world.query::<(Entity, &SceneName)>().iter(world).find(|(_, name)| name.0 == "overlay").unwrap().0;
    let first = overlay(&mut world);
    let before = *world.get::<SceneInstance>(first).unwrap();
    let first_key = world.get::<SceneRecordId>(first).unwrap().0;
    assert_eq!(before.local_id, world.get::<SceneInstance>(main).unwrap().local_id);
    assert_ne!(first_key, world.get::<SceneRecordId>(main).unwrap().0);
    let child = world.query::<(Entity, &ParentEntity, &SceneInstance)>().iter(&world)
        .find(|(_, _, instance)| instance.local_id == 2 && instance.generation == before.generation).unwrap();
    assert_eq!(child.1.0, first);
    let fields = &world.get::<ScriptComponents>(first).unwrap().slots[0].fields;
    assert_eq!(fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(child.0, world.get::<SceneRecordId>(child.0).unwrap().0)));
    assert_eq!(world.resource::<PhysicsSettings2D>().gravity, [0.0, -7.0]);
    let first_body = world.resource::<PhysicsWorld2D>().body_handle(first).unwrap();

    assert_eq!(advance(&mut world, SceneSwitchTarget::AdditivePathOrName("Sanctum".into()), 0, false, &seen), None);
    assert_eq!(advance(&mut world, SceneSwitchTarget::AdditiveIndex(0), 0, false, &seen), None);
    assert_error(&world, "AdditiveTargetIsMain");
    assert_eq!(advance(&mut world, SceneSwitchTarget::AdditiveIndex(2), 0, false, &seen), None);
    assert_error(&world, if MULTIPLE_ADDITIVE_SCENES { "SceneCorruptOrUnsupported" } else { "AdditiveSlotOccupied" });
    assert_eq!(advance(&mut world, SceneSwitchTarget::Index(2), 0, false, &seen), None);
    assert_eq!(advance(&mut world, SceneSwitchTarget::Index(1), 2, true, &seen), None);
    assert_eq!(advance(&mut world, SceneSwitchTarget::UnloadAdditive, 2, true, &seen), None);
    assert_eq!(overlay(&mut world), first);
    assert!(destroy_log(&mut world).is_empty());
    assert_eq!(seen.get(), 2);

    assert_eq!(advance(&mut world, SceneSwitchTarget::UnloadAdditive, 2, false, &seen), Some(SceneChangeKind::AdditiveUnload));
    assert!(world.get_entity(first).is_err());
    let physics = world.resource::<PhysicsWorld2D>();
    assert_eq!(physics.body_entity(first_body), None);
    assert_eq!(physics.body_velocity(main), Some(velocity));
    assert_eq!(destroy_log(&mut world), ["overlay"]);
    assert_eq!(advance(&mut world, load(), 4, false, &seen), Some(SceneChangeKind::AdditiveLoad));
    let reloaded = overlay(&mut world);
    assert_ne!(reloaded, first);
    assert!(world.get::<SceneInstance>(reloaded).unwrap().generation > before.generation);
    assert_ne!(world.get::<SceneRecordId>(reloaded).unwrap().0, first_key);
    assert_eq!(advance(&mut world, SceneSwitchTarget::Index(1), 2, false, &seen), Some(SceneChangeKind::Single));
    assert_eq!(destroy_log(&mut world), ["overlay", "main"]);
    assert!(world.get_entity(main).is_err());
    assert!(world.get_entity(reloaded).is_err());
    assert!(world.resource::<SceneSwitchQueue>().additive.is_none());

    let outpost_count = read_target(&root, Path::new(verify::OUTPOST)).unwrap().entities.len();
    assert_eq!(advance(&mut world, SceneSwitchTarget::AdditiveIndex(0), 2 + outpost_count, false, &seen), Some(SceneChangeKind::AdditiveLoad));
    unload_additive_for_stop(&mut world);
    assert_eq!(target_entities(&mut world).len(), 2);
    assert!(world.resource::<SceneSwitchQueue>().additive.is_none());
    assert!(!world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::Index(0)));
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
#[test]
fn multiple_additive_scenes_unload_by_address_and_isolate_survivors() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = verify::prepare(stage.path()).unwrap().canonicalize().unwrap();
    let mut project = Project::open(&root).unwrap();
    let first_path = "assets/scenes/Sanctum.mscene.ron";
    let second_path = "assets/alternate/Sanctum.mscene.ron";
    fs::create_dir_all(root.join("assets/alternate")).unwrap();
    let meta = me_asset::AssetMeta::for_path(second_path, me_asset::ImporterKind::Scene);
    meta.write(&root.join(second_path)).unwrap();
    project.manifest.scenes.as_mut().unwrap().push(me_project::ProjectSceneEntry { guid: meta.guid, path: second_path.into(), enabled: true });
    save_scene_ron(&root.join(first_path), &scene(&root, "first", [0.0; 2])).unwrap();
    save_scene_ron(&root.join(second_path), &scene(&root, "second", [0.0; 2])).unwrap();
    let catalog = project.scene_list().unwrap().catalog;
    let options = ScriptSessionOptions::player(&root, None);
    let mut world = me_app::App::new().world;
    let main_scene = scene(&root, "main", [0.0; 2]);
    save_scene_ron(&root.join(verify::OUTPOST), &main_scene).unwrap();
    let main = restore_scene_snapshot(&mut world, &main_scene)[&1];
    begin(&mut world, catalog, verify::OUTPOST, options.clone(), 0);
    me_script::begin_play_session(&mut world, options).unwrap();
    let step = |world: &mut World, target, count, fail| advance(world, target, count, fail, &Cell::new(0));
    let load = |path: &str| SceneSwitchTarget::AdditivePathOrName(path.into());
    let unload = |path: &str| SceneSwitchTarget::UnloadAdditivePathOrName(path.into());
    let latest_path = |world: &World| world.resource::<SceneSwitchQueue>().additive.as_ref().map(|scene| scene.path.clone());

    let mut queue = world.resource::<me_script::AsyncSceneLoadQueue>().clone();
    let deferred = queue.enqueue(load(first_path), true, false).unwrap();
    let poll_async = |world: &mut World, queue: &mut me_script::AsyncSceneLoadQueue| {
        assert_eq!(apply_pending_with(world, |_, _, _, _| panic!("unexpected preflight"),
            |_, _, _, _| panic!("unexpected teardown"), |_, _, _| panic!("unexpected publication")), None);
        queue.drain_events()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let events = poll_async(&mut world, &mut queue);
        assert!(events.iter().all(|event| event.error.is_none()), "{events:?}");
        if events.iter().any(|event| event.id == deferred && event.phase == "ready") { break; }
        assert!(std::time::Instant::now() < deadline, "additive scene did not finish reading");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(step(&mut world, load(first_path), 4, false), Some(SceneChangeKind::AdditiveLoad));
    assert_eq!(step(&mut world, load(second_path), 6, false), Some(SceneChangeKind::AdditiveLoad));
    assert!(queue.activate(deferred));
    let duplicate = queue.enqueue(load(first_path), true, true).unwrap();
    for id in [deferred, duplicate] {
        let events = poll_async(&mut world, &mut queue);
        assert!(events.iter().all(|event| event.error.is_none()), "{events:?}");
        assert!(events.iter().any(|event| event.id == id && event.phase == "complete"), "{events:?}");
    }
    assert_eq!(target_entities(&mut world).len(), 6);
    let mut entities = world.query::<(Entity, &SceneName)>();
    let first = entities.iter(&world).find(|(_, name)| name.0 == "first").unwrap().0;
    let second = entities.iter(&world).find(|(_, name)| name.0 == "second").unwrap().0;
    assert_eq!(latest_path(&world).as_deref(), Some(second_path));
    assert_eq!(step(&mut world, load(first_path), 0, false), None);
    for (address, code) in [("Sanctum", "AmbiguousSceneName"), ("Outpost", "UnloadTargetIsMain"), ("Ghost", "AdditiveSceneNotLoaded")] {
        assert_eq!(step(&mut world, unload(address), 0, false), None);
        assert_error(&world, code);
    }
    assert_eq!(step(&mut world, unload(first_path), 4, true), None);
    assert_error(&world, "SceneCorruptOrUnsupported");
    assert_eq!(target_entities(&mut world).len(), 6);
    assert!(destroy_log(&mut world).is_empty());

    assert_eq!(step(&mut world, unload("assets/scenes/Sanctum"), 4, false), Some(SceneChangeKind::AdditiveUnload));
    assert!(world.get_entity(first).is_err());
    assert!(world.get_entity(main).is_ok() && world.get_entity(second).is_ok());
    assert_eq!(latest_path(&world).as_deref(), Some(second_path));
    assert_eq!(destroy_log(&mut world), ["first"]);
    assert_eq!(step(&mut world, load(first_path), 6, false), Some(SceneChangeKind::AdditiveLoad));
    assert_eq!(step(&mut world, SceneSwitchTarget::UnloadAdditive, 4, false), Some(SceneChangeKind::AdditiveUnload));
    assert_eq!(latest_path(&world).as_deref(), Some(second_path));
    assert_eq!(destroy_log(&mut world), ["first"]);
    assert_eq!(step(&mut world, unload("Sanctum"), 2, false), Some(SceneChangeKind::AdditiveUnload));
    assert_eq!(destroy_log(&mut world), ["second"]);
    assert!(latest_path(&world).is_none());

    for stop in [false, true] {
        assert_eq!(step(&mut world, load(first_path), 4, false), Some(SceneChangeKind::AdditiveLoad));
        assert_eq!(step(&mut world, load(second_path), 6, false), Some(SceneChangeKind::AdditiveLoad));
        if stop {
            unload_additive_for_stop(&mut world);
            assert_eq!(target_entities(&mut world).len(), 2);
        } else {
            assert_eq!(step(&mut world, SceneSwitchTarget::Index(0), 2, false), Some(SceneChangeKind::Single));
            assert!(world.get_entity(main).is_err());
        }
        assert!(latest_path(&world).is_none());
    }
}
