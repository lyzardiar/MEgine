use crate::{SceneName, UiText};
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, Resource, SceneRecordId, World, bevy_ecs};
use me_physics::{BodyDisplayPose2D, Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsEventKind, PhysicsSettings2D,
    PhysicsWorld2D, RigidBody2D, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D, reset_physics_2d, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_script::{ScriptComponents, ScriptHost, ScriptSlot, dispatch_canvas_click};
use serde_json::{Value, json};

mod body;
mod contacts;

pub const SCENE: &str = "assets/physics-read/Replay.mscene.ron";
pub const COOKED_SCENE: &str = "assets/physics-read/Replay.mscene.bin";
const SETTINGS: PhysicsSettings2D = PhysicsSettings2D { gravity: [0.0; 2] };
const DT: f32 = 1.0 / 64.0;
const BOX: ColliderShape2D = ColliderShape2D::Cuboid { half_extents: [1.0; 2] };
const BALL: ColliderShape2D = ColliderShape2D::Ball { radius: 1.0 };
const INITIAL_MASS: [f64; 6] = [8.0, 1.5, 0.0, 10.0, 21.5, 70.0 / 3.0];
const UPDATED_MASS: [f64; 6] = [16.0, 0.75, 0.0, 10.0, 20.75, 113.0 / 3.0];
type Result<T = ()> = std::result::Result<T, String>;

fn lookup(world: &mut World, name: &str) -> Result<Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).find(|(_, value)| value.0 == name)
        .map(|(entity, _)| entity).ok_or_else(|| format!("missing fixture entity {name}"))
}

fn collider(shape: ColliderShape2D) -> Collider2D { Collider2D { shape, ..Default::default() } }

fn spawn(world: &mut World, name: &str, id: u64, xy: [f32; 2], shape: Option<ColliderShape2D>) -> Entity {
    let mut entity = world.spawn((SceneName(name.into()), SceneRecordId(id), LocalTransform::from_translation(Vec3::new(xy[0], xy[1], 0.0))));
    if let Some(shape) = shape { entity.insert(collider(shape)); }
    entity.id()
}

fn transform(world: &mut World, entity: Entity, xy: [f32; 2], angle: f32, scale: Vec3) {
    world.entity_mut(entity).insert(LocalTransform::from_trs(Vec3::new(xy[0], xy[1], 0.0), Quat::from_rotation_z(angle), scale));
}

fn dynamic() -> RigidBody2D { RigidBody2D { gravity_scale: 0.0, angular_damping: 0.0, can_sleep: false, ..Default::default() } }

fn chunk(x: f32, y: f32, half: [f32; 2], revision: u64) -> TileColliderChunk2D {
    TileColliderChunk2D { revision, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, y], half)]) }
}

fn compound(world: &mut World, entity: Entity) {
    world.entity_mut(entity).insert((TilemapCollider2D::default(), ComputedTileColliderChunks2D {
        chunks: [([0, 0], chunk(3.0, 0.0, [1.0; 2], 1))].into(),
    }));
}

/// Install the computed rectangle for the archived MP2 startup actor before the runtime's first publication.
pub fn prepare_startup(app: &mut App) -> Result {
    let probe = lookup(&mut app.world, "Probe")?;
    compound(&mut app.world, probe);
    app.world.resource_mut::<Time>().fixed_dt = DT;
    Ok(())
}

/// Apply the staged density request after the startup hook returns and before the runtime's post-Awake sync.
pub fn apply_awake_request(app: &mut App) {
    if let Err(error) = apply_density(&mut app.world) { app.world.insert_resource(AwakeFailure(error)); }
}

#[derive(Resource)]
struct AwakeFailure(String);

