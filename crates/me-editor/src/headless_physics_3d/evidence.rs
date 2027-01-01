use me_app::Time;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{Collider3D, PhysicsEvent3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, QueryFilter3D, RigidBody3D};
use me_scene::{SceneName, scene_record_id};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, fs, path::{Component, Path, PathBuf}};

pub(crate) type Result<T = ()> = std::result::Result<T, String>;
pub(crate) const SCENE: &str = "assets/physics-3d-events-layers/scenes/Main.mscene.ron";
pub(crate) const PROOF: &str = "tmp/docs-artifacts/testing-batches/physics-3d-events-layers";
pub(crate) const DIMENSIONS: [u32; 2] = [1280, 720];
pub(crate) const BASELINE_FRAMES: [u64; 3] = [0, 30, 60];
pub(crate) const MUTATED_FRAMES: [u64; 2] = [46, 90];
const MUTATION_FRAME: u64 = 45;
const HOT: u64 = 301;
const GATE: u64 = 302;
const BLOCKER: u64 = 401;
const ZONE: u64 = 402;

pub(crate) fn checkpoint_name(step: u64, mutate: bool) -> String {
    if mutate { format!("mutated-f{step}") } else { format!("f{step}") }
}

pub(crate) trait FixedStepHost {
    fn world(&mut self) -> &mut World;
    fn step(&mut self) -> Result;
}

pub(crate) fn replay<H: FixedStepHost>(host: &mut H, checkpoints: &[u64], mutate: bool, mut record: impl FnMut(&mut H, u64, Value) -> Result) -> Result<Vec<Event>> {
    let world = host.world();
    let fixture = Fixture::read(world)?;
    require((world.resource::<Time>().fixed_dt - 1.0 / 60.0).abs() <= 1e-8, || "physics replay requires a 1/60 s fixed step".into())?;
    require(frame(world) == 0 && world.resource::<Time>().fixed_steps_this_frame == 0 && fixture.events(world, 0)?.is_empty(),
        || "F0 must register geometry with zero steps and no events".into())?;
    let counts = fixture.audit(world, None, None, None)?;
    require(counts == json!({"bodies": 9, "colliders": 11}), || format!("F0 handle counts differ: {counts}"))?;
    let rays_zero = fixture.rays_zero(world)?;
    for (id, expected) in [(101, 4.0), (201, 3.0), (HOT, 1.2)] {
        let height = fixture.translation(world, id)?[1];
        require((height - expected).abs() <= 1e-6, || format!("F0 actor #{id} height {height} differs from {expected}"))?;
    }

    let mut events = Vec::new();
    let mut before_mutation = None;
    let last = *checkpoints.last().ok_or("no physics replay checkpoints")?;
    for step in 0..=last {
        if step > 0 { host.step()?; }
        let world = host.world();
        let time = world.resource::<Time>();
        require(time.frame_count == step && time.fixed_steps_this_frame == u32::from(step > 0),
            || format!("F{step} boundary reached F{} with {} fixed steps", time.frame_count, time.fixed_steps_this_frame))?;
        let current = fixture.events(world, step)?;
        if mutate && step == MUTATION_FRAME {
            let height = fixture.translation(world, HOT)?[1];
            require((height - 0.60).abs() <= 0.02, || format!("F45 hot box is not resting on the gate: {height}"))?;
            let blocker = fixture.entity(BLOCKER);
            let engine = physics(world)?;
            let body = engine.body_handle(blocker).ok_or("F45 blocker body missing")?;
            let collider = engine.collider_handle(blocker).ok_or("F45 blocker collider missing")?;
            before_mutation = Some((height, body, collider));
            let mut gate = world.get_mut::<Collider3D>(fixture.entity(GATE)).ok_or("F45 gate collider missing")?;
            require(gate.collision_mask == 1 << 4, || "F45 gate mask differs from the fixture".into())?;
            gate.collision_mask = 0;
            require(world.despawn(blocker), || "F45 blocker already despawned".into())?;
        }
        let changed = mutate && step > MUTATION_FRAME;
        if changed && step == MUTATION_FRAME + 1 {
            let (height, body, collider) = before_mutation.ok_or("F45 mutation checkpoint missing")?;
            let engine = physics(world)?;
            require(engine.rigid_body_set.get(body).is_none() && engine.collider_set.get(collider).is_none(),
                || "F46 retained an old blocker handle".into())?;
            let hot = engine.body_handle(fixture.entity(HOT)).and_then(|handle| engine.rigid_body_set.get(handle));
            let after = fixture.translation(world, HOT)?[1];
            require(hot.is_some_and(|body| !body.is_sleeping()) && after < height && after < 0.60,
                || format!("F46 hot box did not descend awake: {height} -> {after}"))?;
            let affected = [HOT, GATE, BLOCKER, ZONE];
            let exits: Vec<_> = current.iter().filter(|event| event.kind == "exit"
                && (affected.contains(&event.first) || affected.contains(&event.second))).map(Event::signature).collect();
            require(exits == [("collision", "exit", HOT, GATE), ("trigger", "exit", ZONE, BLOCKER)],
                || format!("F46 expected one CollisionExit and one TriggerExit, got {exits:?}"))?;
        }
        events.extend(current);
        if !checkpoints.contains(&step) { continue; }

        let counts = fixture.audit(world, None, None, changed.then_some(BLOCKER))?;
        if changed { require(counts == json!({"bodies": 8, "colliders": 10}), || format!("F{step} handle counts differ: {counts}"))?; }
        let mut snapshot = fixture.snapshot(world, counts, &events)?;
        snapshot["track_d"] = fixture.track_d_ray(world, changed)?;
        if step == 0 { snapshot["rays_zero"] = rays_zero.clone(); }
        record(host, step, snapshot)?;
    }
    Ok(events)
}

