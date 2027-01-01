//! Wave 13 Multiplayer & DLC script host API.

pub const MAX_NET_KEY_BYTES: usize = 64;
pub const MAX_NET_METHOD_BYTES: usize = 64;
pub const MAX_NET_STRING_BYTES: usize = 512;
pub const MAX_NET_PAYLOAD_BYTES: usize = 512;
pub const MAX_NET_ADDR_BYTES: usize = 256;
pub const MAX_DLC_ID_BYTES: usize = 128;
pub const MAX_DLC_PATH_BYTES: usize = 512;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptNetStatus {
    pub role: String,
    pub connected: bool,
    pub peer_id: u32,
    pub rtt_ms: f32,
    pub server_tick: u32,
    pub peer_count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptNetRpc {
    pub net_id: u64,
    pub sender_peer: u32,
    pub method: String,
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptNetPropValue {
    Bool(bool),
    Int(i64),
    Float(f32),
    Vec3([f32; 3]),
    String(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptDlcMountInfo {
    pub id: String,
    pub priority: i32,
    pub entry_count: u32,
}

pub(crate) fn handles(op: &str) -> bool {
    matches!(
        op,
        "netHost" | "netConnect" | "netDisconnect" | "netGetStatus"
            | "netSendRpc" | "netDrainRpcs" | "netSetProp" | "netGetProp" | "netSubmitInput"
            | "dlcListMounted" | "dlcMountPak" | "dlcUnmount" | "dlcReadText"
    )
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "netHost" | "netConnect" | "netDisconnect" | "netSendRpc" | "netDrainRpcs"
            | "netSetProp" | "netSubmitInput" | "dlcMountPak" | "dlcUnmount"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native {
    use super::*;
    use crate::host_api::js_util::{
        can_target_component, read_bounded_string, read_finite_f32, read_int_in_range, read_vec3,
        resolve_target, stage_op, string_value, unpack_pair, vec3_object,
    };
    use crate::host_api::{Invocation, ScriptRuntimeComponent, StagedOp};
    use crate::physics_3d::RaycastScope;
    use rquickjs::{Array, Ctx, Exception, IntoJs, Object, Value};
    use std::cell::RefCell;

    const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;

    fn is_valid_dlc_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 64
            && !id.starts_with("__")
            && id.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
    }

    fn is_valid_dlc_rel_path(path: &str) -> bool {
        if path.is_empty() || path.len() > 256 || path.contains('\0') || path.contains(':') {
            return false;
        }
        if path.starts_with('/') || path.starts_with('\\') {
            return false;
        }
        let normalized = path.replace('\\', "/");
        if normalized.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
            return false;
        }
        normalized.starts_with("dlc/") && normalized.ends_with(".mepak")
    }

    fn is_valid_blake3_hex(hash: &str) -> bool {
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
    }

    fn read_net_prop_value(value: &Value<'_>) -> rquickjs::Result<Result<Option<ScriptNetPropValue>, ()>> {
        if value.is_null() || value.is_undefined() { return Ok(Ok(None)); }
        if let Some(b) = value.as_bool() { return Ok(Ok(Some(ScriptNetPropValue::Bool(b)))); }
        if let Some(i) = value.as_int() { return Ok(Ok(Some(ScriptNetPropValue::Int(i64::from(i))))); }
        if let Some(n) = value.as_number() {
            if !n.is_finite() { return Ok(Err(())); }
            if n.fract() == 0.0 && (-MAX_SAFE_INT..=MAX_SAFE_INT).contains(&n) {
                return Ok(Ok(Some(ScriptNetPropValue::Int(n as i64))));
            }
            let f = n as f32;
            return Ok(f.is_finite().then_some(Some(ScriptNetPropValue::Float(f))).ok_or(()));
        }
        if value.is_string() {
            let Some(text) = string_value(value)? else { return Ok(Err(())); };
            if text.len() > MAX_NET_STRING_BYTES || text.contains('\0') { return Ok(Err(())); }
            return Ok(Ok(Some(ScriptNetPropValue::String(text))));
        }
        if value.is_object() {
            return Ok(read_vec3(value)?.map(|v| Some(ScriptNetPropValue::Vec3(v))).ok_or(()));
        }
        Ok(Err(()))
    }

    fn write_net_prop_value<'js>(ctx: &Ctx<'js>, value: ScriptNetPropValue) -> rquickjs::Result<Value<'js>> {
        match value {
            ScriptNetPropValue::Bool(b) => b.into_js(ctx),
            ScriptNetPropValue::Int(i) => (i as f64).into_js(ctx),
            ScriptNetPropValue::Float(f) if f.is_finite() => f.into_js(ctx),
            ScriptNetPropValue::Float(_) => Ok(Value::new_null(ctx.clone())),
            ScriptNetPropValue::Vec3(v) => vec3_object(ctx, v),
            ScriptNetPropValue::String(s) => s.into_js(ctx),
        }
    }

    pub(crate) fn dispatch<'js>(
        ctx: &Ctx<'js>,
        current: &RefCell<Option<Invocation>>,
        scope: &RaycastScope,
        token: u32,
        op: &str,
        [a, b, c]: [Value<'js>; 3],
    ) -> rquickjs::Result<Value<'js>> {
        let default = {
            let active = current.borrow();
            let Some(invocation) = active.as_ref().filter(|inv| token == 0 || inv.token == token) else {
                return Err(Exception::throw_type(ctx, "script host API requires an active callback"));
            };
            invocation.entity
        };

        match op {
            "netHost" => {
                let Some(port) = read_int_in_range(&a, 0.0, f64::from(u16::MAX)) else { return false.into_js(ctx); };
                stage_op(current, token, StagedOp::NetHost { port: port as u16 }).into_js(ctx)
            }
            "netConnect" => {
                let Some(addr) = read_bounded_string(&a, MAX_NET_ADDR_BYTES)? else { return false.into_js(ctx); };
                stage_op(current, token, StagedOp::NetConnect { addr }).into_js(ctx)
            }
            "netDisconnect" => stage_op(current, token, StagedOp::NetDisconnect).into_js(ctx),
            "netGetStatus" => {
                let status = scope.read(|world, adapter| adapter.net_get_status(world))
                    .unwrap_or_else(|| ScriptNetStatus { role: "offline".into(), ..Default::default() });
                let obj = Object::new(ctx.clone())?;
                obj.set("role", status.role)?;
                obj.set("connected", status.connected)?;
                obj.set("peerId", status.peer_id)?;
                obj.set("rttMs", status.rtt_ms)?;
                obj.set("serverTick", status.server_tick)?;
                obj.set("peerCount", status.peer_count)?;
                Ok(obj.into_value())
            }
            "netSendRpc" => {
                let Some(entity) = resolve_target(&a, default)? else { return false.into_js(ctx); };
                let Some(method) = read_bounded_string(&b, MAX_NET_METHOD_BYTES)? else { return false.into_js(ctx); };
                let (payload_val, target_val) = unpack_pair(ctx, c)?;
                let Some(payload) = string_value(&payload_val)? else { return false.into_js(ctx); };
                if payload.len() > MAX_NET_PAYLOAD_BYTES || payload.contains('\0') { return false.into_js(ctx); }
                let target = if target_val.is_undefined() || target_val.is_null() {
                    "server".to_owned()
                } else {
                    let Some(t) = string_value(&target_val)? else { return false.into_js(ctx); };
                    if !matches!(t.as_str(), "server" | "all" | "owner") { return false.into_js(ctx); }
                    t
                };
                if !can_target_component(scope, entity, ScriptRuntimeComponent::NetworkObject3D) {
                    return false.into_js(ctx);
                }
                stage_op(current, token, StagedOp::NetSendRpc { entity, method, payload, target }).into_js(ctx)
            }
            "netDrainRpcs" => {
                let out = Array::new(ctx.clone())?;
                let filter = if a.is_null() || a.is_undefined() {
                    None
                } else {
                    let Some(entity) = resolve_target(&a, None)? else { return Ok(out.into_value()); };
                    Some(entity)
                };
                let (already_drained, drained_entities) = {
                    let active = current.borrow();
                    let inv = active.as_ref().filter(|inv| token == 0 || inv.token == token);
                    let mut drained_all = false;
                    let mut drained_exact = false;
                    let mut entities = Vec::new();
                    if let Some(inv) = inv {
                        for op in &inv.ops {
                            match op {
                                StagedOp::ClearNetRpcs { entity: None } => drained_all = true,
                                StagedOp::ClearNetRpcs { entity: Some(e) } => {
                                    if filter == Some(*e) {
                                        drained_exact = true;
                                    } else if filter.is_none() {
                                        entities.push(*e);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    (drained_all || drained_exact, entities)
                };
                if already_drained { return Ok(out.into_value()); }
                let rpcs = scope.read(|world, adapter| {
                    let mut rpcs = adapter.peek_net_rpcs(world, filter);
                    if filter.is_none() && !drained_entities.is_empty() {
                        let drained_ids: std::collections::HashSet<u64> = drained_entities
                            .iter()
                            .filter_map(|&e| adapter.net_entity_id(world, e))
                            .collect();
                        if !drained_ids.is_empty() {
                            rpcs.retain(|rpc| !drained_ids.contains(&rpc.net_id));
                        }
                    }
                    rpcs
                }).unwrap_or_default();
                if !rpcs.is_empty() {
                    stage_op(current, token, StagedOp::ClearNetRpcs { entity: filter });
                }
                for (i, rpc) in rpcs.into_iter().enumerate() {
                    let item = Object::new(ctx.clone())?;
                    item.set("netId", rpc.net_id as f64)?;
                    item.set("senderPeer", rpc.sender_peer)?;
                    item.set("method", rpc.method)?;
                    item.set("payload", rpc.payload)?;
                    out.set(i, item)?;
                }
                Ok(out.into_value())
            }
            "netSetProp" => {
                let Some(entity) = resolve_target(&a, default)? else { return false.into_js(ctx); };
                let Some(key) = read_bounded_string(&b, MAX_NET_KEY_BYTES)? else { return false.into_js(ctx); };
                let Ok(value) = read_net_prop_value(&c)? else { return false.into_js(ctx); };
                if !can_target_component(scope, entity, ScriptRuntimeComponent::NetworkObject3D) {
                    return false.into_js(ctx);
                }
                stage_op(current, token, StagedOp::NetSetProp { entity, key, value }).into_js(ctx)
            }
            "netGetProp" => {
                let Some(entity) = resolve_target(&a, default)? else { return Ok(Value::new_null(ctx.clone())); };
                let Some(key) = read_bounded_string(&b, MAX_NET_KEY_BYTES)? else { return Ok(Value::new_null(ctx.clone())); };
                let staged = current.borrow().as_ref().filter(|inv| token == 0 || inv.token == token)
                    .and_then(|inv| inv.ops.iter().rev().find_map(|op| match op {
                        StagedOp::NetSetProp { entity: e, key: k, value } if *e == entity && k == &key => Some(value.clone()),
                        _ => None,
                    }));
                let value = match staged {
                    Some(value) => value,
                    None => scope.read(|world, adapter| adapter.net_get_prop(world, entity, &key)).flatten(),
                };
                match value {
                    Some(value) => write_net_prop_value(ctx, value),
                    None => Ok(Value::new_null(ctx.clone())),
                }
            }
            "netSubmitInput" => {
                let Some(move_axis) = read_vec3(&a)? else { return false.into_js(ctx); };
                let Some(look_yaw) = read_finite_f32(&b) else { return false.into_js(ctx); };
                let Some(buttons) = read_int_in_range(&c, 0.0, f64::from(u32::MAX)) else { return false.into_js(ctx); };
                stage_op(current, token, StagedOp::NetSubmitInput { move_axis, look_yaw, buttons: buttons as u32 }).into_js(ctx)
            }
            "dlcListMounted" => {
                let out = Array::new(ctx.clone())?;
                for (i, info) in scope.read(|world, adapter| adapter.dlc_list_mounted(world)).unwrap_or_default().into_iter().enumerate() {
                    let item = Object::new(ctx.clone())?;
                    item.set("id", info.id)?;
                    item.set("priority", info.priority)?;
                    item.set("entryCount", info.entry_count)?;
                    out.set(i, item)?;
                }
                Ok(out.into_value())
            }
            "dlcMountPak" => {
                let Some(id) = string_value(&a)? else { return false.into_js(ctx); };
                if !is_valid_dlc_id(&id) { return false.into_js(ctx); }
                let Some(rel_path) = string_value(&b)? else { return false.into_js(ctx); };
                if !is_valid_dlc_rel_path(&rel_path) { return false.into_js(ctx); }
                let (hash_val, priority_val) = unpack_pair(ctx, c)?;
                let expected_blake3 = if hash_val.is_undefined() || hash_val.is_null() {
                    None
                } else {
                    let Some(hash) = string_value(&hash_val)? else { return false.into_js(ctx); };
                    if !is_valid_blake3_hex(&hash) { return false.into_js(ctx); }
                    Some(hash)
                };
                let priority = if priority_val.is_undefined() || priority_val.is_null() {
                    1
                } else {
                    let Some(p) = read_int_in_range(&priority_val, f64::from(i32::MIN), f64::from(i32::MAX)) else {
                        return false.into_js(ctx);
                    };
                    p as i32
                };
                stage_op(current, token, StagedOp::DlcMountPak { id, rel_path, expected_blake3, priority }).into_js(ctx)
            }
            "dlcUnmount" => {
                let Some(id) = read_bounded_string(&a, MAX_DLC_ID_BYTES)? else { return false.into_js(ctx); };
                stage_op(current, token, StagedOp::DlcUnmount { id }).into_js(ctx)
            }
            "dlcReadText" => {
                let Some(virtual_path) = read_bounded_string(&a, MAX_DLC_PATH_BYTES)? else { return Ok(Value::new_null(ctx.clone())); };
                match scope.read(|world, adapter| adapter.dlc_read_text(world, &virtual_path)).flatten() {
                    Some(text) => text.into_js(ctx),
                    None => Ok(Value::new_null(ctx.clone())),
                }
            }
            _ => unreachable!("wave13_api op checked via handles()"),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web {
    use wasm_bindgen::JsValue;

    pub(crate) fn dispatch(op: &str) -> Result<JsValue, JsValue> {
        Ok(match op {
            "netDrainRpcs" | "dlcListMounted" => js_sys::Array::new().into(),
            "netGetProp" | "dlcReadText" => JsValue::NULL,
            "netGetStatus" => {
                let obj = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&obj, &"role".into(), &"offline".into());
                let _ = js_sys::Reflect::set(&obj, &"connected".into(), &false.into());
                let _ = js_sys::Reflect::set(&obj, &"peerId".into(), &0.into());
                let _ = js_sys::Reflect::set(&obj, &"rttMs".into(), &0.into());
                let _ = js_sys::Reflect::set(&obj, &"serverTick".into(), &0.into());
                let _ = js_sys::Reflect::set(&obj, &"peerCount".into(), &0.into());
                obj.into()
            }
            _ => JsValue::from(false),
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "wave13_api_tests.rs"]
mod tests;
