//! Typed runtime commands shared by script callbacks and host adapters.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, entity_object, finite_vector, parse_target};
use me_ecs::{Component, Entity, Resource, bevy_ecs};
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Coerced, Ctx, Exception, FromJs, Object, Value};

#[cfg(not(target_arch = "wasm32"))]
mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub use audio::{ScriptMixerEffect, ScriptVoice, ScriptVoiceAction, ScriptVoiceOcclusion, ScriptVoiceSpatial, ScriptVoiceState};
pub(crate) mod lighting;

#[derive(Clone, Copy, Default, PartialEq)]
pub struct ScriptBodyMotion2D {
    pub velocity: [f32; 2],
    pub grounded: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ScriptBodyMassProperties2D {
    pub mass: f32,
    pub local_center_of_mass: [f32; 2],
    pub world_center_of_mass: [f32; 2],
    pub inertia: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ScriptFixedJoint2D {
    pub enabled: bool,
    pub connected_entity: Option<Entity>,
    pub collide_connected: bool,
    pub auto_configure: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub is_active: bool,
}

impl ScriptFixedJoint2D {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("enabled", self.enabled)?;
        object.set("connectedEntity", optional_entity(ctx, self.connected_entity)?)?;
        object.set("collideConnected", self.collide_connected)?;
        object.set("autoConfigure", self.auto_configure)?;
        object.set("localAnchorA", array(ctx, self.local_anchor_a)?)?;
        object.set("localAnchorB", array(ctx, self.local_anchor_b)?)?;
        object.set("referenceAngleDeg", self.reference_angle_deg)?;
        object.set("isActive", self.is_active)?;
        Ok(object)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct ScriptHingeJoint2D {
    pub joint: ScriptFixedJoint2D,
    pub use_limits: bool,
    pub min_angle_deg: f32,
    pub max_angle_deg: f32,
    pub use_motor: bool,
    pub motor_speed_deg: f32,
    pub max_torque: f32,
    pub current_angle_deg: Option<f32>,
    pub current_speed_deg: Option<f32>,
}

impl ScriptHingeJoint2D {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = self.joint.to_js(ctx)?;
        object.set("useLimits", self.use_limits)?;
        object.set("minAngleDeg", self.min_angle_deg)?;
        object.set("maxAngleDeg", self.max_angle_deg)?;
        object.set("useMotor", self.use_motor)?;
        object.set("motorSpeedDeg", self.motor_speed_deg)?;
        object.set("maxTorque", self.max_torque)?;
        for (name, value) in [("currentAngleDeg", self.current_angle_deg), ("currentSpeedDeg", self.current_speed_deg)] {
            if let Some(value) = value { object.set(name, value)?; }
            else { object.set(name, Value::new_null(ctx.clone()))?; }
        }
        Ok(object)
    }
}

/// Opaque per-process replay ticket. Only its decimal string crosses the JS boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptAnimationRun {
    pub run: u64,
    pub finished: bool,
}

pub(crate) fn next_animation_run() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .expect("animation replay ticket space exhausted")
}

/// Target bone identifier supplied by scripts for ragdoll impulses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptRagdollBone {
    Index(usize),
    Name(String),
}

pub(crate) fn is_body_motion_write(op: &str) -> bool {
    matches!(op, "addForce2D" | "addForce3D" | "addImpulse2D" | "addImpulse3D" | "setBodyVelocity3D")
}

