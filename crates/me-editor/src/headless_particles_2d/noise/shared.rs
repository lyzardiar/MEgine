//! Shared production simulation probes for the Editor and native Player.

use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, SceneRecordId, WorldTransform};
use me_scene::SceneName;
use me_vfx::{ParticleMotionSample2D, ParticleRuntime2D};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
#[allow(dead_code)] // Used by me-editor; unused in me-player's #[path] include.
pub(crate) const PROJECT: &str = "assets/particles-2d-noise";
#[allow(dead_code)] // Used by me-editor; unused in me-player's #[path] include.
pub(crate) const SCENE: &str = "assets/scenes/Noise.mscene.ron";
pub(crate) const COOKED: &str = "assets/scenes/Noise.mscene.bin";
pub(crate) const LEGACY: &str = "witness/Legacy44.mscene.bin";
pub(crate) const LEGACY45: &str = "witness/Legacy45.mscene.bin";
pub(crate) const STEP: f32 = 0.125;

pub(crate) fn current_magic() -> String { std::str::from_utf8(me_scene::format::SCENE_BIN_MAGIC).expect("ASCII scene archive magic").into() }

const SEED3: [[f32; 4]; 5] = [
    [0.0; 4], [0.229595, 0.182862, 1.836763, 1.462894], [0.627411, 0.532334, 3.182521, 2.795778],
    [0.990644, 0.881995, 2.905866, 2.797287], [1.260158, 1.018278, 2.156117, 1.090264],
];
const SEED4: [[f32; 4]; 5] = [
    [0.0; 4], [-0.226990, 0.101716, -1.815917, 0.813727], [-0.672101, 0.273251, -3.560888, 1.372280],
    [-1.291888, 0.366273, -4.958301, 0.744178], [-2.030731, 0.334563, -5.910745, -0.253682],
];
const FREQ2: [[f32; 4]; 5] = [
    [0.0; 4], [0.229595, 0.182862, 1.836763, 1.462894], [0.504672, 0.465914, 2.200609, 2.264414],
    [0.687675, 0.527261, 1.464026, 0.490779], [0.785367, 0.381024, 0.781535, -1.169899],
];

pub(crate) fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

pub(crate) fn entity(app: &mut App, name: &str) -> Result<Entity> {
    app.world.query::<(Entity, &SceneName)>().iter(&app.world).find_map(|(entity, label)| (label.0 == name).then_some(entity))
        .ok_or_else(|| format!("missing {name} in particle fixture").into())
}

pub(crate) fn path<'a>(root: &Path, paths: &[&'a str]) -> Result<&'a str> {
    paths.iter().copied().find(|path| root.join(path).is_file()).ok_or_else(|| format!("missing fixture scene {paths:?}").into())
}

pub(crate) fn pose(sample: &ParticleMotionSample2D) -> [f32; 4] {
    [sample.center.x, sample.center.y, sample.velocity.x, sample.velocity.y]
}

pub(crate) fn close(actual: &[f32], expected: &[f32], label: &str) -> Result {
    require(actual.len() == expected.len() && actual.iter().zip(expected).all(|(a,b)| (a - b).abs() <= 1e-4),
        format!("{label}: got {actual:?}, expected {expected:?}"))
}

fn simulation(app: &App) -> &me_vfx::ParticleSimulation2D {
    app.world.resource::<ParticleRuntime2D>().simulation()
}

fn start_trace(app: &mut App) { app.world.resource_mut::<ParticleRuntime2D>().simulation_mut().capture_collision_trace(true); }

pub(crate) fn motion(app: &App, entity: Entity) -> Vec<ParticleMotionSample2D> { simulation(app).motion_samples(entity.to_bits()) }

