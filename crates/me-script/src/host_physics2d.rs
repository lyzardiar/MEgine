use super::{Invocation, Snapshot, StagedOp, parse_entity_ref};
use crate::ScriptRuntimeCommand::{AllowOneWayPassThrough2D, ClearOneWayPassThrough2D};
use rquickjs::{Ctx, IntoJs, Value};
use std::cell::RefCell;

/// Read-only eligibility captured from the host at the callback boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptOneWaySupport2D {
    Unsupported,
    Actor,
    /// Can be used as either the actor or the specific platform.
    Platform,
}

pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, snapshot: &Snapshot, op: &str, actor: &Value<'js>, platform: Option<&Value<'js>>, duration: Option<&Value<'js>>) -> Option<rquickjs::Result<Value<'js>>> {
    let allow = match op {
        "allowOneWayPassThrough" => true,
        "clearOneWayPassThrough" => false,
        _ => return None,
    };
    Some((|| {
        let rejected = || if allow { false.into_js(ctx) } else { Ok(Value::new_undefined(ctx.clone())) };
        let Some(actor) = parse_entity_ref(ctx, actor, false)? else { return rejected(); };
        if !snapshot.entities.get(&actor).is_some_and(|state| state.active && state.one_way_support != ScriptOneWaySupport2D::Unsupported) {
            return rejected();
        }
        let command = if allow {
            let Some(duration) = duration.and_then(Value::as_number).filter(|seconds| seconds.is_finite() && *seconds >= 0.0) else { return rejected(); };
            let platform = match platform {
                Some(value) if value.is_null() => None,
                Some(value) => {
                    let Some(platform) = parse_entity_ref(ctx, value, false)? else { return rejected(); };
                    if platform == actor || !snapshot.entities.get(&platform).is_some_and(|state| state.active && state.one_way_support == ScriptOneWaySupport2D::Platform) {
                        return rejected();
                    }
                    Some(platform)
                }
                None => return rejected(),
            };
            AllowOneWayPassThrough2D { platform, duration_sec: duration.min(f64::from(f32::MAX)) as f32 }
        } else {
            ClearOneWayPassThrough2D
        };
        current.borrow_mut().as_mut().unwrap().ops.push(StagedOp::Runtime(actor, command));
        if allow { true.into_js(ctx) } else { Ok(Value::new_undefined(ctx.clone())) }
    })())
}