pub enum ScriptRuntimeCommand {
    #[cfg(feature = "navigation")]
    SetAgentDestination3D { goal: [f32; 3], options: me_nav::NavQueryOptions3D },
    #[cfg(feature = "navigation")]
    SetNavObstacleCarving(bool),
    #[cfg(feature = "navigation")]
    SetAgentAvoidance3D(me_nav::NavAvoidanceSettings3D),
    #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
    SetAgentAreaMask3D(u32),
    #[cfg(all(feature = "navigation", not(target_arch = "wasm32")))]
    SetAgentAreaCost3D { area: u8, cost: f32 },
    StopAgent3D,
    CameraFollow(crate::ScriptCameraFollowCommand),
    BodyVelocity2D([f32; 2]),
    BodyVelocity3D([f32; 3]),
    AddForce2D([f32; 2]),
    AddForce3D([f32; 3]),
    AddImpulse2D([f32; 2]),
    AddImpulse3D([f32; 3]),
    Gravity2D([f32; 2]),
    Gravity3D([f32; 3]),
    BodyFrozen2D(bool),
    AllowOneWayPassThrough2D { platform: Option<Entity>, duration_sec: f32 },
    ClearOneWayPassThrough2D,
    CollisionMask3D(u32),
    MoveCharacter3D([f32; 3]),
    EnableRagdoll3D,
    DisableRagdoll3D { blend_duration: Option<f32> },
    ApplyRagdollImpulse3D { bone: ScriptRagdollBone, impulse: [f32; 3], world_point: Option<[f32; 3]> },
    SpotLight { inner: f32, outer: f32, color: [f32; 3] },
    FixedJointEnabled(bool),
    FixedJointConnectedBody(Option<(Entity, u64)>),
    #[cfg(not(target_arch = "wasm32"))]
    JointBody2D { fixed: bool, body: Option<(Entity, u64)> },
    #[cfg(not(target_arch = "wasm32"))]
    JointCollision2D { fixed: bool, collide: bool },
    Joint3D(crate::ScriptJoint3DCommand),
    Joint2DExtended(crate::ScriptJoint2DExtendedCommand),
    HingeJointEnabled(bool),
    HingeJointLimits { enabled: bool, min_deg: f32, max_deg: f32 },
    HingeJointMotor { enabled: bool, speed_deg: f32, max_torque: f32 },
    AnimatorFloat(String, f32),
    AnimatorInt(String, i32),
    AnimatorBool(String, bool),
    AnimatorTrigger(String, bool),
    AnimatorOverrideWeight(f64),
    AnimatorLayerWeight3D { layer_index: u32, weight: f64 },
    AnimatorControllerLayerWeight { layer_index: u32, weight: f64 },
    SetAimConstraint3D { joint_path: Vec<String>, local_axis: [f32; 3], model_target: [f32; 3], weight: f32 },
    ClearAimConstraint3D,
    SetFootIkWeight3D(f32),
    SetRigConstraintWeight3D { index: usize, weight: f32 },
    AnimationPaused(bool),
    ReplayAnimation,
    ReplayAnimationTracked(u64),
    PlayTimeline,
    StopTimeline,
    SetTimelineTime(f32),
    LightIntensity2D(f32),
    LightOuterRadius2D(f32),
    LightShadows2D(bool),
    LightSpotAngles2D { inner_angle_deg: f32, outer_angle_deg: f32 },
    LightShadowSoftness2D(f32),
    LightHeight2D(f32),
    RequestReflectionProbeRender,
    ButtonInteractable(bool),
    MeshRendererEnabled(bool),
    Material(crate::ScriptMaterialCommand),
    Ui(crate::ScriptUiCommand),
    TextColor([f32; 4]),
    ImageColor([f32; 4]),
    ImageSprite(Option<(me_asset::SpriteKey, String)>),
    GridColumns(u32),
    GridSpacing([f32; 2]),
    CanvasInputEnabled(bool),
    CanvasModal(Option<Entity>),
    CanvasFocus(Option<Entity>),
    ConsumeCanvasInput,
    PointerLock(bool),
    GamepadVibration(crate::GamepadVibration),
    GizmoLine(crate::ScriptGizmoLine),
}

/// Opt-in script navigation policy, attached to a live canvas for the Play session.
#[derive(Component, Default)]
pub struct ScriptCanvasState {
    pub input_enabled: bool,
    pub logical_size: Option<[f32; 2]>,
    pub modal: Option<Entity>,
    pub focus_request: Option<Option<Entity>>,
}

#[derive(Resource, Default)]
pub struct ScriptCanvasInputClaim(pub(crate) bool);

#[derive(Resource, Default)]
pub(crate) struct CanvasLinkLayoutChanged(pub bool);

#[derive(Clone, Default, PartialEq)]
pub struct ScriptInputSample {
    pub keys_down: Vec<KeyCode>,
    pub keys_pressed: Vec<KeyCode>,
    pub cursor_delta: [f32; 2],
    pub pointer: Option<crate::ScriptPointerInput>,
    pub touch: Option<crate::ScriptTouchInput>,
    pub gamepads: Vec<(GamepadId, GamepadState)>,
}