fn sample(app: &App, emitters: &BTreeMap<String, Entity>) -> Result<Value> {
    let sim = simulation(app);
    let mut rows = BTreeMap::new();
    for (name, entity) in emitters {
        let key = entity.to_bits();
        let emitter = sim.emitter(key).ok_or_else(|| format!("no live emitter {name}"))?;
        require(emitter.diagnostic.is_none(), format!("{name}: {:?}", emitter.diagnostic))?;
        let collision = emitter.stats.collision;
        let hit = |hit: me_vfx::ParticleCollisionHit2D| json!({
            "ordinal":hit.particle_ordinal, "wall_id":app.world.get::<SceneRecordId>(hit.hit_entity).map(|id| id.0),
            "point":hit.hit_point, "normal":hit.hit_normal
        });
        rows.insert(name.clone(), json!({
            "frame":emitter.frame, "actual_seed":emitter.actual_seed, "noise_seed":emitter.config.noise.seed,
            "frequency":emitter.config.noise.frequency, "strength":emitter.config.noise.strength, "noise_enabled":emitter.config.noise.enabled,
            "space":format!("{:?}",emitter.config.simulation_space), "backend":"CPU",
            "requested":emitter.stats.requested, "born":emitter.stats.spawned, "expired":emitter.stats.expired, "alive":emitter.stats.alive,
            "queries":collision.step_queries_used,"hits":collision.step_collided_hits,"last_hit":collision.last_hit.map(hit),
            "total_queries":collision.queries_used,"total_hits":collision.collided_hits,
            "particles":sim.motion_samples(key).into_iter().map(|p| json!({
                "ordinal":p.ordinal,"age":p.age_ticks,"life":p.life_ticks,"position":p.center.to_array(),"velocity":p.velocity.to_array(),"radius":p.radius,
            })).collect::<Vec<_>>(),
            "draw_ordinals":sim.quads(key).iter().map(|quad| quad.ordinal).collect::<Vec<_>>(),
            "trace":sim.collision_trace(key).iter().map(|trace| json!({
                "kind":format!("{:?}",trace.kind), "from":trace.from.to_array(), "position":trace.center.to_array(),
                "velocity":trace.velocity.to_array(), "radius":trace.radius, "hit":trace.contact.map(hit),
            })).collect::<Vec<_>>()
        }));
    }
    Ok(json!({"fixed_step":sim.sub_emitter_step().step,"substeps":app.world.resource::<Time>().fixed_steps_this_frame,"emitters":rows}))
}

fn emitters(app: &mut App, names: &[&str]) -> Result<BTreeMap<String, Entity>> {
    names.iter().map(|&name| Ok((name.to_owned(), entity(app, name)?))).collect()
}

fn single(app: &App, key: Entity, step: u64, expected: [f32; 4], label: &str) -> Result {
    let samples = motion(app, key);
    let [p] = samples.as_slice() else { return Err(format!("{label}: expected one particle at F{step}, got {}", samples.len()).into()); };
    require((p.ordinal, p.age_ticks, p.life_ticks) == (0, step - 1, 8), format!("{label}: birth/age/life mismatch {p:?}"))?;
    require(p.center.z == 0.0 && p.velocity.z == 0.0, format!("{label}: unexpected Z"))?;
    close(&pose(p), &expected, label)
}

fn legacy_pose(step: u64) -> [f32; 4] {
    let age = (step - 1) as f32;
    [age * STEP, -age * (age + 1.0) * STEP * 0.5, 1.0, -age]
}

