use crate::{CanvasControlCommand, MAX_SCRIPT_DROPDOWN_OPTIONS, ScriptCameraFollowCommand, ScriptDropdownOption, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptImageFillPatch, ScriptImageFillState, ScriptRuntimeCommand};
use crate::web_value::*;
use js_sys::Array;
use me_base::{FollowTransitionMode, ImageFillMethod, SpriteDrawMode, normalize_fill_amount};
use me_ecs::Entity;
use wasm_bindgen::JsValue;

pub(super) fn joint(joint: &ScriptFixedJoint2D) -> JsResult<JsValue> {
    object([
        ("enabled", joint.enabled.into()), ("connectedEntity", optional_entity(joint.connected_entity)),
        ("collideConnected", joint.collide_connected.into()), ("autoConfigure", joint.auto_configure.into()),
        ("localAnchorA", array(joint.local_anchor_a)), ("localAnchorB", array(joint.local_anchor_b)),
        ("referenceAngleDeg", joint.reference_angle_deg.into()), ("isActive", joint.is_active.into()),
    ])
}

pub(super) fn hinge(hinge: &ScriptHingeJoint2D) -> JsResult<JsValue> {
    let value = joint(&hinge.joint)?;
    for (key, field) in [
        ("useLimits", hinge.use_limits.into()), ("minAngleDeg", hinge.min_angle_deg.into()), ("maxAngleDeg", hinge.max_angle_deg.into()),
        ("useMotor", hinge.use_motor.into()), ("motorSpeedDeg", hinge.motor_speed_deg.into()), ("maxTorque", hinge.max_torque.into()),
        ("currentAngleDeg", hinge.current_angle_deg.map_or(JsValue::NULL, Into::into)),
        ("currentSpeedDeg", hinge.current_speed_deg.map_or(JsValue::NULL, Into::into)),
    ] { set(&value, key, field)?; }
    Ok(value)
}

pub(super) fn image(image: ScriptImageFillState) -> JsResult<JsValue> {
    object([
        ("drawMode", format!("{:?}", image.draw_mode).into()), ("method", format!("{:?}", image.fill.method).into()),
        ("origin", image.fill.origin.into()), ("amount", image.fill.amount.into()), ("clockwise", image.fill.clockwise.into()),
    ])
}

pub(super) fn image_write(op: &str, value: &JsValue) -> JsResult<ScriptImageFillPatch> {
    let amount = |value: &JsValue| Ok(normalize_fill_amount(number(value)?.clamp(0.0, 1.0) as f32));
    if op == "setImageFillAmount" {
        return Ok(ScriptImageFillPatch { amount: Some(amount(value)?), ..Default::default() });
    }
    if !value.is_object() || Array::is_array(value) || value.is_function() { return Err(type_error("UiImage fill patch must be an object")); }
    Ok(ScriptImageFillPatch {
        draw_mode: optional(value, "drawMode", |value| Ok(match string(value)?.as_str() {
            "Simple" => SpriteDrawMode::Simple, "Sliced" => SpriteDrawMode::Sliced, "Tiled" => SpriteDrawMode::Tiled, "Filled" => SpriteDrawMode::Filled,
            _ => return Err(type_error("unknown UiImage drawMode")),
        }))?,
        method: optional(value, "method", |value| Ok(match string(value)?.as_str() {
            "Horizontal" => ImageFillMethod::Horizontal, "Vertical" => ImageFillMethod::Vertical, "Radial90" => ImageFillMethod::Radial90,
            "Radial180" => ImageFillMethod::Radial180, "Radial360" => ImageFillMethod::Radial360,
            _ => return Err(type_error("unknown UiImage fill method")),
        }))?,
        origin: optional(value, "origin", |value| {
            let origin = number(value)?;
            if origin.fract() != 0.0 { return Err(range_error("UiImage fill origin must be an integer")); }
            Ok(origin as u8)
        })?,
        amount: optional(value, "amount", amount)?,
        clockwise: optional(value, "clockwise", boolean)?,
    })
}

