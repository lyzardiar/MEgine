use super::{AREA_ID, REPLACEMENT_ID, Recorder, Report, SECOND_AREA_ID, STEP_SECONDS, TARGET_ID};
use crate::SceneAsset;
use me_ecs::{LocalTransform, SceneActive, SceneRecordId, World};
use me_physics::{AreaDirectionalForce2D, BodyKind, Collider2D, ColliderShape2D, PhysicsWorld2D, RigidBody2D, SceneLayer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    Accept, ComponentMask, SensorMask, TargetMask, DisableArea, DisableSensor, DeactivateArea,
    RemoveForce, DespawnArea, RemoveSensor, ChangeLayer, ReplaceTarget, Batched,
    Concave, Stacked, SleepingDisabled, SleepingZero, SleepingMask, SleepingOpposed, Hole, Fixed, Kinematic, SensorTarget,
}

impl Case {
    pub(super) const ALL: [Self; 23] = [Self::Accept, Self::ComponentMask, Self::SensorMask, Self::TargetMask, Self::DisableArea,
        Self::DisableSensor, Self::DeactivateArea, Self::RemoveForce, Self::DespawnArea, Self::RemoveSensor, Self::ChangeLayer,
        Self::ReplaceTarget, Self::Batched, Self::Concave, Self::Stacked, Self::SleepingDisabled, Self::SleepingZero, Self::SleepingMask,
        Self::SleepingOpposed, Self::Hole, Self::Fixed, Self::Kinematic, Self::SensorTarget];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Accept => "AF-01/accept", Self::ComponentMask => "AF-01/component-mask", Self::SensorMask => "AF-01/sensor-mask",
            Self::TargetMask => "AF-01/target-mask", Self::DisableArea => "AF-01/disable-area", Self::DisableSensor => "AF-01/disable-sensor",
            Self::DeactivateArea => "AF-01/deactivate-area", Self::RemoveForce => "AF-01/remove-force", Self::DespawnArea => "AF-01/despawn-area",
            Self::RemoveSensor => "AF-01/remove-sensor", Self::ChangeLayer => "AF-01/change-layer", Self::ReplaceTarget => "AF-01/replace-target",
            Self::Concave => "AF-02/concave", Self::Stacked => "AF-02/stacked", Self::Batched => "AF-03/batched",
            Self::SleepingDisabled => "AF-03/sleep-disabled", Self::SleepingZero => "AF-03/sleep-zero", Self::SleepingMask => "AF-03/sleep-mask",
            Self::SleepingOpposed => "AF-03/sleep-opposed", Self::Hole => "AF-03/concave-gap", Self::Fixed => "AF-03/fixed-target",
            Self::Kinematic => "AF-03/kinematic-target", Self::SensorTarget => "AF-03/sensor-target",
        }
    }

    pub(super) fn polygon(self) -> bool { matches!(self, Self::Concave | Self::Stacked | Self::Hole) }
    pub(super) fn sleep(self) -> bool { matches!(self, Self::SleepingDisabled | Self::SleepingZero | Self::SleepingMask | Self::SleepingOpposed | Self::Hole) }
    pub(super) fn batched(self) -> bool { self == Self::Batched }
    pub(super) fn steps(self) -> usize {
        match self {
            Self::Concave | Self::Stacked => 7,
            Self::SleepingDisabled | Self::SleepingZero | Self::SleepingMask | Self::SleepingOpposed => 2,
            Self::Hole | Self::Fixed | Self::Kinematic | Self::SensorTarget => 1,
            _ => 6,
        }
    }

    pub(super) fn initial_action(self) -> Option<&'static str> {
        match self {
            Self::ComponentMask => Some("reject-target-in-component"), Self::SensorMask => Some("reject-target-in-sensor"),
            Self::TargetMask => Some("reject-sensor-in-target"), Self::Stacked => Some("enable-second-area"),
            Self::SleepingDisabled => Some("sleep-with-area-disabled"), Self::SleepingZero => Some("sleep-with-zero-force"),
            Self::SleepingMask => Some("sleep-with-layer-rejected"), Self::SleepingOpposed => Some("sleep-with-opposing-areas"),
            Self::Hole => Some("sleep-in-concave-gap"), Self::Fixed => Some("fixed-target"), Self::Kinematic => Some("kinematic-target"),
            Self::SensorTarget => Some("sensor-target"), _ => None,
        }
    }

    pub(super) fn configure(self, scene: &mut SceneAsset) -> Result<(), String> {
        for id in [AREA_ID, TARGET_ID, SECOND_AREA_ID] {
            let record = scene.entities.iter_mut().find(|record| record.stable_id == id).ok_or_else(|| format!("missing fixture record {id}"))?;
            let collider = record.collider_2d.as_mut().ok_or_else(|| format!("missing fixture collider {id}"))?;
            match id {
                AREA_ID => {
                    let area = record.area_directional_force_2d.as_mut().ok_or("missing fixture area force")?;
                    if matches!(self, Self::ComponentMask | Self::SleepingMask) { area.affected_layers &= !(1 << 2); }
                    if self == Self::SensorMask { collider.collision_mask &= !(1 << 2); }
                    if self == Self::SleepingDisabled { area.enabled = false; }
                    if self == Self::SleepingZero { area.force_newtons = 0.0; }
                }
                SECOND_AREA_ID => {
                    let area = record.area_directional_force_2d.as_mut().ok_or("missing second fixture area force")?;
                    area.enabled = matches!(self, Self::Stacked | Self::SleepingOpposed);
                    record.active = area.enabled;
                    if self == Self::SleepingOpposed { area.direction_degrees = 270.0; }
                }
                _ => {
                    let body = record.rigid_body_2d.as_mut().ok_or("missing fixture target body")?;
                    if self == Self::TargetMask { collider.collision_mask &= !(1 << 1); }
                    if self.steps() <= 2 {
                        record.translation[0] = 0.0;
                        body.linear_velocity = [0.0; 2];
                        body.can_sleep = self.sleep();
                    }
                    if self == Self::Hole { collider.shape = ColliderShape2D::Cuboid { half_extents: [0.25, 0.25] }; }
                    if self == Self::Fixed { body.kind = BodyKind::Fixed; }
                    if self == Self::Kinematic { body.kind = BodyKind::KinematicPosition; }
                    if self == Self::SensorTarget { collider.is_sensor = true; }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn apply_action(world: &mut World, recorder: &mut Recorder) -> Result<Option<&'static str>, String> {
    let [area, second] = recorder.regions;
    let target = recorder.target;
    let active = recorder.step == 4;
    let action = match (recorder.case, recorder.step) {
        (Case::DisableArea, 3 | 4) => {
            world.get_mut::<AreaDirectionalForce2D>(area).ok_or("missing force")?.enabled = active;
            if active { "enable-area" } else { "disable-area" }
        }
        (Case::DisableSensor, 3 | 4) => {
            world.get_mut::<Collider2D>(area).ok_or("missing sensor")?.enabled = active;
            if active { "enable-sensor" } else { "disable-sensor" }
        }
        (Case::DeactivateArea, 3 | 4) => {
            world.entity_mut(area).insert(SceneActive(active));
            if active { "activate-area" } else { "deactivate-area" }
        }
        (Case::RemoveForce, 3) => { world.entity_mut(area).remove::<AreaDirectionalForce2D>(); "remove-force" }
        (Case::DespawnArea, 3) => { world.despawn(area); "despawn-area" }
        (Case::RemoveSensor, 3) => { world.entity_mut(area).remove::<Collider2D>(); "remove-sensor" }
        (Case::ChangeLayer, 3 | 4) => {
            world.entity_mut(target).insert(SceneLayer(if active { 2 } else { 3 }));
            if active { "restore-target-layer" } else { "reject-target-layer" }
        }
        (Case::ReplaceTarget, 3) => {
            let pose = *world.get::<LocalTransform>(target).ok_or("missing target pose")?;
            let body = *world.get::<RigidBody2D>(target).ok_or("missing target body")?;
            let collider = world.get::<Collider2D>(target).ok_or("missing target collider")?.clone();
            recorder.retired_body_handle = Some(world.resource::<PhysicsWorld2D>().body_handle(target).ok_or("missing old physics handle")?.into_raw_parts());
            world.despawn(target);
            recorder.target = world.spawn((SceneRecordId(REPLACEMENT_ID), SceneLayer(3), pose, body, collider)).id();
            recorder.ids.insert(recorder.target, REPLACEMENT_ID);
            "replace-target-on-rejected-layer"
        }
        (Case::SleepingDisabled | Case::SleepingZero | Case::SleepingMask | Case::SleepingOpposed, 2) => {
            world.entity_mut(area).insert(AreaDirectionalForce2D { direction_degrees: 90.0, force_newtons: 60.0, affected_layers: 1 << 2, ..Default::default() });
            world.get_mut::<AreaDirectionalForce2D>(second).ok_or("missing second force")?.enabled = false;
            "enable-single-eligible-area"
        }
        _ => return Ok(None),
    };
    Ok(Some(action))
}

pub(super) fn validate(report: &Report) -> Result<(), String> {
    if report.version != 1 || report.tracks.len() != Case::ALL.len() { return Err("area force report version or track count mismatch".into()); }
    let near = |a: f32, b: f32| (a - b).abs() <= 1e-4;
    for (case, track) in Case::ALL.into_iter().zip(&report.tracks) {
        if track.name != case.name() || track.steps.len() != case.steps() + 1 { return Err(format!("unexpected track or step count: {}", track.name)); }
        for (i, step) in track.steps.iter().enumerate() {
            let (vy, contributions) = expected(case, i);
            let x = if case.steps() <= 2 { 0.0 } else { (if case.polygon() { -3.125 } else { -2.0 }) + i.saturating_sub(1) as f32 };
            let vx = if case.steps() <= 2 { 0.0 } else { 60.0 };
            let id = if case == Case::ReplaceTarget && i >= 3 { REPLACEMENT_ID } else { TARGET_ID };
            let sleeping = case.sleep() && i <= 1;
            let mass = if matches!(case, Case::Concave | Case::Stacked) { 3.0 } else { 1.0 };
            if step.fixed_step != i as u64 || step.fixed_dt != STEP_SECONDS || step.stable_id != id || step.sleeping != sleeping
                || !near(step.position_before[0], x) || !near(step.velocity[0], vx) || !near(step.velocity[1], vy) || step.contributions != contributions
                || (!matches!(case, Case::Fixed | Case::Kinematic | Case::SensorTarget) && !near(step.mass, mass)) {
                return Err(format!("{} F{i}: expected x={x}, v=({vx},{vy}), mass={mass}, sleep={sleeping}, contributions={contributions}; got {step:?}", track.name));
            }
            if matches!(case, Case::TargetMask | Case::SensorMask) && !step.triggers.is_empty() { return Err(format!("{} F{i}: unexpected Trigger", track.name)); }
        }
    }
    let (accept, rejected) = (&report.tracks[0], &report.tracks[1]);
    if accept.steps.iter().all(|step| step.triggers.is_empty()) || !accept.steps.iter().zip(&rejected.steps).all(|(a, b)| a.triggers == b.triggers) {
        return Err("component mask changed the accepted Trigger sequence".into());
    }
    let batched = report.tracks.iter().find(|track| track.name == Case::Batched.name()).ok_or("missing batched trace")?;
    if accept.steps != batched.steps { return Err("single-step and batched reports differ".into()); }
    Ok(())
}

fn expected(case: Case, i: usize) -> (f32, u32) {
    match case {
        Case::Accept | Case::Batched => ([0., 0., 1., 2., 3., 3., 3.][i], u32::from((2..=4).contains(&i))),
        Case::DisableArea | Case::DisableSensor | Case::DeactivateArea | Case::ChangeLayer => ([0., 0., 1., 1., 2., 2., 2.][i], u32::from(i == 2 || i == 4)),
        Case::RemoveForce | Case::DespawnArea | Case::RemoveSensor => ([0., 0., 1., 1., 1., 1., 1.][i], u32::from(i == 2)),
        Case::ReplaceTarget => (if i == 2 { 1.0 } else { 0.0 }, u32::from(i == 2)),
        Case::Concave | Case::Stacked => {
            let count = if case == Case::Stacked { 2 } else { 1 };
            ([0., 0., 0., 1., 2., 3., 4., 4.][i] * count as f32, u32::from((3..=6).contains(&i)) * count)
        }
        Case::SleepingOpposed if i == 1 => (0.0, 2),
        Case::SleepingDisabled | Case::SleepingZero | Case::SleepingMask | Case::SleepingOpposed if i == 2 => (1.0, 1),
        _ => (0.0, 0),
    }
}