fn run_fixed(app: &mut App, frames: &mut Vec<Value>) -> Result {
    let names = ["LegacyRon","Disabled","ZeroStrength","Seed3","Seed4","Frequency2","Seed0","SeedMax",
        "LocalChild","WorldChild","StaticBounce","ScriptedBounce","NoNoiseBounce"];
    let ids = emitters(app, &names)?;
    let parent = entity(app, "MovingParent")?;
    let moving_wall = entity(app, "MovingWall")?;
    start_trace(app);
    for step in 0..=9 {
        if step == 3 {
            let trs = LocalTransform::from_trs(Vec3::new(3.0,-2.0,0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2.0,1.0,1.0));
            *app.world.get_mut::<LocalTransform>(parent).ok_or("missing parent transform")? = trs;
        }
        if step > 0 { app.tick_fixed_once(); }
        let mut frame = sample(app, &ids)?;
        let wall = app.world.get::<WorldTransform>(moving_wall).ok_or("missing scripted wall world transform")?.to_mat4().w_axis.truncate().to_array();
        frame["scripted_wall_position"] = json!(wall);
        frames.push(frame.clone());
        require(frame["fixed_step"] == step && frame["substeps"] == u32::from(step != 0), format!("wrong fixed step F{step}"))?;
        for name in names { require(frame["emitters"][name]["actual_seed"] == 1, format!("{name}: wrong birth seed"))?; }
        let e = &frame["emitters"];
        for name in ["Disabled","ZeroStrength"] {
            for key in ["particles","draw_ordinals","requested","born","expired","queries","hits"] {
                require(e[name][key] == e["LegacyRon"][key], format!("PN-01 {name} changed {key} at F{step}"))?;
            }
        }
        if step == 0 || step == 9 {
            for name in names.into_iter().filter(|name| !name.ends_with("Child")) {
                require(e[name]["alive"] == 0 && e[name]["born"] == u64::from(step == 9) && e[name]["expired"] == u64::from(step == 9),
                    format!("{name}: birth/expiry counters at F{step}"))?;
                require(e[name]["queries"] == 0, format!("{name}: query at F{step} without live particles"))?;
            }
        } else {
            for name in names.into_iter().filter(|name| !name.ends_with("Child")) {
                require(e[name]["alive"] == 1 && e[name]["born"] == 1 && e[name]["expired"] == 0, format!("{name}: counts at F{step}"))?;
            }
            if step <= 5 {
                for name in ["LegacyRon","Disabled","ZeroStrength"] { single(app, ids[name], step, legacy_pose(step), name)?; }
                for (name, expected, seed, frequency) in [("Seed3",SEED3,3,1.0),("Seed4",SEED4,4,1.0),("Frequency2",FREQ2,3,2.0)] {
                    require(e[name]["noise_seed"] == seed && e[name]["frequency"].as_f64() == Some(frequency), format!("{name}: wrong noise settings"))?;
                    single(app, ids[name], step, expected[step as usize - 1], name)?;
                }
            }
        }
        if step == 2 {
            for name in ["LocalChild","WorldChild"] { single(app, ids[name], 2, SEED3[1], name)?; }
            single(app, ids["Seed0"], 2, [-0.192832,0.090565,-1.542654,0.724518], "seed 0")?;
            single(app, ids["SeedMax"], 2, [-0.236618,0.046038,-1.892941,0.368302], "seed max")?;
            require(e["Seed0"]["noise_seed"] == 0 && e["SeedMax"]["noise_seed"] == u32::MAX, "wrong extreme noise seeds")?;
        }
        if step == 3 {
            for (name, expected) in [("LocalChild",[2.467666,-0.745179,-2.795778,6.365043]), ("WorldChild",SEED3[2])] {
                let particles = motion(app, ids[name]);
                let [old, born] = particles.as_slice() else { return Err(format!("{name}: expected two particles at F3").into()); };
                require((old.ordinal, old.age_ticks, born.ordinal, born.age_ticks) == (0,2,1,0), format!("{name}: wrong F3 birth"))?;
                close(&pose(old), &expected, name)?;
                close(&pose(born), &[3.0,-2.0,0.0,0.0], name)?;
            }
        }
        if step == 4 {
            let particles = motion(app, ids["WorldChild"]);
            let born = particles.get(1).ok_or("World child ordinal 1 missing at F4")?;
            close(&pose(born), &[2.850134,-1.901050,-1.198931,0.791603], "World child F4")?;
        }
        if step <= 2 { close(&wall, &[if step == 2 { 0.25 } else { 2.125 },0.0,0.0], "fixed-script wall pose")?; }
        for (name, wall) in [("StaticBounce",13),("ScriptedBounce",14)] {
            let collision = &e[name];
            let counts = match step { 1 => Some((0,0)), 2 => Some((2,1)), 3 => Some((1,0)), _ => None };
            if let Some((queries,hits)) = counts {
                require(collision["queries"] == queries && collision["hits"] == hits, format!("{name}: collision counts at F{step}"))?;
            }
            if step == 2 {
                single(app, ids[name], 2, [0.020305,0.182862,-1.836763,1.462894], name)?;
                let traces = simulation(app).collision_trace(ids[name].to_bits());
                let [trace] = traces else { return Err(format!("{name}: expected one F2 collision trace").into()); };
                let hit = trace.contact.ok_or("missing first hit")?;
                require(trace.radius == 0.0 && hit.particle_ordinal == 0 && collision["last_hit"]["wall_id"] == wall,
                    format!("{name}: wrong wall, radius or collision ordinal"))?;
                close(&hit.hit_point, &[0.125,0.099557], name)?;
                close(&hit.hit_normal, &[-1.0,0.0], name)?;
            }
            if step == 3 { single(app, ids[name], 3, [0.008073,0.546777,-0.097855,2.911318], name)?; }
        }
        if step == 2 {
            single(app, ids["NoNoiseBounce"], 2, [0.0;4], "collision disabled-noise control")?;
            require(e["NoNoiseBounce"]["queries"] == 0 && e["NoNoiseBounce"]["hits"] == 0, "stationary particle queried collision")?;
        }
    }
    Ok(())
}

