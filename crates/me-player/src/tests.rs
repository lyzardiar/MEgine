use super::*;
use me_app::Time;
use me_base::Vec2;
use me_physics::{PhysicsWorld2D, QueryFilter2D};
use me_scene::SceneName;

mod async_data;
mod render_texture_v57;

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