pub(super) fn camera(op: &str, camera: Option<Entity>, value: &JsValue, notify: &JsValue, stable_id: impl Fn(Entity) -> Option<u64>) -> JsResult<Option<ScriptCameraFollowCommand>> {
    use ScriptCameraFollowCommand::*;
    Ok(Some(match op {
        "snapCameraFollow" => Snap,
        "setCameraFollowOffset" => Offset(vector(value)?),
        "setCameraFollowBounds" if value.is_null() => Bounds(None),
        "setCameraFollowBounds" => {
            let (a, b) = if Array::is_array(value) {
                let [x0, y0, x1, y1] = vector(value)?;
                ([x0, y0], [x1, y1])
            } else {
                (vector(&get(value, "min")?)?, vector(&get(value, "max")?)?)
            };
            Bounds(Some(([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])])))
        }
        "setCameraFollowTarget" => {
            let mode = if notify.is_undefined() { None } else {
                Some(match string(notify)?.as_str() {
                    "smooth" => FollowTransitionMode::Smooth, "snap" => FollowTransitionMode::Snap,
                    _ => return Err(type_error("expected smooth or snap")),
                })
            };
            let binding = if value.is_null() { None } else {
                if value.is_undefined() { return Err(type_error("expected a follow target or null")); }
                let Some(target) = parse_entity(value, None)? else { return Ok(None); };
                if Some(target) == camera { return Err(range_error("camera cannot follow itself")); }
                let Some(id) = stable_id(target) else { return Ok(None); };
                Some((target, id))
            };
            Target { binding, mode }
        }
        _ => return Err(type_error("unknown camera operation")),
    }))
}

pub(super) fn control(op: &str, value: &JsValue, notify: &JsValue) -> JsResult<(CanvasControlCommand, bool)> {
    use CanvasControlCommand::*;
    let command = match op {
        "setSliderValue" => SetSliderValue(number(value)?.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32),
        "setToggleOn" => SetToggleOn(boolean(value)?),
        "setDropdownValue" => SetDropdownValue(number(value)? as i32),
        "setDropdownOptions" => {
            if !Array::is_array(value) { return Err(type_error("dropdown options must be an array")); }
            let options = Array::from(value);
            if options.length() as usize > MAX_SCRIPT_DROPDOWN_OPTIONS { return Err(range_error("dropdown options exceed 1024 items")); }
            return Ok((SetDropdownOptions(options.iter().map(dropdown_option).collect::<JsResult<_>>()?), false));
        }
        _ => return Err(type_error("unknown Canvas control operation")),
    };
    Ok((command, !notify.is_undefined() && boolean(notify)?))
}

fn dropdown_option(value: JsValue) -> JsResult<ScriptDropdownOption> {
    let plain = |text| ScriptDropdownOption { text, interactable: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0 };
    if let Some(text) = value.as_string() { return Ok(plain(text)); }
    if !value.is_object() || Array::is_array(&value) || value.is_function() { return Err(type_error("dropdown option must be a string or object")); }
    let mut option = plain(string(&get(&value, "text")?)?);
    option.interactable = optional(&value, "interactable", boolean)?.unwrap_or(true);
    let guid = get(&value, "spriteGuid")?;
    if !guid.is_undefined() && !guid.is_null() {
        option.sprite_guid = Some(string(&guid)?.parse().map_err(|_| type_error("invalid dropdown sprite GUID"))?);
    }
    option.sprite_path = optional(&value, "spritePath", string)?.unwrap_or_default();
    option.sprite_slice_id = optional(&value, "spriteSliceId", u32_value)?.unwrap_or(0);
    Ok(option)
}

