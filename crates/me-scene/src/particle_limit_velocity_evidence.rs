//! Shared fixed-step truth checks for the Editor and Native Player replays.

use crate::{EntityRecord, SCENE_SCHEMA_VERSION, SceneAsset, SceneName};
use me_app::{App, Time};
use me_ecs::{Entity, World};
use me_vfx::{ParticleBurst, ParticleCollision2D, ParticleLimitVelocity2D, ParticleNoise2D, ParticleRuntime2D, ParticleSeed, ParticleSimulation2D, ParticleSimulationSpace, ParticleSystem2D};
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path};

pub type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;
pub const DT: f32 = 0.125;
pub const SOURCE: &str = "assets/LimitVelocity.mscene.ron";
pub const COOKED: &str = "assets/LimitVelocity.mscene.bin";
const SEED: u32 = 7;
pub const CASES: &[&str] = &["PLV-01", "PLV-02", "PLV-03", "PLV-04a", "PLV-04b", "PLV-04b-soft",
    "PLV-05-off", "PLV-05-zero", "PLV-06", "PLV-07", "PLV-08", "PLV-09", "PLV-10-local", "PLV-10-world"];

pub fn require(condition: bool, error: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(error.into().into()) }
}

fn fixture() -> ParticleSystem2D {
    ParticleSystem2D { looping: false, duration: 1.0, rate_per_second: 0.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], max_particles: 8,
        lifetime: [2.0; 2], direction_degrees: [0.0; 2], seed: ParticleSeed::Fixed(SEED), simulation_space: ParticleSimulationSpace::World,
        limit_velocity: ParticleLimitVelocity2D { enabled: true, speed_limit: 5.0, dampen: 0.5 }, ..Default::default() }
}

pub fn prepare(project: &Path) -> Result {
    let mut scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Limit Velocity".into(),
        physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: Vec::new() };
    let template: EntityRecord = ron::from_str(r#"(stable_id: 0, name: "", tag: "", parent_id: None,
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))"#)?;
    let speeds = [3.0, 5.0, 10.0, 0.0, 4.0, 4.0, 7.0, 7.0, 10.0, 12.0, 4.0, 7.0, 8.0, 8.0];
    for (index, (&name, speed)) in CASES.iter().zip(speeds).enumerate() {
        let mut row = EntityRecord { stable_id: index as u64 + 1, name: name.into(), ..template.clone() };
        let mut config = ParticleSystem2D { start_speed: [speed; 2], ..fixture() };
        let limit = &mut config.limit_velocity;
        match name {
            "PLV-03" => config.direction_degrees = [53.130_102; 2],
            "PLV-04a" | "PLV-04b" => { limit.speed_limit = 0.0; limit.dampen = 1.0; }
            "PLV-04b-soft" => limit.speed_limit = 0.0,
            "PLV-05-off" => { limit.enabled = false; limit.speed_limit = 0.0; }
            "PLV-05-zero" => { limit.speed_limit = 0.0; limit.dampen = 0.0; }
            "PLV-06" => { config.looping = true; config.prewarm = true; config.duration = 0.5; config.collision = ParticleCollision2D { collides_with: 4, ..collision() }; }
            "PLV-07" => { limit.speed_limit = 4.0; config.collision = collision(); }
            "PLV-08" => { limit.dampen = 1.0; config.acceleration = [8.0, 0.0];
                config.noise = ParticleNoise2D { enabled: true, strength: 16.0, frequency: 1.0, seed: 7 }; }
            "PLV-09" => *limit = Default::default(),
            "PLV-10-local" | "PLV-10-world" => {
                limit.dampen = 1.0;
                row.scale = [2.0, 1.0, 1.0];
                if name == "PLV-10-local" { config.simulation_space = ParticleSimulationSpace::Local; }
            }
            _ => {}
        }
        row.particle_system_2d = Some(config);
        scene.entities.push(row);
    }
    scene.entities.push(ron::from_str(r#"(stable_id: 100, name: "Wall", tag: "", parent_id: None, layer: 1,
        translation: (1.375, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        collider_2d: Some((shape: Cuboid(half_extents: (0.125, 2.0)), is_sensor: false)))"#)?);
    scene.entities.push(EntityRecord { stable_id: 101, name: "Prewarm Wall".into(), layer: 2, translation: [100.0, 0.0, 0.0],
        ..scene.entities.last().unwrap().clone() });
    crate::save_scene_ron(&project.join(SOURCE), &scene)?;
    let authored = crate::load_scene_ron(&project.join(SOURCE))?;
    crate::save_scene_bin(&project.join(COOKED), &authored)?;
    require(crate::load_scene_bin(&project.join(COOKED))? == authored, "PLV Cook archive changed authored data")?;
    fs::write(project.join(me_project::PROJECT_FILE),
        format!(r#"(name: "Particle Limit Velocity", engine_version: "{}", startup_scene: "{COOKED}")"#, me_project::ENGINE_VERSION))?;
    Ok(())
}

fn collision() -> ParticleCollision2D {
    ParticleCollision2D { enabled: true, collides_with: 2, restitution: 1.0, dampen: 0.0, lifetime_loss: 0.0,
        radius_scale: 0.0, max_queries_per_step: 8, max_bounces_per_step: 2, ..Default::default() }
}

pub fn entity(world: &mut World, name: &str) -> Result<Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, label)| (label.0 == name).then_some(entity))
        .ok_or_else(|| format!("{name}: emitter missing").into())
}

