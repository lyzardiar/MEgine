//! Fixed-step PPW replay shared by the Editor and native Player probes.

use crate::{EntityRecord, PrefabAsset, PrefabSourceRef, PrefabSourceRegistry, SceneAsset, SerializedPrefabLink, SCENE_SCHEMA_VERSION};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::{SceneRecordId, World};
use me_vfx::{ParticleBurst, ParticleRuntime2D, ParticleSeed, ParticleSystem2D};
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path};

pub const DT: f32 = 0.125;
pub const LAST_FRAME: u64 = 7;
const FIRST_RECORD: u64 = 91_001;
const COLD_RECORD: u64 = FIRST_RECORD + 1;
const NON_LOOPING_RECORD: u64 = FIRST_RECORD + 2;
const PREFAB_RECORD: u64 = FIRST_RECORD + 5;
const LEGACY_PREFAB: &str = "assets/ParticlePrewarmLegacy.prefab.ron";
const MAIN_SCENE: &str = "assets/ParticlePrewarmReplay.mscene.ron";
const EDITOR_SCENE: &str = "witnesses/ParticlePrewarmReplay.mscene.ron";
const LEGACY_RON: &str = "assets/ParticlePrewarmLegacy.mscene.ron";
pub const REPLAYS: &[(&str, &str, u64)] = &[
    ("ppw", EDITOR_SCENE, LAST_FRAME), ("legacy-ron", LEGACY_RON, 2),
];

pub fn fixture() -> ParticleSystem2D {
    ParticleSystem2D { duration: 0.5, lifetime: [0.375; 2], start_speed: [0.0; 2], start_size: [1.0; 2],
        rate_per_second: 6.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 0.25, count: 1 }],
        max_particles: 32, seed: ParticleSeed::Fixed(7), prewarm: true, ..Default::default() }
}

fn scene(mut base: SceneAsset) -> Result<SceneAsset, ron::error::SpannedError> {
    base.schema_version = SCENE_SCHEMA_VERSION;
    base.name = "ParticlePrewarmReplay".into();
    base.entities.retain(|row| row.particle_system_2d.is_none());
    let cfg = fixture();
    let cases = [
        ("PPW-01", cfg.clone()),
        ("PPW-02", ParticleSystem2D { prewarm: false, ..cfg.clone() }),
        ("PPW-03", ParticleSystem2D { looping: false, ..cfg.clone() }),
        ("PPW-06", ParticleSystem2D { duration: 75.125, rate_per_second: 8.0, bursts: vec![ParticleBurst { time_seconds: 75.0, count: 2 }], ..cfg.clone() }),
        ("PPW-07", ParticleSystem2D { duration: 0.3125, bursts: Vec::new(), ..cfg }),
    ];
    let template: EntityRecord = ron::from_str(r#"(stable_id:0,name:"",tag:"",parent_id:None,
        translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#)?;
    base.entities.extend(cases.into_iter().enumerate().map(|(i, (name, config))| EntityRecord {
        stable_id: FIRST_RECORD + i as u64, name: name.into(), particle_system_2d: Some(config), ..template.clone()
    }));
    Ok(base)
}

pub fn prepare(project: &Path, base: SceneAsset) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(project.join("assets"))?;
    fs::create_dir_all(project.join("witnesses"))?;
    let mut main = scene(base)?;
    let cold = main.entities.iter().find(|row| row.stable_id == COLD_RECORD).unwrap().clone();
    let mut legacy = main.clone();
    legacy.schema_version = SCENE_SCHEMA_VERSION;
    legacy.name = "ParticlePrewarmLegacy".into();
    legacy.entities.retain(|row| row.particle_system_2d.is_none() || row.stable_id == COLD_RECORD);
    me_scene::save_scene_ron(&project.join(LEGACY_RON), &legacy)?;

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "ParticlePrewarmLegacy".into(), entities: vec![cold.clone()] };
    let prefab_path = project.join(LEGACY_PREFAB);
    me_scene::save_scene_ron(&prefab_path, &SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: prefab.name.clone(), physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: prefab.entities.clone() })?;
    let meta = AssetMeta::load_or_create(&prefab_path, LEGACY_PREFAB, ImporterKind::Prefab)?;
    let source = PrefabSourceRef { guid: Some(meta.guid), path: LEGACY_PREFAB.into() };
    let mut registry = PrefabSourceRegistry::scan(project)?;
    let loaded = registry.register(&source).template.as_ref().ok_or("PPW legacy Prefab could not be loaded")?;
    if loaded.entities.first().and_then(|row| row.particle_system_2d.as_ref()) != cold.particle_system_2d.as_ref() {
        return Err("PPW legacy Prefab differs from the explicit false control".into());
    }
    let mut instance = cold;
    instance.stable_id = PREFAB_RECORD;
    instance.name = "PPW-02 Prefab".into();
    // The stale snapshot makes the replay detect a missing Prefab source or skipped materialization.
    instance.particle_system_2d.as_mut().unwrap().prewarm = true;
    instance.prefab_link = Some(SerializedPrefabLink { source, instance_root_id: PREFAB_RECORD, source_entity_id: COLD_RECORD, overridden_fields: Default::default() });
    main.entities.push(instance);
    me_scene::save_scene_ron(&project.join(EDITOR_SCENE), &main)?;
    me_scene::prefab_diff::reconcile_scene_prefabs(&mut main, &mut registry)?;
    me_scene::save_scene_ron(&project.join(MAIN_SCENE), &main)?;
    let main_meta = AssetMeta::load_or_create(&project.join(MAIN_SCENE), MAIN_SCENE, ImporterKind::Scene)?;
    let legacy_meta = AssetMeta::load_or_create(&project.join(LEGACY_RON), LEGACY_RON, ImporterKind::Scene)?;

    fs::create_dir_all(project.join("assets/scripts"))?;
    fs::write(project.join("assets/scripts/MoveWall.js"), include_bytes!("../../../assets/particles-2d-noise/assets/scripts/MoveWall.js"))?;
    fs::write(project.join("assets/scripts/MoveWall.js.meta"), include_bytes!("../../../assets/particles-2d-noise/assets/scripts/MoveWall.js.meta"))?;
    let main_guid = ron::to_string(&main_meta.guid)?;
    let legacy_guid = ron::to_string(&legacy_meta.guid)?;
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(
        name: "Particle Prewarm Replay", engine_version: "2.0.0-alpha.0", startup_scene: "{MAIN_SCENE}",
        scenes: Some([(guid: {main_guid}, path: "{MAIN_SCENE}"), (guid: {legacy_guid}, path: "{LEGACY_RON}")]),
    )"#))?;
    Ok(())
}

