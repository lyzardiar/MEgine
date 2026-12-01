use crate::{CanvasControlCommand, CanvasGroupState, CanvasGroupWrite, CanvasValueChange, ScriptImageFillPatch, ScriptImageFillState};
use crate::runtime_api::{ScriptBodyMotion2D, ScriptFixedJoint2D, ScriptHingeJoint2D, ScriptRuntimeCommand};
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Error, Exception, Function, Object, Persistent, Value, function::Opt, object::Property};
#[cfg(not(target_arch = "wasm32"))]
use crate::{camera_follow::CameraFollowApi, image_fill::ImageFillApi};
#[cfg(not(target_arch = "wasm32"))]
use std::{cell::Cell, rc::Rc};

mod staging;
pub(crate) use staging::{CommitOutcome, HostBridge, Invocation, ScriptTime};
#[cfg(not(target_arch = "wasm32"))]
mod dispatch;
#[cfg(not(target_arch = "wasm32"))]
use dispatch::dispatch;
#[cfg(not(target_arch = "wasm32"))]
use staging::{Snapshot, StagedOp};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use dispatch::{canvas_target, finite_vector, parse_target};

#[cfg(target_arch = "wasm32")]
pub(crate) mod web_dispatch;

pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;
pub(crate) const LOGS_PER_FRAME: usize = 64;

/// Implemented by the scene/render integration. Reads must be side-effect free.
/// Setters are infallible and ignore a missing component.
/// Callers validate all operations before setters run.
pub trait ScriptHostAdapter {
    fn entity_name<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn entity_stable_id(&self, _world: &World, _entity: Entity) -> Option<u64> { None }
    fn get_text<'w>(&self, _world: &'w World, _entity: Entity) -> Option<&'w str> { None }
    fn get_sprite_order(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_slider_value(&self, _world: &World, _entity: Entity) -> Option<f32> { None }
    fn get_toggle_on(&self, _world: &World, _entity: Entity) -> Option<bool> { None }
    fn get_dropdown_value(&self, _world: &World, _entity: Entity) -> Option<i32> { None }
    fn get_canvas_group(&self, _world: &World, _entity: Entity) -> Option<CanvasGroupState> { None }
    fn get_image_fill(&self, _world: &World, _entity: Entity) -> Option<ScriptImageFillState> { None }

    /// Edit attached Image fill state, returning whether it changed. None means no Image exists.
    fn apply_image_fill(&self, _world: &mut World, _entity: Entity, _patch: ScriptImageFillPatch) -> Option<bool> { None }

    /// Edit an attached group, returning whether it changed. None means no group exists.
    fn apply_canvas_group(&self, _world: &mut World, _entity: Entity, _write: CanvasGroupWrite) -> Option<bool> { None }

    fn set_text(&self, _world: &mut World, _entity: Entity, _text: String) {}
    fn set_sprite_order(&self, _world: &mut World, _entity: Entity, _order: i32) {}
    fn set_sprite_color(&self, _world: &mut World, _entity: Entity, _rgba: [f32; 4]) {}

    fn get_body_motion_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptBodyMotion2D> { None }
    fn get_fixed_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptFixedJoint2D> { None }
    fn get_hinge_joint_2d(&self, _world: &World, _entity: Entity) -> Option<ScriptHingeJoint2D> { None }
    fn apply_runtime_command(&self, _world: &mut World, _entity: Entity, _command: ScriptRuntimeCommand) {}
    fn trigger_enters_2d(&self, _world: &World, _cursor: &mut usize) -> Vec<(Entity, Entity)> { Vec::new() }

    /// Normalize and commit the control value and any group peers atomically. Return only
    /// effective value changes (old toggle members first), with their committed payloads.
    /// Replacing options also refreshes the selection and caption silently and returns no changes.
    /// The script host queues notifications after commit; this method must never dispatch callbacks.
    fn apply_canvas_control(&self, _world: &mut World, _entity: Entity, _command: CanvasControlCommand) -> Vec<CanvasValueChange> { Vec::new() }
}

#[derive(Default)]
pub struct NoScriptHostAdapter;
impl ScriptHostAdapter for NoScriptHostAdapter {}

#[cfg(not(target_arch = "wasm32"))]
impl HostBridge {
    pub fn install<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Persistent<Object<'static>>> {
        let current = self.current.clone();
        let read_only = self.read_only.clone();
        let call = Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, op: String, a: Opt<Value<'js>>, b: Opt<Value<'js>>, notify: Opt<Value<'js>>| {
            if read_only.get() && (b.0.is_some() || ImageFillApi::setter(&op).is_some() || CameraFollowApi::setter(&op).is_some() || matches!(op.as_str(), "info" | "warn" | "error")) {
                return Err(Exception::throw_type(&ctx, "World mutation is disabled during debugger evaluation"));
            }
            dispatch(&ctx, &current, token, &op, a.0, b.0, notify.0)
        })?;
        let factory: Function = ctx.eval(include_str!("host_api.js"))?;
        let bridge: Object = factory.call((call,))?;
        ctx.globals().prop("ME", Property::from(bridge.get::<_, Object>("global")?))?;
        Ok(Persistent::save(ctx, bridge))
    }

    pub(crate) fn read_only_flag(&self) -> Rc<Cell<bool>> { self.read_only.clone() }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn context_object<'js>(ctx: &Ctx<'js>, bridge: Object<'js>, token: u32, entity: Entity, slot_id: u32, time: ScriptTime) -> rquickjs::Result<Object<'js>> {
    let script_time = Object::new(ctx.clone())?;
    script_time.set("dt", time.dt)?;
    script_time.set("fixedDt", time.fixed_dt)?;
    script_time.set("elapsed", time.elapsed)?;
    script_time.set("frame", time.frame as f64)?;
    let make: Function = bridge.get("context")?;
    make.call((token, entity_object(ctx, entity)?, slot_id, script_time))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn entity_object<'js>(ctx: &Ctx<'js>, entity: Entity) -> rquickjs::Result<Object<'js>> {
    let bits = entity.to_bits();
    let object = Object::new(ctx.clone())?;
    object.prop("lo", Property::from(f64::from(bits as u32)).enumerable())?;
    object.prop("hi", Property::from(f64::from((bits >> 32) as u32)).enumerable())?;
    Ok(object)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn array<'js, const N: usize>(ctx: &Ctx<'js>, values: [f32; N]) -> rquickjs::Result<Array<'js>> {
    let array = Array::new(ctx.clone())?;
    for (index, value) in values.into_iter().enumerate() { array.set(index, value)?; }
    Ok(array)
}

pub(crate) fn truncate_utf8(mut text: String, limit: usize) -> String {
    if text.len() > limit { text.truncate(text.floor_char_boundary(limit)); }
    text
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exception(ctx: &Ctx<'_>, message: &str) -> Error { Exception::throw_type(ctx, message) }
