//! QuickJS host bridge exposing the frozen `MENet` global object.

use crate::net::{
    NetClient,
    http::{HttpRequest, HttpResponse, MAX_HTTP_REQUEST_BYTES},
    websocket::{WsEvent, WsEventKind},
    ws_frame::MAX_WS_MESSAGE_BYTES,
};
use rquickjs::{
    Array, ArrayBuffer, Ctx, Exception, Function, IntoJs, Object, TypedArray, Value,
    function::Opt, object::Property,
};
use std::{cell::RefCell, rc::Rc};

pub(in crate::host_api) fn install<'js>(
    ctx: &Ctx<'js>,
    guard: impl Fn(&Ctx<'js>) -> rquickjs::Result<()> + 'js,
) -> rquickjs::Result<()> {
    install_with_client(ctx, guard, NetClient::new())
}

fn install_with_client<'js>(
    ctx: &Ctx<'js>,
    guard: impl Fn(&Ctx<'js>) -> rquickjs::Result<()> + 'js,
    client: NetClient,
) -> rquickjs::Result<()> {
    let state = Rc::new(RefCell::new(client));
    let call = Function::new(
        ctx.clone(),
        move |ctx: Ctx<'js>, group: String, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>, c: Opt<Value<'js>>| {
            guard(&ctx)?;
            match (group.as_str(), op.as_str()) {
                ("http", "request") => {
                    let req = parse_http_request(&ctx, a.0)?;
                    let id = state
                        .borrow_mut()
                        .http
                        .request(req)
                        .map_err(|err| Exception::throw_type(&ctx, &err))?;
                    (id as f64).into_js(&ctx)
                }
                ("http", "poll") => {
                    let freeze = require_fn(&ctx, b.0, "Object.freeze")?;
                    let create = require_fn(&ctx, c.0, "Object.create")?;
                    match a.0 {
                        None => poll_http_all(&ctx, &state, &freeze, &create),
                        Some(v) if v.is_undefined() || v.is_null() => {
                            poll_http_all(&ctx, &state, &freeze, &create)
                        }
                        Some(v) => {
                            let id = parse_positive_id(&ctx, v, "requestId")?;
                            let resp = state.borrow_mut().http.poll_one(id);
                            match resp {
                                Some(resp) => http_response_to_js(&ctx, resp, &freeze, &create),
                                None => Ok(Value::new_null(ctx)),
                            }
                        }
                    }
                }
                ("http", "cancel") => {
                    let id = parse_positive_id(
                        &ctx,
                        a.0.ok_or_else(|| Exception::throw_type(&ctx, "Expected requestId"))?,
                        "requestId",
                    )?;
                    state.borrow_mut().http.cancel(id).into_js(&ctx)
                }
                ("http", "activeCount") => (state.borrow_mut().http.active_count() as u32).into_js(&ctx),
                ("ws", "connect") => {
                    let url = match a.0 {
                        Some(ref v) => match v.as_string() {
                            Some(s) => s.to_string()?,
                            None => return Err(Exception::throw_type(&ctx, "Expected WebSocket URL string")),
                        },
                        None => return Err(Exception::throw_type(&ctx, "Expected WebSocket URL string")),
                    };
                    let (headers, timeout_ms) = parse_ws_options(&ctx, b.0)?;
                    let id = state
                        .borrow_mut()
                        .ws
                        .connect(&url, headers, timeout_ms)
                        .map_err(|err| Exception::throw_type(&ctx, &err))?;
                    (id as f64).into_js(&ctx)
                }
                ("ws", "send") => {
                    let id = parse_positive_id(
                        &ctx,
                        a.0.ok_or_else(|| Exception::throw_type(&ctx, "Expected socketId"))?,
                        "socketId",
                    )?;
                    let data = b
                        .0
                        .ok_or_else(|| Exception::throw_type(&ctx, "Expected string or Uint8Array payload"))?;
                    let sent = if let Some(s) = data.as_string() {
                        state.borrow().ws.send_text(id, s.to_string()?)
                    } else if let Some(bytes) = read_uint8_array(&ctx, data, MAX_WS_MESSAGE_BYTES)? {
                        state.borrow().ws.send_binary(id, bytes)
                    } else {
                        return Err(Exception::throw_type(
                            &ctx,
                            "WebSocket send payload must be a string or Uint8Array",
                        ));
                    };
                    sent.map_err(|err| Exception::throw_type(&ctx, &err))?.into_js(&ctx)
                }
                ("ws", "close") => {
                    let id = parse_positive_id(
                        &ctx,
                        a.0.ok_or_else(|| Exception::throw_type(&ctx, "Expected socketId"))?,
                        "socketId",
                    )?;
                    let code = match b.0 {
                        None => 1000u16,
                        Some(v) if v.is_undefined() || v.is_null() => 1000u16,
                        Some(v) => parse_u64(&ctx, v, "code")
                            .and_then(|n| u16::try_from(n).map_err(|_| Exception::throw_range(&ctx, "Invalid close code")))?,
                    };
                    let reason = match c.0 {
                        None => String::new(),
                        Some(v) if v.is_undefined() || v.is_null() => String::new(),
                        Some(v) => v
                            .as_string()
                            .ok_or_else(|| Exception::throw_type(&ctx, "Close reason must be a string"))?
                            .to_string()?,
                    };
                    state
                        .borrow()
                        .ws
                        .close(id, code, reason)
                        .map_err(|err| Exception::throw_type(&ctx, &err))?
                        .into_js(&ctx)
                }
                ("ws", "poll") => {
                    let id = match a.0 {
                        None => None,
                        Some(v) if v.is_undefined() || v.is_null() => None,
                        Some(v) => Some(parse_positive_id(&ctx, v, "socketId")?),
                    };
                    let freeze = require_fn(&ctx, b.0, "Object.freeze")?;
                    let events = state.borrow_mut().ws.poll(id);
                    let arr = Array::new(ctx.clone())?;
                    for (idx, ev) in events.into_iter().enumerate() {
                        arr.set(idx, ws_event_to_js(&ctx, ev, &freeze)?)?;
                    }
                    freeze.call((arr.into_value(),))
                }
                ("ws", "state") => {
                    let id = parse_positive_id(
                        &ctx,
                        a.0.ok_or_else(|| Exception::throw_type(&ctx, "Expected socketId"))?,
                        "socketId",
                    )?;
                    state.borrow().ws.state(id).as_str().into_js(&ctx)
                }
                ("ws", "activeCount") => (state.borrow().ws.active_count() as u32).into_js(&ctx),
                _ => Err(Exception::throw_type(&ctx, "Unknown MENet operation")),
            }
        },
    )?;

    let factory: Function = ctx.eval(
        r#"(call) => {
            const freeze = Object.freeze;
            const create = Object.create;
            return freeze({
                http: freeze({
                    request: (opts) => call("http", "request", opts),
                    poll: (requestId) => call("http", "poll", requestId, freeze, create),
                    cancel: (requestId) => call("http", "cancel", requestId),
                    activeCount: () => call("http", "activeCount"),
                }),
                websocket: freeze({
                    connect: (url, options) => call("ws", "connect", url, options),
                    send: (socketId, data) => call("ws", "send", socketId, data),
                    close: (socketId, code, reason) => call("ws", "close", socketId, code, reason),
                    poll: (socketId) => call("ws", "poll", socketId, freeze),
                    state: (socketId) => call("ws", "state", socketId),
                    activeCount: () => call("ws", "activeCount"),
                }),
            });
        }"#,
    )?;
    let api: Object = factory.call((call,))?;
    ctx.globals().prop("MENet", Property::from(api))
}