fn apply_density(world: &mut World) -> Result {
    use me_script::ScriptHostAdapter;
    let probe = lookup(world, "Probe")?;
    if world.get::<UiText>(probe).map(|text| text.text.as_str()) != Some("MP2-08 density=3") {
        return Err("MP2-08 onAwake did not stage the density request".into());
    }
    let before = crate::SceneScriptHost.get_body_mass_properties_2d(world, probe).ok_or("MP2-08 missing initial mass publication")?;
    world.get_mut::<Collider2D>(probe).ok_or("MP2-08 missing collider")?.density = 3.0;
    if crate::SceneScriptHost.get_body_mass_properties_2d(world, probe) != Some(before) {
        return Err("MP2-08 density write changed the snapshot before synchronization".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn stage(project: &std::path::Path) -> Result {
    use me_asset::{AssetMeta, ImporterKind};
    use std::fs;
    let root = project.join("assets/physics-read");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let app = &mut App::new();
    app.world.insert_resource(SETTINGS);
    let probe = spawn(&mut app.world, "Probe", 1, [10.0, 20.0], Some(BOX));
    transform(&mut app.world, probe, [10.0, 20.0], std::f32::consts::FRAC_PI_2, Vec3::ONE);
    app.world.entity_mut(probe).insert((dynamic(), UiText::default(), ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, script_path: "assets/physics-read/probe.js".into(), ..Default::default() },
    ], 2)));
    let pv = spawn(&mut app.world, "PV-actor", 2, [10.0, -3.0], Some(ColliderShape2D::Ball { radius: 1.0 / 32.0 }));
    app.world.entity_mut(pv).insert((RigidBody2D { enabled: false, linear_velocity: [3.0, -4.0], ..dynamic() }, UiText::default(),
        ScriptComponents::from_slots(["pv-step.js", "pv-observer.js"].into_iter().enumerate().map(|(i, path)| ScriptSlot {
            slot_id: i as u32 + 1, script_path: format!("assets/physics-read/{path}"), ..Default::default()
        }).collect(), 3)));
    let scene = crate::capture_scene_document(&mut app.world, "Physics read replay");
    let scene_path = project.join(SCENE);
    crate::save_scene_ron(&scene_path, &scene).map_err(|e| e.to_string())?;
    AssetMeta::load_or_create(&scene_path, SCENE, ImporterKind::Scene).map_err(|e| e.to_string())?;
    for (name, source) in [
        ("entry.js", "// Replay logic lives in the scene's script components.\n"),
        ("probe.js", include_str!("physics_read_2d_replay/probe.js")),
        ("pv-step.js", include_str!("physics_read_2d_replay/pv-step.js")),
        ("pv-observer.js", include_str!("physics_read_2d_replay/pv-observer.js")),
        ("pv2.js", include_str!("script_host/point_velocity_replay.js")),
        ("ct2.js", include_str!("../tests/fixtures/ct2_probe.js")),
    ] {
        fs::write(root.join(name), source).map_err(|e| e.to_string())?;
    }
    fs::write(project.join("meproject.ron"), format!(r#"(name: "Physics read replay", engine_version: "2.0.0-alpha.0",
        template: Some(Canvas2D), startup_scene: "{SCENE}", script_entry: "assets/physics-read/entry.js")"#))
        .map_err(|e| e.to_string())
}

struct Replay<'a, Step> {
    app: &'a mut App,
    step: Step,
    probe: Entity,
    host: &'a str,
    rows: Vec<Value>,
    spawned: Vec<Entity>,
}

