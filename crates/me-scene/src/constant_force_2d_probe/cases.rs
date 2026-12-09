use super::{DT, Frame};
use me_base::Vec2;
use me_ecs::{Entity, ParentEntity, SceneActive, World};
use me_physics::{BodyKind, ConstantForce2D, PhysicsWorld2D, RigidBody2D};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    World, WorldRotated, WorldBatched, Local, LocalParent, LocalMirror, Spinning, Torque, Offset,
    DisabledRunning, RemovedRunning, SleepZero, SleepDisabled, SleepCancel, SleepLocked, SleepTorque,
    MissingBody, DisabledBody, InactiveBody, Fixed, Kinematic, Frozen, Invalid, Overflow, Script, ScriptControl,
    RecoveryControl, MovingRecoveryControl, Legacy,
}

impl Case {
    pub const SUITE: &[Self] = &[
        Self::World, Self::WorldRotated, Self::WorldBatched, Self::Local, Self::LocalParent, Self::LocalMirror,
        Self::Spinning, Self::Torque, Self::Offset, Self::DisabledRunning, Self::RemovedRunning,
        Self::SleepZero, Self::SleepDisabled, Self::SleepCancel, Self::SleepLocked, Self::SleepTorque,
        Self::MissingBody, Self::DisabledBody, Self::InactiveBody, Self::Fixed, Self::Kinematic, Self::Frozen,
        Self::Invalid, Self::Overflow, Self::Script, Self::ScriptControl, Self::RecoveryControl, Self::MovingRecoveryControl,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::World | Self::WorldRotated | Self::WorldBatched => "CF2-01",
            Self::Local | Self::LocalParent | Self::LocalMirror => "CF2-02",
            Self::Spinning | Self::Torque | Self::Offset => "CF2-03",
            Self::DisabledRunning | Self::RemovedRunning => "CF2-04",
            Self::SleepZero | Self::SleepDisabled | Self::SleepCancel | Self::SleepLocked | Self::SleepTorque => "CF2-05",
            Self::MissingBody | Self::DisabledBody | Self::InactiveBody | Self::Fixed | Self::Kinematic | Self::Frozen |
            Self::RecoveryControl | Self::MovingRecoveryControl => "CF2-06",
            Self::Invalid | Self::Overflow => "CF2-07",
            Self::Script | Self::ScriptControl => "CF2-08",
            Self::Legacy => "CF2-09",
        }
    }

    pub fn variant(self) -> &'static str {
        match self {
            Self::World => "world", Self::WorldRotated => "world_rotated", Self::WorldBatched => "world_batched",
            Self::Local => "local", Self::LocalParent => "local_parent", Self::LocalMirror => "local_mirror",
            Self::Spinning => "spinning", Self::Torque => "torque", Self::Offset => "offset_center",
            Self::DisabledRunning => "disable_resume", Self::RemovedRunning => "remove_restore",
            Self::SleepZero => "sleep_zero", Self::SleepDisabled => "sleep_disabled", Self::SleepCancel => "sleep_cancel",
            Self::SleepLocked => "sleep_locked", Self::SleepTorque => "sleep_torque",
            Self::MissingBody => "missing_body", Self::DisabledBody => "disabled_body", Self::InactiveBody => "inactive_body",
            Self::Fixed => "fixed", Self::Kinematic => "kinematic", Self::Frozen => "freeze_resume",
            Self::Invalid => "invalid_scalars", Self::Overflow => "linear_overflow",
            Self::Script => "script_and_area", Self::ScriptControl => "script_and_area_control", Self::Legacy => "legacy_startup",
            Self::RecoveryControl => "recovery_control", Self::MovingRecoveryControl => "moving_recovery_control",
        }
    }

    pub fn stable_id(self) -> u64 {
        match self {
            Self::World | Self::WorldBatched => 101,
            Self::WorldRotated => 102, Self::Local => 103, Self::LocalParent => 104, Self::LocalMirror => 105,
            Self::Spinning => 106, Self::Torque => 107, Self::Offset => 108,
            Self::DisabledRunning => 109, Self::RemovedRunning => 110,
            Self::SleepZero => 111, Self::SleepDisabled => 112, Self::SleepCancel => 113, Self::SleepLocked => 114, Self::SleepTorque => 115,
            Self::MissingBody => 116, Self::DisabledBody => 117, Self::InactiveBody => 118, Self::Fixed => 119,
            Self::Kinematic => 120, Self::Frozen => 121, Self::Invalid => 122, Self::Overflow => 123,
            Self::Script => 124, Self::ScriptControl => 125, Self::RecoveryControl => 126, Self::MovingRecoveryControl => 127,
            Self::Legacy => 6901,
        }
    }

    fn origin(self) -> [f64; 2] {
        if self == Self::Legacy { return [0.0; 2]; }
        let index = self.stable_id() - 101;
        [(index % 5) as f64 * 8.0, (index / 5) as f64 * 8.0]
    }

    pub fn steps(self) -> usize {
        match self {
            Self::WorldBatched | Self::DisabledRunning | Self::RemovedRunning => 5,
            Self::SleepZero | Self::SleepDisabled | Self::SleepCancel | Self::SleepLocked | Self::SleepTorque |
            Self::Script | Self::ScriptControl => 2,
            Self::MissingBody | Self::DisabledBody | Self::InactiveBody | Self::Fixed | Self::Kinematic => 3,
            Self::Overflow | Self::RecoveryControl | Self::MovingRecoveryControl => 1,
            _ => 4,
        }
    }

    pub fn recovery_control(self) -> Option<Self> {
        match self {
            Self::MissingBody | Self::DisabledBody | Self::InactiveBody | Self::Fixed => Some(Self::RecoveryControl),
            Self::Kinematic => Some(Self::MovingRecoveryControl),
            _ => None,
        }
    }

    fn author_force(self) -> Option<ConstantForce2D> {
        let force = match self {
            Self::World | Self::WorldBatched | Self::WorldRotated => force([384.0, -192.0], [0.0; 2], 0.0),
            Self::Local | Self::LocalParent | Self::LocalMirror => force([384.0, 0.0], [-192.0, 384.0], 0.0),
            Self::Spinning => force([0.0; 2], [384.0, 0.0], -256.0),
            Self::Torque | Self::SleepLocked => force([0.0; 2], [0.0; 2], 256.0),
            Self::Offset | Self::Script | Self::Frozen => linear(),
            Self::DisabledRunning | Self::RemovedRunning | Self::MissingBody | Self::DisabledBody | Self::InactiveBody |
            Self::Fixed | Self::Kinematic | Self::RecoveryControl | Self::MovingRecoveryControl => force([384.0, 0.0], [0.0; 2], 256.0),
            Self::SleepZero | Self::SleepTorque | Self::Invalid => ConstantForce2D::default(),
            Self::SleepDisabled => ConstantForce2D { enabled: false, ..linear() },
            Self::SleepCancel => force([384.0, 0.0], [-384.0, 0.0], 0.0),
            Self::Overflow => force([f32::MAX, 0.0], [f32::MAX, 0.0], 0.125),
            Self::ScriptControl | Self::Legacy => return None,
        };
        Some(force)
    }

    fn reported_force(self, step: usize) -> Option<ConstantForce2D> {
        match (self, step) {
            (Self::DisabledRunning, 3 | 4) => self.author_force().map(|force| ConstantForce2D { enabled: false, ..force }),
            (Self::RemovedRunning, 3 | 4) => None,
            (Self::SleepZero | Self::SleepDisabled | Self::SleepCancel | Self::SleepLocked, 2) => Some(linear()),
            (Self::SleepTorque, 2) => Some(force([0.0; 2], [0.0; 2], 256.0)),
            (Self::Invalid, 1..) => Some(force([0.0, -192.0], [384.0, 0.0], 0.0)),
            _ => self.author_force(),
        }
    }

    pub fn replay(self, world: &mut World, actor: Entity, step: usize) -> Result<(), String> {
        match (self, step) {
            (Self::DisabledRunning, 3 | 5) | (Self::RemovedRunning, 5) |
            (Self::SleepZero | Self::SleepDisabled | Self::SleepCancel | Self::SleepLocked | Self::SleepTorque, 2) => {
                world.entity_mut(actor).insert(self.reported_force(step).ok_or("missing replay force")?);
            }
            (Self::RemovedRunning, 3) => { world.entity_mut(actor).remove::<ConstantForce2D>(); }
            (Self::SleepZero | Self::SleepDisabled | Self::SleepCancel | Self::SleepLocked | Self::SleepTorque, 1) => {
                if !world.resource_mut::<PhysicsWorld2D>().set_probe_body_motion(actor, Vec2::ZERO, 0.0, true) { return Err("sleep requires a live dynamic body".into()); }
            }
            (Self::Frozen, 2 | 4) => {
                world.resource_mut::<PhysicsWorld2D>().set_body_frozen(actor, step == 2);
            }
            (Self::MissingBody | Self::DisabledBody | Self::Fixed | Self::Kinematic, 3) => {
                let body = world.get::<RigidBody2D>(actor).copied().unwrap_or_else(|| RigidBody2D { gravity_scale: 0.0, angular_damping: 0.0, can_sleep: false, ..Default::default() });
                world.entity_mut(actor).insert(RigidBody2D { enabled: true, kind: BodyKind::Dynamic, ..body });
            }
            (Self::InactiveBody, 3) => {
                let parent = world.get::<ParentEntity>(actor).ok_or("missing inactive parent")?.0;
                world.entity_mut(parent).insert(SceneActive(true));
            }
            (Self::Invalid, 1) => {
                world.entity_mut(actor).insert(force([f32::NAN, -192.0], [384.0, f32::INFINITY], f32::NEG_INFINITY));
            }
            _ => {}
        }
        Ok(())
    }
}

