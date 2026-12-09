//! Fixed-step PPW replay shared by the Editor and native Player probes.

use crate::{EntityRecord, SceneAsset, SCENE_SCHEMA_VERSION};
use me_ecs::{SceneRecordId, World};
use me_vfx::{ParticleBurst, ParticleRuntime2D, ParticleSeed, ParticleSystem2D};
use serde_json::{Value, json};

pub const DT: f32 = 0.125;
const FIRST_RECORD: u64 = 91_001;

pub fn fixture() -> ParticleSystem2D {
    ParticleSystem2D { duration: 0.5, lifetime: [0.375; 2], start_speed: [0.0; 2], start_size: [1.0; 2],
        rate_per_second: 6.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 0.25, count: 1 }],
        max_particles: 32, seed: ParticleSeed::Fixed(7), prewarm: true, ..Default::default() }
}

pub fn scene(mut base: SceneAsset) -> Result<SceneAsset, ron::error::SpannedError> {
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

pub fn sample(world: &World, frame: u64) -> Result<Value, String> {
    let simulation = world.get_resource::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?.simulation();
    if simulation.fixed_dt() != f64::from(DT) || frame > 2 { return Err("PPW replay expects dt=0.125 and F0 through F2".into()); }
    let mut samples = Vec::new();
    for (i, expected) in EXPECTED.iter().enumerate() {
        let id = FIRST_RECORD + i as u64;
        let key = simulation.emitters().find_map(|emitter| {
            let entity = me_ecs::Entity::from_bits(emitter.key);
            (world.get::<SceneRecordId>(entity)?.0 == id).then_some(emitter.key)
        }).ok_or_else(|| format!("missing PPW record {id}"))?;
        let emitter = simulation.emitter(key).unwrap();
        let mut particles: Vec<_> = simulation.motion_samples(key).into_iter().map(|p| (p.ordinal, p.age_ticks, p.life_ticks)).collect();
        particles.sort_unstable();
        let (steps, requested, expired, ages) = expected[frame as usize];
        let stats = emitter.stats;
        let quads = simulation.quads(key).len();
        let clipped = (i == 3).then_some(601);
        if (emitter.frame, emitter.prewarm_steps, emitter.actual_seed, emitter.prewarm_clipped_from) != (frame, steps, Some(7), clipped)
            || (stats.requested, stats.spawned, stats.expired, stats.dropped_capacity) != (requested, requested, expired, 0)
            || (stats.alive, quads) != (ages.len(), ages.len())
            || !particles.iter().copied().eq(ages.iter().map(|&(ordinal, age)| (ordinal, age, 3))) {
            return Err(format!("PPW record {id} F{frame}: W={}, stats={stats:?}, particles={particles:?}", emitter.prewarm_steps));
        }
        samples.push(json!({ "record_id": id, "frame": emitter.frame, "prewarm_steps": steps, "seed": emitter.actual_seed,
            "clipped_from": clipped, "alive": stats.alive, "quads": quads, "particles": particles,
            "requested": stats.requested, "spawned": stats.spawned, "expired": stats.expired, "dropped_capacity": stats.dropped_capacity }));
    }
    Ok(json!({ "frame": frame, "emitters": samples }))
}
