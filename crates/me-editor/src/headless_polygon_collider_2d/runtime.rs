//! Shared host observations for polygon collider runtime and archive cases.

#[path = "runtime/cases.rs"]
mod cases;
#[path = "runtime/archive.rs"]
mod archive;

use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_physics::{Collider2D, ColliderShape2D, PhysicsRayProbe2D, PhysicsStepSample2D, PolygonColliderIssue2D, QueryFilter2D, polygon2d::PolygonError, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_scene::{format::SCENE_SCHEMA_VERSION, scene_record_id};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

pub(super) type Result<T = ()> = std::result::Result<T, String>;
pub(super) const FLAG: &str = "--verify-polygon-collider-2d";
pub(super) const EVIDENCE: &str = "tmp/docs-artifacts/polygon-collider-2d";
pub(super) const SAVED_SCENE: &str = "--polygon-collider-scene";
pub(super) const U: [[f32; 2]; 8] = [[0., 0.], [4., 0.], [4., 4.], [3., 4.], [3., 1.], [1., 1.], [1., 4.], [0., 4.]];
const EPS: f32 = 1e-4;

pub(super) trait Host {
    fn load(&mut self, root: &Path, scene: &Path) -> Result;
    fn app(&mut self) -> &mut App;
}

pub(super) fn run(host: &mut dyn Host, mode: &str, output: &Path, saved_scene: &Path, args: &[String]) -> Result {
    let root = output.join("runtime-project");
    fs::create_dir(&root).map_err(message)?;
    fs::create_dir(root.join("assets")).map_err(message)?;
    fs::write(root.join("meproject.ron"), r#"(schema_version: 1, name: "Polygon Runtime QA", engine_version: "2.0.0-alpha.0", startup_scene: "assets/pc01-static.mscene.ron")"#).map_err(message)?;
    let mut replay = Replay { host, root, steps: Vec::new(), inputs: Vec::new() };
    let cases: [(&str, fn(&mut Replay<'_>) -> Result); 6] = [
        ("PC-01", cases::queries), ("PC-02", cases::mirrors), ("PC-03", cases::validation),
        ("PC-04", cases::seam), ("PC-05", cases::triggers), ("PC-08", archive::legacy),
    ];
    let mut results = Vec::new();
    for (id, check) in cases {
        results.push(replay.case(id, |replay| check(replay)));
    }
    let result = replay.case("PC-07", |replay| archive::saved(replay, saved_scene));
    results.insert(5, result);
    let passed = results.iter().filter(|case| case["status"] == "passed").count();
    let failed = results.len() - passed;
    let report = output.join(format!("{mode}-runtime-receipt.json"));
    let bin = std::env::current_exe().map_err(message)?;
    let receipt = json!({"schema_version": 1, "host": mode, "passed": passed, "failed": failed, "exit_code": u8::from(failed != 0),
        "cases": results, "project": replay.root, "repro": {"executable": bin, "args": args}});
    fs::write(&report, serde_json::to_vec_pretty(&receipt).map_err(message)?).map_err(message)?;
    println!("Polygon runtime {mode}: {passed} passed, {failed} failed; {}", report.display());
    for case in results.iter().filter(|case| case["status"] == "failed") { eprintln!("{} {}", case["id"], case["error"]); }
    ensure(failed == 0, || format!("see {}", report.display()))
}

struct Replay<'a> {
    host: &'a mut dyn Host,
    root: PathBuf,
    steps: Vec<Value>,
    inputs: Vec<PathBuf>,
}

impl Replay<'_> {
    fn case(&mut self, id: &str, check: impl FnOnce(&mut Self) -> Result) -> Value {
        let result = check(self);
        json!({"id": id, "status": if result.is_ok() { "passed" } else { "failed" }, "error": result.err(),
            "steps": std::mem::take(&mut self.steps), "inputs": std::mem::take(&mut self.inputs)})
    }

    fn load(&mut self, path: &Path) -> Result {
        self.inputs.push(path.to_owned());
        self.host.load(&self.root, path)?;
        sync_bodies_and_colliders_2d(&mut self.host.app().world);
        Ok(())
    }

    fn fixture(&mut self, name: &str, gravity: [f32; 2], entities: &[String]) -> Result {
        let [gx, gy] = gravity;
        let rows = entities.join(",\n");
        let text = format!("(schema_version:{SCENE_SCHEMA_VERSION},name:{name:?},physics_2d:(gravity:({gx:?},{gy:?})),entities:[{rows}])");
        let path = self.root.join("assets").join(format!("{name}.mscene.ron"));
        fs::write(&path, text).map_err(message)?;
        self.load(&path)
    }

    fn world(&mut self) -> &mut World { &mut self.host.app().world }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = self.world();
        world.query::<Entity>().iter(world).find(|&entity| scene_record_id(world, entity) == Some(id)).ok_or_else(|| format!("missing stable scene entity {id}"))
    }

    fn step(&mut self) { self.host.app().tick_fixed_once(); }

    fn sync(&mut self) { sync_bodies_and_colliders_2d(self.world()); }

    fn outline(&mut self, entity: Entity, vertices: &[[f32; 2]]) -> Result {
        self.world().get_mut::<Collider2D>(entity).ok_or("missing polygon")?.shape = ColliderShape2D::Polygon { vertices: vertices.to_vec() };
        self.sync();
        Ok(())
    }

    fn sample(&mut self, label: &str, step: u64, rays: &[PhysicsRayProbe2D], points: &[Vec2], bodies: &[Entity]) -> Result<PhysicsStepSample2D> {
        let world = self.world();
        let points: Vec<_> = points.iter().map(|&point| (point, QueryFilter2D::default())).collect();
        let sample = sample_physics_2d(world, rays, &points, bodies);
        let id = |entity| scene_record_id(world, entity);
        let ray_samples: Vec<_> = rays.iter().zip(&sample.rays).map(|(ray, hits)| json!({
            "origin": ray.origin.to_array(), "direction": ray.direction.to_array(), "max_toi": ray.max_toi, "solid": ray.solid,
            "layer_mask": ray.filter.layer_mask, "include_sensors": ray.filter.include_sensors,
            "hits": hits.iter().map(|hit| json!({"stable_id": id(hit.entity), "toi": hit.toi, "point": hit.point.to_array(),
                "normal": hit.normal.to_array(), "is_sensor": hit.is_sensor})).collect::<Vec<_>>()
        })).collect();
        let point_samples: Vec<_> = points.iter().zip(&sample.points).map(|((point, _), hits)| json!({
            "point": point.to_array(), "hits": hits.iter().copied().map(id).collect::<Vec<_>>()
        })).collect();
        let body_samples: Vec<_> = bodies.iter().zip(&sample.bodies).map(|(&entity, body)| body.map(|body| json!({
            "stable_id": id(entity), "position": body.position.to_array(), "angle": body.angle, "linear_velocity": body.linear_velocity.to_array(),
            "angular_velocity": body.angular_velocity, "mass": body.mass
        }))).collect();
        let contacts: Vec<_> = sample.contacts.iter().map(|contact| json!({
            "a": id(contact.entity_a), "b": id(contact.entity_b), "point": contact.point.to_array(),
            "normal_a_to_b": contact.normal_a_to_b.to_array(), "separation": contact.separation
        })).collect();
        let collisions: Vec<_> = sample.events.collisions.iter().map(|event| json!({
            "kind": format!("{:?}", event.kind), "a": id(event.entity_a), "b": id(event.entity_b),
            "point": event.point.to_array(), "normal_a_to_b": event.normal_a_to_b.to_array()
        })).collect();
        let triggers: Vec<_> = sample.events.triggers.iter().map(|event| json!({
            "kind": format!("{:?}", event.kind), "sensor": id(event.sensor), "other": id(event.other)
        })).collect();
        let diagnostics: Vec<_> = sample.polygon_diagnostics.iter().map(|&(entity, diagnostic)| {
            let issue = match diagnostic.issue {
                PolygonColliderIssue2D::InvalidShape(error) => json!({"kind": "InvalidColliderShape2D", "code": error.code(), "indices": indices(error)}),
                PolygonColliderIssue2D::DegenerateTransform => json!({"kind": "DegenerateTransform"}),
            };
            json!({"stable_id": id(entity), "issue": issue, "occurrences": diagnostic.occurrences})
        }).collect();
        self.steps.push(json!({"id": label, "fixed_step": sample.fixed_step, "fixed_dt": sample.fixed_dt, "rays": ray_samples, "points": point_samples,
            "bodies": body_samples, "contacts": contacts, "events": {"collisions": collisions, "triggers": triggers}, "diagnostics": diagnostics}));
        ensure(sample.fixed_step == step && close(sample.fixed_dt, 1. / 60.), || format!("{label}: expected F{step} at 1/60, got F{} at {}", sample.fixed_step, sample.fixed_dt))?;
        Ok(sample)
    }
}

fn indices(error: PolygonError) -> Value {
    match error {
        PolygonError::IntersectingEdges { edges } => json!({"edges": edges}),
        PolygonError::DuplicateVertices { vertices } => json!({"vertices": vertices}),
        PolygonError::ShortEdge { edge } => json!({"edge": edge}),
        PolygonError::NonFiniteVertex { vertex } => json!({"vertex": vertex}),
        PolygonError::VertexCount { count } => json!({"count": count}),
        _ => Value::Null,
    }
}

fn ray(origin: Vec2, direction: Vec2, max_toi: f32, solid: bool) -> PhysicsRayProbe2D {
    PhysicsRayProbe2D { origin, direction, max_toi, solid, filter: QueryFilter2D::default() }
}

fn hit(sample: &PhysicsStepSample2D, index: usize, entity: Entity, toi: f32, point: Vec2, normal: Vec2) -> Result {
    let hits = &sample.rays[index];
    ensure(matches!(hits.as_slice(), [hit] if hit.entity == entity && close(hit.toi, toi) && hit.point.distance(point) <= EPS && hit.normal.distance(normal) <= EPS),
        || format!("F{} ray {index}: expected one hit at {point:?} with TOI {toi}, normal {normal:?}; got {hits:?}", sample.fixed_step))
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }
fn close(a: f32, b: f32) -> bool { (a - b).abs() <= EPS }
fn ensure(condition: bool, error: impl FnOnce() -> String) -> Result { if condition { Ok(()) } else { Err(error()) } }

fn polygon(vertices: &[[f32; 2]], fields: &str) -> String {
    let points = vertices.iter().map(|[x, y]| format!("({x:?},{y:?})")).collect::<Vec<_>>().join(",");
    format!("collider_2d:Some((shape:Polygon(vertices:[{points}]),friction:0.0,restitution:0.0,{fields})),")
}

fn entity(id: u64, at: [f32; 2], rotation: [f32; 4], scale: [f32; 2], fields: &str) -> String {
    let [x, y] = at;
    let [sx, sy] = scale;
    let [rx, ry, rz, rw] = rotation;
    format!("(stable_id:{id},name:\"Probe {id}\",tag:\"\",sibling_index:{id},translation:({x:?},{y:?},0.0),rotation:({rx:?},{ry:?},{rz:?},{rw:?}),scale:({sx:?},{sy:?},1.0),{fields})")
}

fn simple_entity(id: u64, fields: &str) -> String { entity(id, [0., 0.], [0., 0., 0., 1.], [1., 1.], fields) }
