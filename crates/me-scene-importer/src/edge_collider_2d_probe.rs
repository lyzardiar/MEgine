//! Shared Edge Collider 2D runtime cases, driven by the native Editor and Player hosts.

#[path = "edge_collider_2d_probe/cases.rs"]
mod cases;
#[path = "edge_collider_2d_probe/archive.rs"]
mod archive;

use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_physics::{Collider2D, ColliderShape2D, PhysicsRayProbe2D, PhysicsStepSample2D, QueryFilter2D, sample_physics_2d, sync_bodies_and_colliders_2d};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

const FLAG: &str = "--verify-edge-collider-2d";
const CASE_FLAG: &str = "--edge-collider-case";
const EPS: f32 = 1e-4;
const H: [[f32; 2]; 3] = [[0., 0.], [2., 0.], [4., 0.]];
const U: [[f32; 2]; 4] = [[0., 2.], [0., 0.], [4., 0.], [4., 2.]];
const ZERO: [f32; 2] = [0., 0.];

pub type Result<T = ()> = std::result::Result<T, String>;

pub trait Host {
    fn load(&mut self, root: &Path, scene: &Path) -> Result;
    fn app(&mut self) -> &mut App;
}

pub fn run_with_inputs(host: &mut dyn Host, mode: &str, output: &Path, selected: Option<&str>, fixtures: Option<&Path>, authored: Option<&Path>) -> Result {
    type Case = (&'static str, fn(&mut Replay<'_>) -> Result);
    let cases: [Case; 8] = [
        ("EC-01", cases::sides), ("EC-02", cases::seam), ("EC-03", cases::queries),
        ("EC-04", cases::mounts), ("EC-05", cases::events), ("EC-06", cases::validation),
        ("EC-08", archive::round_trip), ("EC-09", cases::box_cast),
    ];
    ensure(selected.is_none_or(|id| cases.iter().any(|(case, _)| *case == id) || id == "EC-07"), || format!("unknown Edge Collider 2D case {selected:?}"))?;
    let repro_output = Path::new("tmp/docs-artifacts/edge-collider-2d/repro");
    fs::create_dir_all(output).map_err(message)?;
    let output = output.canonicalize().map_err(message)?;
    let root = output.join(format!("{mode}-edge-runtime-project"));
    fs::create_dir_all(root.join("assets")).map_err(message)?;
    fs::write(root.join("meproject.ron"), r#"(schema_version:1,name:"Edge Collider QA",engine_version:"2.0.0-alpha.0",startup_scene:"assets/ec01-above.mscene.ron")"#).map_err(message)?;
    let executable = std::env::current_exe().map_err(message)?;
    let executable_sha256 = hash(&executable)?;
    let args: Vec<_> = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let default_fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/edge-collider-round3");
    let mut replay = Replay { host, root, fixtures: fixtures.unwrap_or(&default_fixtures), authored, steps: Vec::new(), inputs: BTreeMap::new() };
    let mut reports = Vec::new();
    for (id, run) in cases {
        if selected.is_some_and(|selected| selected != id) {
            reports.push(json!({"id":id,"status":"not_run","reason":"case filter"}));
            continue;
        }
        let result = run(&mut replay);
        let mut repro = vec!["--nographics".to_owned(), FLAG.into(), repro_output.join(mode).join(id).display().to_string(), CASE_FLAG.into(), id.to_owned()];
        if let Some(fixtures) = fixtures {
            repro.extend(["--edge-collider-fixtures".into(), fixtures.display().to_string()]);
        }
        if let Some(authored) = authored {
            repro.extend(["--edge-collider-authored-scene".into(), authored.display().to_string()]);
        }
        reports.push(json!({"id":id,"status":if result.is_ok() {"passed"} else {"failed"}, "error":result.err(),
            "steps":std::mem::take(&mut replay.steps),"fixture_sha256":std::mem::take(&mut replay.inputs),"repro_args":repro}));
    }
    let reason = if mode == "editor" { "see Editor Scene author receipt" } else { "Editor Scene author case" };
    reports.insert(6, json!({"id":"EC-07","status":"not_run","reason":reason}));
    let passed = reports.iter().filter(|case| case["status"] == "passed").count();
    let failed = reports.iter().filter(|case| case["status"] == "failed").count();
    let path = output.join(format!("{mode}-edge-runtime-receipt.json"));
    let receipt = json!({"schema_version":1,"host":mode,"candidate_commit":std::env::var("ME_EDGE_CANDIDATE_COMMIT").ok(),
        "build":if cfg!(debug_assertions) {"debug"} else {"release"},"executable":executable,"executable_sha256":executable_sha256,
        "args":args,"passed":passed,"failed":failed,"exit_code":u8::from(failed != 0),"cases":reports});
    fs::write(&path, serde_json::to_vec_pretty(&receipt).map_err(message)?).map_err(message)?;
    println!("Edge Collider 2D {mode}: {passed} passed, {failed} failed ({})", path.display());
    for case in reports.iter().filter(|case| case["status"] == "failed") { eprintln!("{} {}", case["id"], case["error"]); }
    ensure(failed == 0, || format!("Edge Collider 2D checks failed, see {}", path.display()))
}