/// Post-Canvas input with independent edge consumption for frame and fixed updates.
#[derive(Resource, Default)]
pub struct ScriptGameInput {
    frame: ScriptInputSample,
    fixed: ScriptInputSample,
    in_fixed_update: bool,
    pub(crate) pointer_lock: bool,
    vibration: std::collections::BTreeMap<GamepadId, crate::GamepadVibration>,
}

impl ScriptGameInput {
    pub fn submit(&mut self, next: ScriptInputSample) {
        Self::merge(&mut self.frame, next.clone());
        Self::merge(&mut self.fixed, next);
    }

    pub fn submit_keys(&mut self, next: ScriptInputSample) {
        let frame = ScriptInputSample { gamepads: self.frame.gamepads.clone(), ..next.clone() };
        let fixed = ScriptInputSample { gamepads: self.fixed.gamepads.clone(), ..next };
        Self::merge(&mut self.frame, frame);
        Self::merge(&mut self.fixed, fixed);
    }

    pub fn pointer_lock_requested(&self) -> bool { self.pointer_lock }

    pub(crate) fn queue_gamepad_vibration(&mut self, command: crate::GamepadVibration) {
        self.vibration.insert(command.id, command);
    }

    pub fn take_gamepad_vibration(&mut self) -> impl Iterator<Item = crate::GamepadVibration> {
        std::mem::take(&mut self.vibration).into_values()
    }

    pub fn add_cursor_delta(&mut self, delta: [f32; 2]) {
        for sample in [&mut self.frame, &mut self.fixed] {
            for (axis, value) in sample.cursor_delta.iter_mut().zip(delta) { *axis += value; }
        }
    }

    pub fn add_wheel_delta(&mut self, delta: [f32; 2]) {
        for sample in [&mut self.frame, &mut self.fixed] {
            let pointer = sample.pointer.get_or_insert_with(Default::default);
            pointer.position = None;
            for (axis, value) in pointer.wheel.iter_mut().zip(delta) { *axis += value; }
        }
    }

    fn merge(previous: &mut ScriptInputSample, mut next: ScriptInputSample) {
        for (axis, value) in next.cursor_delta.iter_mut().zip(previous.cursor_delta) { *axis += value; }
        if let Some(pointer) = &mut next.pointer {
            if let Some(old) = &previous.pointer {
                for (axis, value) in pointer.wheel.iter_mut().zip(old.wheel) { *axis += value; }
                for &button in &old.buttons_pressed {
                    if !pointer.buttons_pressed.contains(&button) { pointer.buttons_pressed.push(button); }
                }
                for &button in &old.buttons_released {
                    if !pointer.buttons_released.contains(&button) { pointer.buttons_released.push(button); }
                }
            }
        } else { next.pointer = previous.pointer.take(); }
        if let Some(touch) = &mut next.touch {
            if let Some(mut old) = previous.touch.take() {
                old.touch_events.append(&mut touch.touch_events);
                old.gestures.append(&mut touch.gestures);
                touch.touch_events = old.touch_events;
                touch.gestures = old.gestures;
            }
        } else { next.touch = previous.touch.take(); }
        for &key in &previous.keys_pressed {
            if !next.keys_pressed.contains(&key) { next.keys_pressed.push(key); }
        }
        for (id, state) in &mut next.gamepads {
            if let Some((_, old_state)) = previous.gamepads.iter().find(|(old_id, _)| old_id == id) {
                for button in PAD_BUTTONS {
                    if old_state.just_pressed.contains(button) { state.just_pressed.insert(button); }
                    if old_state.just_released.contains(button) { state.just_released.insert(button); }
                }
            }
        }
        *previous = next;
    }

    pub(crate) fn sample(&self) -> &ScriptInputSample {
        if self.in_fixed_update { &self.fixed } else { &self.frame }
    }

    pub fn consume_edges(&mut self) {
        Self::clear_edges(&mut self.frame);
        Self::clear_edges(&mut self.fixed);
    }

    pub(crate) fn begin_fixed_update(&mut self) { self.in_fixed_update = true; }

    pub(crate) fn end_fixed_update(&mut self) {
        Self::clear_edges(&mut self.fixed);
    }

