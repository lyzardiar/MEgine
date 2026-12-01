use me_app::Time;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{Collider3D, PhysicsEventKind, PhysicsEvents3D, PhysicsWorld3D, QueryFilter3D, RigidBody3D};
use me_scene::{SceneName, scene_record_id};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, fs, path::{Component, Path, PathBuf}};

pub(crate) type Result<T = ()> = std::result::Result<T, String>;
pub(crate) const PACK: &str = "assets/physics-3d-events-layers";
pub(crate) const SCENE: &str = "assets/physics-3d-events-layers/scenes/Main.mscene.ron";
pub(crate) const SIDE: &str = "assets/physics-3d-events-layers/scenes/Main.mscene.ron.meta";
pub(crate) const PROOF: &str = "tmp/docs-artifacts/testing-batches/physics-3d-events-layers";
pub(crate) const DIMENSIONS: [u32; 2] = [1280, 720];
pub(crate) const FRAMES: [u64; 3] = [0, 30, 60];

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
        let hit_entity: Option<Entity> = hit.entity.into();
        let id = hit_entity.map(|entity| self.id(entity)).transpose()?.ok_or("ray returned an unmapped handle")?;
        require(id == expected && (hit.toi - toi).abs() <= 0.01, || format!("F{} ray expected #{expected} TOI {toi:.2}, got #{id} TOI {:.4}", frame(world), hit.toi))?;
        Ok(json!({ "id": id, "toi": hit.toi, "sensor": hit.is_sensor }))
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
        let entity: Option<Entity> = legacy.entity.into();
        require(entity == Some(self.entity(expected)) && (legacy.toi - toi).abs() <= 0.01,
            || format!("legacy raycast diverged from filtered query at F{}", frame(world)))?;
        Ok(recorded)
    }

    pub(crate) fn events(&self, world: &World, step: u64) -> Result<Vec<Event>> {
        let buffer = world.get_resource::<PhysicsEvents3D>().ok_or("missing PhysicsEvents3D")?;
        let collisions = buffer.collisions.iter().map(|event| Ok(Event { step, stream: "collision", kind: event_kind(event.kind),
            first: self.id(event.entity_a)?, second: self.id(event.entity_b)?, contact: Some((event.point.to_array(), event.normal_a_to_b.to_array())) }));
        let triggers = buffer.triggers.iter().map(|event| Ok(Event { step, stream: "trigger", kind: event_kind(event.kind),
            first: self.id(event.sensor)?, second: self.id(event.other)?, contact: None }));
        collisions.chain(triggers).collect()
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

pub(crate) fn output_directory(path: &Path) -> Result<PathBuf> {
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let root = cwd.join(PROOF);
    let output = cwd.join(path);
    let relative = output.strip_prefix(&root).map_err(|_| format!("output must be within {PROOF}"))?;
    require(relative.components().all(|part| matches!(part, Component::Normal(_))), || "invalid proof directory".into())?;
    // Resolve each existing ancestor before creating its children, keeping all writes in the proof tree.
    let mut parent = cwd.canonicalize().map_err(|error| error.to_string())?;
    for part in Path::new(PROOF).components().chain(relative.components()) {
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
