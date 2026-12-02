//! Fixed-step evidence for the 3D joint fixture using the production Player session.

use crate::{args::Options, begin_player_session, canvas::PlayerCanvas, platformer_capture::write_json,
    presentation::{HEADLESS_FORMAT, Presentation}, write_png};
use me_app::{App, Time};
use me_base::{EulerRot, Quat};
use me_ecs::{Entity, LocalTransform, World, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_physics::{FixedJoint3D, HingeJoint3D, PhysicsEvent3D, PhysicsEvents3D, PhysicsWorld3D, RuntimeBodyBinding};
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::OsStr, path::Path};

type Result<T = ()> = std::result::Result<T, String>;
const OWNERS: [u64; 5] = [11, 22, 31, 41, 43];
const REQUIRED: [u64; 11] = [10, 11, 21, 22, 30, 31, 40, 41, 43, 44, 45];
const ANCHOR: u64 = 42;
const INVALIDATE_AFTER: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReplayCase { Main, BrokenRef, InvalidateF30, UpperLimit }

impl ReplayCase {
    pub(crate) fn parse(value: &OsStr) -> Result<Self> {
        match value.to_str() {
            Some("main") => Ok(Self::Main),
            Some("broken-ref") => Ok(Self::BrokenRef),
            Some("invalidate-f30") => Ok(Self::InvalidateF30),
            Some("upper-limit") => Ok(Self::UpperLimit),
            _ => Err(format!("unknown 3D joint replay case {value:?}; expected main, broken-ref, invalidate-f30 or upper-limit")),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::BrokenRef => "broken-ref",
            Self::InvalidateF30 => "invalidate-f30",
            Self::UpperLimit => "upper-limit",
        }
    }

    pub(crate) fn checkpoints(self) -> &'static [u32] {
        match self {
            Self::Main => &[0, 30, 60, 120],
            Self::BrokenRef | Self::UpperLimit => &[0, 60],
            Self::InvalidateF30 => &[0, INVALIDATE_AFTER, 31, 60, 90],
        }
    }
}

struct Fixture {
    entities: BTreeMap<u64, Entity>,
    ids: BTreeMap<Entity, u64>,
}

impl Fixture {
    fn new(world: &mut World, case: ReplayCase) -> Result<Self> {
        let mut entities = BTreeMap::new();
        let mut query = world.query::<(Entity, &LocalTransform)>();
        for (entity, _) in query.iter(world) {
            if let Some(id) = me_scene::scene_record_id(world, entity) && entities.insert(id, entity).is_some() {
                return Err(format!("duplicate stable entity ID {id} in 3D joint fixture"));
            }
        }
        for id in REQUIRED {
            if !entities.contains_key(&id) { return Err(format!("3D joint fixture is missing entity #{id}")); }
        }
        let fixed = |id| world.get::<FixedJoint3D>(entities[&id]).ok_or_else(|| format!("entity #{id} has no FixedJoint3D"));
        let hinge = |id| world.get::<HingeJoint3D>(entities[&id]).ok_or_else(|| format!("entity #{id} has no HingeJoint3D"));
        fixed(11)?;
        hinge(22)?;
        hinge(31)?;
        let drop = fixed(41)?;
        let orphan = hinge(43)?;
        let broken = case == ReplayCase::BrokenRef;
        let anchor = entities.get(&ANCHOR).copied();
        let binding = anchor.map_or(RuntimeBodyBinding::Missing(ANCHOR), |entity| RuntimeBodyBinding::Entity { entity, stable_id: ANCHOR });
        if drop.enabled == broken || anchor.is_none() != broken || orphan.connected_body != binding {
            return Err(format!("3D joint scene does not match {} fixture bindings for #41, #42 and #43", case.name()));
        }
        let ids = entities.iter().map(|(&id, &entity)| (entity, id)).collect();
        Ok(Self { entities, ids })
    }

    fn entity(&self, id: u64) -> Entity { self.entities[&id] }

    fn id(&self, world: &World, entity: Entity) -> Result<u64> {
        // Keep the loaded identity of deleted entities for collision/trigger Exit.
        self.ids.get(&entity).copied().or_else(|| me_scene::scene_record_id(world, entity))
            .ok_or_else(|| "3D joint event participant has no stable scene ID".into())
    }