struct Replay<'a> {
    host: &'a mut dyn Host,
    root: PathBuf,
    fixtures: &'a Path,
    authored: Option<&'a Path>,
    steps: Vec<Value>,
    inputs: BTreeMap<PathBuf, String>,
}

impl Replay<'_> {
    fn world(&mut self) -> &mut World { &mut self.host.app().world }
    fn sync(&mut self) { sync_bodies_and_colliders_2d(self.world()); }
    fn step(&mut self) { self.host.app().tick_fixed_once(); }

    fn load(&mut self, path: &Path) -> Result {
        self.inputs.insert(path.to_owned(), hash(path)?);
        self.host.load(&self.root, path)?;
        self.sync();
        Ok(())
    }

    fn fixture(&mut self, name: &str, [gx, gy]: [f32; 2], entities: &[String]) -> Result {
        let path = self.root.join("assets").join(format!("{name}.mscene.ron"));
        let entities = entities.join(",\n");
        let schema = crate::format::SCENE_SCHEMA_VERSION;
        fs::write(&path, format!("(schema_version:{schema},name:{name:?},physics_2d:(gravity:({gx:?},{gy:?})),entities:[{entities}])")).map_err(message)?;
        self.load(&path)
    }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = self.world();
        world.query::<Entity>().iter(world).find(|&entity| crate::scene_record_id(world, entity) == Some(id)).ok_or_else(|| format!("missing scene entity {id}"))
    }

    fn collider(&mut self, entity: Entity) -> Result<me_ecs::Mut<'_, Collider2D>> {
        self.world().get_mut::<Collider2D>(entity).ok_or_else(|| format!("fixture collider missing on {entity:?}"))
    }

    fn sample(&mut self, label: &str, step: u64, rays: &[PhysicsRayProbe2D], points: &[Vec2], bodies: &[Entity]) -> Result<PhysicsStepSample2D> {
        let world = self.world();
        let queries: Vec<_> = points.iter().map(|&point| (point, QueryFilter2D::default())).collect();
        let sample = sample_physics_2d(world, rays, &queries, bodies);
        let id = |entity| crate::scene_record_id(world, entity);
        let is_edge = |entity| world.get::<Collider2D>(entity).is_some_and(|c| matches!(c.shape, ColliderShape2D::Edge { .. }));
        let rays: Vec<_> = rays.iter().zip(&sample.rays).map(|(ray, hits)| json!({"origin":ray.origin.to_array(),
            "direction":ray.direction.to_array(),"max_toi":ray.max_toi,"solid":ray.solid,"layer_mask":ray.filter.layer_mask,
            "include_sensors":ray.filter.include_sensors,"exclude":ray.filter.exclude_entity.and_then(id),
            "hits":hits.iter().map(|hit| json!({"stable_id":id(hit.entity),"toi":hit.toi,"point":hit.point.to_array(),
                "normal":hit.normal.to_array(),"sensor":hit.is_sensor})).collect::<Vec<_>>() })).collect();
        let points: Vec<_> = points.iter().zip(&sample.points).map(|(point, hits)| json!({"point":point.to_array(),"hits":hits.iter().copied().map(id).collect::<Vec<_>>() })).collect();
        let bodies: Vec<_> = bodies.iter().zip(&sample.bodies).map(|(&entity, body)| body.map(|body| json!({"stable_id":id(entity),
            "position":body.position.to_array(),"velocity":body.linear_velocity.to_array(),"mass":body.mass}))).collect();
        let contacts: Vec<_> = sample.contacts.iter().map(|contact| {
            let (a, b, normal) = if is_edge(contact.entity_b) && !is_edge(contact.entity_a) {
                (contact.entity_b, contact.entity_a, -contact.normal_a_to_b)
            } else { (contact.entity_a, contact.entity_b, contact.normal_a_to_b) };
            json!({"a":id(a),"b":id(b),"normal_a_to_b":normal.to_array(),"point":contact.point.to_array(),"separation":contact.separation})
        }).collect();
        let collisions: Vec<_> = sample.events.collisions.iter().map(|event| json!({"kind":format!("{:?}",event.kind),"a":id(event.entity_a),
            "b":id(event.entity_b),"point":event.point.to_array(),"normal_a_to_b":event.normal_a_to_b.to_array()})).collect();
        let triggers: Vec<_> = sample.events.triggers.iter().map(|event| json!({"kind":format!("{:?}",event.kind),"sensor":id(event.sensor),"other":id(event.other)})).collect();
        self.steps.push(json!({"label":label,"fixed_step":sample.fixed_step,"fixed_dt":sample.fixed_dt,
            "rays":rays,"points":points,"bodies":bodies,"contacts":contacts,"events":{"collision":collisions,"trigger":triggers}}));
        ensure(sample.fixed_step == step && close(sample.fixed_dt, 1. / 60.), || format!("{label}: expected F{step} at 1/60, got F{} at {}", sample.fixed_step, sample.fixed_dt))?;
        Ok(sample)
    }
}