// (W, requested, expired, ordinal:age pairs) at F0, F1 and F2.
type Expected = (u64, u64, u64, &'static [(u64, u64)]);
const COLD: [Expected; 3] = [(0, 0, 0, &[]), (0, 2, 0, &[(0, 0), (1, 0)]), (0, 3, 0, &[(0, 1), (1, 1), (2, 0)])];
const EXPECTED: [[Expected; 3]; 5] = [
    [(4, 6, 2, &[(2, 2), (3, 1), (4, 1), (5, 0)]), (4, 8, 3, &[(3, 2), (4, 2), (5, 1), (6, 0), (7, 0)]),
        (4, 9, 5, &[(5, 2), (6, 1), (7, 1), (8, 0)])],
    COLD,
    COLD,
    [(600, 600, 597, &[(597, 2), (598, 1), (599, 0)]), (600, 603, 598, &[(598, 2), (599, 1), (600, 0), (601, 0), (602, 0)]),
        (600, 604, 599, &[(599, 2), (600, 1), (601, 1), (602, 1), (603, 0)])],
    [(3, 2, 0, &[(0, 1), (1, 0)]), (3, 3, 0, &[(0, 2), (1, 1), (2, 0)]), (3, 3, 1, &[(1, 2), (2, 1)])],
];

// PPW-03 emits 2, 1, 2, 1 particles over four steps. Lifetime is exactly three steps.
const NON_LOOPING_TAIL: [Expected; 5] = [
    (0, 5, 0, &[(0, 2), (1, 2), (2, 1), (3, 0), (4, 0)]),
    (0, 6, 2, &[(2, 2), (3, 1), (4, 1), (5, 0)]),
    (0, 6, 3, &[(3, 2), (4, 2), (5, 1)]),
    (0, 6, 5, &[(5, 2)]),
    (0, 6, 6, &[]),
];

pub fn sample(world: &World, scene_path: &Path, frame: u64) -> Result<Value, String> {
    let simulation = world.get_resource::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?.simulation();
    if simulation.fixed_dt() != f64::from(DT) || frame > LAST_FRAME { return Err("PPW replay expects dt=0.125 and F0 through F7".into()); }
    let filename = scene_path.file_name();
    let is = |relative: &str| filename == Path::new(relative).file_name();
    let is_main = is(MAIN_SCENE) || is("ParticlePrewarmReplay.mscene.bin");
    let frame_index = frame as usize;
    // (record ID, truth, life ticks, actual seed, clipped from, authored Prewarm)
    let checks: Vec<_> = if frame > 2 {
        if !is_main { return Err("PPW legacy replays expect F0 through F2".into()); }
        vec![(NON_LOOPING_RECORD, NON_LOOPING_TAIL[frame_index - 3], 3, 7, None, true)]
    } else if is(LEGACY_RON) || is("ParticlePrewarmLegacy.mscene.bin") {
        vec![(COLD_RECORD, COLD[frame_index], 3, 7, None, false)]
    } else if is_main {
        EXPECTED.iter().enumerate().map(|(i, rows)| (FIRST_RECORD + i as u64, rows[frame_index], 3, 7, (i == 3).then_some(601), i != 1))
            .chain([(PREFAB_RECORD, COLD[frame_index], 3, 7, None, false)]).collect()
    } else {
        return Err(format!("unrecognized PPW fixture scene {}", scene_path.display()));
    };
    let mut samples = Vec::new();
    for (id, (steps, requested, expired, ages), life, seed, clipped, prewarm) in checks {
        let key = simulation.emitters().find_map(|emitter| {
            let entity = me_ecs::Entity::from_bits(emitter.key);
            (world.get::<SceneRecordId>(entity)?.0 == id).then_some(emitter.key)
        }).ok_or_else(|| format!("missing PPW record {id}"))?;
        let emitter = simulation.emitter(key).unwrap();
        let authored = world.get::<ParticleSystem2D>(me_ecs::Entity::from_bits(key)).ok_or("missing PPW author settings")?;
        let playing = simulation.is_playing(key);
        let mut particles: Vec<_> = simulation.motion_samples(key).into_iter().map(|p| (p.ordinal, p.age_ticks, p.life_ticks)).collect();
        particles.sort_unstable();
        let stats = emitter.stats;
        let quads = simulation.quads(key).len();
        if authored.prewarm != prewarm || playing != (frame < LAST_FRAME)
            || (emitter.frame, emitter.prewarm_steps, emitter.actual_seed, emitter.prewarm_clipped_from) != (frame, steps, Some(seed), clipped)
            || (stats.requested, stats.spawned, stats.expired, stats.dropped_capacity) != (requested, requested, expired, 0)
            || (stats.alive, quads) != (ages.len(), ages.len())
            || !particles.iter().copied().eq(ages.iter().map(|&(ordinal, age)| (ordinal, age, life))) {
            return Err(format!("PPW record {id} F{frame}: emitter F{}, Prewarm={}, W={}, playing={playing}, stats={stats:?}, particles={particles:?}",
                emitter.frame, authored.prewarm, emitter.prewarm_steps));
        }
        samples.push(json!({ "record_id": id, "frame": emitter.frame, "prewarm": authored.prewarm, "playing": playing, "prewarm_steps": steps, "seed": emitter.actual_seed,
            "clipped_from": clipped, "alive": stats.alive, "quads": quads, "particles": particles,
            "requested": stats.requested, "spawned": stats.spawned, "expired": stats.expired, "dropped_capacity": stats.dropped_capacity }));
    }
    Ok(json!({ "frame": frame, "emitters": samples }))
}

#[test]
fn prewarm_replay_fixture_archives_and_truth() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_9e8a4728");
    fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root).unwrap();
    let project = stage.path();
    let source = include_str!("../../../assets/particles-2d/scenes/Main.mscene.ron");
    prepare(project, crate::format::decode_scene_ron(source).unwrap()).unwrap();
    let manifest = me_project::Project::open(project).unwrap();
    assert_eq!(manifest.scene_list().unwrap().catalog.enabled().len(), 2);
    let mut registry = PrefabSourceRegistry::scan(project).unwrap();
    let mut main = crate::load_scene_ron(&project.join(EDITOR_SCENE)).unwrap();
    me_scene::prefab_diff::reconcile_scene_prefabs(&mut main, &mut registry).unwrap();
    let cooked_main = project.join(MAIN_SCENE).with_extension("bin");
    let cook_source = crate::load_scene_ron(&project.join(MAIN_SCENE)).unwrap();
    me_scene::save_scene_bin(&cooked_main, &cook_source).unwrap();
    let record = |scene: &SceneAsset, id| scene.entities.iter().find(|row| row.stable_id == id).unwrap().particle_system_2d.clone().unwrap();
    let cold = record(&main, COLD_RECORD);
    assert_eq!(cold, ParticleSystem2D { prewarm: false, ..fixture() });
    assert_eq!(record(&main, PREFAB_RECORD), cold);
    assert_eq!(record(&crate::load_scene_ron(&project.join(LEGACY_RON)).unwrap(), COLD_RECORD), cold);

    let replay = |path: &Path, scene: &SceneAsset, last_frame| {
        let mut app = me_app::App::new();
        app.world.resource_mut::<me_app::Time>().fixed_dt = DT;
        crate::format::try_restore_scene_snapshot(&mut app.world, scene).unwrap();
        me_vfx::initialize_particle_simulation_2d(&mut app.world).unwrap();
        let mut frames = vec![sample(&app.world, path, 0).unwrap()];
        for frame in 1..=last_frame {
            app.world.resource_mut::<ParticleRuntime2D>().simulation_mut().step();
            frames.push(sample(&app.world, path, frame).unwrap());
        }
        frames
    };
    let main_frames = replay(Path::new(MAIN_SCENE), &main, LAST_FRAME);
    assert_eq!(main_frames, replay(&cooked_main, &crate::load_scene_bin(&cooked_main).unwrap(), LAST_FRAME));
    let legacy_path = project.join(LEGACY_RON);
    let legacy_scene = crate::load_scene_ron(&legacy_path).unwrap();
    for (frame, sample) in replay(&legacy_path, &legacy_scene, 2).into_iter().enumerate() {
        assert_eq!(sample["emitters"][0], main_frames[frame]["emitters"][1]);
    }
}