    fn start_change(&self, world: &mut World, case: ReplayCase, operations: &mut Vec<Value>) -> Result {
        match case {
            ReplayCase::InvalidateF30 => {
                world.get_mut::<FixedJoint3D>(self.entity(41)).ok_or("missing crate joint #41")?.collide_connected = true;
                operations.push(json!({"before_f0": true, "op": "set_collide_connected", "id": 41, "value": true}));
            }
            ReplayCase::UpperLimit => {
                let mut joint = world.get_mut::<HingeJoint3D>(self.entity(31)).ok_or("missing arm joint #31")?;
                joint.use_motor = true;
                joint.motor.target_speed_deg = 120.0;
                operations.push(json!({"before_f0": true, "op": "set_hinge_motor", "id": 31, "speed_deg_s": 120.0}));
            }
            ReplayCase::Main | ReplayCase::BrokenRef => {}
        }
        Ok(())
    }

    fn invalidate(&self, world: &mut World, operations: &mut Vec<Value>) -> Result {
        let mut physics = world.resource_mut::<PhysicsWorld3D>();
        for id in [41, 43] {
            let handle = physics.body_handle(self.entity(id)).ok_or_else(|| format!("F30 crate #{id} has no body handle"))?;
            physics.rigid_body_set.get_mut(handle).ok_or_else(|| format!("F30 crate #{id} has a stale body handle"))?.sleep();
        }
        world.get_mut::<FixedJoint3D>(self.entity(41)).ok_or("F30 crate #41 has no fixed joint")?.enabled = false;
        if !world.despawn(self.entity(ANCHOR)) { return Err("F30 support #42 was already removed".into()); }
        operations.extend([
            json!({"after_step": INVALIDATE_AFTER, "op": "sleep_rigid_bodies", "ids": [41, 43]}),
            json!({"after_step": INVALIDATE_AFTER, "op": "disable_fixed_joint", "id": 41}),
            json!({"after_step": INVALIDATE_AFTER, "op": "despawn", "id": ANCHOR}),
        ]);
        Ok(())
    }

    fn append_events(&self, world: &World, frame: u32, ordered: &mut Vec<Value>) -> Result {
        let id = |entity| self.id(world, entity);
        for event in &world.resource::<PhysicsEvents3D>().ordered {
            let seq = ordered.len() + 1;
            let row = match event {
                PhysicsEvent3D::Collision(c) => json!({"seq": seq, "frame": frame, "event": "Collision3D", "kind": format!("{:?}", c.kind),
                    "a": id(c.entity_a)?, "b": id(c.entity_b)?, "point": c.point.to_array(), "normal_a_to_b": c.normal_a_to_b.to_array()}),
                PhysicsEvent3D::Trigger(t) => json!({"seq": seq, "frame": frame, "event": "Trigger3D", "kind": format!("{:?}", t.kind),
                    "sensor": id(t.sensor)?, "other": id(t.other)?}),
            };
            ordered.push(row);
        }
        Ok(())
    }

    fn sample(&self, world: &World, frame: u32, rotor_angle: f32) -> Result<Value> {
        let physics = world.resource::<PhysicsWorld3D>();
        let pose = |id| world.get::<LocalTransform>(self.entity(id)).ok_or_else(|| format!("F{frame} lost joint owner #{id}"));
        for id in OWNERS { pose(id)?; }
        let entities: BTreeMap<_, _> = REQUIRED.into_iter().chain([ANCHOR]).map(|id| {
            let entity = self.entities.get(&id).copied();
            let local = entity.and_then(|entity| world.get::<LocalTransform>(entity));
            let world_matrix = entity.and_then(|entity| world.get::<WorldTransform>(entity)).map(|transform| transform.matrix);
            let handle = entity.and_then(|entity| physics.body_handle(entity));
            let body = handle.and_then(|handle| physics.rigid_body_set.get(handle));
            let fixed = entity.and_then(|entity| world.get::<FixedJoint3D>(entity));
            let hinge = entity.and_then(|entity| world.get::<HingeJoint3D>(entity));
            let fixed_handle = entity.is_some_and(|entity| physics.fixed_joint_handle(entity).is_some());
            let hinge_handle = entity.is_some_and(|entity| physics.hinge_joint_handle(entity).is_some());
            let joint = fixed.map(|joint| json!({"kind": "Fixed", "enabled": joint.enabled, "binding": joint.connected_body}))
                .or_else(|| hinge.map(|joint| json!({"kind": "Hinge", "enabled": joint.enabled, "binding": joint.connected_body})));
            (id, json!({
                "present": local.is_some(), "local_pose": local.map(|pose| json!({
                    "translation": pose.translation, "rotation_xyzw": pose.rotation, "scale": pose.scale
                })), "world_matrix": world_matrix, "body_handle": handle.is_some(), "fixed_joint_handle": fixed_handle, "hinge_joint_handle": hinge_handle,
                "sleeping": body.map(|body| body.is_sleeping()), "linear_velocity": body.map(|body| body.linvel().to_array()), "joint": joint,
            }))
        }).collect();

        let (yaw, _, _) = Quat::from_array(pose(11)?.rotation).to_euler(EulerRot::YXZ);
        Ok(json!({"frame": frame, "joint_count": physics.joint_count(), "entities": entities,
            "11": pose(11)?.translation, "11_yaw": yaw.to_degrees(),
            "22": pose(22)?.translation, "22_angle": rotor_angle, "22_speed": physics.hinge_angular_speed_deg(self.entity(22)),
            "31": pose(31)?.translation, "31_angle": physics.hinge_angle_deg(self.entity(31)),
            "31_speed": physics.hinge_angular_speed_deg(self.entity(31)), "crate_y_m": [pose(41)?.translation[1], pose(43)?.translation[1]]}))
    }
}