fn require_fn<'js>(
    ctx: &Ctx<'js>,
    val: Option<Value<'js>>,
    label: &str,
) -> rquickjs::Result<Function<'js>> {
    val.and_then(Value::into_function)
        .ok_or_else(|| Exception::throw_type(ctx, &format!("Missing captured intrinsic {label}")))
}

fn parse_u64<'js>(ctx: &Ctx<'js>, value: Value<'js>, name: &str) -> rquickjs::Result<u64> {
    let Some(num) = value.as_number() else {
        return Err(Exception::throw_type(ctx, &format!("{name} must be a number")));
    };
    if !num.is_finite() || num.fract() != 0.0 || num < 0.0 || num > (1u64 << 53) as f64 {
        return Err(Exception::throw_range(ctx, &format!("{name} must be a non-negative integer")));
    }
    Ok(num as u64)
}

fn parse_positive_id<'js>(ctx: &Ctx<'js>, value: Value<'js>, name: &str) -> rquickjs::Result<u64> {
    let id = parse_u64(ctx, value, name)?;
    if id == 0 {
        return Err(Exception::throw_range(ctx, &format!("{name} must be a positive integer")));
    }
    Ok(id)
}

fn read_uint8_array<'js>(
    ctx: &Ctx<'js>,
    value: Value<'js>,
    max_bytes: usize,
) -> rquickjs::Result<Option<Vec<u8>>> {
    let Ok(arr) = TypedArray::<u8>::from_value(value) else {
        return Ok(None);
    };
    // SAFETY: Single-threaded QuickJS callback; no JS runs while checking length and copying.
    let Some(bytes) = (unsafe { arr.as_bytes() }) else {
        return Ok(None);
    };
    if bytes.len() > max_bytes {
        return Err(Exception::throw_range(
            ctx,
            &format!("Binary payload exceeds {max_bytes} bytes limit"),
        ));
    }
    Ok(Some(bytes.to_vec()))
}

