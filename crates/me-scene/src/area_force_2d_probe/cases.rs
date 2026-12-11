use super::{AREA_ID, REPLACEMENT_ID, REPORT_VERSION, Recorder, Report, SECOND_AREA_ID, STEP_SECONDS, TARGET_ID, contacts};
use crate::SceneAsset;
use me_base::{Quat, Vec2};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SceneRecordId, World};
use me_physics::{AreaDirectionalForce2D, BodyKind, Collider2D, ColliderShape2D, PhysicsWorld2D, RigidBody2D, SceneLayer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    Accept, ComponentMask, SensorMask, TargetMask, DisableArea, DisableSensor, DeactivateArea,
    RemoveForce, DespawnArea, RemoveSensor, ChangeLayer, ReplaceTarget, Batched,
    Concave, Stacked, SleepingDisabled, SleepingZero, SleepingMask, SleepingOpposed, Hole, Fixed, Kinematic, SensorTarget,
    Fast, ParentRotation, ParentOffset, Mirrored, EmptyMask, Disabled, NoComponent,
}

impl Case {
    pub(super) const ALL: [Self; 30] = [Self::Accept, Self::ComponentMask, Self::SensorMask, Self::TargetMask, Self::DisableArea,
        Self::DisableSensor, Self::DeactivateArea, Self::RemoveForce, Self::DespawnArea, Self::RemoveSensor, Self::ChangeLayer,
        Self::ReplaceTarget, Self::Batched, Self::Concave, Self::Stacked, Self::SleepingDisabled, Self::SleepingZero, Self::SleepingMask,
        Self::SleepingOpposed, Self::Hole, Self::Fixed, Self::Kinematic, Self::SensorTarget, Self::Fast, Self::ParentRotation,
        Self::ParentOffset, Self::Mirrored, Self::EmptyMask, Self::Disabled, Self::NoComponent];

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
            Self::Fast => "AE2-01/fast-crossing", Self::ParentRotation => "AE2-01/parent-rotation", Self::ParentOffset => "AE2-01/parent-offset",
            Self::Mirrored => "AE2-01/mirrored-scale", Self::EmptyMask => "AE2-03/empty-mask",
            Self::Disabled => "AE2-05/disabled", Self::NoComponent => "AE2-05/no-component",
        }
    }

    pub(super) fn polygon(self) -> bool { matches!(self, Self::Concave | Self::Stacked | Self::Hole) }
    pub(super) fn sleep(self) -> bool { matches!(self, Self::SleepingDisabled | Self::SleepingZero | Self::SleepingMask | Self::SleepingOpposed | Self::Hole) }
    pub(super) fn batched(self) -> bool { self == Self::Batched }
    pub(super) fn direction_variant(self) -> bool { matches!(self, Self::ParentRotation | Self::ParentOffset | Self::Mirrored) }
    pub(super) fn contact_replay(self) -> bool { matches!(self, Self::NoComponent | Self::ComponentMask | Self::Disabled | Self::SensorMask | Self::TargetMask) }
    pub(super) fn reenters(self, step: u64) -> bool { matches!(self, Self::Accept | Self::Batched) && step == 7 }
    fn starts_at_rest(self) -> bool { self.sleep() || self.direction_variant() || matches!(self, Self::Fixed | Self::Kinematic | Self::SensorTarget) }
    fn vx(self) -> f32 {
        if self.starts_at_rest() { 0.0 } else if self == Self::Fast { 240.0 } else { 60.0 }
    }
    pub(super) fn steps(self) -> usize {
        match self {
            Self::Accept | Self::Batched | Self::Concave | Self::Stacked => 7,
            Self::SleepingDisabled | Self::SleepingZero | Self::SleepingMask | Self::SleepingOpposed | Self::Fast => 2,
            Self::Hole | Self::Fixed | Self::Kinematic | Self::SensorTarget | Self::ParentRotation | Self::ParentOffset | Self::Mirrored => 1,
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
            Self::SensorTarget => Some("sensor-target"), Self::EmptyMask => Some("clear-affected-layers"),
            Self::Disabled => Some("keep-area-disabled"), Self::NoComponent => Some("omit-area-component"), _ => None,
        }
    }

    pub(super) fn configure(self, scene: &mut SceneAsset) -> Result<(), String> {
        const PARENT_ID: u64 = 8;
        for id in [AREA_ID, TARGET_ID, SECOND_AREA_ID] {
            let record = scene.entities.iter_mut().find(|record| record.stable_id == id).ok_or_else(|| format!("missing fixture record {id}"))?;
            let collider = record.collider_2d.as_mut().ok_or_else(|| format!("missing fixture collider {id}"))?;
            match id {
                AREA_ID => {
                    let area = record.area_directional_force_2d.as_mut().ok_or("missing fixture area force")?;
                    if matches!(self, Self::ComponentMask | Self::SleepingMask) { area.affected_layers = 1 << 3; }
                    if self == Self::SensorMask { collider.collision_mask &= !(1 << 2); }
                    if matches!(self, Self::ChangeLayer | Self::ReplaceTarget) { collider.collision_mask |= 1 << 3; }
                    if matches!(self, Self::Disabled | Self::SleepingDisabled) { area.enabled = false; }
                    if self == Self::SleepingZero { area.force_newtons = 0.0; }
                    if self == Self::EmptyMask { area.affected_layers = 0; }
                    if self == Self::DeactivateArea || self.direction_variant() { record.parent_id = Some(PARENT_ID); }
                    if self.direction_variant() {
                        area.direction_degrees = 0.0;
                        record.rigid_body_2d = Some(RigidBody2D { kind: BodyKind::Fixed, ..Default::default() });
                        if self != Self::ParentRotation { collider.offset = [0.125, -0.125]; }
                    }
                    if self == Self::NoComponent { record.area_directional_force_2d = None; }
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
                    if self.starts_at_rest() {
                        record.translation[0] = 0.0;
                        body.can_sleep = self.sleep();
                    }
                    body.linear_velocity = [self.vx(), 0.0];
                    if self == Self::Hole { collider.shape = ColliderShape2D::Cuboid { half_extents: [0.25, 0.25] }; }
                    if self == Self::Fixed { body.kind = BodyKind::Fixed; }
                    if self == Self::Kinematic { body.kind = BodyKind::KinematicPosition; }
                    if self == Self::SensorTarget { collider.is_sensor = true; }
                }
            }
        }
        if self == Self::DeactivateArea || self.direction_variant() {
            let mut parent = scene.entities.iter().find(|record| record.stable_id == 1).ok_or("missing fixture camera")?.clone();
            parent.stable_id = PARENT_ID;
            parent.sibling_index = 4;
            parent.name = "Sensor Parent".into();
            parent.tag.clear();
            parent.camera = None;
            parent.translation = [0.0; 3];
            let angle = match self {
                Self::Mirrored => { parent.scale = [-2.0, 3.0, 1.0]; 0.523 }
                Self::ParentRotation | Self::ParentOffset => std::f32::consts::FRAC_PI_2,
                _ => 0.0,
            };
            parent.rotation = Quat::from_rotation_z(angle).to_array();
            scene.entities.push(parent);
        }
        if self.contact_replay() { contacts::add_pair(scene)?; }
        Ok(())
    }
}