    pub(crate) fn begin_frame_update(&mut self) { self.in_fixed_update = false; self.pointer_lock = false; }

    pub(crate) fn end_frame_update(&mut self) { Self::clear_edges(&mut self.frame); }

    fn clear_edges(sample: &mut ScriptInputSample) {
        sample.keys_pressed.clear();
        sample.cursor_delta = [0.0; 2];
        if let Some(pointer) = &mut sample.pointer {
            pointer.wheel = [0.0; 2];
            pointer.delta = [0.0; 2];
            pointer.buttons_pressed.clear();
            pointer.buttons_released.clear();
        }
        if let Some(touch) = &mut sample.touch {
            touch.touch_events.clear();
            touch.gestures.clear();
        }
        for (_, state) in &mut sample.gamepads { state.begin_frame(); }
    }
}

pub(crate) const PAD_BUTTONS: [GamepadButton; 12] = {
    use GamepadButton::*;
    [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
};

impl ScriptInputSample {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn to_js<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let input = Object::new(ctx.clone())?;
        let keys = |values: &[KeyCode]| {
            let mut names: Vec<_> = values.iter().map(|key| format!("{key:?}")).collect();
            names.sort_unstable();
            names
        };
        input.set("cursorDelta", array(ctx, self.cursor_delta)?)?;
        let empty = crate::ScriptPointerInput::default();
        let pointer = self.pointer.as_ref().unwrap_or(&empty);
        let position = pointer.position.map(|point| array(ctx, point)).transpose()?;
        input.set("cursorPosition", position.map_or_else(|| Value::new_null(ctx.clone()), |point| point.into_value()))?;
        input.set("wheelDelta", array(ctx, pointer.wheel)?)?;
        let buttons = |buttons: &[me_platform::MouseButton]| buttons.iter().map(|button| format!("{button:?}")).collect::<Vec<_>>();
        input.set("mouseButtonsDown", buttons(&pointer.buttons_down))?;
        input.set("mouseButtonsPressed", buttons(&pointer.buttons_pressed))?;
        input.set("mouseButtonsReleased", buttons(&pointer.buttons_released))?;
        let empty = crate::ScriptTouchInput::default();
        let touch = self.touch.as_ref().unwrap_or(&empty);
        let contacts = |touches: &[crate::ScriptTouch]| -> rquickjs::Result<_> {
            let result = rquickjs::Array::new(ctx.clone())?;
            for (index, touch) in touches.iter().enumerate() {
                let contact = Object::new(ctx.clone())?;
                contact.set("id", touch.id as f64)?;
                contact.set("position", array(ctx, touch.position)?)?;
                contact.set("phase", touch.phase.as_str())?;
                result.set(index, contact)?;
            }
            Ok(result)
        };
        input.set("touches", contacts(&touch.touches)?)?;
        input.set("touchEvents", contacts(&touch.touch_events)?)?;
        let gestures = rquickjs::Array::new(ctx.clone())?;
        for (index, gesture) in touch.gestures.iter().enumerate() {
            use crate::ScriptTouchGesture::*;
            let entry = Object::new(ctx.clone())?;
            match *gesture {
                Tap { id, position } => {
                    entry.set("kind", "tap")?;
                    entry.set("id", id as f64)?;
                    entry.set("position", array(ctx, position)?)?;
                }
                Swipe { id, delta } => {
                    entry.set("kind", "swipe")?;
                    entry.set("id", id as f64)?;
                    entry.set("delta", array(ctx, delta)?)?;
                }
                Transform { ids, center, scale, rotation } => {
                    entry.set("kind", "transform")?;
                    let pair = rquickjs::Array::new(ctx.clone())?;
                    for (index, id) in ids.into_iter().enumerate() { pair.set(index, id as f64)?; }
                    entry.set("ids", pair)?;
                    entry.set("center", array(ctx, center)?)?;
                    entry.set("scale", scale)?;
                    entry.set("rotation", rotation)?;
                }
            }
            gestures.set(index, entry)?;
        }
        input.set("gestures", gestures)?;
        input.set("keysDown", keys(&self.keys_down))?;
        input.set("keysPressed", keys(&self.keys_pressed))?;
        let mut pads = self.gamepads.iter().filter(|(_, state)| state.connected).collect::<Vec<_>>();
        pads.sort_unstable_by_key(|(id, _)| *id);
        let gamepads = rquickjs::Array::new(ctx.clone())?;
        for (index, (id, state)) in pads.into_iter().enumerate() {
            let pad = Object::new(ctx.clone())?;
            pad.set("id", f64::from(id.0))?;
            pad.set("buttonsDown", PAD_BUTTONS.into_iter().filter(|&button| state.pressed.contains(button)).map(|button| format!("{button:?}")).collect::<Vec<_>>())?;
            pad.set("buttonsPressed", PAD_BUTTONS.into_iter().filter(|&button| state.just_pressed.contains(button)).map(|button| format!("{button:?}")).collect::<Vec<_>>())?;
            pad.set("buttonsReleased", PAD_BUTTONS.into_iter().filter(|&button| state.just_released.contains(button)).map(|button| format!("{button:?}")).collect::<Vec<_>>())?;
            pad.set("leftStick", array(ctx, state.left_stick.to_array())?)?;
            pad.set("rightStick", array(ctx, state.right_stick.to_array())?)?;
            pad.set("leftTrigger", state.left_trigger)?;
            pad.set("rightTrigger", state.right_trigger)?;
            pad.set("canVibrate", state.can_vibrate)?;
            gamepads.set(index, pad)?;
        }
        input.set("gamepads", gamepads)?;
        Ok(input)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn optional_entity<'js>(ctx: &Ctx<'js>, entity: Option<Entity>) -> rquickjs::Result<Value<'js>> {
    entity.map_or_else(|| Ok(Value::new_null(ctx.clone())), |entity| entity_object(ctx, entity).map(Object::into_value))
}