pub(crate) fn verify(
    root: &Path, scene: &str, report: &Path, host: &str, mut open: impl FnMut(&str) -> Result<App>,
    mut editor_checks: impl FnMut(&mut Value) -> Result,
) -> Result {
    let scene_bytes = fs::read(root.join(scene))?;
    let archive = if scene.ends_with(".bin") {
        scene_bytes.get(..8).ok_or("truncated particle scene archive")?.to_vec()
    } else { b"RON".to_vec() };
    let binary_blake3 = blake3::Hasher::new().update_reader(fs::File::open(std::env::current_exe()?)?)?.finalize().to_hex().to_string();
    let mut fixed = Vec::new();
    let mut cadence = Vec::new();
    let mut legacy = Vec::new();
    let mut legacy45 = Vec::new();
    let mut authoring = Value::Null;
    let result = (|| -> Result {
        run_fixed(&mut open(scene)?, &mut fixed)?;
        let mut app = open(scene)?;
        let ids = emitters(&mut app, &["Seed3"])?;
        for (delta, step, substeps) in [(STEP/2.0,0,0),(STEP/2.0,1,1),(2.0*STEP,3,2),(STEP/2.0,3,0),(STEP/2.0,4,1),(STEP,5,1)] {
            app.tick(delta);
            let frame = sample(&app, &ids)?;
            cadence.push(json!({"display_delta":delta,"frame":frame}));
            require(frame["fixed_step"] == step && frame["substeps"] == substeps, "PN-02 display cadence advanced incorrectly")?;
            require(frame["emitters"]["Seed3"] == fixed[step as usize]["emitters"]["Seed3"], format!("independent seed 3 session diverged at F{step}"))?;
        }
        for (relative, name, magic, samples) in [(LEGACY, "Legacy44", b"MSCENE44", &mut legacy), (LEGACY45, "Legacy45", b"MSCENE45", &mut legacy45)] {
            let historical_path = path(root, &[relative])?;
            require(fs::read(root.join(historical_path))?.starts_with(magic), format!("{relative} has an unexpected archive version"))?;
            let mut historical = open(historical_path)?;
            let ids = emitters(&mut historical, &[name])?;
            for step in 0..=5 {
                if step > 0 { historical.tick_fixed_once(); }
                let frame = sample(&historical, &ids)?;
                samples.push(frame.clone());
                require(frame["emitters"][name] == fixed[step as usize]["emitters"]["LegacyRon"], format!("{name} differs from missing-field RON at F{step}"))?;
            }
        }
        Ok(())
    })();
    let author_result = editor_checks(&mut authoring);
    let errors: Vec<_> = [result.as_ref().err(), author_result.as_ref().err()].into_iter().flatten().map(ToString::to_string).collect();
    let witness = fs::read(root.join(LEGACY)).ok();
    let legacy_archive = witness.as_ref().and_then(|bytes| bytes.get(..8)).map(String::from_utf8_lossy);
    let legacy_blake3 = witness.as_ref().map(|bytes| blake3::hash(bytes).to_hex().to_string());
    let witness45 = fs::read(root.join(LEGACY45)).ok();
    let legacy45_blake3 = witness45.as_ref().map(|bytes| blake3::hash(bytes).to_hex().to_string());
    let receipt = json!({"host":host,"archive":String::from_utf8_lossy(&archive),"legacy_archive":legacy_archive,"scene":scene,"fixed_dt":STEP,
        "binary_blake3":binary_blake3,"scene_blake3":blake3::hash(&scene_bytes).to_hex().to_string(),"legacy_blake3":legacy_blake3,
        "fixed":fixed,"mixed_cadence":cadence,"legacy":legacy,"legacy45":legacy45,"legacy45_blake3":legacy45_blake3,
        "authoring":authoring,"errors":errors,"exit_code":u8::from(!errors.is_empty())});
    if let Some(parent) = report.parent().filter(|parent| !parent.as_os_str().is_empty()) { fs::create_dir_all(parent)?; }
    fs::write(report, serde_json::to_vec_pretty(&receipt)?)?;
    println!("Particle Noise {host}: fixed={} cadence={} legacy44={} legacy45={} failures={} ({})", fixed.len(), cadence.len(), legacy.len(), legacy45.len(), errors.len(), report.display());
    result.and(author_result)
}
