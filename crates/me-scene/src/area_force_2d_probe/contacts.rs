use super::{AREA_ID, Recorder, TARGET_ID, Track, cases::{Case, near_xy}};
use crate::SceneAsset;
use me_base::Vec2;
use me_ecs::{LocalTransform, World};
use me_physics::{BodyKind, PhysicsWorld2D};

pub(super) const SOLID_FIXED_ID: u64 = 6;
pub(super) const SOLID_TARGET_ID: u64 = 7;

pub(super) fn add_pair(scene: &mut SceneAsset) -> Result<(), String> {
    let fixture = scene.entities.iter().find(|record| record.stable_id == TARGET_ID).ok_or("missing contact fixture target")?.clone();
    for (id, kind, x) in [(SOLID_FIXED_ID, BodyKind::Fixed, 0.0), (SOLID_TARGET_ID, BodyKind::Dynamic, -1.5)] {
        let mut record = fixture.clone();
        record.stable_id = id;
        record.sibling_index = id as u32;
        record.name = format!("Solid Contact {id}");
        record.translation = [x, 12.0, 0.0];
        record.layer = 8;
        record.sprite = None;
        let body = record.rigid_body_2d.as_mut().ok_or("missing contact fixture body")?;
        body.kind = kind;
        body.linear_velocity = [0.0; 2];
        record.collider_2d.as_mut().ok_or("missing contact fixture collider")?.collision_mask = 1 << record.layer;
        scene.entities.push(record);
    }
    Ok(())
}

pub(super) fn sync_poses(world: &mut World, recorder: &Recorder) -> Result<Option<&'static str>, String> {
    // Use the same horizontal pre-solve pose in every contact variant.
    let step = recorder.step;
    world.get_mut::<LocalTransform>(recorder.target).ok_or("missing Trigger target pose")?.translation = [step as f32 - 3.0, 0.0, 0.0];
    let [_, target] = recorder.solid_pair.ok_or("missing solid pair")?;
    let x = match step { 2..=4 => -0.45, 5 => -1.5, _ => return Ok(Some("sync-trigger-pose")) };
    world.get_mut::<LocalTransform>(target).ok_or("missing solid target pose")?.translation[0] = x;
    if !world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(target, Vec2::ZERO, 0.0, false) { return Err("missing solid target body".into()); }
    Ok(Some(if step == 5 { "sync-trigger-and-separate-solids" } else { "sync-trigger-and-overlap-solids" }))
}

pub(super) fn validate<'a>(track: impl Fn(Case) -> &'a Track) -> Result<(), String> {
    let baseline = track(Case::NoComponent);
    for case in [Case::NoComponent, Case::ComponentMask, Case::Disabled, Case::SensorMask, Case::TargetMask] {
        let masked = matches!(case, Case::SensorMask | Case::TargetMask);
        for (step, reference) in track(case).steps.iter().zip(&baseline.steps) {
            let i = step.fixed_step;
            // Trigger publication follows the solved pose, while AE2 samples before solving.
            let trigger = match (masked, i) { (false, 1) => Some("enter"), (false, 4) => Some("exit"), _ => None };
            let triggers_match = match (trigger, step.triggers.as_slice()) {
                (None, []) => true,
                (Some(kind), [event]) => event.kind == kind && event.sensor_id == AREA_ID && event.other_id == TARGET_ID && step.triggers == reference.triggers,
                _ => false,
            };
            if !triggers_match { return Err(format!("{} F{i}: expected Trigger {trigger:?} for ({AREA_ID}, {TARGET_ID}); got {:?}", case.name(), step.triggers)); }

            let collision = match i { 2 => Some(("enter", [-1.0, 0.0])), 5 => Some(("exit", [0.0; 2])), _ => None };
            let collisions_match = match (collision, step.collisions.as_slice(), reference.collisions.as_slice()) {
                (None, [], []) => true,
                (Some((kind, normal)), [event], [reference]) => event.kind == kind && event.entity_a_id == SOLID_FIXED_ID && event.entity_b_id == SOLID_TARGET_ID
                    && near_xy(event.normal_a_to_b, normal) && near_xy(event.normal_a_to_b, reference.normal_a_to_b),
                _ => false,
            };
            if !collisions_match || step.solid_contact != (2..=4).contains(&i) {
                return Err(format!("{} F{i}: expected Collision {collision:?} for ({SOLID_FIXED_ID}, {SOLID_TARGET_ID}); got {:?}, active={}", case.name(), step.collisions, step.solid_contact));
            }
        }
    }
    Ok(())
}
