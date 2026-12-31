//! Write-operation parsing helpers extracted from `dispatch.rs`.

use super::parse_target;
use crate::canvas_controls::parse_canvas_write;
use crate::host_api::{MAX_TEXT_BYTES, Snapshot, StagedOp, array};
use crate::physics_3d::unsigned_mask;
use crate::runtime_api::{ScriptRuntimeCommand, parse_runtime_write};
use me_ecs::{Entity, LocalTransform};
use rquickjs::{Array, Ctx, Exception, FromJs, Object, Value};

pub(super) fn parse_write<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    target: Option<Entity>,
    value: Value<'js>,
    notify: Option<Value<'js>>,
    snapshot: &Snapshot,
    reload: bool,
) -> rquickjs::Result<Option<StagedOp>> {
    if matches!(op, "setSliderValue" | "setToggleOn" | "setDropdownValue" | "setDropdownOptions") {
        let (command, notify) = parse_canvas_write(ctx, op, value, notify)?;
        return Ok(target.map(|entity| StagedOp::Canvas(entity, command, notify)));
    }
    if op == "setCollisionMask3D" {
        let mask = unsigned_mask(ctx, value)?;
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::CollisionMask3D(mask))));
    }
    if op == "moveCharacter3D" {
        let displacement = finite_vector(ctx, value, "non-finite character displacement")?;
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::MoveCharacter3D(displacement))));
    }
    if op == "enableRagdoll" {
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::EnableRagdoll3D)));
    }
    if op == "disableRagdoll" {
        let blend_duration = if value.is_null() || value.is_undefined() {
            None
        } else {
            let secs = f64::from_js(ctx, value)?;
            if !secs.is_finite() || secs < 0.0 || secs > f64::from(f32::MAX) {
                return Err(Exception::throw_range(ctx, "ragdoll blendDuration must be finite and non-negative"));
            }
            Some(secs as f32)
        };
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::DisableRagdoll3D { blend_duration })));
    }
    if op == "applyRagdollImpulse" {
        let spec = Object::from_js(ctx, value)?;
        let bone_val: Value = spec.get("bone")?;
        let bone = if let Some(name) = bone_val.as_string() {
            crate::ScriptRagdollBone::Name(name.to_string()?)
        } else if let Some(idx) = bone_val.as_number() {
            if !idx.is_finite() || idx < 0.0 || idx.fract() != 0.0 || idx > usize::MAX as f64 {
                return Err(Exception::throw_range(ctx, "ragdoll bone index must be a non-negative integer"));
            }
            crate::ScriptRagdollBone::Index(idx as usize)
        } else {
            return Err(Exception::throw_type(ctx, "ragdoll bone must be a string name or integer index"));
        };
        let impulse = finite_vector::<3>(ctx, spec.get("impulse")?, "non-finite ragdoll impulse")?;
        let point_val: Value = spec.get("worldPoint")?;
        let world_point = if point_val.is_null() || point_val.is_undefined() {
            None
        } else {
            Some(finite_vector::<3>(ctx, point_val, "non-finite ragdoll worldPoint")?)
        };
        return Ok(target.map(|entity| StagedOp::Runtime(entity, ScriptRuntimeCommand::ApplyRagdollImpulse3D { bone, impulse, world_point })));
    }
    let Some(target) = target else { return Ok(None); };
    let operation = match op {
        "setSpotLight" => {
            let light = Object::from_js(ctx, value)?;
            let inner: f32 = light.get("innerAngleDeg")?;
            let outer: f32 = light.get("outerAngleDeg")?;
            let color = checked_vector::<3>(ctx, light.get("color")?, "non-finite spot light color", true)?;
            if !inner.is_finite() || !outer.is_finite() { return Err(Exception::throw_range(ctx, "non-finite spot light angles")); }
            StagedOp::Runtime(target, ScriptRuntimeCommand::SpotLight { inner, outer, color })
        }
        "setPosition" => StagedOp::Position(target, finite_vector(ctx, value, "non-finite transform")?),
        "setAnchoredPosition" => StagedOp::AnchoredPosition(target, finite_vector(ctx, value, "non-finite anchored position")?),
        "setFixedRect" => {
            if snapshot.entities.get(&target).and_then(|entry| entry.fixed_rect).is_none() { return Ok(None); }
            let values = Array::from_js(ctx, value)?;
            if values.len() != 4 { return Err(Exception::throw_range(ctx, "expected [width, height, pivotX, pivotY]")); }
            let rect = crate::ScriptFixedRect::new([values.get(0)?, values.get(1)?, values.get(2)?, values.get(3)?])
                .ok_or_else(|| Exception::throw_range(ctx, "fixed RectTransform size or pivot out of range"))?;
            StagedOp::FixedRect(target, rect)
        }
        "setRectRotation" => {
            let degrees = f32::from_js(ctx, value)?;
            if !degrees.is_finite() { return Err(Exception::throw_range(ctx, "non-finite RectTransform rotation")); }
            StagedOp::RectRotation(target, degrees)
        }
        "setTransform" => {
            let trs = Object::from_js(ctx, value)?;
            let position: Value = trs.get("position")?;
            let position = if position.is_undefined() { trs.get("translation")? } else { position };
            StagedOp::Transform(target, LocalTransform {
                translation: finite_vector(ctx, position, "non-finite transform")?,
                rotation: finite_vector(ctx, trs.get("rotation")?, "non-finite transform")?,
                scale: finite_vector(ctx, trs.get("scale")?, "non-finite transform")?,
                ..LocalTransform::IDENTITY
            })
        }
        "setText" => {
            let text = String::from_js(ctx, value)?;
            if text.len() > MAX_TEXT_BYTES { return Err(Exception::throw_range(ctx, "text exceeds 16 KiB")); }
            StagedOp::Text(target, text)
        }
        "setSpriteOrder" => {
            let order = f64::from_js(ctx, value)?;
            if !order.is_finite() { return Err(Exception::throw_range(ctx, "non-finite sprite order")); }
            if reload && (!(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&order) || order.fract() != 0.0) {
                return Err(Exception::throw_range(ctx, "reload sprite order must be an i32 integer"));
            }
            StagedOp::SpriteOrder(target, order as i32)
        }
        "setSpriteColor" => StagedOp::SpriteColor(target, checked_vector::<4>(ctx, value, "non-finite sprite color", reload)?.map(|value| value.clamp(0.0, 1.0))),
        "setActive" => StagedOp::Active(target, bool::from_js(ctx, value)?),
        "setFixedJointConnectedBody" => {
            let binding = if value.is_null() { None } else {
                if value.is_undefined() { return Err(Exception::throw_type(ctx, "expected an entity reference")); }
                let Some(body) = parse_target(ctx, value, None)? else { return Ok(None); };
                if body == target { return Err(Exception::throw_range(ctx, "self-connected joint")); }
                let Some(stable_id) = snapshot.entities.get(&body).and_then(|body| body.stable_id) else { return Ok(None); };
                Some((body, stable_id))
            };
            StagedOp::Runtime(target, ScriptRuntimeCommand::FixedJointConnectedBody(binding))
        }
        _ => StagedOp::Runtime(target, parse_runtime_write(ctx, op, value)?),
    };
    Ok(Some(operation))
}

