use super::*;
use me_base::{Mat4, Vec3};
use me_ecs::{Resource, WorldTransform};
use me_physics::{PhysicsEventKind, PhysicsEvents2D, PhysicsRayHit2D, QueryFilter2D, sample_physics_2d};
use me_render::CameraFollowRuntimeState2D;

const PROJECT_BYTES: &[u8] = include_bytes!("../../../../assets/rigidbody-2d-interpolation/meproject.ron");
const SCENE_BYTES: &[u8] = include_bytes!("../../../../assets/rigidbody-2d-interpolation/assets/scenes/Main.mscene.ron");
const SCENE_META: &[u8] = include_bytes!("../../../../assets/rigidbody-2d-interpolation/assets/scenes/Main.mscene.ron.meta");
const SPRITE_BYTES: &[u8] = include_bytes!("../../../../assets/rigidbody-2d-interpolation/assets/Textures/Heading.png");
const SPRITE_META: &[u8] = include_bytes!("../../../../assets/rigidbody-2d-interpolation/assets/Textures/Heading.png.meta");

#[derive(PartialEq, Serialize, Deserialize)]
pub(super) struct Fixture {
    files_blake3: std::collections::BTreeMap<String, String>,
    schedule_blake3: String,
    step_seconds: f32,
    max_fixed_steps: u32,
    output_size: [u32; 2],
}

#[derive(Serialize, Deserialize)]
pub(super) struct Report {
    version: u32,
    host: String,
    pub(super) fixture: Fixture,
    pub(super) half_turn_degrees: Option<f32>,
    pub(super) failure: Option<String>,
    pub(super) runs: Vec<CaseTrace>,
}

impl Report {
    pub(super) fn new(host: &str) -> Self {
        let files_blake3 = [("meproject.ron", PROJECT_BYTES), (FIXTURE_SCENE, SCENE_BYTES), ("assets/scenes/Main.mscene.ron.meta", SCENE_META),
            ("assets/Textures/Heading.png", SPRITE_BYTES), ("assets/Textures/Heading.png.meta", SPRITE_META)].into_iter()
            .map(|(path, data)| (path.to_owned(), blake3::hash(data).to_hex().to_string())).collect();
        let schedule_blake3 = blake3::hash(include_bytes!("cases.rs")).to_hex().to_string();
        Self { version: 1, host: host.into(), fixture: Fixture { files_blake3, schedule_blake3, step_seconds: STEP_SECONDS, max_fixed_steps: MAX_FIXED_STEPS, output_size: OUTPUT_SIZE },
            half_turn_degrees: None, failure: None, runs: Vec::new() }
    }

