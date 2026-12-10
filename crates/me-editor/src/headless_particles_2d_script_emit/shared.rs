//! Production frame replay shared by Editor Play and Native Player.
use me_app::{App, Stage, Time};
use me_ecs::{Entity, Resource, SceneRecordId, World, bevy_ecs, bevy_ecs::schedule::IntoScheduleConfigs};
use me_vfx::{ParticleBirthSource2D, ParticleReplaySeedSource2D, ParticleRuntime2D, ParticleSeed, ParticleSystem2D};
use serde_json::{Value, json};
use std::{ffi::OsStr, fs, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicU32, Ordering}}};

pub(super) type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-particles-2d-script-emit";
const STEP: f32 = 0.125;
const FIXTURE: &str = "assets/particles-2d-script-emit";
const CADENCE: &str = "assets/scenes/PSE-02.mscene.ron";
const RESTART: &str = "assets/scenes/PSE-05.mscene.ron";

pub(super) fn dispatch<T: AsRef<OsStr>>(args: &[T], run: fn(&Path, &Path) -> Result) -> Option<std::result::Result<(), String>> {
    if !args.iter().any(|arg| arg.as_ref() == FLAG) { return None; }
    Some((|| {
        let mut output = None;
        let mut nographics = false;
        let mut args = args.iter().map(AsRef::as_ref);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--nographics") if !nographics => nographics = true,
                Some(FLAG) if output.is_none() => {
                    let path = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--")).ok_or("missing replay output path")?;
                    output = Some(PathBuf::from(path));
                }
                _ => return Err(format!("unexpected particle replay argument {arg:?}")),
            }
        }
        if !nographics { return Err(format!("{FLAG} requires --nographics")); }
        let output = output.ok_or("missing replay output path")?;
        std::thread::Builder::new().name("particle-script-emit-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let (project, output) = prepare(&output).map_err(|error| error.to_string())?;
                run(&project, &output).map_err(|error| error.to_string())
            }).map_err(|error| error.to_string())?.join().map_err(|_| "particle replay worker panicked".to_owned())?
    })())
}

fn prepare(output: &Path) -> Result<(PathBuf, PathBuf)> {
    let cwd = std::env::current_dir()?;
    let artifacts = cwd.join("tmp/docs-artifacts");
    let output = std::path::absolute(output)?;
    if !output.starts_with(&artifacts) || output == artifacts || output.components().any(|part| part == std::path::Component::ParentDir) {
        return Err("use a fresh output directory under tmp/docs-artifacts".into());
    }
    fs::create_dir_all(&artifacts)?;
    let artifacts = artifacts.canonicalize()?;
    if artifacts != cwd.canonicalize()?.join("tmp").join("docs-artifacts")
        || !output.parent().ok_or("missing output parent")?.canonicalize()?.starts_with(&artifacts) {
        return Err("particle replay artifacts resolve outside the local artifact directory".into());
    }
    fs::create_dir(&output)?;
    let project = output.join("project");
    let mut copy = vec![(cwd.join(FIXTURE), project.clone())];
    while let Some((from, to)) = copy.pop() {
        fs::create_dir(&to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let destination = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy.push((entry.path(), destination));
            } else if entry.file_type()?.is_file() {
                fs::copy(entry.path(), destination)?;
            }
        }
    }
    Ok((project, output.join("replay.json")))
}

#[derive(Resource, Default)]
struct Substeps(Vec<Value>);

fn emitter(world: &mut World) -> Result<Entity> {
    world.query::<(Entity, &SceneRecordId, &ParticleSystem2D)>().iter(world)
        .find_map(|(entity, id, _)| (id.0 == 1).then_some(entity)).ok_or_else(|| "missing fixture emitter record 1".into())
}

fn snapshot(world: &mut World, include_births: bool) -> Result<Value> {
    let key = emitter(world)?.to_bits();
    let sim = world.get_resource::<ParticleRuntime2D>().ok_or("missing Play particle runtime")?.simulation();
    let state = sim.step_emitter(key).ok_or("missing Play emitter snapshot")?;
    let births: Vec<_> = sim.step_births().iter().filter(|birth| include_births && birth.key == key).map(|birth| {
        let source = match birth.source {
            ParticleBirthSource2D::Burst => "Burst",
            ParticleBirthSource2D::Continuous => "Continuous",
            ParticleBirthSource2D::Script => "Script",
        };
        json!({"global_step":birth.global_step,"local_step":birth.local_step,"source":source,
            "ordinal":birth.ordinal,"actual_seed":birth.actual_seed,"age":birth.age_ticks,
            "play_generation":birth.play_generation,"emitter_generation":birth.emitter_generation})
    }).collect();
    let mut particles = sim.motion_samples(key);
    particles.sort_by_key(|sample| sample.ordinal);
    let particles: Vec<_> = particles.iter().map(|p| json!({
        "ordinal":p.ordinal,"age":p.age_ticks,"life":p.life_ticks,"center":p.center.truncate().to_array(),
    })).collect();
    let s = state.stats;
    Ok(json!({"global_step":state.global_step,"local_step":state.local_step,"actual_seed":state.actual_seed,
        "play_generation":state.play_generation,"emitter_generation":state.emitter_generation,
        "counts":[s.requested,s.spawned,s.dropped_capacity,s.alive],"births":births,"particles":particles}))
}