fn force(world_force: [f32; 2], local_force: [f32; 2], torque: f32) -> ConstantForce2D {
    ConstantForce2D { enabled: true, world_force, local_force, torque }
}

fn linear() -> ConstantForce2D { force([384.0, 0.0], [0.0; 2], 0.0) }

pub(super) struct Truth {
    case: Case,
    center: [f64; 2],
    velocity: [f64; 2],
    angle: f64,
    angular_velocity: f64,
}

impl Truth {
    pub fn new(case: Case) -> Self {
        let mut center = case.origin();
        if case == Case::Offset { center[0] += 0.375; center[1] -= 0.25; }
        let velocity = match case { Case::MovingRecoveryControl => [2.0, 0.0], Case::Legacy => [1.0, 0.0], _ => [0.0; 2] };
        let angle = if matches!(case, Case::WorldRotated | Case::Local | Case::LocalParent | Case::LocalMirror) { FRAC_PI_2 } else { 0.0 };
        Self { case, center, velocity, angle, angular_velocity: 0.0 }
    }

    pub fn check(&mut self, frame: &Frame) -> Result<(), String> {
        let case = self.case;
        let step = usize::try_from(frame.step).map_err(|error| error.to_string())?;
        let force = case.reported_force(step);
        let frozen = case == Case::Frozen && matches!(step, 2 | 3);
        let recovering = step >= 3 && case.recovery_control().is_some();
        let no_body = !recovering && matches!(case, Case::MissingBody | Case::DisabledBody | Case::InactiveBody);
        let dynamic = recovering || (!no_body && !matches!(case, Case::Fixed | Case::Kinematic));
        let sleeping = dynamic.then_some(step == 1 && matches!(case, Case::SleepZero | Case::SleepDisabled | Case::SleepCancel | Case::SleepLocked | Case::SleepTorque));
        let (mass, inertia) = if case == Case::Overflow { (1.0 / 512.0, 1.0 / 768.0) } else { (6.0, 4.0) };
        if frame.stable_id != case.stable_id() || frame.force != force || frame.frozen != frozen || frame.sleeping != sleeping || frame.mass.is_some() == no_body || frame.inertia.is_some() == no_body {
            return Err(format!("expected ID {}, force {force:?}, frozen {frozen}, sleeping {sleeping:?}, live binding {}; observed {frame:?}", case.stable_id(), !no_body));
        }
        if frame.fixed_dt != DT { return Err(format!("expected fixed step {DT}, got {}", frame.fixed_dt)); }
        if dynamic {
            near("mass", f64::from(frame.mass.ok_or("mass missing")?), mass, 1e-5)?;
            near("inertia", f64::from(frame.inertia.ok_or("inertia missing")?), inertia, 1e-5)?;
        }
        if step != 0 && !frozen {
            let dt = f64::from(DT);
            if case == Case::Kinematic { self.velocity = [2.0, 0.0]; }
            if dynamic {
                let mut applied = [0.0; 2];
                let mut torque = 0.0;
                if let Some(force) = force.filter(|force| force.enabled) {
                    let [lx, ly] = force.local_force.map(f64::from);
                    let [wx, wy] = force.world_force.map(f64::from);
                    let (sin, cos) = self.angle.sin_cos();
                    if case != Case::Overflow { applied = [wx + cos * lx - sin * ly, wy + sin * lx + cos * ly]; }
                    if case != Case::SleepLocked { torque = f64::from(force.torque); }
                }
                if matches!(case, Case::Script | Case::ScriptControl) {
                    if step == 1 { self.velocity[0] = 2.0; }
                    applied[0] += 192.0;
                }
                for (velocity, force) in self.velocity.iter_mut().zip(applied) { *velocity += force * dt / mass; }
                self.angular_velocity += torque * dt / inertia;
            }
            for (position, velocity) in self.center.iter_mut().zip(self.velocity) { *position += dt * velocity; }
            self.angle += dt * self.angular_velocity;
        }
        let expected_velocity = if frozen { [0.0; 2] } else { self.velocity };
        for axis in 0..2 {
            near("center", f64::from(frame.center[axis]), self.center[axis], 2e-5)?;
            near("velocity", f64::from(frame.velocity[axis]), expected_velocity[axis], 2e-5)?;
        }
        near("angle error", (f64::from(frame.angle) - self.angle + PI).rem_euclid(TAU) - PI, 0.0, 2e-5)?;
        near("angular velocity", f64::from(frame.angular_velocity), self.angular_velocity, 2e-5)
    }
}

fn near(name: &str, actual: f64, expected: f64, tolerance: f64) -> Result<(), String> {
    if !actual.is_finite() || (actual - expected).abs() > tolerance { return Err(format!("{name}: expected {expected} ± {tolerance}, observed {actual}")); }
    Ok(())
}
