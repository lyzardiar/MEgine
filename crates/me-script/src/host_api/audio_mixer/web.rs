use super::{MixerOutcome, MixerValue, dispatch_mixer};
use super::super::{Invocation, StagedOp, particle_emit::entity_reference};
use crate::{physics_3d::RaycastScope, web_value::{JsResult, get, type_error}};
use me_ecs::Entity;
use std::cell::RefCell;
use wasm_bindgen::JsValue;

pub(in crate::host_api) fn dispatch(current: &RefCell<Option<Invocation>>, scope: &RaycastScope, owner: Option<Entity>, op: &str, args: [&JsValue; 3]) -> JsResult<JsValue> {
    match dispatch_mixer(scope, op, args, |value| {
        if value.is_undefined() { return Ok(owner); }
        if !value.is_object() { return Ok(None); }
        Ok(entity_reference(get(value, "lo")?.as_f64(), get(value, "hi")?.as_f64()))
    })? {
        Some(MixerOutcome::Null) => Ok(JsValue::NULL),
        Some(MixerOutcome::Number(value)) => Ok(value.into()),
        Some(MixerOutcome::Boolean(value)) => Ok(value.into()),
        Some(MixerOutcome::Text(value)) => Ok(value.into()),
        Some(MixerOutcome::Command(command)) => {
            current.borrow_mut().as_mut().expect("active audio invocation").ops.push(StagedOp::Audio(command));
            Ok(true.into())
        }
        None => Err(type_error("unknown script audio operation")),
    }
}

impl MixerValue for JsValue {
    type Error = JsValue;
    fn is_undefined(&self) -> bool { JsValue::is_undefined(self) }
    fn is_null(&self) -> bool { JsValue::is_null(self) }
    fn as_number(&self) -> Option<f64> { self.as_f64() }
    fn as_bool(&self) -> Option<bool> { JsValue::as_bool(self) }
    fn string(&self) -> JsResult<Option<String>> { Ok(self.as_string()) }
}
