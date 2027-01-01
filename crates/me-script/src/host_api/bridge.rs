use super::{HostBridge, ScriptTime, actions, dispatch::{dispatch, is_write, valid_invocation}, entity_object};
use me_ecs::Entity;
use rquickjs::{Ctx, Exception, Function, IntoJs, Object, Persistent, Value, function::Opt, object::Property};
use crate::canvas_coordinates::{GET_SCROLL, SET_SCROLL};

#[cfg(all(feature = "lan", any(target_os = "windows", target_os = "linux", target_os = "macos")))]
mod lan;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) mod net;

impl HostBridge {
    pub fn install<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Persistent<Object<'static>>> {
        #[cfg(all(feature = "lan", any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let current = self.current.clone();
            let read_only = self.read_only.clone();
            lan::install(ctx, move |ctx| {
                if read_only.get() { return Err(Exception::throw_type(ctx, "LAN operations are disabled during debugger evaluation")); }
                if let Some(invocation) = current.borrow_mut().as_mut().filter(|invocation| invocation.reload.is_some()) {
                    let message = "LAN operations are disabled during hot reload";
                    invocation.invalid.get_or_insert_with(|| message.into());
                    return Err(Exception::throw_type(ctx, message));
                }
                Ok(())
            })?;
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            let current = self.current.clone();
            let read_only = self.read_only.clone();
            net::install(ctx, move |ctx| {
                if read_only.get() { return Err(Exception::throw_type(ctx, "Network operations are disabled during debugger evaluation")); }
                if let Some(invocation) = current.borrow_mut().as_mut().filter(|invocation| invocation.reload.is_some()) {
                    let message = "Network operations are disabled during hot reload";
                    invocation.invalid.get_or_insert_with(|| message.into());
                    return Err(Exception::throw_type(ctx, message));
                }
                Ok(())
            })?;
        }
        let current = self.current.clone();
        let async_loads = self.async_loads.clone();
        let timer_callbacks = std::rc::Rc::downgrade(&self.timer_callbacks);
        let async_current = current.clone();
        let read_only = self.read_only.clone();
        let raycast_scope = self.raycast_scope.clone();
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>, notify: Opt<Value<'js>>| {
            if op == crate::canvas_coordinates::FLUSH_LAYOUT {
                let flush = || super::staging::flush_canvas_layout(&current, token, &raycast_scope, !read_only.get())
                    .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"));
                #[cfg(feature = "canvas-layout-replay")]
                if let Some(probe) = ctx.globals().get::<_, Option<Function>>(crate::canvas_layout_replay::PROBE_GLOBAL)? {
                    return crate::canvas_layout_replay::with_probe(|| probe.call::<_, ()>(()), flush)?.into_js(&ctx);
                }
                return flush()?.into_js(&ctx);
            }
            let op_str = op.as_str();
            if crate::asset_reads::handles(op_str) {
                if read_only.get() { return Err(Exception::throw_type(&ctx, "Script asset operations are disabled during debugger evaluation")); }
                let mut active = current.borrow_mut();
                let mut invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
                if let Some(invocation) = invocation.as_deref_mut().filter(|invocation| invocation.reload.is_some() && !invocation.is_reload_candidate()) {
                    let message = "Script asset operations are forbidden during module preparation and retirement";
                    invocation.invalid.get_or_insert_with(|| message.into());
                    return Err(Exception::throw_type(&ctx, message));
                }
                let value = |value: Opt<Value<'js>>| value.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                return crate::asset_reads::native(&ctx, invocation, op_str, value(a), value(b));
            }
            if crate::async_load::bridge::handles(op_str) {
                let writing = crate::async_load::bridge::is_write(op_str);
                let (owner, reload_active) = {
                    let active = current.borrow();
                    let Some(invocation) = active.as_ref().filter(|invocation| token == 0 || invocation.token == token) else {
                        return Err(Exception::throw_type(&ctx, "script host API requires an active callback"));
                    };
                    (invocation.mail_slot, invocation.reload.is_some())
                };
                if writing && read_only.get() {
                    return Err(Exception::throw_type(&ctx, "Async scene loading is disabled during debugger evaluation"));
                }
                if reload_active {
                    let message = "Async loading is forbidden during hot reload";
                    if let Some(invocation) = current.borrow_mut().as_mut() {
                        invocation.invalid.get_or_insert_with(|| message.into());
                    }
                    return Err(Exception::throw_type(&ctx, message));
                }
                let args = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                return crate::async_load::bridge::native(&ctx, &async_loads, &raycast_scope, owner, op_str, args);
            }
            if crate::local_storage::slots::bridge::handles(op_str) {
                let writing = crate::local_storage::slots::bridge::is_write(op_str);
                if valid_invocation(current.borrow().as_ref(), token).is_none() {
                    return Err(Exception::throw_type(&ctx, "script host API requires an active callback"));
                }
                if writing {
                    if read_only.get() {
                        return Err(Exception::throw_type(&ctx, "Save slot mutation is disabled during debugger evaluation"));
                    }
                    if let Some(invocation) = current.borrow_mut().as_mut().filter(|invocation| token == 0 || invocation.token == token)
                        && invocation.reload.is_some()
                    {
                        let message = "Save slot mutation is forbidden during hot reload";
                        invocation.invalid.get_or_insert_with(|| message.into());
                        return Err(Exception::throw_type(&ctx, message));
                    }
                }
                let value = |value: Opt<Value<'js>>| value.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                return crate::local_storage::slots::bridge::native(&ctx, &raycast_scope, op_str, value(a), value(b));
            }
            if super::mail::handles(op_str) {
                if read_only.get() { return Err(Exception::throw_type(&ctx, "World mutation is disabled during debugger evaluation")); }
                let args = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                return super::mail::native(&ctx, &current, &raycast_scope, &timer_callbacks, token, op_str, args);
            }
            let virtual_list = if op_str.starts_with("virtualList.") { Some(&op_str[12..]) } else { None };
            let nav = virtual_list.is_none() && crate::navigation_api::handles(op_str);
            let wave12 = virtual_list.is_none() && !nav && crate::wave12_api::handles(op_str);
            let wave13 = virtual_list.is_none() && !nav && !wave12 && crate::wave13_api::handles(op_str);
            let write = if nav { crate::navigation_api::is_write(op_str) }
                else if wave12 { crate::wave12_api::is_write(op_str) }
                else if wave13 { crate::wave13_api::is_write(op_str) }
                else { virtual_list.map_or_else(|| op_str == "ignoreCollision2D" || actions::is_write(op_str) || is_write(op_str, b.0.is_some()), crate::virtual_list_api::quickjs::is_write) };
            if let Some(invocation) = current.borrow_mut().as_mut().filter(|invocation| token == 0 || invocation.token == token)
                && let Some(access) = &invocation.reload {
                let guard = if op_str == "hasNativeComponent" && b.0.as_ref().and_then(Value::as_string)
                    .and_then(|name| name.to_string().ok()).as_deref() == Some("CharacterController3D") { "hasCharacterController3D" } else { op_str };
                if let Err(reason) = access.check(guard, write) {
                    invocation.invalid.get_or_insert_with(|| format!("{op_str}: {reason}"));
                    return Err(Exception::throw_type(&ctx, reason));
                }
            }
            if read_only.get() && (write || matches!(op_str, "info" | "warn" | "error")) {
                return Err(Exception::throw_type(&ctx, "World mutation is disabled during debugger evaluation"));
            }
            if let Some(op) = virtual_list {
                use crate::virtual_list_api::{VirtualListCommand, quickjs};
                let default = valid_invocation(current.borrow().as_ref(), token)
                    .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?.entity;
                let [target, value, extra] = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                if !write { return quickjs::read(&ctx, &raycast_scope, op, default, target, value); }
                // JS accessors can call back into the host. Decode before borrowing the invocation mutably.
                let parsed = super::parse_target(&ctx, target, default).and_then(|target| quickjs::decode(&ctx, op, value, extra).map(|command| (target, command)));
                let mut active = current.borrow_mut();
                let invocation = active.as_mut().expect("the synchronous callback is active");
                let (target, command) = parsed.inspect_err(|_| {
                    invocation.invalid.get_or_insert_with(|| format!("{op}: invalid virtual list write"));
                })?;
                if let Some(target) = target.filter(|target| raycast_scope.read(|world, adapter| adapter.virtual_list_count(world, *target).is_some()).unwrap_or(false)) {
                    if matches!(command, VirtualListCommand::Set(_) | VirtualListCommand::Insert(..) | VirtualListCommand::Remove(_) | VirtualListCommand::Clear) {
                        let keys = invocation.virtual_list_keys.entry(target).or_insert_with(|| {
                            if matches!(command, VirtualListCommand::Set(_) | VirtualListCommand::Clear) { return Default::default(); }
                            raycast_scope.read(|world, adapter| adapter.virtual_list_keys(world, target)).flatten().unwrap_or_default()
                        });
                        quickjs::stage_keys(keys, &command).map_err(|reason| {
                            invocation.invalid.get_or_insert_with(|| format!("{op}: {reason}"));
                            Exception::throw_range(&ctx, reason)
                        })?;
                    }
                    invocation.ops.push(super::StagedOp::VirtualList(target, command));
                }
                return Ok(Value::new_undefined(ctx.clone()));
            }
            if nav {
                let args = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                return crate::navigation_api::native::dispatch(&ctx, &current, token, op_str, args);
            }
            if wave12 {
                let args = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                return crate::wave12_api::native::dispatch(&ctx, &current, &raycast_scope, token, op_str, args);
            }
            if wave13 {
                let args = [a.0, b.0, notify.0].map(|value| value.unwrap_or_else(|| Value::new_undefined(ctx.clone())));
                return crate::wave13_api::native::dispatch(&ctx, &current, &raycast_scope, token, op_str, args);
            }
            match op_str {
                GET_SCROLL | SET_SCROLL => {
                    let target = a.0.and_then(|value| {
                        let world = crate::physics_3d::SCRIPT_ENTITY_WORLD.get()?;
                        let origin = value.as_object()?.get::<_, Value>("__meWorld").ok().or_else(|| { ctx.catch(); None })?;
                        if origin.as_string()?.to_string().ok()?.parse::<usize>().ok()? != world { return None; }
                        super::canvas_target(&ctx, value, None, false, false, "ScrollRect").unwrap_or_else(|_| { ctx.catch(); None })
                    });
                    let mut active = current.borrow_mut();
                    let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token)
                        .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?;
                    if op_str == SET_SCROLL {
                        let value = b.0.and_then(|x| Some([x.as_number()?, notify.0?.as_number()?]));
                        return invocation.stage_scroll_rect(&raycast_scope, target, value).into_js(&ctx);
                    }
                    match invocation.scroll_rect(&raycast_scope, target) {
                        Some((_, value)) => {
                            let pair = rquickjs::Array::new(ctx.clone())?;
                            pair.set(0, value[0])?;
                            pair.set(1, value[1])?;
                            Ok(pair.into_value())
                        }
                        None => Ok(Value::new_null(ctx.clone())),
                    }
                }
                "getParticleState2D" | "emitParticles2D" | "playParticles3D" | "stopParticles3D" => {
                    use super::particle_emit::{entity_reference, playback_command, read_state, stage_emit, stage_playback, unsigned_integer};
                    let bad_target = || Exception::throw_type(&ctx, "expected an entity reference");
                    let target = a.0.as_ref().and_then(Value::as_object).ok_or_else(bad_target)?;
                    let half = |key| -> rquickjs::Result<Option<f64>> {
                        let value: Value = target.get(key)?;
                        Ok(value.as_number())
                    };
                    let entity = entity_reference(half("lo")?, half("hi")?).ok_or_else(bad_target)?;
                    if op_str == "getParticleState2D" {
                        let Some(state) = read_state(&raycast_scope, entity) else { return Ok(Value::new_null(ctx)); };
                        let result = Object::new(ctx)?;
                        result.set("particleCount", state.particle_count as f64)?;
                        result.set("isPlaying", state.is_playing)?;
                        result.set("isPaused", state.is_paused)?;
                        return Ok(result.into_value());
                    }
                    if let Some(command) = playback_command(op_str) {
                        let mut active = current.borrow_mut();
                        let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
                        return stage_playback(&raycast_scope, invocation, entity, command).into_js(&ctx);
                    }
                    let count = b.0.as_ref().and_then(Value::as_number).ok_or_else(|| Exception::throw_type(&ctx, "particle count must be a number"))?;
                    let count = unsigned_integer(count).ok_or_else(|| Exception::throw_range(&ctx, "particle count must be an integer from 0 to 4294967295"))?;
                    let mut active = current.borrow_mut();
                    let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token);
                    stage_emit(&raycast_scope, invocation, entity, count).into_js(&ctx)
                }
                "colliderDistanceRef2D" | "colliderDistance2D" => {
                    use crate::physics_2d::distance;
                    let active = valid_invocation(current.borrow().as_ref(), token).is_some();
                    if op_str == "colliderDistanceRef2D" { distance::reference(&raycast_scope, &ctx, a.0.filter(|_| active)) }
                    else { distance::query(&raycast_scope, &ctx, a.0.filter(|_| active), b.0) }
                }
                "getContacts2D" => {
                    if valid_invocation(current.borrow().as_ref(), token).is_none() {
                        return Err(Exception::throw_type(&ctx, "script host API requires an active callback"));
                    }
                    crate::contacts_2d::quickjs(&raycast_scope, &ctx, a.0, b.0, notify.0)
                }
                "findPath2D" => {
                    let owner = valid_invocation(current.borrow().as_ref(), token).map(|invocation| invocation.entity)
                        .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?;
                    crate::navigation_2d::quickjs::dispatch(&raycast_scope, &ctx, a.0.unwrap_or_else(|| Value::new_undefined(ctx.clone())), owner)
                }
                "overlapCapsule2D" => {
                    let Some(entity) = valid_invocation(current.borrow().as_ref(), token).map(|invocation| invocation.entity)
                        else { return Ok(rquickjs::Array::new(ctx.clone())?.into_value()); };
                    let request = a.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    crate::physics_2d::dispatch_capsule_overlap(&raycast_scope, &ctx, request, entity)
                }
                "getColliderRef2D" | "ignoreCollision2D" => {
                    if valid_invocation(current.borrow().as_ref(), token).is_none() {
                        return Err(Exception::throw_type(&ctx, "script host API requires an active callback"));
                    }
                    if op_str == "getColliderRef2D" {
                        let part = |arg: Opt<Value<'js>>| arg.0.and_then(|value| value.as_number()).map(|part| part as u32)
                            .ok_or_else(|| Exception::throw_type(&ctx, "expected an EntityId"));
                        let (lo, hi) = (part(a)?, part(b)?);
                        let entity = Entity::try_from_bits(u64::from(lo) | (u64::from(hi) << 32))
                            .ok_or_else(|| Exception::throw_type(&ctx, "expected an EntityId"))?;
                        return match raycast_scope.read(|world, adapter| adapter.get_collider_ref_2d(world, entity)).flatten() {
                            Some(id) => id.into_js(&ctx),
                            None => Ok(Value::new_null(ctx.clone())),
                        };
                    }
                    let reference = |arg: Opt<Value<'js>>| {
                        arg.0.and_then(Value::into_string).ok_or_else(|| Exception::throw_type(&ctx, "expected a ScriptColliderRef2D"))?.to_string()
                    };
                    let a = reference(a)?;
                    let b = reference(b)?;
                    let ignore = notify.0.and_then(|value| value.as_bool()).ok_or_else(|| Exception::throw_type(&ctx, "ignore must be a boolean"))?;
                    raycast_scope.read(|world, adapter| adapter.ignore_collision_2d(world, &a, &b, ignore)).unwrap_or(false).into_js(&ctx)
                }
                "raycast2D" | "raycast3D" | "shapeCast3D" | "overlapShape3D" | "boxCast2D" | "capsuleCast2D" | "overlapPoint2D" => {
                    let capsule = op_str == "capsuleCast2D";
                    let Some(entity) = valid_invocation(current.borrow().as_ref(), token).map(|invocation| invocation.entity) else {
                        if capsule { return Ok(Value::new_null(ctx.clone())); }
                        return Err(Exception::throw_type(&ctx, "script host API requires an active callback"));
                    };
                    let request = a.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                    if op_str == "raycast3D" { raycast_scope.dispatch(&ctx, request, entity) }
                    else if matches!(op_str, "shapeCast3D" | "overlapShape3D") { raycast_scope.dispatch_shape(&ctx, request, entity, op_str == "shapeCast3D") }
                    else if op_str == "raycast2D" { crate::physics_2d::dispatch_ray(&raycast_scope, &ctx, request, entity) }
                    else if op_str == "overlapPoint2D" { crate::physics_2d::dispatch_overlap(&raycast_scope, &ctx, request, entity) }
                    else { crate::physics_2d::dispatch(&raycast_scope, &ctx, request, entity, capsule) }
                }
                s if s.starts_with("input.") => {
                    let mut active = current.borrow_mut();
                    let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token)
                        .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?;
                    let args = a.0.and_then(Value::into_array).ok_or_else(|| Exception::throw_type(&ctx, "expected input action arguments"))?;
                    actions::dispatch(&ctx, invocation, &s[6..], args)
                }
                s if s.starts_with("audio.") => {
                    super::audio_mixer::dispatch(&ctx, &current, &raycast_scope, token, &s[6..], [a.0, b.0, notify.0])
                }
                _ => dispatch(&ctx, &current, &raycast_scope, token, op_str, [a.0, b.0, notify.0]),
            }
        })?;
        let check_async = Function::new(ctx.clone(), move |ctx: Ctx<'js>, api: String| {
            if let Some(invocation) = async_current.borrow_mut().as_mut() && invocation.reload.is_some() {
                let message = format!("{api}: asynchronous work is forbidden during hot reload");
                invocation.invalid.get_or_insert_with(|| message.clone());
                return Err(Exception::throw_type(&ctx, &message));
            }
            Ok(())
        })?;
        let factory: Function = ctx.eval(include_str!("../host_api.js"))?;
        let bridge: Object = factory.call((call, check_async, true, Value::new_undefined(ctx.clone()), cfg!(feature = "navigation")))?;
        let global = bridge.get::<_, Object>("global")?;
        ctx.globals().prop("Localization", Property::from(global.get::<_, Object>("localization")?))?;
        ctx.globals().prop("ME", Property::from(global.clone()))?;
        ctx.globals().prop("me", Property::from(global))?;
        Ok(Persistent::save(ctx, bridge))
    }
}

pub(crate) fn context_object<'js>(ctx: &Ctx<'js>, make: &Function<'js>, token: u32, entity: Entity, slot_id: u32, time: ScriptTime) -> rquickjs::Result<Object<'js>> {
    let script_time = Object::new(ctx.clone())?;
    script_time.set("dt", time.dt)?;
    script_time.set("fixedDt", time.fixed_dt)?;
    script_time.set("elapsed", time.elapsed)?;
    script_time.set("unscaledDt", time.unscaled_dt)?;
    script_time.set("unscaledElapsed", time.unscaled_elapsed)?;
    script_time.set("timeScale", time.scale)?;
    script_time.set("frame", time.frame as f64)?;
    make.call((token, entity_object(ctx, entity)?, slot_id, script_time))
}
