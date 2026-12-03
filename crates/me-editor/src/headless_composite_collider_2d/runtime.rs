//! Shared CO runtime replay. Both hosts load the same authored RON and run their normal fixed-step schedule.

#[path = "runtime/cases.rs"]
pub(crate) mod cases;
#[path = "runtime/remaining.rs"]
pub(crate) mod remaining;
#[path = "runtime/sample.rs"]
pub(crate) mod sample;

use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneRecordId, World};
use me_physics::{PhysicsRayProbe2D, PhysicsStepSample2D, PhysicsWorld2D, QueryFilter2D, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_scene::format::SCENE_SCHEMA_VERSION;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

pub(crate) type Result<T = ()> = std::result::Result<T, String>;
pub(crate) const FLAG: &str = "--verify-composite-collider-2d";
pub(crate) const EVIDENCE: &str = "tmp/docs-artifacts/composite-collider-2d";
const DT: f32 = 1.0 / 60.0;
const EPS: f32 = 1e-4;
const ZERO: [f32; 2] = [0.0; 2];

pub(crate) trait Host {
    fn load(&mut self, root: &Path, scene: &Path) -> Result;
    fn app(&mut self) -> &mut App;
}

pub(crate) fn run(host: &mut dyn Host, mode: &str, output: &Path, args: &[String]) -> Result {
    ensure(matches!(mode, "editor" | "player"), || format!("unknown composite runtime host {mode:?}"))?;
    fs::create_dir_all(output).map_err(message)?;
    let mut results = Vec::new();
    let setup = project(output, mode);
    if let Ok(root) = &setup {
        let mut replay = Replay { host, root: root.clone(), variant: String::new(), ids: HashMap::new(), steps: Vec::new(), inputs: Vec::new(), observations: Vec::new() };
        let cases: [(&str, fn(&mut Replay<'_>) -> Result); 6] = [
            ("CO-01", cases::co_01), ("CO-02", cases::co_02), ("CO-03", cases::co_03),
            ("CO-04", remaining::co_04), ("CO-05", remaining::co_05), ("CO-06", remaining::co_06),
        ];
        for (id, check) in cases { results.push(replay.case(id, check)); }
    }
    let passed = results.iter().filter(|case| case["passed"] == true).count();
    let failed = results.len() - passed + usize::from(setup.is_err());
    let report = output.join(format!("{mode}-runtime-receipt.json"));
    let executable = std::env::current_exe().map_err(message)?;
    let receipt = json!({"schema_version": 1, "host": mode, "debug_assertions": cfg!(debug_assertions), "exit_code": u8::from(failed != 0), "passed": passed, "failed": failed,
        "cases": results, "project": setup.as_ref().ok(), "setup_error": setup.as_ref().err(), "repro": {"executable": executable, "args": args}});
    fs::write(&report, serde_json::to_vec_pretty(&receipt).map_err(message)?).map_err(|error| format!("{}: {error}", report.display()))?;
    println!("Composite runtime {mode}: {passed} passed, {failed} failed; {}", report.display());
    let errors = setup.err().into_iter().chain(results.iter().filter_map(|case| case["error"].as_str().map(|error| format!("{} {error}", case["id"]))));
    for error in errors { eprintln!("{error}"); }
    ensure(failed == 0, || format!("see {}", report.display()))
}

fn project(output: &Path, mode: &str) -> Result<PathBuf> {
    for attempt in 0_u32.. {
        let root = output.join(format!("{mode}-runtime-project-{attempt}"));
        match fs::create_dir(&root) {
            Ok(()) => {
                fs::create_dir(root.join("assets")).map_err(message)?;
                fs::write(root.join("meproject.ron"), r#"(schema_version:1,name:"Composite Runtime QA",engine_version:"2.0.0-alpha.0",startup_scene:"assets/co01-seam.mscene.ron")"#).map_err(message)?;
                return Ok(root);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("create {}: {error}", root.display())),
        }
    }
    unreachable!("project suffixes exhausted")
}

struct Replay<'a> {
    host: &'a mut dyn Host,
    root: PathBuf,
    variant: String,
    ids: HashMap<Entity, u64>,
    steps: Vec<Value>,
    inputs: Vec<PathBuf>,
    observations: Vec<Value>,
}

impl Replay<'_> {
    fn case(&mut self, id: &str, check: fn(&mut Self) -> Result) -> Value {
        self.variant.clear();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(self)))
            .unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).into()))
                .unwrap_or_else(|| "composite runtime case panicked".into())));
        json!({"id": id, "passed": result.is_ok(), "error": result.err(), "inputs": std::mem::take(&mut self.inputs),
            "steps": std::mem::take(&mut self.steps), "observations": std::mem::take(&mut self.observations)})
    }

    fn fixture(&mut self, name: &str, gravity: [f32; 2], entities: &[String]) -> Result {
        let path = write_fixture(&self.root, name, gravity, entities)?;
        self.load_fixture(name, path)
    }

    fn open(&mut self, fixture: Fixture) -> Result {
        let path = fixture.write(&self.root)?;
        self.load_fixture(&fixture.name, path)
    }

    fn load_fixture(&mut self, name: &str, path: PathBuf) -> Result {
        self.inputs.push(path.clone());
        self.variant = name.into();
        self.ids.clear();
        self.host.load(&self.root, &path)?;
        self.sync();
        self.refresh_ids();
        Ok(())
    }

    fn entity(&mut self, stable_id: u64) -> Result<Entity> {
        let world = self.world();
        world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, id)| (id.0 == stable_id).then_some(entity))
            .ok_or_else(|| format!("missing stable scene entity {stable_id}"))
    }

    fn world(&mut self) -> &mut World { &mut self.host.app().world }
    fn physics(&mut self) -> &PhysicsWorld2D { self.world().resource::<PhysicsWorld2D>() }
    fn step(&mut self) { self.host.app().tick_fixed_once(); }
    fn sync(&mut self) { sync_bodies_and_colliders_2d(self.world()); }

    fn observe(&mut self, label: &str, value: Value) {
        self.observations.push(json!({"label": label, "variant": self.variant, "value": value}));
    }

    fn refresh_ids(&mut self) {
        let world = &mut self.host.app().world;
        self.ids.extend(world.query::<(Entity, &SceneRecordId)>().iter(world).map(|(entity, id)| (entity, id.0)));
    }

    fn sample(&mut self, label: &str, step: u64, rays: &[PhysicsRayProbe2D], points: &[Vec2], bodies: &[Entity], groups: &[Entity]) -> Result<PhysicsStepSample2D> {
        let points: Vec<_> = points.iter().map(|&point| (point, QueryFilter2D::default())).collect();
        self.sample_filtered(label, step, rays, &points, bodies, groups)
    }

    fn sample_filtered(&mut self, label: &str, step: u64, rays: &[PhysicsRayProbe2D], points: &[(Vec2, QueryFilter2D)], bodies: &[Entity], groups: &[Entity]) -> Result<PhysicsStepSample2D> {
        self.refresh_ids();
        let world = &self.host.app().world;
        let sample = sample_physics_2d(world, rays, points, bodies);
        let row = sample::row(world, &self.ids, label, &self.variant, &sample, rays, points, bodies, groups);
        self.steps.push(row);
        ensure(sample.fixed_step == step && (sample.fixed_dt - DT).abs() <= f32::EPSILON,
            || format!("{label}: expected F{step} at 1/60, got F{} at {}", sample.fixed_step, sample.fixed_dt))?;
        Ok(sample)
    }
}