// Each row is vx, vy, x, y for ordinal zero. Prewarm includes F0.
fn motion(name: &str, frame: usize) -> Option<[f32; 4]> {
    if name == "PLV-06" {
        return [[5.625, 0.0, 2.421875, 0.0], [5.3125, 0.0, 3.0859375, 0.0], [5.15625, 0.0, 3.7304688, 0.0],
            [5.078125, 0.0, 4.3652344, 0.0], [5.0390625, 0.0, 4.995117, 0.0]].get(frame).copied();
    }
    let age = frame.checked_sub(1)?;
    let uniform = |speed| [speed, 0.0, (age as f32) * speed * DT, 0.0];
    let along_x = |speeds: [f32; 4], positions: [f32; 4]| [speeds[age], 0.0, positions[age], 0.0];
    Some(match name {
        "PLV-01" => uniform(3.0),
        "PLV-02" => uniform(5.0),
        "PLV-03" => [[6.0, 8.0, 0.0, 0.0], [4.5, 6.0, 0.5625, 0.75], [3.75, 5.0, 1.03125, 1.375], [3.375, 4.5, 1.453125, 1.9375]][age],
        "PLV-04a" => uniform(0.0),
        "PLV-04b" => along_x([4.0, 0.0, 0.0, 0.0], [0.0; 4]),
        "PLV-04b-soft" => along_x([4.0, 2.0, 1.0, 0.5], [0.0, 0.25, 0.375, 0.4375]),
        "PLV-05-off" | "PLV-05-zero" | "PLV-09" => uniform(7.0),
        "PLV-07" => along_x([12.0, 8.0, -6.0, -5.0], [0.0, 1.0, 0.7499, 0.1249]),
        "PLV-08" => [[4.0, 0.0, 0.0, 0.0], [4.772647, 1.490583, 0.596581, 0.186323],
            [4.891523, 1.035857, 1.208021, 0.315805], [4.999475, 0.072447, 1.832956, 0.324861]][age],
        "PLV-10-local" => along_x([16.0, 10.0, 10.0, 10.0], [0.0, 1.25, 2.5, 3.75]),
        "PLV-10-world" => along_x([16.0, 5.0, 5.0, 5.0], [0.0, 0.625, 1.25, 1.875]),
        _ => return None,
    })
}