#[derive(Clone, Copy)]
pub(crate) struct Actor(pub &'static str, pub u64, pub bool);
pub(crate) const ACTORS: [Actor; 11] = [
    Actor("Drop_Ball", 101, true), Actor("Mid_Sensor", 102, false), Actor("Solid_Floor", 103, true),
    Actor("Crate_OneWay", 201, true), Actor("Platform_Reject", 202, true), Actor("Catch_Floor_B", 203, true),
    Actor("HotMask_Box", 301, true), Actor("Gate_Platform", 302, true), Actor("Blocker_Wall", 401, true),
    Actor("Zone_Sensor_D", 402, false), Actor("Back_Target", 403, true),
];

pub(crate) struct Fixture { entities: HashMap<u64, Entity>, ids: HashMap<Entity, u64> }

impl Fixture {
    pub(crate) fn read(world: &mut World) -> Result<Self> {
        let mut query = world.query::<(Entity, &SceneName)>();
        let found: Vec<_> = query.iter(world).filter(|(_, name)| ACTORS.iter().any(|actor| actor.0 == name.0)).collect();
        require(found.len() == ACTORS.len(), || format!("expected {} named fixture actors, found {}", ACTORS.len(), found.len()))?;
        let mut entities = HashMap::new();
        for (entity, name) in found {
            let Actor(_, id, has_body) = ACTORS.into_iter().find(|actor| actor.0 == name.0).unwrap();
            require(scene_record_id(world, entity) == Some(id), || format!("{} stable scene record must be {id}", name.0))?;
            require(world.get::<RigidBody3D>(entity).is_some() == has_body && world.get::<Collider3D>(entity).is_some(), || format!("{} authored attachment mismatch", name.0))?;
            require(entities.insert(id, entity).is_none(), || format!("duplicate fixture id {id}"))?;
        }
        let ids = entities.iter().map(|(&id, &entity)| (entity, id)).collect();
        Ok(Self { entities, ids })
    }

    pub(crate) fn entity(&self, id: u64) -> Entity { self.entities[&id] }

    fn id(&self, entity: Entity) -> Result<u64> {
        self.ids.get(&entity).copied().ok_or_else(|| format!("unexpected physics entity {entity:?}"))
    }

    pub(crate) fn audit(&self, world: &World, detached_body: Option<u64>, detached_collider: Option<u64>, despawned: Option<u64>) -> Result<Value> {
        let engine = physics(world)?;
        let mut bodies = HashSet::new();
        let mut colliders = HashSet::new();
        let mut expected_bodies = 0;
        let mut expected_colliders = 0;
        for Actor(name, id, authored_body) in ACTORS {
            let live = despawned != Some(id);
            let expected_body = live && authored_body && detached_body != Some(id);
            let expected_collider = live && detached_collider != Some(id);
            let entity = self.entity(id);
            require(world.get_entity(entity).is_ok() == live, || format!("{name} lifecycle mapping mismatch"))?;
            let (body, collider) = (engine.body_handle(entity), engine.collider_handle(entity));
            require(body.is_some() == expected_body && collider.is_some() == expected_collider, || format!("{name} handle presence mismatch, body={body:?}, collider={collider:?}"))?;
            if expected_body { expected_bodies += 1; }
            if expected_collider { expected_colliders += 1; }
            if let Some(handle) = body { require(engine.rigid_body_set.get(handle).is_some() && bodies.insert(handle), || format!("{name} missing or duplicate body handle"))?; }
            if let Some(handle) = collider {
                let shape = engine.collider_set.get(handle).ok_or_else(|| format!("{name} missing collider handle"))?;
                require(colliders.insert(handle) && shape.parent() == body, || format!("{name} duplicate collider handle or incorrect rigid body parent"))?;
            }
        }
        let actual = (engine.rigid_body_set.len(), engine.collider_set.len());
        require(actual == (expected_bodies, expected_colliders), || format!("expected {expected_bodies} bodies / {expected_colliders} colliders, found {}/{}", actual.0, actual.1))?;
        Ok(json!({ "bodies": actual.0, "colliders": actual.1 }))
    }

    pub(crate) fn translation(&self, world: &World, id: u64) -> Result<[f32; 3]> {
        world.get::<LocalTransform>(self.entity(id)).map(|transform| transform.translation).ok_or_else(|| format!("F{} missing transform #{id}", frame(world)))
    }

    pub(crate) fn snapshot(&self, world: &World, counts: Value, events: &[Event]) -> Result<Value> {
        let mut actors = serde_json::Map::new();
        for Actor(_, id, _) in ACTORS {
            let entity = self.entity(id);
            if let Some(pose) = world.get::<LocalTransform>(entity) {
                require(pose.translation.iter().chain(&pose.rotation).all(|component| component.is_finite()), || format!("F{} non-finite pose for #{id}", frame(world)))?;
                actors.insert(id.to_string(), json!({ "position": pose.translation, "rotation": pose.rotation }));
            }
        }
        Ok(json!({ "schema": 1, "frame": frame(world), "fixed_dt": world.resource::<Time>().fixed_dt, "counts": counts,
            "actors": actors, "events": events.iter().map(Event::json).collect::<Vec<_>>() }))
    }

    pub(crate) fn ray(&self, world: &World, origin: Vec3, direction: Vec3, filter: QueryFilter3D, expected: u64, toi: f32) -> Result<Value> {
        let hit = physics(world)?.raycast_filtered(origin, direction, 10.0, true, filter)
            .ok_or_else(|| format!("F{} ray missed expected #{expected}", frame(world)))?;
        let id = hit.entity.map(|entity| self.id(entity)).transpose()?.ok_or("ray returned an unmapped handle")?;
        require(id == expected && (hit.toi - toi).abs() <= 0.01, || format!("F{} ray expected #{expected} TOI {toi:.2}, got #{id} TOI {:.4}", frame(world), hit.toi))?;
        let name = ACTORS.iter().find(|actor| actor.1 == id).ok_or("ray returned an unknown actor")?.0;
        Ok(json!({ "id": id, "name": name, "toi": hit.toi, "sensor": hit.is_sensor }))
    }

    pub(crate) fn rays_zero(&self, world: &World) -> Result<Value> {
        let exclude_entity = Some(self.entity(101));
        let solid = self.ray(world, Vec3::new(-6.0, 4.0, 0.0), Vec3::NEG_Y, QueryFilter3D { exclude_entity, ..Default::default() }, 103, 4.0)?;
        let sensor = self.ray(world, Vec3::new(-6.0, 4.0, 0.0), Vec3::NEG_Y, QueryFilter3D { exclude_entity, include_sensors: true, ..Default::default() }, 102, 1.6)?;
        require(solid["sensor"] == false && sensor["sensor"] == true, || "F0 ray hit missing solid/sensor identity".into())?;
        Ok(json!({ "drop_solid": solid, "drop_sensor": sensor, "track_d": self.track_d_ray(world, false)? }))
    }

    pub(crate) fn track_d_ray(&self, world: &World, blocker_removed: bool) -> Result<Value> {
        let (expected, toi) = if blocker_removed { (403, 6.6) } else { (401, 2.6) };
        let origin = Vec3::new(6.0, 1.0, 5.0);
        let recorded = self.ray(world, origin, Vec3::NEG_Z, QueryFilter3D { layer_mask: 1 << 6, ..Default::default() }, expected, toi)?;
        let legacy = physics(world)?.raycast(origin, Vec3::NEG_Z, 10.0).ok_or("legacy raycast missed track D")?;
        require(legacy.entity == Some(self.entity(expected)) && (legacy.toi - toi).abs() <= 0.01,
            || format!("legacy raycast diverged from filtered query at F{}", frame(world)))?;
        Ok(recorded)
    }

    pub(crate) fn events(&self, world: &World, step: u64) -> Result<Vec<Event>> {
        let buffer = world.get_resource::<PhysicsEvents3D>().ok_or("missing PhysicsEvents3D")?;
        buffer.ordered.iter().map(|event| Ok(match event {
            PhysicsEvent3D::Collision(event) => Event { step, stream: "collision", kind: event_kind(event.kind),
                first: self.id(event.entity_a)?, second: self.id(event.entity_b)?, contact: Some((event.point.to_array(), event.normal_a_to_b.to_array())) },
            PhysicsEvent3D::Trigger(event) => Event { step, stream: "trigger", kind: event_kind(event.kind),
                first: self.id(event.sensor)?, second: self.id(event.other)?, contact: None },
        })).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Event {
    pub step: u64,
    pub stream: &'static str,
    pub kind: &'static str,
    pub first: u64,
    pub second: u64,
    pub contact: Option<([f32; 3], [f32; 3])>,
}

impl Event {
    pub(crate) fn json(&self) -> Value { json!({ "step": self.step, "stream": self.stream, "kind": self.kind, "first": self.first, "second": self.second, "contact": self.contact }) }
    pub(crate) fn signature(&self) -> (&'static str, &'static str, u64, u64) { (self.stream, self.kind, self.first, self.second) }
}

fn event_kind(kind: PhysicsEventKind) -> &'static str {
    match kind { PhysicsEventKind::Enter => "enter", PhysicsEventKind::Exit => "exit" }
}

pub(crate) fn physics(world: &World) -> Result<&PhysicsWorld3D> { world.get_resource().ok_or_else(|| "missing PhysicsWorld3D".into()) }

pub(crate) fn frame(world: &World) -> u64 { world.resource::<Time>().frame_count }

pub(crate) fn require(ok: bool, message: impl FnOnce() -> String) -> Result {
    if ok { Ok(()) } else { Err(message()) }
}

pub(crate) fn write_json(path: &Path, value: &Value) -> Result {
    let data = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    fs::write(path, data).map_err(|error| format!("write {}: {error}", path.display()))
}

#[allow(dead_code)] // Used by me-editor verifiers; unused in me-player's #[path] include.
pub(crate) fn sha256(mut input: impl std::io::Read) -> Result<String> {
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut process = Command::new("powershell.exe");
        process.creation_flags(0x0800_0000).args(["-NoProfile", "-NonInteractive", "-Command",
            "$sha=[Security.Cryptography.SHA256]::Create(); try { [BitConverter]::ToString($sha.ComputeHash([Console]::OpenStandardInput())).Replace('-','') } finally { $sha.Dispose() }"]);
        process
    };
    #[cfg(not(windows))]
    let mut command = Command::new("sha256sum");
    let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    std::io::copy(&mut input, &mut process.stdin.take().ok_or("SHA-256 utility stdin missing")?).map_err(|e| e.to_string())?;
    let output = process.wait_with_output().map_err(|e| e.to_string())?;
    require(output.status.success(), || format!("SHA-256 utility error: {}", String::from_utf8_lossy(&output.stderr)))?;
    let digest = std::str::from_utf8(&output.stdout).map_err(|e| e.to_string())?.split_ascii_whitespace().next().ok_or("SHA-256 utility returned no digest")?;
    require(digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()), || "invalid SHA-256 output".into())?;
    Ok(digest.to_ascii_lowercase())
}

pub(crate) fn output_directory(path: &Path) -> Result<PathBuf> {
    output_directory_under(path, PROOF)
}

pub(crate) fn output_directory_under(path: &Path, proof: &str) -> Result<PathBuf> {
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let root = cwd.join(proof);
    let output = cwd.join(path);
    let relative = output.strip_prefix(&root).map_err(|_| format!("output must be within {proof}"))?;
    require(relative.components().all(|part| matches!(part, Component::Normal(_))), || "invalid proof directory".into())?;
    // Resolve each existing ancestor before creating its children, keeping all writes in the proof tree.
    let mut parent = cwd.canonicalize().map_err(|error| error.to_string())?;
    for part in Path::new(proof).components().chain(relative.components()) {
        let next = parent.join(part.as_os_str());
        match fs::symlink_metadata(&next) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                require(next.canonicalize().map_err(|error| error.to_string())? == next, || format!("redirected proof directory: {}", next.display()))?;
            }
            Ok(_) => return Err(format!("invalid proof directory: {}", next.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&next).map_err(|error| error.to_string())?,
            Err(error) => return Err(error.to_string()),
        }
        parent = next;
    }
    Ok(parent)
}