pub(crate) fn animator_i32(value: f64) -> Option<i32> {
    ((f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value) && value.fract() == 0.0).then_some(value as i32)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_runtime_write<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>) -> rquickjs::Result<ScriptRuntimeCommand> {
    use ScriptRuntimeCommand::*;
    let boolean = |v: &Value| v.as_bool().ok_or_else(|| Exception::throw_type(ctx, "expected a boolean"));
    let number = |v: &Value, min: f32, max: f32| {
        let n = v.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))? as f32;
        if !(min..=max).contains(&n) { return Err(Exception::throw_range(ctx, "runtime number out of range")); }
        Ok(n)
    };
    Ok(match op {
        "setBodyVelocity2D" => BodyVelocity2D(finite_vector(ctx, value, "non-finite body velocity")?),
        "addForce2D" => AddForce2D(finite_vector(ctx, value, "non-finite physics vector")?),
        "addForce3D" => AddForce3D(finite_vector(ctx, value, "non-finite physics vector")?),
        "addImpulse2D" => AddImpulse2D(finite_vector(ctx, value, "non-finite physics vector")?),
        "addImpulse3D" => AddImpulse3D(finite_vector(ctx, value, "non-finite physics vector")?),
        "setGravity2D" => Gravity2D(finite_vector(ctx, value, "non-finite physics vector")?),
        "setGravity3D" => Gravity3D(finite_vector(ctx, value, "non-finite physics vector")?),
        "setBodyVelocity3D" => BodyVelocity3D(finite_vector(ctx, value, "non-finite physics vector")?),
        "setBodyFrozen2D" => BodyFrozen2D(boolean(&value)?),
        "setFixedJointEnabled" => FixedJointEnabled(Coerced::<bool>::from_js(ctx, value)?.0),
        "setHingeJointEnabled" => HingeJointEnabled(Coerced::<bool>::from_js(ctx, value)?.0),
        "setHingeJointLimits" => {
            let limits = value.as_object().ok_or_else(|| Exception::throw_range(ctx, "invalid hinge limits"))?;
            let min = joint_number(ctx, limits, "minDeg", "invalid hinge limits")?;
            let max = joint_number(ctx, limits, "maxDeg", "invalid hinge limits")?;
            if min > max { return Err(Exception::throw_range(ctx, "invalid hinge limits")); }
            HingeJointLimits { enabled: limits.get::<_, Coerced<bool>>("enabled")?.0, min_deg: min as f32, max_deg: max as f32 }
        }
        "setHingeJointMotor" => {
            let motor = value.as_object().ok_or_else(|| Exception::throw_range(ctx, "invalid hinge motor"))?;
            let speed = joint_number(ctx, motor, "speedDeg", "invalid hinge motor")?;
            let torque = joint_number(ctx, motor, "maxTorque", "invalid hinge motor")?;
            if torque < 0.0 { return Err(Exception::throw_range(ctx, "invalid hinge motor")); }
            HingeJointMotor { enabled: motor.get::<_, Coerced<bool>>("enabled")?.0, speed_deg: speed as f32, max_torque: torque as f32 }
        }
        "setAnimatorFloat" | "setAnimatorInt" | "setAnimatorBool" | "setAnimatorTrigger" => {
            let parameter = Object::from_js(ctx, value)?;
            let name: String = parameter.get("name")?;
            if name.is_empty() || name.len() > 256 { return Err(Exception::throw_range(ctx, "invalid animator parameter name")); }
            let value = parameter.get("value")?;
            match op {
                "setAnimatorFloat" => AnimatorFloat(name, number(&value, -f32::MAX, f32::MAX)?),
                "setAnimatorInt" => AnimatorInt(name, value.as_number().and_then(animator_i32).ok_or_else(|| Exception::throw_range(ctx, "expected a signed 32-bit integer"))?),
                "setAnimatorBool" => AnimatorBool(name, boolean(&value)?),
                _ => AnimatorTrigger(name, boolean(&value)?),
            }
        }
        "setAnimatorOverrideWeight" => AnimatorOverrideWeight(value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))?),
        "setAnimatorLayerWeight3D" | "setLayerWeight" => {
            let settings = Object::from_js(ctx, value)?;
            let layer_index = settings.get::<_, Value>("layerIndex")?.as_number()
                .filter(|index| (0.0..=f64::from(u32::MAX)).contains(index) && index.fract() == 0.0)
                .ok_or_else(|| Exception::throw_range(ctx, "expected a zero-based layer index"))? as u32;
            let weight = settings.get::<_, Value>("weight")?.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))?;
            if !weight.is_finite() { return Err(Exception::throw_range(ctx, "weight must be finite")); }
            if op == "setLayerWeight" {
                AnimatorControllerLayerWeight { layer_index, weight }
            } else {
                AnimatorLayerWeight3D { layer_index, weight }
            }
        }
        "setAimConstraint3D" if value.is_null() => ClearAimConstraint3D,
        "setFootIkWeight3D" => SetFootIkWeight3D(crate::animator_state_3d::parse_foot_ik_weight(ctx, value)?),
        "setRigConstraintWeight3D" => {
            let (index, weight) = crate::animator_state_3d::parse_rig_constraint_weight(ctx, value)?;
            SetRigConstraintWeight3D { index, weight }
        }
        "setAimConstraint3D" => {
            let settings = Object::from_js(ctx, value)?;
            let joint_path: Vec<String> = settings.get("jointPath")?;
            if joint_path.is_empty() { return Err(Exception::throw_range(ctx, "aim jointPath must contain at least one name")); }
            let local_axis = finite_vector(ctx, settings.get("localAxis")?, "aim localAxis must be finite")?;
            let model_target = finite_vector(ctx, settings.get("modelTarget")?, "aim modelTarget must be finite")?;
            if me_base::Vec3::from_array(local_axis).try_normalize().is_none() { return Err(Exception::throw_range(ctx, "aim localAxis must be nonzero")); }
            let weight = number(&settings.get("weight")?, 0.0, 1.0)?;
            SetAimConstraint3D { joint_path, local_axis, model_target, weight }
        }
        "setAnimationPaused" => AnimationPaused(boolean(&value)?),
        "replayAnimation" => ReplayAnimation,
        "playTimeline" => PlayTimeline,
        "stopTimeline" => StopTimeline,
        "setTimelineTime" => {
            let seconds = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))? as f32;
            if !seconds.is_finite() || seconds < 0.0 {
                return Err(Exception::throw_range(ctx, "timeline time must be finite and >= 0"));
            }
            SetTimelineTime(seconds)
        }
        "setLightIntensity2D" => LightIntensity2D(number(&value, 0.0, 64.0)?),
        "setLightOuterRadius2D" => LightOuterRadius2D(number(&value, 0.0, 1024.0)?),
        "setLightShadows2D" => LightShadows2D(boolean(&value)?),
        "setLightSpotAngles2D" => {
            let (inner_angle_deg, outer_angle_deg) = lighting::parse_light_spot_angles_2d(ctx, value)?;
            LightSpotAngles2D { inner_angle_deg, outer_angle_deg }
        }
        "setLightShadowSoftness2D" => LightShadowSoftness2D(lighting::parse_light_scalar_2d(ctx, value, lighting::validate_light_shadow_softness_2d)?),
        "setLightHeight2D" => LightHeight2D(lighting::parse_light_scalar_2d(ctx, value, lighting::validate_light_height_2d)?),
        "requestReflectionProbeRender" => RequestReflectionProbeRender,
        "setButtonInteractable" => ButtonInteractable(boolean(&value)?),
        "setMeshRendererEnabled" => MeshRendererEnabled(boolean(&value)?),
        op if crate::material_api::is_write(op) => Material(crate::material_api::parse_write(ctx, op, value)?),
        op if crate::ui_api::is_write(op) => Ui(crate::ui_api::parse_write_js(ctx, op, value)?),
        "setTextColor" => TextColor(finite_vector::<4>(ctx, value, "non-finite text color")?.map(|component| component.clamp(0.0, 1.0))),
        "setImageColor" => ImageColor(finite_vector::<4>(ctx, value, "non-finite image color")?.map(|component| component.clamp(0.0, 1.0))),
        "setGridColumns" => GridColumns(u32::from_js(ctx, value)?),
        "setGridSpacing" => GridSpacing(finite_vector::<2>(ctx, value, "non-finite grid spacing")?),
        "setCanvasInputEnabled" => CanvasInputEnabled(boolean(&value)?),
        "setCanvasModal" => CanvasModal(parse_target(ctx, value, None)?),
        "setCanvasFocus" => CanvasFocus(parse_target(ctx, value, None)?),
        "consumeCanvasInput" => ConsumeCanvasInput,
        "setPointerLock" => PointerLock(boolean(&value)?),
        "setGamepadVibration" => {
            let data = rquickjs::Array::from_js(ctx, value)?;
            let values = [data.get(0)?, data.get(1)?, data.get(2)?, data.get(3)?];
            GamepadVibration(crate::GamepadVibration::from_values(values).ok_or_else(|| Exception::throw_range(ctx, "invalid gamepad vibration"))?)
        }
        "setGizmoLine" => {
            let line = Object::from_js(ctx, value)?;
            GizmoLine(crate::ScriptGizmoLine {
                from: finite_vector(ctx, line.get("from")?, "invalid Gizmo start")?,
                to: finite_vector(ctx, line.get("to")?, "invalid Gizmo end")?,
                color: finite_vector::<4>(ctx, line.get("color")?, "invalid Gizmo color")?.map(|channel| channel.clamp(0.0, 1.0)),
            })
        }
        _ => return Err(Exception::throw_type(ctx, "unknown script host operation")),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn joint_number<'js>(ctx: &Ctx<'js>, value: &Object<'js>, key: &str, message: &str) -> rquickjs::Result<f64> {
    value.get::<_, Value>(key)?.as_number().filter(|number| (*number as f32).is_finite())
        .ok_or_else(|| Exception::throw_range(ctx, message))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptAudioGroup {
    pub id: me_base::AssetGuid,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptAudioCurve { Linear, SmoothStep, EqualPower }

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptAudioCommand {
    SetVolume(me_base::AssetGuid, f32, f64),
    SetMute(me_base::AssetGuid, bool, f64),
    Transition(me_base::AssetGuid, f64, ScriptAudioCurve),
    SetSourceGroup(Entity, Option<ScriptAudioGroup>),
    #[cfg(not(target_arch = "wasm32"))]
    SetGroupEffect(me_base::AssetGuid, ScriptMixerEffect),
    #[cfg(not(target_arch = "wasm32"))]
    PlayOneShot2D(Entity, f32),
    #[cfg(not(target_arch = "wasm32"))]
    Voice2D(ScriptVoice, ScriptVoiceAction),
    #[cfg(not(target_arch = "wasm32"))]
    Voice(ScriptVoice, ScriptVoiceAction),
}