pub fn sample(sim: &ParticleSimulation2D, key: u64, name: &str, frame: usize) -> Result<Value> {
    require(frame <= 4, "PLV replay supports F0 through F4")?;
    let emitter = sim.emitter(key).ok_or_else(|| format!("{name}: missing emitter"))?;
    let label = format!("{name} F{frame}");
    require(emitter.diagnostic.is_none() && emitter.frame == frame as u64 && emitter.actual_seed == Some(SEED),
        format!("{label}: frame, seed or emitter diagnostic: {:?}", emitter.diagnostic))?;
    let warm = name == "PLV-06";
    let particles = sim.motion_samples(key);
    let count = if warm { 1 + usize::from(frame > 0) } else { usize::from(frame > 0) };
    require(particles.len() == count, format!("{label}: expected {count} particles, got {}", particles.len()))?;
    if let Some(expected) = motion(name, frame) {
        let p = &particles[0];
        let actual = [p.velocity.x, p.velocity.y, p.center.x, p.center.y];
        let age = if warm { frame + 3 } else { frame - 1 };
        let position_tolerance = if name == "PLV-07" && frame >= 3 { 1e-4 } else { 1e-5 };
        require(p.ordinal == 0 && p.age_ticks == age as u64 && p.velocity.is_finite() && p.center.is_finite()
            && actual.into_iter().zip(expected).zip([1e-5, 1e-5, position_tolerance, 1e-5]).all(|((a, e), tolerance)| (a - e).abs() <= tolerance),
            format!("{label}: expected {expected:?}, observed {actual:?}"))?;
    }
    if warm && frame > 0 {
        let p = particles[1];
        require(p.ordinal == 1 && p.age_ticks == frame as u64 - 1, format!("{label}: post-prewarm birth mismatch"))?;
        if frame == 1 { require(p.velocity.x == 10.0 && p.center.x == 0.0, format!("{label}: newborn velocity changed"))?; }
    }
    let c = emitter.stats.collision;
    let queries = if warm { [0, 1, 2, 2, 2][frame] } else if name == "PLV-07" { [0, 0, 1, 2, 1][frame] } else { 0 };
    let hits = u32::from(name == "PLV-07" && frame == 3);
    require(c.step_queries_used == queries && c.step_collided_hits == hits && emitter.prewarm_steps == if warm { 4 } else { 0 },
        format!("{label}: incorrect prewarm or collision counters: {c:?}"))?;
    if hits > 0 {
        let hit = c.last_hit.ok_or_else(|| format!("{label}: missing wall hit"))?;
        require(hit.particle_ordinal == 0 && (hit.hit_point[0] - 1.25).abs() <= 0.0001 && hit.hit_normal == [-1.0, 0.0],
            format!("{label}: wrong sweep contact: {hit:?}"))?;
    }
    Ok(json!({"case":name, "frame":frame, "seed":emitter.actual_seed, "queries":queries, "hits":hits, "prewarm_steps":emitter.prewarm_steps,
        "hit":c.last_hit.map(|hit| json!({"point":hit.hit_point,"normal":hit.hit_normal})),
        "particles":particles.iter().map(|p| json!({"ordinal":p.ordinal, "age":p.age_ticks, "position":p.center.to_array(),
            "velocity":p.velocity.to_array()})).collect::<Vec<_>>() }))
}

pub fn replay(mut open: impl FnMut() -> Result<App>) -> Result<Value> {
    let mut app = open()?;
    let keys: Vec<_> = CASES.iter().map(|name| entity(&mut app.world, name).map(Entity::to_bits)).collect::<Result<_>>()?;
    let snapshot = |app: &App, frame| -> Result<Value> {
        let sim = app.world.resource::<ParticleRuntime2D>().simulation();
        require(sim.sub_emitter_step().step == frame as u64 && sim.sub_emitter_step().requested == 0, format!("F{frame}: incorrect fixed step or event count"))?;
        let emitters = keys.iter().zip(CASES).map(|(&key, &name)| sample(sim, key, name, frame)).collect::<Result<Vec<_>>>()?;
        Ok(json!({"frame":frame,"events":sim.sub_emitter_step().requested,"emitters":emitters}))
    };
    let mut sequential = Vec::new();
    for frame in 0..=4 {
        if frame > 0 { app.tick_fixed_once(); }
        sequential.push(snapshot(&app, frame)?);
    }
    let mut app = open()?;
    // Fresh application worlds may assign different entity handles.
    let key = entity(&mut app.world, "PLV-03")?.to_bits();
    app.tick_fixed_once();
    // Submit one queued fixed interval with two real intervals under Time's 0.25 s delta cap.
    app.world.resource_mut::<Time>().fixed_accumulator = f64::from(DT);
    app.tick(2.0 * DT);
    require(app.world.resource::<Time>().fixed_steps_this_frame == 3, "PLV-03 expected three fixed substeps")?;
    let read = |app: &App| sample(app.world.resource::<ParticleRuntime2D>().simulation(), key, "PLV-03", 4);
    let batch = read(&app)?;
    require(batch == sequential[4]["emitters"][2], "PLV-03 batched steps diverged")?;
    app.tick(0.0);
    require(read(&app)? == batch && app.world.resource::<Time>().fixed_steps_this_frame == 0, "PLV-03 zero-step refresh changed motion")?;
    Ok(json!({"fixed_dt":DT,"sequential":sequential,"three_substeps":batch,"zero_steps_preserved":true}))
}

pub fn write_report(path: &Path, host: &str, result: Value) -> Result {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut binary = fs::File::open(std::env::current_exe()?)?;
    let mut digest = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let count = binary.read(&mut buf)?;
        if count == 0 { break; }
        digest.update(&buf[..count]);
    }
    fs::write(path, serde_json::to_vec_pretty(&json!({"host":host, "build_id":me_project::BUILD_ID,
        "binary_sha256":format!("{:x}", digest.finalize()), "result":result}))?)?;
    println!("{host} PLV replay passed");
    Ok(())
}