pub(crate) fn finite_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, message: &str) -> rquickjs::Result<[f32; N]> {
    checked_vector(ctx, value, message, false)
}

fn checked_vector<'js, const N: usize>(ctx: &Ctx<'js>, value: Value<'js>, message: &str, unit_range: bool) -> rquickjs::Result<[f32; N]> {
    let array = Array::from_js(ctx, value)?;
    if array.len() != N { return Err(Exception::throw_range(ctx, "incorrect vector length")); }
    let mut values = [0.0; N];
    for (index, slot) in values.iter_mut().enumerate() {
        let component = array.get::<f64>(index)?;
        if unit_range && !(0.0..=1.0).contains(&component) { return Err(Exception::throw_range(ctx, "reload sprite color channels must be between 0 and 1")); }
        *slot = component as f32;
        if !slot.is_finite() { return Err(Exception::throw_range(ctx, message)); }
    }
    Ok(values)
}

pub(super) fn transform_object<'js>(ctx: &Ctx<'js>, transform: LocalTransform) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    let position = array(ctx, transform.translation)?;
    object.set("position", position.clone())?;
    object.set("translation", position)?;
    object.set("rotation", array(ctx, transform.rotation)?)?;
    object.set("scale", array(ctx, transform.scale)?)?;
    Ok(object)
}