    pub(super) fn check_rates(&self) -> Result<(), String> {
        let baseline = self.runs.iter().find(|run| run.case == Case::Capped && run.mode == Mode::None).ok_or("Missing RI-02 baseline")?;
        let reference: Vec<_> = baseline.frames.iter().flat_map(|frame| &frame.steps).collect();
        for run in &self.runs {
            if matches!(run.case, Case::Hz128 | Case::Hz64 | Case::Hz32 | Case::Jitter | Case::Capped | Case::BufferedEvents) {
                for step in run.frames.iter().flat_map(|frame| &frame.steps) {
                    let expected = reference.iter().find(|item| item.number == step.number).ok_or("Missing baseline physics step")?;
                    check_same_step(expected, step).map_err(|error| format!("{} {:?} {:?}: {error}", run.case.id(), run.case, run.mode))?;
                }
            } else if run.mode == Mode::Interpolate {
                let none = self.runs.iter().find(|item| item.case == run.case && item.mode == Mode::None).ok_or("Missing mode baseline")?;
                if none.frames.len() != run.frames.len() { return Err(format!("Frame count changed with mode in {:?}", run.case)); }
                for (a, b) in none.frames.iter().zip(&run.frames) {
                    if a.steps.len() != b.steps.len() { return Err(format!("Step count changed with mode in {:?}", run.case)); }
                    for (a, b) in a.steps.iter().zip(&b.steps) { check_same_step(a, b)?; }
                }
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct CaseTrace {
    pub(super) mode: Mode,
    pub(super) case: Case,
    pub(super) frames: Vec<Frame>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Frame {
    pub(super) display_frame: u64,
    pub(super) dt: f32,
    pub(super) elapsed_in_steps: f64,
    pub(super) fixed_step: u64,
    pub(super) accumulator: f64,
    pub(super) alpha: f64,
    pub(super) time_alpha: f64,
    pub(super) substeps: u32,
    pub(super) steps: Vec<Step>,
    pub(super) published_events: Vec<Event>,
    pub(super) authority: Body,
    pub(super) actor_world: [f32; 3],
    pub(super) actor_display: [f32; 3],
    pub(super) child_body: Body,
    pub(super) child_display: [f32; 3],
    pub(super) marker_world: [f32; 3],
    pub(super) marker_display: [f32; 3],
    pub(super) affine_world: [f32; 16],
    pub(super) affine_display: [f32; 16],
    pub(super) actor_world_matrix: [f32; 16],
    pub(super) affine_local_chain: [f32; 16],
    pub(super) display_ray: Option<Ray>,
    pub(super) authority_ray: Option<Ray>,
    pub(super) old_ray: Option<Ray>,
    pub(super) destination_ray: Option<Ray>,
    pub(super) camera_authority: [f64; 2],
    pub(super) camera_display: [f32; 2],
    pub(super) camera_world: [f32; 2],
    pub(super) camera_projection: [f32; 16],
    pub(super) pixel_center: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Step {
    pub(super) number: u64,
    pub(super) actor: Body,
    pub(super) child: Body,
    pub(super) ball: Body,
    pub(super) ray: Option<Ray>,
    pub(super) events: Vec<Event>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Body {
    pub(super) pose: [f32; 3],
    pub(super) previous: [f32; 3],
    pub(super) current: [f32; 3],
    pub(super) velocity: [f32; 2],
    pub(super) angular_velocity: f32,
    pub(super) sleeping: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Ray {
    pub(super) entity: u64,
    pub(super) toi: f32,
    pub(super) point: [f32; 2],
    pub(super) normal: [f32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Kind { TriggerEnter, TriggerExit, ContactEnter, ContactExit }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Event {
    pub(super) kind: Kind,
    pub(super) from: u64,
    pub(super) to: u64,
    point: Option<[f32; 2]>,
    normal: Option<[f32; 2]>,
}

impl Event {
    pub(super) fn key(&self) -> (Kind, u64, u64) { (self.kind, self.from, self.to) }
}

#[derive(Resource)]
pub(super) struct Recorder {
    ids: Ids,
    number: u64,
    pending: Vec<Step>,
    error: Option<String>,
}

impl Recorder {
    pub(super) fn new(ids: Ids) -> Self { Self { ids, number: 0, pending: Vec::new(), error: None } }
}

/// Submit the independent world's target through the normal kinematic transform input.
pub(super) fn set_child_world_target(world: &mut World) {
    let recorder = world.resource::<Recorder>();
    let ids = recorder.ids;
    let x = (recorder.number + 1) as f32 * 4.0;
    let Some(parent) = world.get::<LocalTransform>(ids.entity(ACTOR)).copied() else { return; };
    let goal = parent.to_affine().inverse().transform_point3(Vec3::new(x, 5.0, 1.0));
    if let Some(mut child) = world.get_mut::<LocalTransform>(ids.entity(CHILD_BODY)) {
        child.translation = goal.to_array();
        child.rotation = parent.rotation_quat().inverse().to_array();
    }
}

pub(super) fn record_step(world: &mut World) {
    let ids = world.resource::<Recorder>().ids;
    let step = read_step(world, ids);
    let mut buffer = world.resource_mut::<Recorder>();
    match step {
        Ok(step) => { buffer.number = step.number; buffer.pending.push(step); }
        Err(error) => buffer.error = Some(error),
    }
}

fn pose(xy: Vec2, radians: f32) -> [f32; 3] { [xy.x, xy.y, radians.to_degrees()] }

fn matrix_pose(model: Mat4) -> [f32; 3] { pose(model.w_axis.truncate().truncate(), model.x_axis.y.atan2(model.x_axis.x)) }

fn read_step(world: &World, ids: Ids) -> Result<Step, String> {
    let entities = [ACTOR, CHILD_BODY, BALL].map(|id| ids.entity(id));
    let sample = sample_physics_2d(world, &[], &[], &entities);
    let physics = world.resource::<PhysicsWorld2D>();
    let body = |index: usize| {
        let entity = entities[index];
        let sample = sample.bodies[index].ok_or_else(|| format!("Missing Rapier body {entity:?}"))?;
        let pair = physics.display_sample(entity).ok_or_else(|| format!("Missing committed samples for {entity:?}"))?;
        Ok::<_, String>(Body { pose: pose(sample.position, sample.angle), previous: pose(pair.previous.position, pair.previous.angle),
            current: pose(pair.current.position, pair.current.angle), velocity: sample.linear_velocity.to_array(),
            angular_velocity: sample.angular_velocity, sleeping: physics.body_is_sleeping(entity) })
    };
    let actor = body(0)?;
    let ray = raycast(physics, ids, [actor.pose[0], actor.pose[1]])?;
    Ok(Step { number: sample.fixed_step, actor, child: body(1)?, ball: body(2)?, ray, events: Vec::new() })
}

fn raycast(physics: &PhysicsWorld2D, ids: Ids, [x, y]: [f32; 2]) -> Result<Option<Ray>, String> {
    let hit = physics.raycast(Vec2::new(x, y + 2.0), Vec2::NEG_Y, 4.0, false, QueryFilter2D { layer_mask: 1, ..Default::default() });
    hit.map(|PhysicsRayHit2D { entity, toi, point, normal, .. }| Ok(Ray { entity: ids.stable(entity)?, toi, point: point.to_array(), normal: normal.to_array() })).transpose()
}

fn events(events: PhysicsEvents2D, ids: Ids) -> Result<Vec<Event>, String> {
    let mut result = Vec::new();
    for event in events.collisions {
        let kind = if event.kind == PhysicsEventKind::Enter { Kind::ContactEnter } else { Kind::ContactExit };
        result.push(Event { kind, from: ids.stable(event.entity_a)?, to: ids.stable(event.entity_b)?, point: Some(event.point.to_array()), normal: Some(event.normal_a_to_b.to_array()) });
    }
    for event in events.triggers {
        let kind = if event.kind == PhysicsEventKind::Enter { Kind::TriggerEnter } else { Kind::TriggerExit };
        result.push(Event { kind, from: ids.stable(event.sensor)?, to: ids.stable(event.other)?, point: None, normal: None });
    }
    Ok(result)
}

pub(super) fn read_frame(world: &mut World, ids: Ids, scene: &ExtractedScene) -> Result<Frame, String> {
    let mut recorder = world.resource_mut::<Recorder>();
    if let Some(error) = recorder.error.take() { return Err(error); }
    let mut steps = std::mem::take(&mut recorder.pending);
    let captured = world.resource_mut::<PhysicsWorld2D>().take_step_events();
    let time = *world.resource::<Time>();
    let alpha = world.get_resource::<me_ecs::transform::RuntimeDisplayTransforms>().ok_or("Missing runtime display transform resource")?.alpha();
    if steps.len() != captured.len() || steps.len() != time.fixed_steps_this_frame as usize {
        return Err(format!("Expected {} fixed records, got {} pose/ray records and {} event records", time.fixed_steps_this_frame, steps.len(), captured.len()));
    }
    for (step, raw) in steps.iter_mut().zip(captured) {
        if step.number != raw.step { return Err(format!("Pose/event step mismatch: {} != {}", step.number, raw.step)); }
        step.events = events(raw.events, ids)?;
    }
    let last = read_step(world, ids)?;
    let physics = world.resource::<PhysicsWorld2D>();
    let authority = last.actor;
    let sprite = |id| scene.sprites.iter().find(|sprite| sprite.entity == ids.entity(id) && !sprite.missing_texture)
        .map(|sprite| sprite.model).ok_or_else(|| format!("Actual render input lacks usable Sprite for stable ID {id}"));
    let ecs = |id| world.get::<WorldTransform>(ids.entity(id)).map(|world| world.to_mat4()).ok_or_else(|| format!("Missing WorldTransform for {id}"));
    let local = |id| world.get::<LocalTransform>(ids.entity(id)).map(|local| local.to_affine()).ok_or_else(|| format!("Missing LocalTransform for {id}"));
    let actor_display = matrix_pose(sprite(ACTOR)?);
    let camera = ids.entity(CAMERA);
    if scene.active_camera != Some(camera) { return Err("Presentation did not select the fixture camera".into()); }
    let camera_authority = world.get::<CameraFollowRuntimeState2D>(camera).ok_or("Missing authoritative follow center")?.continuous_center_xy;
    let pixel_center = scene.pixel_perfect_world_frame(4096).map(|[a, _, c, _]| ((a + c) * 0.5).truncate().to_array());
    Ok(Frame {
        display_frame: time.frame_count.checked_sub(1).ok_or("Missing display tick")?, dt: time.delta_seconds, elapsed_in_steps: time.elapsed_seconds / f64::from(STEP_SECONDS),
        fixed_step: last.number, accumulator: time.fixed_accumulator, alpha: f64::from(alpha),
        time_alpha: (time.fixed_accumulator / f64::from(time.fixed_dt.max(1e-4))).clamp(0.0, 1.0),
        substeps: time.fixed_steps_this_frame, steps, published_events: events(world.resource::<PhysicsEvents2D>().clone(), ids)?,
        authority, actor_world: matrix_pose(ecs(ACTOR)?), actor_display,
        child_body: last.child, child_display: matrix_pose(sprite(CHILD_BODY)?), marker_world: ecs(MARKER)?.w_axis.truncate().to_array(),
        marker_display: sprite(MARKER)?.w_axis.truncate().to_array(), affine_world: ecs(AFFINE_MARKER)?.to_cols_array(),
        affine_display: sprite(AFFINE_MARKER)?.to_cols_array(), actor_world_matrix: ecs(ACTOR)?.to_cols_array(),
        affine_local_chain: Mat4::from(local(MIRROR)? * local(AFFINE_MARKER)?).to_cols_array(),
        display_ray: raycast(physics, ids, [actor_display[0], actor_display[1]])?, authority_ray: last.ray,
        old_ray: raycast(physics, ids, [4.0, 2.0])?, destination_ray: raycast(physics, ids, [40.0, 20.0])?,
        camera_authority, camera_display: scene.camera.position.truncate().to_array(), camera_world: ecs(CAMERA)?.w_axis.truncate().truncate().to_array(),
        camera_projection: scene.camera.proj.to_cols_array(), pixel_center,
    })
}

pub(super) fn check_same_step(a: &Step, b: &Step) -> Result<(), String> {
    let context = || format!("Authority differs at S{} versus S{}", a.number, b.number);
    if a.number != b.number || !a.events.iter().map(Event::key).eq(b.events.iter().map(Event::key)) { return Err(format!("{}: event kind, entity or direction", context())); }
    for (x, y) in [(&a.actor, &b.actor), (&a.child, &b.child), (&a.ball, &b.ball)] {
        if !cases::same_pose(x.pose, y.pose) || x.sleeping != y.sleeping || !cases::same_values(x.velocity, y.velocity) || (x.angular_velocity - y.angular_velocity).abs() > 1e-4 {
            return Err(format!("{}: Rapier pose, motion or sleep", context()));
        }
    }
    match (&a.ray, &b.ray) {
        (None, None) => Ok(()),
        (Some(a), Some(b)) if a.entity == b.entity && (a.toi - b.toi).abs() <= 1e-4 && cases::same_values(a.point, b.point) && cases::same_values(a.normal, b.normal) => Ok(()),
        _ => Err(format!("{}: query result", context())),
    }
}
