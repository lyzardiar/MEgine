use super::{HostBridge, ScriptHostAdapter, ScriptTime, actions, dispatch::{dispatch, is_write, valid_invocation}, entity_object};
use me_ecs::{Entity, World};
use rquickjs::{Ctx, Exception, Function, Object, Persistent, Value, function::Opt, object::Property};

impl HostBridge {
    pub fn install<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Persistent<Object<'static>>> {
        let current = self.current.clone();
        let async_current = current.clone();
        let read_only = self.read_only.clone();
        let raycast_scope = self.raycast_scope.clone();
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>, notify: Opt<Value<'js>>| {
            let write = actions::is_write(&op) || is_write(&op, b.0.is_some());
            if let Some(invocation) = current.borrow_mut().as_mut().filter(|invocation| token == 0 || invocation.token == token)
                && let Some(access) = &invocation.reload && let Err(reason) = access.check(&op, write) {
                invocation.invalid.get_or_insert_with(|| format!("{op}: {reason}"));
                return Err(Exception::throw_type(&ctx, reason));
            }
            if read_only.get() && (write || matches!(op.as_str(), "info" | "warn" | "error")) {
                return Err(Exception::throw_type(&ctx, "World mutation is disabled during debugger evaluation"));
            }
            if let Some(op) = op.strip_prefix("input.") {
                let mut active = current.borrow_mut();
                let invocation = active.as_mut().filter(|invocation| token == 0 || invocation.token == token)
                    .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?;
                let args = a.0.and_then(Value::into_array).ok_or_else(|| Exception::throw_type(&ctx, "expected input action arguments"))?;
                return actions::dispatch(&ctx, invocation, op, args);
            }
            if matches!(op.as_str(), "raycast3D" | "boxCast2D") {
                let entity = valid_invocation(current.borrow().as_ref(), token)
                    .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?.entity;
                let request = a.0.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
                return if op == "boxCast2D" { crate::physics_2d::dispatch(&raycast_scope, &ctx, request, entity) }
                    else { raycast_scope.dispatch(&ctx, request, entity) };
            }
            if let Some(op) = op.strip_prefix("audio.") {
                return super::audio_mixer::dispatch(&ctx, &current, &raycast_scope, token, op, [a.0, b.0, notify.0]);
            }
            dispatch(&ctx, &current, token, &op, a.0, b.0, notify.0)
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
        let bridge: Object = factory.call((call, check_async, true))?;
        let global = bridge.get::<_, Object>("global")?;
        ctx.globals().prop("Localization", Property::from(global.get::<_, Object>("localization")?))?;
        ctx.globals().prop("ME", Property::from(global.clone()))?;
        ctx.globals().prop("me", Property::from(global))?;
        Ok(Persistent::save(ctx, bridge))
    }

    pub(crate) fn with_raycast<R>(&self, world: &World, adapter: &dyn ScriptHostAdapter, run: impl FnOnce() -> R) -> R {
        self.raycast_scope.run(world, adapter, run)
    }
}

pub(crate) fn context_object<'js>(ctx: &Ctx<'js>, bridge: Object<'js>, token: u32, entity: Entity, slot_id: u32, time: ScriptTime) -> rquickjs::Result<Object<'js>> {
    let script_time = Object::new(ctx.clone())?;
    script_time.set("dt", time.dt)?;
    script_time.set("fixedDt", time.fixed_dt)?;
    script_time.set("elapsed", time.elapsed)?;
    script_time.set("frame", time.frame as f64)?;
    let make: Function = bridge.get("context")?;
    make.call((token, entity_object(ctx, entity)?, slot_id, script_time))
}
