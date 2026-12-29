use me_ecs::{Entity, World};

/// A validated prefab spawn that can be applied at a world mutation boundary.
pub type PreparedScriptPrefab = Box<dyn FnOnce(&mut World) -> Result<Entity, String> + Send + Sync>;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::host_api::{Invocation, StagedOp, entity_object};
    use crate::physics_3d::{RaycastScope, SCRIPT_ENTITY_WORLD};
    use me_ecs::Resource;
    use rquickjs::{Ctx, Object, Value};
    use std::{cell::RefCell, collections::VecDeque, sync::atomic::{AtomicU32, Ordering}};

    const MAX_OPERATIONS: usize = 1024;
    const MAX_RESULTS: usize = 1024;

    pub(crate) enum RuntimeEntityCommand {
        Spawn(u32, Option<Entity>, String, PreparedScriptPrefab),
        Destroy(Entity),
    }

    #[derive(Default, Resource)]
    pub(crate) struct RuntimeEntityQueue {
        pub operations: Vec<RuntimeEntityCommand>,
        pub tearing_down: bool,
        last_request: AtomicU32,
        results: VecDeque<(u32, Result<Entity, String>)>,
    }

    impl RuntimeEntityQueue {
        pub fn record(&mut self, request: u32, result: Result<Entity, String>) {
            if self.results.len() == MAX_RESULTS { self.results.pop_front(); }
            self.results.push_back((request, result));
        }
    }

    pub(crate) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, op: &str, a: Value<'js>, b: Option<Value<'js>>, caller: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        if op == "getPrefabSpawnResult" {
            let Some(request) = a.as_number().and_then(crate::host_api::particle_emit::unsigned_integer) else { return Ok(Value::new_null(ctx.clone())); };
            let result = scope.read(|world, _| {
                let queue = world.get_resource::<RuntimeEntityQueue>()?;
                queue.results.iter().rev().find(|(id, _)| *id == request).map(|(_, result)| result.clone())
            }).flatten();
            return match result {
                None => Ok(Value::new_null(ctx.clone())),
                Some(Err(reason)) => failure(ctx, &reason),
                Some(Ok(entity)) => {
                    let object = Object::new(ctx.clone())?;
                    object.set("ok", true)?;
                    object.set("entity", entity_object(ctx, entity)?)?;
                    Ok(object.into_value())
                }
            };
        }
        let command = if op == "destroyEntity" {
            let Some(target) = target(ctx, a, caller).ok().flatten() else { return failure(ctx, "InvalidTarget"); };
            Request::Destroy(target)
        } else {
            let Some(path) = a.as_string().and_then(|path| path.to_string().ok()).filter(|path| !path.is_empty() && path.len() <= 4096) else { return failure(ctx, "InvalidPrefabPath"); };
            let (parent, offset) = match options(ctx, b) {
                Ok(options) => options,
                Err(reason) => return failure(ctx, reason),
            };
            Request::Spawn(path, parent, offset)
        };
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().expect("active script invocation");
        if invocation.reload.is_some() { return failure(ctx, "UnavailableDuringReload"); }
        let staged = invocation.ops.iter().filter(|op| matches!(op, StagedOp::RuntimeEntity(_))).count();
        let result: Result<_, String> = scope.read(|world, adapter| {
            let queue = world.get_resource::<RuntimeEntityQueue>().ok_or("Unavailable")?;
            if queue.tearing_down || world.get_resource::<crate::SceneSwitchQueue>().is_some_and(|queue| queue.is_tearing_down()) { return Err("UnavailableDuringTeardown".into()); }
            if queue.operations.len() + staged >= MAX_OPERATIONS { return Err("QueueFull".into()); }
            match command {
                Request::Destroy(entity) => {
                    if !adapter.is_runtime_scene_entity(world, entity) { return Err("TargetMissing".into()); }
                    Ok((RuntimeEntityCommand::Destroy(entity), None))
                }
                Request::Spawn(path, parent, offset) => {
                    if parent.is_some_and(|parent| !adapter.is_runtime_scene_entity(world, parent)) { return Err("ParentMissing".into()); }
                    let spawn = adapter.prepare_prefab_spawn(world, &path, parent, offset, caller)?;
                    let previous = queue.last_request.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1)).map_err(|_| "RequestLimit")?;
                    let request = previous + 1;
                    Ok((RuntimeEntityCommand::Spawn(request, caller, path, spawn), Some(request)))
                }
            }
        }).unwrap_or_else(|| Err("Unavailable".into()));
        let (command, request) = match result { Ok(result) => result, Err(reason) => return failure(ctx, &reason) };
        let object = Object::new(ctx.clone())?;
        object.set("ok", true)?;
        if let Some(request) = request { object.set("requestId", request)?; }
        invocation.ops.push(StagedOp::RuntimeEntity(command));
        Ok(object.into_value())
    }

    enum Request { Destroy(Entity), Spawn(String, Option<Entity>, [f32; 3]) }

    fn options<'js>(ctx: &Ctx<'js>, options: Option<Value<'js>>) -> Result<(Option<Entity>, [f32; 3]), &'static str> {
        let Some(options) = options.filter(|options| !options.is_undefined()) else { return Ok((None, [0.0; 3])); };
        let options = options.as_object().filter(|object| !object.is_array()).ok_or("InvalidPrefabOptions")?;
        let get = |key| options.get::<_, Value>(key).map_err(|_| { ctx.catch(); "InvalidPrefabOptions" });
        let parent = target(ctx, get("parent")?, None)?;
        let offset = get("offset")?;
        if offset.is_undefined() { return Ok((parent, [0.0; 3])); }
        let array = offset.as_array().filter(|array| array.len() == 3).ok_or("InvalidPrefabOffset")?;
        let number = |index| array.get::<Value>(index).map_err(|_| { ctx.catch(); "InvalidPrefabOffset" })?.as_number()
            .map(|number| number as f32).filter(|number| number.is_finite()).ok_or("InvalidPrefabOffset");
        Ok((parent, [number(0)?, number(1)?, number(2)?]))
    }

    fn target<'js>(ctx: &Ctx<'js>, value: Value<'js>, default: Option<Entity>) -> Result<Option<Entity>, &'static str> {
        if value.is_undefined() { return Ok(default); }
        if value.is_null() { return Ok(None); }
        let object = value.as_object().ok_or("InvalidTarget")?;
        let world: Value = object.get("__meWorld").map_err(|_| { ctx.catch(); "InvalidTarget" })?;
        if !world.is_undefined() {
            let owner = world.as_string().and_then(|world| world.to_string().ok()).and_then(|world| world.parse::<usize>().ok()).ok_or("InvalidTarget")?;
            if SCRIPT_ENTITY_WORLD.get() != Some(owner) { return Err("InvalidTarget"); }
        }
        crate::host_api::dispatch::parse_target(ctx, value, None).map_err(|_| { ctx.catch(); "InvalidTarget" })?.map(Some).ok_or("InvalidTarget")
    }

    fn failure<'js>(ctx: &Ctx<'js>, reason: &str) -> rquickjs::Result<Value<'js>> {
        let object = Object::new(ctx.clone())?;
        object.set("ok", false)?;
        object.set("reason", reason)?;
        Ok(object.into_value())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{RuntimeEntityCommand, RuntimeEntityQueue};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::dispatch;
