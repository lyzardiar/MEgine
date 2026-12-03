//! RI-07 uses the same state controls as the Editor toolbar and keyboard.

use super::{ACTOR_ID, EditorHost, Mode, STEP, probe};
use me_app::Time;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneRecordId, WorldTransform};
use me_physics::{PhysicsWorld2D, QueryFilter2D, RigidBody2D, RigidBodyInterpolation2D, sample_physics_2d};
use me_render::ExtractedScene;
use me_scene::{SceneName, TransactionLog, scene_record_id};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn run(host: &mut EditorHost, output: &Path) -> Result<(), String> {
    let mut rows = Vec::new();
    let result = replay(host, output, &mut rows);
    let report = json!({"case": "RI-07", "host": "editor", "frames": rows, "passed": result.is_ok(), "error": result.as_ref().err()});
    fs::write(output.join("editor-ri07.json"), serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    result
}

fn replay(host: &mut EditorHost, output: &Path, rows: &mut Vec<Value>) -> Result<(), String> {
    host.open(Mode::Interpolate)?;
    let actor = actor(host)?;
    host.state.select_entity(Some(actor), &host.app);
    host.state.edit_selected_transform(&mut host.app, |transform| transform.scale[2] = 2.0, "RI-07 edit scale");
    host.state.edit_selected_transform(&mut host.app, |transform| transform.scale[2] = 3.0, "RI-07 second edit scale");
    host.state.undo(&mut host.app).ok_or("RI-07 failed to create redo history")?;
    let edit = edit_state(host, actor)?;
    require(edit.1 == [1, 1] && edit.2 && edit.3 == Some(actor), "expected a dirty edit with Undo, Redo and Actor selected")?;
    host.start()?;
    probe::configure_fixture_solver(&mut host.app.world)?;
    host.app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    let frame = sample(host, rows, "play-f0", actor, None)?;
    frame.expect([0.0, 0.0, 170.0], [3.0, -2.0], &[])?;
    host.app.tick(2.5 * STEP);
    let paused = sample(host, rows, "running-2.5H", actor, None)?;
    paused.expect([3.0, 1.5, -160.0], [6.0, -0.5], &[1, 2])?;

    host.state.toggle_audio_pause(&mut host.app);
    require(host.state.is_paused, "Pause did not enter the paused state")?;
    for label in ["pause", "pause-refresh"] {
        let refresh = sample(host, rows, label, actor, None)?;
        refresh.expect(paused.draw, paused.camera, &[])?;
        require(refresh.frame == paused.frame && refresh.authority == paused.authority, "paused refresh advanced simulation")?;
    }
    host.state.step_play_frame(&mut host.app);
    require(host.state.is_paused && host.state.play_step_count == 1, "Step did not leave a single paused frame")?;
    let step = sample(host, rows, "step", actor, Some(&output.join("editor-game-ri07-step.png")))?;
    step.expect([6.0, 3.0, -130.0], [9.0, 1.0], &[3])?;
    require(step.authority.is_some_and(|pose| pose_close(pose, step.draw)), "Step did not display its committed Rapier pose")?;
    let refresh = sample(host, rows, "step-refresh", actor, None)?;
    refresh.expect(step.draw, step.camera, &[])?;
    require(refresh.frame == step.frame && refresh.authority == step.authority, "Step refresh advanced simulation")?;

    host.state.toggle_audio_pause(&mut host.app);
    require(!host.state.is_paused, "Resume did not leave the paused state")?;
    host.app.tick(STEP / 2.0);
    let resume = sample(host, rows, "resume-half-step", actor, None)?;
    require(pose_close(resume.draw, step.draw) && xy_close(resume.camera, step.camera), "Resume half-step moved away from the Step pose")?;
    require(resume.frame == step.frame + 1 && matches!(resume.steps.as_slice(), [] | [4]), "Resume did not advance one display frame")?;

    host.app.world.get_mut::<RigidBody2D>(actor).ok_or("RI-07 lost Actor body")?.interpolation = RigidBodyInterpolation2D::None;
    host.state.select_entity(None, &host.app);
    host.stop();
    require(!host.state.is_playing && !host.state.is_paused, "Stop did not return to Edit")?;
    let restored = self::actor(host)?;
    let state = edit_state(host, restored)?;
    rows.push(json!({"checkpoint": "stop-edit-state", "mode": format!("{:?}", state.0), "history": state.1,
        "dirty": state.2, "selected_id": state.3.and_then(|id| scene_record_id(&host.app.world, id)),
        "local": {"translation": state.4.translation, "rotation": state.4.rotation, "scale": state.4.scale}}));
    require(state.0 == edit.0 && state.1 == edit.1 && state.2 == edit.2 && state.3 == Some(restored) && state.4 == edit.4,
        "Stop did not restore the mode, transform, dirty state, history and selection")?;
    let stop = sample(host, rows, "stop", restored, None)?;
    stop.expect([0.0, 0.0, 170.0], [3.0, -2.0], &[])?;
    require(stop.alpha.is_none(), "Stop retained the runtime display resource")?;

    host.start()?;
    probe::configure_fixture_solver(&mut host.app.world)?;
    host.app.world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    sample(host, rows, "replay-f0", restored, None)?.expect([0.0, 0.0, 170.0], [3.0, -2.0], &[])?;
    host.app.tick(1.5 * STEP);
    sample(host, rows, "replay-1.5H", restored, None)?.expect([1.0, 0.5, -180.0], [4.0, -1.5], &[1])?;
    binding_breaks(host, rows, restored)
}

fn binding_breaks(host: &mut EditorHost, rows: &mut Vec<Value>, actor: Entity) -> Result<(), String> {
    host.app.world.get_mut::<RigidBody2D>(actor).ok_or("RI-07 lost Actor body")?.enabled = false;
    host.app.tick(STEP / 2.0);
    let disabled = sample(host, rows, "body-disabled", actor, None)?;
    require(disabled.authority.is_none(), "disabled body retained its Rapier sample")?;

    host.app.world.get_mut::<RigidBody2D>(actor).ok_or("RI-07 lost Actor body")?.enabled = true;
    host.app.tick(STEP);
    let enabled = sample(host, rows, "body-reenabled", actor, None)?;
    require(enabled.authority.is_some_and(|pose| pose_close(pose, enabled.draw)), "reactivated body reused its previous display history")?;

    let parent = host.app.world.spawn((SceneName("RI-07 parent".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let revision = host.app.world.resource::<PhysicsWorld2D>().display_sample(actor).ok_or("missing reactivated body sample")?.revision;
    host.state.reparent_entity(actor, Some(parent), &mut host.app);
    require(host.app.world.get::<me_ecs::ParentEntity>(actor).is_some_and(|value| value.0 == parent), "RI-07 failed to reparent Actor")?;
    host.app.tick(STEP);
    let reparented = sample(host, rows, "body-reparented", actor, None)?;
    let pose = host.app.world.resource::<PhysicsWorld2D>().display_sample(actor).ok_or("missing reparented body sample")?;
    require(pose.revision != revision && reparented.authority.is_some_and(|pose| pose_close(pose, reparented.draw)),
        "reparented body reused its previous display history")
}

type EditState = (RigidBodyInterpolation2D, [usize; 2], bool, Option<Entity>, LocalTransform);

fn edit_state(host: &EditorHost, actor: Entity) -> Result<EditState, String> {
    let body = host.app.world.get::<RigidBody2D>(actor).ok_or("RI-07 missing Actor body")?;
    let local = host.app.world.get::<LocalTransform>(actor).ok_or("RI-07 missing Actor transform")?;
    let log = host.app.world.resource::<TransactionLog>();
    Ok((body.interpolation, [log.undo_len(), log.redo_len()], host.state.scene_dirty, host.state.selected, *local))
}

fn actor(host: &mut EditorHost) -> Result<Entity, String> {
    let world = &mut host.app.world;
    world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, id)| (id.0 == ACTOR_ID).then_some(entity))
        .ok_or_else(|| "RI-07 fixture missing Actor".into())
}

struct Frame { draw: [f32; 3], authority: Option<[f32; 3]>, camera: [f32; 2], alpha: Option<f32>, frame: u64, steps: Vec<u64> }

impl Frame {
    fn expect(&self, draw: [f32; 3], camera: [f32; 2], steps: &[u64]) -> Result<(), String> {
        require(pose_close(self.draw, draw) && xy_close(self.camera, camera) && self.steps == steps,
            format!("expected draw {draw:?}, camera {camera:?}, steps {steps:?}; got {:?}, {:?}, {:?}", self.draw, self.camera, self.steps))
    }
}

fn sample(host: &mut EditorHost, rows: &mut Vec<Value>, label: &str, actor: Entity, png: Option<&Path>) -> Result<Frame, String> {
    let (scene, width, height) = host.prepare()?;
    if let Some(path) = png { host.capture(&scene, width, height, path)?; }
    let draw = draw_pose(&scene, actor)?;
    let world = &mut host.app.world;
    let steps = world.resource_mut::<PhysicsWorld2D>().take_step_events();
    let physics = world.resource::<PhysicsWorld2D>();
    let committed = sample_physics_2d(world, &[], &[], &[actor]);
    let authority = committed.bodies[0].map(|body| [body.position.x, body.position.y, body.angle.to_degrees()]);
    let ray = authority.and_then(|[x, y, _]| physics.raycast(Vec2::new(x, y + 2.0), -Vec2::Y, 4.0, true, QueryFilter2D { layer_mask: 1, ..Default::default() }));
    let camera = [scene.camera.position.x, scene.camera.position.y];
    let time = world.resource::<Time>();
    let alpha = world.get_resource::<me_ecs::transform::RuntimeDisplayTransforms>().map(|display| display.alpha());
    let id = |entity| scene_record_id(world, entity);
    let events: Vec<_> = steps.iter().map(|step| json!({"step": step.step,
        "triggers": step.events.triggers.iter().map(|event| json!({"kind": format!("{:?}", event.kind), "sensor": id(event.sensor), "other": id(event.other)})).collect::<Vec<_>>(),
        "collisions": step.events.collisions.iter().map(|event| json!({"kind": format!("{:?}", event.kind), "a": id(event.entity_a), "b": id(event.entity_b),
            "normal_a_to_b": event.normal_a_to_b.to_array()})).collect::<Vec<_>>() })).collect();
    rows.push(json!({"checkpoint": label, "frame": time.frame_count, "elapsed": time.elapsed_seconds, "fixed_step": committed.fixed_step,
        "alpha": alpha, "draw": draw, "rapier": authority,
        "camera": camera, "authority_camera": scene.active_camera.and_then(|e| world.get::<WorldTransform>(e)).map(|transform| transform.translation().to_array()),
        "ray": ray.map(|hit| json!({"entity": id(hit.entity), "toi": hit.toi, "point": hit.point.to_array(), "normal": hit.normal.to_array()})), "steps": events}));
    Ok(Frame { draw, authority, camera, alpha, frame: time.frame_count, steps: steps.into_iter().map(|step| step.step).collect() })
}

fn draw_pose(scene: &ExtractedScene, actor: Entity) -> Result<[f32; 3], String> {
    let draw = scene.sprites.iter().find(|draw| draw.entity == actor).ok_or("RI-07 Actor missing from Game extraction")?;
    Ok([draw.model.w_axis.x, draw.model.w_axis.y, draw.model.x_axis.y.atan2(draw.model.x_axis.x).to_degrees()])
}

fn xy_close(actual: [f32; 2], expected: [f32; 2]) -> bool {
    actual.into_iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() <= 1e-4)
}

fn pose_close([x, y, angle]: [f32; 3], [tx, ty, target]: [f32; 3]) -> bool {
    xy_close([x, y], [tx, ty]) && ((angle - target + 180.0).rem_euclid(360.0) - 180.0).abs() <= 0.01
}

fn require(condition: bool, cause: impl Into<String>) -> Result<(), String> {
    if condition { Ok(()) } else { Err(format!("RI-07 {}", cause.into())) }
}
