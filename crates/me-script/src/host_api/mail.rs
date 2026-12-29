use super::{Invocation, StagedOp};
use crate::{mailbox::{Command, Event, Mailbox, Timer, MAX_CALLBACK_OPS, MAX_DATA_BYTES}, physics_3d::{RaycastScope, SCRIPT_ENTITY_WORLD}};
use me_ecs::Entity;

pub(super) fn handles(op: &str) -> bool { matches!(op, "sendEvent" | "setTimer" | "cancelTimer") }

enum Request { Send(Entity, u32, String, String), Set(f64, bool, String), Cancel(u32) }

fn valid_world(stamp: Option<&str>) -> bool {
    stamp.is_none_or(|stamp| stamp.parse::<usize>().ok().is_some_and(|id| SCRIPT_ENTITY_WORLD.get() == Some(id)))
}

fn id(number: f64) -> Option<u32> {
    ((0.0..=f64::from(u32::MAX)).contains(&number) && number.fract() == 0.0).then_some(number as u32)
}

fn stage(invocation: &mut Invocation, scope: &RaycastScope, request: Request) -> Option<u32> {
    let key = invocation.mail_slot?;
    let pending = || invocation.ops.iter().filter_map(|op| if let StagedOp::Mail(command) = op { Some(command) } else { None });
    if pending().count() >= MAX_CALLBACK_OPS { return None; }
    let (command, result) = scope.read(|world, _| {
        let mailbox = world.get_resource::<Mailbox>()?;
        let owner = mailbox.route(key)?;
        match request {
            Request::Send(target, slot_id, name, data) => {
                if !(1..=64).contains(&name.len()) || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
                    || data.len() > MAX_DATA_BYTES || !mailbox.has_room_for_events(pending().filter(|op| matches!(op, Command::Send(_))).count()) {
                    return None;
                }
                let target = mailbox.route((target, slot_id))?;
                Some((Command::Send(Event { source: owner, target, name, data }), 1))
            }
            Request::Set(delay, repeat, data) => {
                if !(0.0..=3600.0).contains(&delay) || (repeat && delay == 0.0) || data.len() > MAX_DATA_BYTES { return None; }
                let id = mailbox.reserve_timer(pending().filter(|op| matches!(op, Command::Schedule(_))).count())?;
                Some((Command::Schedule(Timer { owner, id, delay, repeat, data }), id))
            }
            Request::Cancel(id) => {
                let exists = pending().rev().find_map(|op| match op {
                    Command::Schedule(timer) if timer.id == id => Some(true),
                    Command::Cancel(_, canceled) if *canceled == id => Some(false),
                    _ => None,
                }).unwrap_or_else(|| mailbox.owns_timer(owner, id));
                exists.then_some((Command::Cancel(owner, id), 1))
            }
        }
    }).flatten()?;
    invocation.ops.push(StagedOp::Mail(command));
    Some(result)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn native<'js>(ctx: &rquickjs::Ctx<'js>, current: &std::cell::RefCell<Option<Invocation>>, scope: &RaycastScope, token: u32, op: &str, args: [rquickjs::Value<'js>; 3]) -> rquickjs::Result<rquickjs::Value<'js>> {
    use rquickjs::{Exception, FromJs, IntoJs, Value};
    let [a, b, c] = args;
    let decoded = (|| -> rquickjs::Result<Option<Request>> {
        let request = match op {
            "sendEvent" => {
                let Some(target) = a.as_object() else { return Ok(None); };
                let stamp = target.get::<_, Value>("__meWorld")?;
                if !stamp.is_undefined() && !valid_world(Some(&String::from_js(ctx, stamp)?)) { return Ok(None); }
                let Some(target) = super::parse_target(ctx, a, None)? else { return Ok(None); };
                let Some(slot) = b.as_number().and_then(id) else { return Ok(None); };
                let Some(parts) = c.as_array() else { return Ok(None); };
                Request::Send(target, slot, parts.get(0)?, parts.get(1)?)
            }
            "setTimer" => {
                let (Some(delay), Some(repeat)) = (a.as_number(), b.as_bool()) else { return Ok(None); };
                Request::Set(delay, repeat, String::from_js(ctx, c)?)
            }
            "cancelTimer" => {
                let Some(timer_id) = a.as_number().and_then(id) else { return Ok(None); };
                Request::Cancel(timer_id)
            }
            _ => unreachable!(),
        };
        Ok(Some(request))
    })()?;
    let mut active = current.borrow_mut();
    let invocation = active.as_mut().filter(|invocation| invocation.token == token)
        .ok_or_else(|| Exception::throw_type(ctx, "script host API requires an active callback"))?;
    let result = decoded.and_then(|request| stage(invocation, scope, request));
    if op == "setTimer" { result.map_or_else(|| Ok(Value::new_null(ctx.clone())), |id| id.into_js(ctx)) } else { result.is_some().into_js(ctx) }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn web(current: &std::cell::RefCell<Option<Invocation>>, scope: &RaycastScope, token: u32, op: &str, args: [wasm_bindgen::JsValue; 3]) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
    use crate::web_value::{get, parse_entity, type_error};
    use wasm_bindgen::JsValue;
    let [a, b, c] = args;
    let decode = || -> Option<Request> {
        Some(match op {
            "sendEvent" => {
                let stamp = get(&a, "__meWorld").ok()?;
                if !stamp.is_undefined() && !valid_world(Some(&stamp.as_string()?)) { return None; }
                Request::Send(parse_entity(&a, None).ok()??, id(b.as_f64()?)?, get(&c, "0").ok()?.as_string()?, get(&c, "1").ok()?.as_string()?)
            }
            "setTimer" => Request::Set(a.as_f64()?, b.as_bool()?, c.as_string()?),
            "cancelTimer" => Request::Cancel(id(a.as_f64()?)?),
            _ => unreachable!(),
        })
    };
    let request = decode();
    let mut active = current.borrow_mut();
    let invocation = active.as_mut().filter(|invocation| invocation.token == token)
        .ok_or_else(|| type_error("script host API requires an active callback"))?;
    let result = request.and_then(|request| stage(invocation, scope, request));
    Ok(if op == "setTimer" { result.map_or(JsValue::NULL, JsValue::from) } else { result.is_some().into() })
}