pub(crate) struct Fixture { pub(crate) name: String, rows: Vec<String> }

impl Fixture {
    fn new(name: impl Into<String>, rows: Vec<String>) -> Self { Self { name: name.into(), rows } }

    pub(crate) fn write(&self, root: &Path) -> Result<PathBuf> { write_fixture(root, &self.name, ZERO, &self.rows) }
}

fn write_fixture(root: &Path, name: &str, gravity: [f32; 2], entities: &[String]) -> Result<PathBuf> {
    ensure(!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')), || format!("invalid fixture name {name:?}"))?;
    let [gx, gy] = gravity;
    let rows = entities.join(",\n");
    let text = format!("(schema_version:{SCENE_SCHEMA_VERSION},name:{name:?},physics_2d:(gravity:({gx:?},{gy:?})),entities:[{rows}])");
    let path = root.join("assets").join(format!("{name}.mscene.ron"));
    fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }
fn close(a: f32, b: f32) -> bool { (a - b).abs() <= EPS }
fn ensure(condition: bool, error: impl FnOnce() -> String) -> Result { if condition { Ok(()) } else { Err(error()) } }

fn ray(origin: Vec2, direction: Vec2, max_toi: f32, solid: bool) -> PhysicsRayProbe2D {
    PhysicsRayProbe2D { origin, direction, max_toi, solid, filter: QueryFilter2D::default() }
}

fn hit(sample: &PhysicsStepSample2D, index: usize, entity: Entity, toi: f32, point: Vec2, normal: Vec2) -> Result {
    let hits = &sample.rays[index];
    ensure(matches!(hits.as_slice(), [hit] if hit.entity == entity && !hit.is_sensor && close(hit.toi, toi)
        && hit.point.distance(point) <= EPS && hit.normal.dot(normal) >= 0.99),
        || format!("F{} ray {index}: expected one solid hit at {point:?} with TOI {toi} and normal {normal:?}; got {hits:?}", sample.fixed_step))
}

fn move_to(run: &mut Replay<'_>, entity: Entity, position: Vec2) -> Result {
    run.world().get_mut::<LocalTransform>(entity).ok_or("missing probe transform")?.translation = position.extend(0.0).to_array();
    Ok(())
}

fn entity(id: u64, at: [f32; 2], scale: [f32; 2], fields: &str) -> String {
    let [x, y] = at;
    let [sx, sy] = scale;
    format!("(stable_id:{id},name:\"Probe {id}\",tag:\"\",sibling_index:{id},translation:({x:?},{y:?},0.0),rotation:(0.0,0.0,0.0,1.0),scale:({sx:?},{sy:?},1.0),{fields})")
}

fn group(id: u64, layer: u8, mask: u32) -> String {
    entity(id, ZERO, [1.0; 2], &format!("layer:{layer},composite_collider_2d:Some((friction:0.0,restitution:0.0,collision_mask:{mask})),"))
}

fn member(id: u64, group: u64, at: [f32; 2], shape: &str, fields: &str) -> String {
    entity(id, at, [1.0; 2], &format!("composite_member_2d:Some((group:Entity({group}))),collider_2d:Some((shape:{shape},friction:0.0,restitution:0.0,collision_mask:0)),{fields}"))
}

fn rect(id: u64, group: u64, min: [f32; 2], max: [f32; 2], fields: &str) -> String {
    let (min, max) = (Vec2::from_array(min), Vec2::from_array(max));
    let [x, y] = ((max - min) * 0.5).to_array();
    member(id, group, min.midpoint(max).to_array(), &format!("Cuboid(half_extents:({x:?},{y:?}))"), fields)
}

fn sensor(id: u64, at: [f32; 2], layer: u8, mask: u32) -> String {
    entity(id, at, [1.0; 2], &format!("layer:{layer},collider_2d:Some((shape:Ball(radius:0.15),is_sensor:true,collision_mask:{mask})),rigid_body_2d:Some((kind:KinematicPosition)),"))
}
