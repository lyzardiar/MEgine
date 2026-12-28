//! No-op navigation API stubs compiled when feature `navigation` is disabled.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptAgentStatus3D;

#[derive(Default)]
#[cfg_attr(not(target_arch = "wasm32"), derive(PartialEq))]
pub(crate) struct NavMeshSnapshot;

pub(crate) fn handles(_op: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_write(_op: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native {
    use rquickjs::{Ctx, Result, Value};
    use std::cell::RefCell;

    pub(crate) fn dispatch<'js>(
        ctx: &Ctx<'js>,
        _current: &RefCell<Option<crate::host_api::Invocation>>,
        _token: u64,
        _op: &str,
        _args: [Value<'js>; 3],
    ) -> Result<Value<'js>> {
        Ok(Value::new_undefined(ctx.clone()))
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web {
    use std::cell::RefCell;
    use wasm_bindgen::JsValue;

    pub(crate) fn dispatch(
        _current: &RefCell<Option<crate::host_api::Invocation>>,
        _snapshot: &crate::host_api::NavigationSnapshot,
        _entity: Option<me_ecs::Entity>,
        _op: &str,
        _args: [&JsValue; 3],
    ) -> Result<JsValue, JsValue> {
        Ok(JsValue::NULL)
    }
}