fn parse_headers<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Vec<(String, String)>> {
    if value.is_undefined() || value.is_null() {
        return Ok(Vec::new());
    }
    let Some(obj) = value.as_object() else {
        return Err(Exception::throw_type(ctx, "headers must be a plain object"));
    };
    let mut headers = Vec::new();
    for entry in obj.props::<String, Value<'js>>() {
        if headers.len() >= crate::net::MAX_HEADERS {
            return Err(Exception::throw_range(
                ctx,
                &format!("headers count exceeds limit ({})", crate::net::MAX_HEADERS),
            ));
        }
        let (key, val) = entry?;
        let text = val
            .as_string()
            .ok_or_else(|| Exception::throw_type(ctx, "header values must be strings"))?
            .to_string()?;
        headers.push((key, text));
    }
    Ok(headers)
}

fn parse_http_request<'js>(ctx: &Ctx<'js>, arg: Option<Value<'js>>) -> rquickjs::Result<HttpRequest> {
    let Some(obj) = arg.and_then(|v| v.into_object()) else {
        return Err(Exception::throw_type(ctx, "Expected HTTP request options object"));
    };
    let url_val: Value = obj.get("url")?;
    let url = url_val
        .as_string()
        .ok_or_else(|| Exception::throw_type(ctx, "HTTP request url must be a string"))?
        .to_string()?;
    let method = match obj.get::<_, Value>("method")? {
        v if v.is_undefined() || v.is_null() => "GET".to_owned(),
        v => v
            .as_string()
            .ok_or_else(|| Exception::throw_type(ctx, "HTTP method must be a string"))?
            .to_string()?,
    };
    let headers = parse_headers(ctx, obj.get::<_, Value>("headers")?)?;
    let body = match obj.get::<_, Value>("body")? {
        v if v.is_undefined() || v.is_null() => None,
        v => {
            if let Some(s) = v.as_string() {
                Some(s.to_string()?.into_bytes())
            } else if let Some(bytes) = read_uint8_array(ctx, v, MAX_HTTP_REQUEST_BYTES)? {
                Some(bytes)
            } else {
                return Err(Exception::throw_type(ctx, "HTTP body must be a string or Uint8Array"));
            }
        }
    };
    let timeout_ms = match obj.get::<_, Value>("timeoutMs")? {
        v if v.is_undefined() || v.is_null() => None,
        v => Some(parse_u64(ctx, v, "timeoutMs")?),
    };
    let max_redirects = match obj.get::<_, Value>("maxRedirects")? {
        v if v.is_undefined() || v.is_null() => None,
        v => Some(
            u32::try_from(parse_u64(ctx, v, "maxRedirects")?)
                .map_err(|_| Exception::throw_range(ctx, "maxRedirects out of range"))?,
        ),
    };
    Ok(HttpRequest { url, method, headers, body, timeout_ms, max_redirects })
}

fn parse_ws_options<'js>(
    ctx: &Ctx<'js>,
    arg: Option<Value<'js>>,
) -> rquickjs::Result<(Vec<(String, String)>, Option<u64>)> {
    let Some(val) = arg.filter(|v| !v.is_undefined() && !v.is_null()) else {
        return Ok((Vec::new(), None));
    };
    let Some(obj) = val.as_object() else {
        return Err(Exception::throw_type(ctx, "WebSocket options must be an object"));
    };
    let headers = parse_headers(ctx, obj.get::<_, Value>("headers")?)?;
    let timeout_ms = match obj.get::<_, Value>("timeoutMs")? {
        v if v.is_undefined() || v.is_null() => None,
        v => Some(parse_u64(ctx, v, "timeoutMs")?),
    };
    Ok((headers, timeout_ms))
}

fn poll_http_all<'js>(
    ctx: &Ctx<'js>,
    state: &Rc<RefCell<NetClient>>,
    freeze: &Function<'js>,
    create: &Function<'js>,
) -> rquickjs::Result<Value<'js>> {
    let list = state.borrow_mut().http.poll_all();
    let arr = Array::new(ctx.clone())?;
    for (idx, resp) in list.into_iter().enumerate() {
        arr.set(idx, http_response_to_js(ctx, resp, freeze, create)?)?;
    }
    freeze.call((arr.into_value(),))
}