pub(super) fn runtime(op: &str, value: &JsValue) -> JsResult<ScriptRuntimeCommand> {
    use ScriptRuntimeCommand::*;
    let interval = |min, max| {
        let n = scalar(value)?;
        if !(min..=max).contains(&n) { return Err(range_error("runtime number out of range")); }
        Ok(n)
    };
    let flag = |key| get(value, key).map(|value| value.is_truthy());
    let real = |key| scalar(&get(value, key)?);
    Ok(match op {
        "enableRagdoll" => EnableRagdoll3D,
        "disableRagdoll" => {
            let blend_duration = if value.is_null() || value.is_undefined() { None } else {
                let seconds = value.as_f64().ok_or_else(|| type_error("expected a number"))?;
                if !(0.0..=f64::from(f32::MAX)).contains(&seconds) { return Err(range_error("ragdoll blendDuration must be finite and non-negative")); }
                Some(seconds as f32)
            };
            DisableRagdoll3D { blend_duration }
        }
        "applyRagdollImpulse" => {
            use crate::{ScriptRagdollBone, physics_3d::finite_vector};
            let bone = get(value, "bone")?;
            let bone = if let Some(name) = bone.as_string() {
                ScriptRagdollBone::Name(name)
            } else if let Some(index) = bone.as_f64() {
                if index.fract() != 0.0 || !(0.0..=usize::MAX as f64).contains(&index) { return Err(range_error("ragdoll bone index must be a non-negative integer")); }
                ScriptRagdollBone::Index(index as usize)
            } else { return Err(type_error("ragdoll bone must be a string name or integer index")); };
            let impulse = finite_vector(&get(value, "impulse")?, "non-finite ragdoll impulse")?;
            let point = get(value, "worldPoint")?;
            let world_point = if point.is_null() || point.is_undefined() { None } else { Some(finite_vector(&point, "non-finite ragdoll worldPoint")?) };
            ApplyRagdollImpulse3D { bone, impulse, world_point }
        }
        "setBodyVelocity2D" => BodyVelocity2D(vector(value)?),
        "addForce2D" => AddForce2D(vector(value)?),
        "addForce3D" => AddForce3D(vector(value)?),
        "addImpulse2D" => AddImpulse2D(vector(value)?),
        "addImpulse3D" => AddImpulse3D(vector(value)?),
        "setGravity2D" => Gravity2D(vector(value)?),
        "setGravity3D" => Gravity3D(vector(value)?),
        "setBodyVelocity3D" => BodyVelocity3D(vector(value)?),
        "setBodyFrozen2D" => BodyFrozen2D(boolean(value)?),
        "setFixedJointEnabled" => FixedJointEnabled(value.is_truthy()),
        "setHingeJointEnabled" => HingeJointEnabled(value.is_truthy()),
        "setHingeJointLimits" => {
            let min_deg = real("minDeg")?;
            let max_deg = real("maxDeg")?;
            if min_deg > max_deg { return Err(range_error("invalid hinge limits")); }
            HingeJointLimits { enabled: flag("enabled")?, min_deg, max_deg }
        }
        "setHingeJointMotor" => {
            let speed_deg = real("speedDeg")?;
            let max_torque = real("maxTorque")?;
            if max_torque < 0.0 { return Err(range_error("invalid hinge motor")); }
            HingeJointMotor { enabled: flag("enabled")?, speed_deg, max_torque }
        }
        "setAnimatorFloat" | "setAnimatorInt" | "setAnimatorBool" | "setAnimatorTrigger" => {
            let name = string(&get(value, "name")?)?;
            if name.is_empty() || name.len() > 256 { return Err(range_error("invalid animator parameter name")); }
            let field = get(value, "value")?;
            match op {
                "setAnimatorFloat" => AnimatorFloat(name, scalar(&field)?),
                "setAnimatorInt" => AnimatorInt(name, field.as_f64().and_then(crate::runtime_api::animator_i32).ok_or_else(|| range_error("expected a signed 32-bit integer"))?),
                "setAnimatorBool" => AnimatorBool(name, boolean(&field)?),
                _ => AnimatorTrigger(name, boolean(&field)?),
            }
        }
        "setAnimatorOverrideWeight" => AnimatorOverrideWeight(value.as_f64().ok_or_else(|| type_error("expected a number"))?),
        "setAnimatorLayerWeight3D" => AnimatorLayerWeight3D { layer_index: u32_value(&get(value, "layerIndex")?)?, weight: number(&get(value, "weight")?)? },
        "setLayerWeight" => AnimatorControllerLayerWeight { layer_index: u32_value(&get(value, "layerIndex")?)?, weight: number(&get(value, "weight")?)? },
        "setAimConstraint3D" if value.is_null() => ClearAimConstraint3D,
        "setAimConstraint3D" => {
            let joint_path = get(value, "jointPath")?;
            if !Array::is_array(&joint_path) { return Err(type_error("aim jointPath must be an array")); }
            let joint_path = Array::from(&joint_path).iter().map(|name| string(&name)).collect::<JsResult<Vec<_>>>()?;
            if joint_path.is_empty() { return Err(range_error("aim jointPath must contain at least one name")); }
            let local_axis = vector(&get(value, "localAxis")?)?;
            let model_target = vector(&get(value, "modelTarget")?)?;
            if me_base::Vec3::from_array(local_axis).try_normalize().is_none() { return Err(range_error("aim localAxis must be nonzero")); }
            let weight = scalar(&get(value, "weight")?)?;
            if !(0.0..=1.0).contains(&weight) { return Err(range_error("runtime number out of range")); }
            SetAimConstraint3D { joint_path, local_axis, model_target, weight }
        }
        "setAnimationPaused" => AnimationPaused(boolean(value)?),
        "replayAnimation" => ReplayAnimation,
        "playTimeline" => PlayTimeline,
        "stopTimeline" => StopTimeline,
        "setTimelineTime" => {
            let seconds = scalar(value)?;
            if !seconds.is_finite() || seconds < 0.0 {
                return Err(range_error("timeline time must be finite and >= 0"));
            }
            SetTimelineTime(seconds)
        }
        "setLightIntensity2D" => LightIntensity2D(interval(0.0, 64.0)?),
        "setLightOuterRadius2D" => LightOuterRadius2D(interval(0.0, 1024.0)?),
        "setLightShadows2D" => LightShadows2D(boolean(value)?),
        "setLightSpotAngles2D" => {
            let inner = number(&get(value, "innerAngleDeg")?)?;
            let outer = number(&get(value, "outerAngleDeg")?)?;
            let (inner_angle_deg, outer_angle_deg) = crate::runtime_api::lighting::validate_light_spot_angles_2d(inner, outer)
                .ok_or_else(|| range_error("spot light angles require inner in [0, 360], outer in [1, 360], and inner <= outer"))?;
            LightSpotAngles2D { inner_angle_deg, outer_angle_deg }
        }
        "setLightShadowSoftness2D" => LightShadowSoftness2D(
            crate::runtime_api::lighting::validate_light_shadow_softness_2d(number(value)?)
                .ok_or_else(|| range_error("runtime number out of range"))?,
        ),
        "setLightHeight2D" => LightHeight2D(
            crate::runtime_api::lighting::validate_light_height_2d(number(value)?)
                .ok_or_else(|| range_error("runtime number out of range"))?,
        ),
        "requestReflectionProbeRender" => RequestReflectionProbeRender,
        "setButtonInteractable" => ButtonInteractable(boolean(value)?),
        "setMeshRendererEnabled" => MeshRendererEnabled(boolean(value)?),
        op if crate::material_api::is_write(op) => Material(crate::material_api::parse_write_web(op, value)?),
        op if crate::ui_api::is_write(op) => Ui(crate::ui_api::parse_write_web(op, value)?),
        "setTextColor" => TextColor(vector(value)?.map(|component| component.clamp(0.0, 1.0))),
        "setImageColor" => ImageColor(vector(value)?.map(|component| component.clamp(0.0, 1.0))),
        "setGridColumns" => GridColumns(u32_value(value)?),
        "setGridSpacing" => GridSpacing(vector(value)?),
        "setCanvasInputEnabled" => CanvasInputEnabled(boolean(value)?),
        "setCanvasModal" => CanvasModal(parse_entity(value, None)?),
        "setCanvasFocus" => CanvasFocus(parse_entity(value, None)?),
        "consumeCanvasInput" => ConsumeCanvasInput,
        "setPointerLock" => PointerLock(boolean(value)?),
        "setGamepadVibration" => {
            let values = Array::from(value);
            let values = [number(&values.get(0))?, number(&values.get(1))?, number(&values.get(2))?, number(&values.get(3))?];
            GamepadVibration(crate::GamepadVibration::from_values(values).ok_or_else(|| range_error("invalid gamepad vibration"))?)
        }
        "setGizmoLine" => GizmoLine(crate::ScriptGizmoLine {
            from: vector(&get(value, "from")?)?,
            to: vector(&get(value, "to")?)?,
            color: vector::<4>(&get(value, "color")?)?.map(|channel| channel.clamp(0.0, 1.0)),
        }),
        _ => match super::extended::parse_ik(op, value) {
            Some(result) => return result,
            None => return Err(type_error("unknown script host operation")),
        },
    })
}

fn optional<T>(object: &JsValue, key: &str, convert: impl FnOnce(&JsValue) -> JsResult<T>) -> JsResult<Option<T>> {
    let value = get(object, key)?;
    if value.is_undefined() { Ok(None) } else { convert(&value).map(Some) }
}

fn u32_value(value: &JsValue) -> JsResult<u32> {
    let value = number(value)?;
    if value.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&value) { return Err(range_error("expected a u32")); }
    Ok(value as u32)
}
