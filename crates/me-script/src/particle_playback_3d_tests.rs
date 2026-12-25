use super::*;
use me_ecs::{IntoScheduleConfigs, WorldTransform};
use me_vfx::{ParticleBurst, ParticleRuntime3D, ParticleSystem3D, begin_particle_playback_3d, initialize_particle_simulation_3d, particle_fixed_update_3d, reset_particle_simulation_3d};

#[test]
fn particle_playback_3d_commits_at_fixed_step_and_resets_with_play_session() {
    let project = Project::new();
    project.write("assets/playback.js", r#"
        let fixed = 0;
        let clicks = 0;
        let auto;
        export default {
            onAwake(ctx) {
                auto = ME.findEntityByName("auto");
                ctx.log.info(ctx.playParticles3D());
                ctx.log.info(ME.stopParticles3D(auto));
                ctx.log.info(ME.playParticles3D(ME.findEntityByName("missing")));
                ctx.log.info(ME.playParticles3D(ME.findEntityByName("inactive")));
            },
            onFixedUpdate(ctx) {
                switch (++fixed) {
                    case 2: ctx.stopParticles3D(); ctx.playParticles3D(); break;
                    case 3: ctx.playParticles3D(); ctx.stopParticles3D(); break;
                }
            },
            onCanvasClick(ctx) {
                ctx.log.info(ctx.playParticles3D());
                if (++clicks === 3) throw Error("discard playback request");
            },
        };
    "#);
    let mut app = app();
    app.add_systems(me_app::Stage::FixedUpdate, particle_fixed_update_3d.after(ScriptFixedUpdate));
    let config = ParticleSystem3D {
        play_on_awake: false, looping: false, rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }], ..Default::default()
    };
    let manual = app.world.spawn((TestScene::new("manual", 1), LocalTransform::IDENTITY, WorldTransform::IDENTITY, config.clone(),
        ScriptComponents::from_slots(vec![slot(1, "assets/playback.js")], 2))).id();
    let auto = app.world.spawn((TestScene::new("auto", 2), WorldTransform::IDENTITY, ParticleSystem3D { play_on_awake: true, ..config.clone() })).id();
    app.world.spawn(TestScene::new("missing", 3));
    let parent = app.world.spawn(SceneActive(false)).id();
    app.world.spawn((TestScene::new("inactive", 4), ParentEntity(parent), WorldTransform::IDENTITY, config.clone()));
    begin_particle_playback_3d(&mut app.world);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    assert_eq!(trace(&mut app.world), ["Queued", "Queued", "TargetMissing", "Inactive"]);
    initialize_particle_simulation_3d(&mut app.world).unwrap();

    let state = |app: &App, entity: Entity| {
        let emitter = app.world.resource::<ParticleRuntime3D>().simulation().emitter(entity.to_bits()).unwrap();
        (emitter.fixed_step, emitter.stats.alive)
    };
    assert_eq!(state(&app, manual), (0, 0));
    for expected in [(1, 2), (1, 2), (0, 0)] {
        app.tick_fixed_once();
        assert_eq!(state(&app, manual), expected);
        assert_eq!(state(&app, auto), (0, 0));
    }
    assert_eq!(app.world.get::<ParticleSystem3D>(manual), Some(&config));

    call_canvas_entity_click(&mut app.world, manual, 1);
    assert_eq!(trace(&mut app.world).last().map(String::as_str), Some("Queued"));
    reset_particle_simulation_3d(&mut app.world);
    call_canvas_entity_click(&mut app.world, manual, 1);
    assert_eq!(trace(&mut app.world), ["Unavailable"]);
    initialize_particle_simulation_3d(&mut app.world).unwrap();
    app.tick_fixed_once();
    assert_eq!(state(&app, manual), (0, 0));
    assert_eq!(state(&app, auto), (1, 2));

    call_canvas_entity_click(&mut app.world, manual, 1);
    app.tick_fixed_once();
    assert_eq!(state(&app, manual), (0, 0));
    assert!(trace(&mut app.world).iter().any(|message| message.contains("discard playback request")));
}