fn hash(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(message)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }
fn close(a: f32, b: f32) -> bool { (a - b).abs() <= EPS }
fn ensure(condition: bool, error: impl FnOnce() -> String) -> Result { if condition { Ok(()) } else { Err(error()) } }
fn ray(origin: Vec2, direction: Vec2, max_toi: f32) -> PhysicsRayProbe2D {
    PhysicsRayProbe2D { origin, direction, max_toi, solid: true, filter: QueryFilter2D::default() }
}

fn hit(sample: &PhysicsStepSample2D, index: usize, entity: Entity, toi: f32, point: Vec2, normal: Vec2) -> Result {
    let hits = &sample.rays[index];
    ensure(matches!(hits.as_slice(), [hit] if hit.entity == entity && close(hit.toi, toi) && hit.point.distance(point) <= EPS && hit.normal.distance(normal) <= EPS),
        || format!("F{} ray {index}: expected one hit at {point:?} with TOI {toi}, normal {normal:?}; got {hits:?}", sample.fixed_step))
}

fn edge(vertices: &[[f32; 2]], fields: &str) -> String {
    let points = vertices.iter().map(|[x, y]| format!("({x:?},{y:?})")).collect::<Vec<_>>().join(",");
    format!("collider_2d:Some((shape:Edge(vertices:[{points}]),{fields})),")
}

fn entity(id: u64, [x, y]: [f32; 2], [sx, sy]: [f32; 2], fields: &str) -> String {
    format!("(stable_id:{id},name:\"Edge probe {id}\",tag:\"\",sibling_index:{id},translation:({x:?},{y:?},0.0),rotation:(0.0,0.0,0.0,1.0),scale:({sx:?},{sy:?},1.0),{fields})")
}

fn at(id: u64, position: [f32; 2], fields: &str) -> String { entity(id, position, [1., 1.], fields) }