fn http_response_to_js<'js>(
    ctx: &Ctx<'js>,
    resp: HttpResponse,
    freeze: &Function<'js>,
    create: &Function<'js>,
) -> rquickjs::Result<Value<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("id", resp.id as f64)?;
    obj.set("ok", resp.ok)?;
    obj.set("status", resp.status as u32)?;
    obj.set("statusText", resp.status_text)?;
    let headers: Object = create.call((Value::new_null(ctx.clone()),))?;
    let mut merged = std::collections::BTreeMap::<String, String>::new();
    for (name, value) in resp.headers {
        let key = name.to_ascii_lowercase();
        merged
            .entry(key)
            .and_modify(|existing| {
                existing.push_str(", ");
                existing.push_str(&value);
            })
            .or_insert(value);
    }
    for (key, value) in merged {
        headers.set(key, value)?;
    }
    let frozen_headers: Value = freeze.call((headers.into_value(),))?;
    obj.set("headers", frozen_headers)?;
    obj.set("body", resp.body)?;
    match resp.error {
        Some(err) => obj.set("error", err)?,
        None => obj.set("error", Value::new_null(ctx.clone()))?,
    }
    obj.set("cancelled", resp.cancelled)?;
    freeze.call((obj.into_value(),))
}

fn ws_event_to_js<'js>(
    ctx: &Ctx<'js>,
    ev: WsEvent,
    freeze: &Function<'js>,
) -> rquickjs::Result<Value<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("socketId", ev.socket_id as f64)?;
    match ev.kind {
        WsEventKind::Open => {
            obj.set("type", "open")?;
        }
        WsEventKind::Message { data, is_binary } => {
            obj.set("type", "message")?;
            obj.set("isBinary", is_binary)?;
            if is_binary {
                let ab = ArrayBuffer::new_copy(ctx.clone(), data)?;
                obj.set("data", TypedArray::<u8>::from_arraybuffer(ab)?)?;
            } else {
                let text = String::from_utf8_lossy(&data).into_owned();
                obj.set("data", text)?;
            }
        }
        WsEventKind::Close { code, reason } => {
            obj.set("type", "close")?;
            obj.set("code", code as u32)?;
            obj.set("reason", reason)?;
        }
        WsEventKind::Error(error) => {
            obj.set("type", "error")?;
            obj.set("error", error)?;
        }
    }
    freeze.call((obj.into_value(),))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menet_is_frozen_and_read_only_guard_blocks_all_operations() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let ctx_ok = rquickjs::Context::full(&runtime).unwrap();
        ctx_ok.with(|ctx| {
            install_with_client(&ctx, |_| Ok(()), NetClient::with_loopback_only(true)).unwrap();
            let frozen: bool = ctx
                .eval("Object.isFrozen(MENet) && Object.isFrozen(MENet.http) && Object.isFrozen(MENet.websocket)")
                .unwrap();
            assert!(frozen);
            let counts: String = ctx
                .eval("[MENet.http.activeCount(), MENet.websocket.activeCount(), MENet.websocket.state(1)].join(',')")
                .unwrap();
            assert_eq!(counts, "0,0,closed");
        });

        let ctx_ro = rquickjs::Context::full(&runtime).unwrap();
        ctx_ro.with(|ctx| {
            install_with_client(
                &ctx,
                |ctx| Err(Exception::throw_type(ctx, "Network operations are disabled during debugger evaluation")),
                NetClient::with_loopback_only(true),
            )
            .unwrap();
            for expr in [
                "MENet.http.request({ url: 'http://127.0.0.1:1/' })",
                "MENet.http.poll()",
                "MENet.http.cancel(1)",
                "MENet.http.activeCount()",
                "MENet.websocket.connect('ws://127.0.0.1:1/')",
                "MENet.websocket.send(1, 'hi')",
                "MENet.websocket.close(1)",
                "MENet.websocket.poll()",
                "MENet.websocket.state(1)",
                "MENet.websocket.activeCount()",
            ] {
                assert!(ctx.eval::<Value, _>(expr).is_err(), "expected guard failure for {expr}");
            }
        });
    }

    #[test]
    fn menet_hot_reload_guard_invalidates_invocation() {
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        let mut bridge = crate::host_api::HostBridge::default();
        let mut world = me_ecs::World::new();
        bridge.begin(&mut world, &crate::NoScriptHostAdapter, None);
        bridge.current.borrow_mut().as_mut().unwrap().reload =
            Some(crate::host_api::reload::ReloadAccess::Module);
        context.with(|ctx| {
            bridge.install(&ctx).unwrap();
            assert!(ctx.eval::<Value, _>("MENet.http.activeCount()").is_err());
            assert!(
                bridge
                    .current
                    .borrow()
                    .as_ref()
                    .and_then(|inv| inv.invalid.as_deref())
                    .is_some_and(|msg| msg.contains("hot reload"))
            );
        });
    }
}
