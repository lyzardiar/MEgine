//! Lightweight 3D Animator state snapshot and IK weight validation helpers.

#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, Object, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptAnimatorState3D {
    pub current_state: String,
    pub state_time: f32,
    pub normalized_time: f32,
    pub sub_state_path: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptAnimatorState3D {
    pub(crate) fn to_js<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("currentState", self.current_state.as_str())?;
        object.set("stateTime", self.state_time)?;
        object.set("normalizedTime", self.normalized_time)?;
        let path = Array::new(ctx.clone())?;
        for (index, segment) in self.sub_state_path.iter().enumerate() {
            path.set(index, segment.as_str())?;
        }
        object.set("subStatePath", path)?;
        Ok(object)
    }
}

pub fn validate_ik_weight(value: f64) -> Option<f32> {
    (value.is_finite() && (0.0..=1.0).contains(&value)).then_some(value as f32)
}

pub fn validate_rig_constraint_index(value: f64) -> Option<usize> {
    (value.is_finite() && value >= 0.0 && value <= f64::from(u32::MAX) && value.fract() == 0.0)
        .then_some(value as usize)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_foot_ik_weight<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<f32> {
    let number = value
        .as_number()
        .ok_or_else(|| Exception::throw_type(ctx, "expected a numeric IK weight"))?;
    validate_ik_weight(number)
        .ok_or_else(|| Exception::throw_range(ctx, "IK weight must be finite and within [0, 1]"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_rig_constraint_weight<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<(usize, f32)> {
    let obj = value
        .as_object()
        .ok_or_else(|| Exception::throw_range(ctx, "expected { index, weight }"))?;
    let index_val: Value = obj.get("index")?;
    let index_num = index_val
        .as_number()
        .ok_or_else(|| Exception::throw_type(ctx, "expected a numeric rig constraint index"))?;
    let index = validate_rig_constraint_index(index_num)
        .ok_or_else(|| Exception::throw_range(ctx, "rig constraint index must be an integer in [0, u32::MAX]"))?;
    let weight_val: Value = obj.get("weight")?;
    let weight = parse_foot_ik_weight(ctx, weight_val)?;
    Ok((index, weight))
}
