use super::{HostBridge, ScriptHostAdapter, ScriptTime, dispatch::{dispatch, valid_invocation}, entity_object};
use crate::{camera_follow::CameraFollowApi, image_fill::ImageFillApi};
use me_ecs::{Entity, World};
use rquickjs::{Ctx, Exception, Function, Object, Persistent, Value, function::Opt, object::Property};

impl HostBridge {
    pub fn install<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Persistent<Object<'static>>> {
        let current = self.current.clone();
        let read_only = self.read_only.clone();
        let raycast_scope = self.raycast_scope.clone();
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>, notify: Opt<Value<'js>>| {
            if read_only.get() && (b.0.is_some() || ImageFillApi::setter(&op).is_some() || CameraFollowApi::setter(&op).is_some() || matches!(op.as_str(), "info" | "warn" | "error")) {
                return Err(Exception::throw_type(&ctx, "World mutation is disabled during debugger evaluation"));
            }
            if op == "raycast3D" {
                let entity = valid_invocation(current.borrow().as_ref(), token)
                    .ok_or_else(|| Exception::throw_type(&ctx, "script host API requires an active callback"))?.entity;
                return raycast_scope.dispatch(&ctx, a.0.unwrap_or_else(|| Value::new_undefined(ctx.clone())), entity);
            }
            dispatch(&ctx, &current, token, &op, a.0, b.0, notify.0)
        })?;
        let factory: Function = ctx.eval(include_str!("../host_api.js"))?;
        let bridge: Object = factory.call((call,))?;
        ctx.globals().prop("ME", Property::from(bridge.get::<_, Object>("global")?))?;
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