impl<Step: FnMut(&mut App, bool)> Replay<'_, Step> {
    fn world(&mut self) -> &mut World { &mut self.app.world }
    fn physics(&self) -> &PhysicsWorld2D { self.app.world.resource() }
    fn fixed(&self) -> u64 { self.physics().contact_fixed_step() }
    fn sync(&mut self) { sync_bodies_and_colliders_2d(self.world()); }

    fn drain(&mut self, expected: &[(&str, &str, u64, &str)]) -> Result {
        let logs = self.world().get_non_send_mut::<ScriptHost>().ok_or("missing script host")?.drain_logs();
        let mut received = Vec::new();
        let mut fault = None;
        for log in logs {
            if log.fault_kind.is_some() { fault.get_or_insert(format!("{}: {}", log.origin.hook, log.message)); }
            if let Some(text) = log.message.strip_prefix("physics-read ") {
                let row: Value = serde_json::from_str(text).map_err(|err| err.to_string())?;
                received.push((row, log.origin.hook));
            }
        }
        if fault.is_some() || received.len() != expected.len() {
            let error = fault.unwrap_or_else(|| format!("expected {expected:?}, got {} rows", received.len()));
            for (mut row, hook) in received {
                row["fixed_step"] = json!(self.fixed());
                row["hook"] = json!(hook);
                self.rows.push(row);
            }
            return Err(error);
        }
        for ((mut row, hook), (id, sample, fixed_step, expected_hook)) in received.into_iter().zip(expected.iter().copied()) {
            if row["id"] != id || row["sample"] != sample || hook != expected_hook {
                return Err(format!("expected {id}/{sample}/{expected_hook}, got {row}/{hook}"));
            }
            row["fixed_step"] = json!(fixed_step);
            row["hook"] = json!(hook);
            self.rows.push(row);
        }
        Ok(())
    }

    fn tick(&mut self, fixed: bool, expected: &[(&str, &str, u64, &str)]) -> Result {
        let before = self.fixed();
        (self.step)(self.app, fixed);
        if self.fixed() != before + u64::from(fixed) || self.app.world.resource::<Time>().fixed_steps_this_frame != u32::from(fixed) {
            return Err(format!("fixed-step boundary: before {before}, requested fixed={fixed}, after {}", self.fixed()));
        }
        self.drain(expected)
    }

    fn actor(&mut self, name: &str, id: u64, xy: [f32; 2], shape: Option<ColliderShape2D>) -> Entity {
        let e = spawn(self.world(), name, id, xy, shape);
        self.spawned.push(e);
        e
    }

    fn set_text(&mut self, value: &str) {
        let probe = self.probe;
        self.world().get_mut::<UiText>(probe).unwrap().text = value.into();
    }

    fn dispatch(&mut self, request: Value) -> Result {
        self.set_text(&request.to_string());
        let probe = self.probe;
        let result = dispatch_canvas_click(self.world(), probe, 1, None).map_err(|e| e.to_string());
        self.set_text("");
        result
    }

    fn command(&mut self, request: Value) -> Result {
        self.dispatch(request)?;
        self.drain(&[])
    }

    fn state(&self, actors: &[Entity]) -> Value {
        let physics = self.physics();
        let sampled = sample_physics_2d(&self.app.world, &[], &[], actors);
        json!({"step": sampled.fixed_step, "events": format!("{:?}", sampled.events),
            "pending": physics.probe_pending_writes(),
            "bodies": actors.iter().zip(sampled.bodies).map(|(&actor, body)| body.map(|body| json!([
                body.position.to_array(), body.angle, body.linear_velocity.to_array(), body.angular_velocity,
                physics.body_is_sleeping(actor), physics.body_is_frozen(actor)]))).collect::<Vec<_>>()})
    }

    fn query(&mut self, id: &str, sample: &str, kind: &str, checks: Value) -> Result {
        let mut actors = self.spawned.clone();
        actors.push(self.probe);
        let before = self.state(&actors);
        self.dispatch(json!({"id": id, "sample": sample, "kind": kind, "checks": checks}))?;
        self.drain(&[(id, sample, self.fixed(), "onCanvasClick")])?;
        if before != self.state(&actors) { return Err(format!("{id}/{sample} changed physics state")); }
        self.rows.last_mut().unwrap()["read_only"] = json!(true);
        Ok(())
    }

    fn contract(&mut self, id: &str, target: &str) -> Result {
        let mut actors = self.spawned.clone();
        actors.push(self.probe);
        let before = self.state(&actors);
        self.dispatch(json!({"id": id, "contract": true, "target": target}))?;
        self.drain(&[(id, "input-contract", self.fixed(), "onCanvasClick")])?;
        if before != self.state(&actors) { return Err(format!("{id} input checks changed physics state")); }
        self.rows.last_mut().unwrap()["read_only"] = json!(true);
        Ok(())
    }

    fn reset(&mut self) {
        self.set_text("");
        for entity in std::mem::take(&mut self.spawned) { self.world().despawn(entity); }
        reset_physics_2d(self.world(), SETTINGS);
    }

    fn pose(&mut self, entity: Entity, position: [f32; 2]) -> Result {
        let pose = BodyDisplayPose2D { position: Vec2::from_array(position), angle: 0.0 };
        self.world().resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(entity, pose).then_some(()).ok_or_else(|| "pose reset rejected".into())
    }

    fn take_events(&mut self, a: Entity, b: Entity, trigger: bool) -> [usize; 2] {
        let captures = self.world().resource_mut::<PhysicsWorld2D>().take_step_events();
        let pair = |x, y| (x == a && y == b) || (x == b && y == a);
        let count = |kind| if trigger {
            captures.iter().flat_map(|row| &row.events.triggers).filter(|event| pair(event.sensor, event.other) && event.kind == kind).count()
        } else {
            captures.iter().flat_map(|row| &row.events.collisions).filter(|event| pair(event.entity_a, event.entity_b) && event.kind == kind).count()
        };
        [count(PhysicsEventKind::Enter), count(PhysicsEventKind::Exit)]
    }

    fn events(&mut self, a: Entity, b: Entity, expected: [usize; 2], trigger: bool) -> Result<[usize; 2]> {
        let actual = self.take_events(a, b, trigger);
        if actual != expected { return Err(format!("step {}: expected events {expected:?}, got {actual:?}", self.fixed())); }
        Ok(actual)
    }

    fn record_failure(&mut self, group: &str, result: Result) {
        if let Err(error) = result {
            self.rows.push(json!({"group": group, "error": error, "fixed_step": self.fixed()}));
            self.reset();
        }
    }
}