pub(crate) fn run(app: &mut App, project: &Path, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, case: ReplayCase, report: &Path) -> Result {
    if legacy.is_some() { return Err("3D joint replay requires a .mscene.ron or .mscene.bin fixture".into()); }
    let fixture = Fixture::new(&mut app.world, case)?;
    let mut operations = Vec::new();
    fixture.start_change(&mut app.world, case, &mut operations)?;
    let gpu = options.capture.as_ref().map(|_| GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| err.to_string())).transpose()?;
    let texture_limit = gpu.as_ref().map_or(options.width.max(options.height), |gpu| gpu.device.limits().max_texture_dimension_2d);
    let [width, height] = [options.width, options.height];
    let canvas = PlayerCanvas::new(app, width, height, 1.0, texture_limit)?;
    begin_player_session(app, project, script_entry)?;
    let mut presentation = gpu.as_ref().map(|gpu| Presentation::new(app, gpu.clone(), HEADLESS_FORMAT, project, None)).transpose()?;
    me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
    canvas.refresh(app);

    let fixed_dt = app.world.resource::<Time>().fixed_step_seconds();
    let mut samples = Vec::new();
    let mut events = Vec::new();
    let rotor = fixture.entity(22);
    let mut previous = app.world.resource::<PhysicsWorld3D>().hinge_angle_deg(rotor).ok_or("F0 motor hinge handle is missing")?;
    let mut angle = 0.0;
    for frame in 0..=options.frames {
        if frame != 0 {
            if !canvas.tick_fixed(app) || app.world.resource::<Time>().fixed_steps_this_frame != 1 {
                return Err(format!("Player did not advance exactly one fixed step at F{frame}"));
            }
            let next = app.world.resource::<PhysicsWorld3D>().hinge_angle_deg(rotor)
                .ok_or_else(|| format!("F{frame} motor hinge handle is missing"))?;
            angle += (next - previous + 180.0).rem_euclid(360.0) - 180.0;
            previous = next;
        }
        fixture.append_events(&app.world, frame, &mut events)?;
        if case.checkpoints().contains(&frame) { samples.push(fixture.sample(&app.world, frame, angle)?); }
        if case == ReplayCase::InvalidateF30 && frame == INVALIDATE_AFTER && frame < options.frames {
            fixture.invalidate(&mut app.world, &mut operations)?;
        }
    }

    let mut evidence = json!({"schema_version": 1, "host": "player", "case": case.name(), "scene": options.scene,
        "fixed_dt_seconds": fixed_dt, "fixed_steps": options.frames, "samples": samples, "operations": operations, "ordered_events": events});
    if let (Some(gpu), Some(renderer), Some(path)) = (&gpu, &mut presentation, &options.capture) {
        let (rgba, _) = renderer.capture(app, gpu, width, height)?;
        write_png(path, &rgba, width, height)?;
        let adapter = gpu.adapter.get_info();
        evidence["render"] = json!({"frame": options.frames, "size": [width, height], "backend": format!("{:?}", adapter.backend), "adapter": adapter.name});
    }
    write_json(report, &evidence)?;
    println!("3D joint Player {} F{}: {} checkpoints, {} ordered events -> {}", case.name(), options.frames, samples.len(), events.len(), report.display());
    Ok(())
}