pub(super) fn apply_action(world: &mut World, recorder: &mut Recorder) -> Result<Option<&'static str>, String> {
    let [area, second] = recorder.regions;
    let target = recorder.target;
    if recorder.case.contact_replay() { return contacts::sync_poses(world, recorder); }
    if recorder.case.reenters(recorder.step) {
        world.get_mut::<LocalTransform>(target).ok_or("missing reentry target pose")?.translation = [-1.0, 0.0, 0.0];
        if !world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(target, Vec2::new(60.0, 0.0), 0.0, false) { return Err("missing reentry body".into()); }
        return Ok(Some("reenter-at-minus-one"));
    }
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
            let parent = world.get::<ParentEntity>(area).ok_or("missing area parent")?.0;
            world.entity_mut(parent).insert(SceneActive(active));
            if active { "activate-area-parent" } else { "deactivate-area-parent" }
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
            let mut body = *world.get::<RigidBody2D>(target).ok_or("missing target body")?;
            body.linear_velocity = [60.0, 0.0];
            let collider = world.get::<Collider2D>(target).ok_or("missing target collider")?.clone();
            recorder.retired_body = Some((target, world.resource::<PhysicsWorld2D>().body_handle(target).ok_or("missing old physics handle")?.into_raw_parts()));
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
    if report.version != REPORT_VERSION || report.tracks.len() != Case::ALL.len() { return Err("area force report version or track count mismatch".into()); }
    for (case, track) in Case::ALL.into_iter().zip(&report.tracks) {
        if track.name != case.name() || track.steps.len() != case.steps() + 1 { return Err(format!("unexpected track or step count: {}", track.name)); }
        let mut position = [if case.starts_at_rest() { 0.0 } else if case.polygon() { -3.125 } else { -2.0 }, 0.0];
        let sensor_angle = track.steps[0].sensor_angle;
        let direction = match (case, sensor_angle) {
            (Case::Mirrored, Some(angle)) if angle.is_finite() => [angle.cos(), angle.sin()],
            (Case::ParentRotation | Case::ParentOffset, Some(angle)) if near(angle, std::f32::consts::FRAC_PI_2) => [0.0, 1.0],
            (_, None) if !case.direction_variant() => [0.0, 1.0],
            _ => return Err(format!("{}: invalid fixture Sensor angle {sensor_angle:?}", track.name)),
        };
        for (i, step) in track.steps.iter().enumerate() {
            let (vy, contributions) = expected(case, i);
            if case.reenters(i as u64) { position = [-1.0, 0.0]; }
            let before = position;
            let velocity = [case.vx() + vy * direction[0], vy * direction[1]];
            if i > 0 { for axis in 0..2 { position[axis] += velocity[axis] * STEP_SECONDS; } }
            let id = if case == Case::ReplaceTarget && i >= 3 { REPLACEMENT_ID } else { TARGET_ID };
            let sleeping = case.sleep() && i <= 1;
            let mass = if matches!(case, Case::Concave | Case::Stacked) { 3.0 } else { 1.0 };
            if step.fixed_step != i as u64 || step.fixed_dt != STEP_SECONDS || step.stable_id != id || step.sleeping != sleeping
                || !near_xy(step.position_before, before) || !near_xy(step.position_after, position) || !near_xy(step.velocity, velocity)
                || !near(step.angle_after, 0.0) || step.contributions != contributions || (step.mass - mass).abs() > 1e-5 || !step.mass.is_finite()
                || step.sensor_angle != sensor_angle {
                return Err(format!("{} F{i}: expected p={before:?} -> {position:?}, v={velocity:?}, mass={mass}, sleep={sleeping}, contributions={contributions}; got {step:?}", track.name));
            }
            if !case.contact_replay() && (!step.collisions.is_empty() || step.solid_contact) { return Err(format!("{} F{i}: unexpected solid contact", track.name)); }
        }
    }
    let track = |case: Case| report.tracks.iter().find(|track| track.name == case.name()).unwrap();
    if track(Case::Accept).steps != track(Case::Batched).steps { return Err("single-step and batched reports differ".into()); }
    contacts::validate(track)
}

pub(super) fn near(a: f32, b: f32) -> bool { (a - b).abs() <= 1e-4 }
pub(super) fn near_xy(a: [f32; 2], b: [f32; 2]) -> bool { near(a[0], b[0]) && near(a[1], b[1]) }

fn expected(case: Case, i: usize) -> (f32, u32) {
    match case {
        Case::Accept | Case::Batched => ([0., 0., 1., 2., 3., 3., 3., 1.][i], u32::from(matches!(i, 2..=4 | 7))),
        Case::ParentRotation | Case::ParentOffset | Case::Mirrored if i == 1 => (1.0, 1),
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