/// Run the same fixed/zero-step schedule in all three runtime hosts.
pub fn run(app: &mut App, host: &str, step: impl FnMut(&mut App, bool)) -> Value {
    let probe = match lookup(&mut app.world, "Probe") {
        Ok(probe) => probe,
        Err(error) => return json!({"host": host, "status": "failed", "error": error}),
    };
    let mut replay = Replay { app, step, probe, host, rows: Vec::new(), spawned: vec![] };
    let startup = if replay.fixed() != 0 { Err("MP2-08 had a fixed step before its first Awake receipt".into()) } else {
        replay.drain(&[("MP2-08", "first-awake-raw", 0, "onAwake"), ("MP2-08", "first-awake", 0, "onAwake"), ("MP2-08", "awake-staged", 0, "onAwake")])
            .and_then(|()| replay.tick(false, &[("MP2-08", "start", 0, "onStart")]))
    };
    let awake = replay.world().remove_resource::<AwakeFailure>();
    replay.record_failure("MP2-08 startup", startup);
    if let Some(AwakeFailure(error)) = awake { replay.record_failure("MP2-08 density write", Err(error)); }
    let mass = replay.mass();
    replay.record_failure("MP2", mass);
    let pv = replay.velocity();
    replay.record_failure("PV2", pv);
    replay.contacts();
    let cases: Vec<_> = [("PV2", 10), ("CT2", 10), ("MP2", 8)].into_iter().flat_map(|(group, count)| (1..=count).map(move |i| format!("{group}-{i:02}")))
        .map(|id| {
            let samples = replay.rows.iter().filter(|row| row["id"] == id).count();
            json!({"id": id, "samples": samples, "status": if samples > 0 { "sampled" } else { "missing" }})
        }).collect();
    let passed = replay.rows.iter().all(|row| row.get("error").is_none()) && cases.iter().all(|case| case["samples"] != 0);
    json!({"schema": 1, "host": replay.host, "status": if passed {"passed"} else {"failed"}, "cases": cases, "rows": replay.rows})
}

#[cfg(not(target_arch = "wasm32"))]
pub fn write_report(path: &std::path::Path, report: Value) -> Result {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    std::fs::write(path, serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if report["status"] == "passed" { Ok(()) } else { Err(format!("physics replay failed. See {}", path.display())) }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cli_arg<'a>(args: &'a [std::ffi::OsString], flag: &str) -> Result<&'a std::path::Path> {
    args.iter().position(|arg| arg == flag).and_then(|index| args.get(index + 1))
        .filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
        .map(std::path::Path::new).ok_or_else(|| format!("missing path for {flag}"))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn physics_read_2d_replay_receipts() {
    use me_asset::{AssetMeta, ImporterKind};

    struct ReplayDebugHook;
    impl me_script::ScriptDebugHook for ReplayDebugHook {}

    let evidence = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_488a7e22").join(me_project::unique_id().unwrap());
    let project = evidence.join("project");
    std::fs::create_dir_all(&evidence).unwrap();
    std::fs::create_dir(&project).unwrap();
    println!("physics-read fixture: {}", project.canonicalize().unwrap().display());
    stage(&project).unwrap();

    let manifest = me_project::Project::open(&project).unwrap().manifest;
    assert_eq!(manifest.startup_scene, SCENE);
    assert!(!manifest.script_entry.is_empty());
    let scene_path = project.join(&manifest.startup_scene);
    let meta = AssetMeta::read(&scene_path, SCENE, ImporterKind::Scene).unwrap();
    assert_eq!(meta.importer, ImporterKind::Scene);
    assert!(!meta.guid.is_zero());
    let scene = crate::load_scene_ron(&scene_path).unwrap();
    let mut app = App::new();
    app.add_plugin(me_physics::PhysicsPlugin).add_plugin(me_script::ScriptPlugin);
    crate::restore_scene_snapshot(&mut app.world, &scene);
    prepare_startup(&mut app).unwrap();
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut options = me_script::ScriptSessionOptions::editor(&project, Some(manifest.script_entry)).with_adapter(crate::SceneScriptHost);
    options.debug_hook = Some(std::rc::Rc::new(std::cell::RefCell::new(ReplayDebugHook)));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    apply_awake_request(&mut app);
    sync_bodies_and_colliders_2d(&mut app.world);
    let report = run(&mut app, "quickjs", |app, fixed| if fixed { app.tick_fixed_once(); } else { app.tick(0.0); });
    let errors: Vec<_> = report["rows"].as_array().unwrap().iter().filter(|row| row.get("error").is_some()).collect();
    let saved = write_report(&evidence.join("quickjs.json"), report.clone());
    assert_eq!(report["status"], "passed", "errors={errors:?}");
    saved.unwrap();
    assert_eq!(report["cases"].as_array().unwrap().len(), 28);
    println!("physics-read quickjs 28 cases, {} samples", report["rows"].as_array().unwrap().len());
}