fn requests(world: &mut World) -> Vec<Value> {
    world.get_non_send_mut::<me_script::ScriptHost>().map_or_else(Vec::new, |mut host| {
        host.drain_logs().into_iter().filter_map(|log| {
            if log.level == me_script::ScriptLogLevel::Error {
                return Some(json!({"fault":log.message,"hook":log.origin.hook}));
            }
            log.message.strip_prefix("PSE ").map(|payload| json!({
                "hook":log.origin.hook,"entity":log.origin.entity_stable_id,
                "call":serde_json::from_str::<Value>(payload).unwrap_or_else(|_| json!({"invalid_log":payload})),
            }))
        }).collect()
    })
}

fn checkpoint(world: &mut World, include_births: bool) -> Value {
    let mut checkpoint = snapshot(world, include_births).unwrap_or_else(|error| json!({"error":error.to_string()}));
    checkpoint["requests"] = json!(requests(world));
    checkpoint
}

fn observe(world: &mut World) {
    let row = checkpoint(world, true);
    world.resource_mut::<Substeps>().0.push(row);
}

fn frame(app: &mut App, dt: f32) -> Value {
    app.tick(dt);
    let steps = std::mem::take(&mut app.world.resource_mut::<Substeps>().0);
    json!({"delta":dt,"substep_count":app.world.resource::<Time>().fixed_steps_this_frame,
        "steps":steps,"end":checkpoint(&mut app.world, false)})
}

fn enter<C>(context: &mut C, app: &mut App, start: fn(&mut C, &mut App) -> Result, seed_calls: &Arc<AtomicU32>, random: bool) -> Result<Value> {
    app.world.resource_mut::<Time>().fixed_dt = STEP;
    if random {
        let entity = emitter(&mut app.world)?;
        app.world.get_mut::<ParticleSystem2D>(entity).ok_or("missing particle config")?.seed = ParticleSeed::RandomOnPlay;
        let count = Arc::clone(seed_calls);
        app.world.insert_resource(ParticleReplaySeedSource2D(Box::new(move || 7 + count.fetch_add(1, Ordering::Relaxed))));
    }
    start(context, app)?;
    app.world.get_resource_mut::<ParticleRuntime2D>().ok_or("Play did not initialize particle runtime")?
        .simulation_mut().capture_step_births(true);
    Ok(checkpoint(&mut app.world, false))
}

pub(super) fn run<C>(
    host: &str, project: &Path, output: &Path, open: fn(&Path, &str) -> Result<(C, App)>,
    start: fn(&mut C, &mut App) -> Result, stop: fn(&mut C, &mut App) -> Result,
) -> Result {
    let mut cases = serde_json::Map::new();
    let mut failed = false;
    for (case, scene, random) in [("PSE-02", CADENCE, false), ("PSE-05/fixed", RESTART, false), ("PSE-05/random", RESTART, true)] {
        let mut trace = json!({});
        let result: Result = (|| {
            let (mut context, mut app) = open(project, scene)?;
            app.insert_resource(Substeps::default());
            app.add_systems(Stage::FixedUpdate, observe.after(me_app::ParticleFixedUpdate2D).after(me_script::ScriptPhysicsEvents));
            let seed_calls = Arc::new(AtomicU32::new(0));
            trace["initial"] = enter(&mut context, &mut app, start, &seed_calls, random)?;
            if case == "PSE-02" {
                trace["frames"] = json!([frame(&mut app, 0.0), frame(&mut app, 0.0), frame(&mut app, 2.0 * STEP), frame(&mut app, STEP)]);
            } else {
                trace["first"] = frame(&mut app, STEP);
                let key = emitter(&mut app.world)?.to_bits();
                if !app.world.resource_mut::<ParticleRuntime2D>().simulation_mut().restart(key) {
                    return Err("production emitter Restart rejected the fixture emitter".into());
                }
                trace["restart"] = checkpoint(&mut app.world, false);
                trace["second"] = frame(&mut app, STEP);
                stop(&mut context, &mut app)?;
                trace["stopped"] = json!({"particle_runtime_present":app.world.contains_resource::<ParticleRuntime2D>(),"requests":requests(&mut app.world)});
                trace["reentered"] = enter(&mut context, &mut app, start, &seed_calls, random)?;
                trace["replay"] = frame(&mut app, STEP);
            }
            stop(&mut context, &mut app)?;
            trace["seed_calls"] = json!(seed_calls.load(Ordering::Relaxed));
            Ok(())
        })();
        if let Err(error) = result {
            trace["error"] = json!(error.to_string());
            failed = true;
        }
        cases.insert(case.into(), trace);
    }
    fs::write(output, serde_json::to_vec_pretty(&json!({"schema":1,"host":host,"fixed_dt":STEP,"cases":cases}))?)?;
    if failed { return Err(format!("particle replay failed; see {}", output.display()).into()); }
    Ok(())
}
