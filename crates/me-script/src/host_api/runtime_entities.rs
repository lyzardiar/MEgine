use me_ecs::{Entity, World};

/// A validated prefab spawn that can be applied at a world mutation boundary.
pub type PreparedScriptPrefab = Box<dyn FnOnce(&mut World) -> Result<Entity, String> + Send + Sync>;

#[derive(Clone, Debug)]
pub struct ScriptEntityCreate {
    pub name: String,
    pub tag: String,
}

macro_rules! runtime_components {
    ($($variant:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum ScriptRuntimeComponent { $($variant,)+ }

        impl ScriptRuntimeComponent {
            pub const ALL: [Self; 28] = [$(Self::$variant,)+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => stringify!($variant),)+ }
            }

            pub fn parse(name: &str) -> Option<Self> {
                match name { $(stringify!($variant) => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

runtime_components!(
    SpriteRenderer,
    AudioSource,
    NavAgent3D,
    Rigidbody2D,
    Rigidbody3D,
    Collider2D,
    Collider3D,
    MeshRenderer,
    DirectionalLight,
    PointLight,
    SpotLight,
    Light2D,
    Camera3D,
    PostProcessVolume3D,
    RectTransform,
    UiImage,
    UiText,
    UiButton,
    Terrain3D,
    BakedLightmap3D,
    BehaviorTreeAgent3D,
    AiPerception3D,
    AiStimulusSource3D,
    Vehicle3D,
    Cloth3D,
    SoftBody3D,
    NetworkObject3D,
    NetworkTransform3D,
);

pub(super) fn handles(op: &str) -> bool {
    matches!(op, "instantiatePrefab" | "getPrefabSpawnResult" | "destroyEntity" | "createEntity" | "cloneEntity" | "getEntityCreateResult"
        | "setEntityParent" | "addComponent" | "removeComponent" | "hasComponent" | "findEntityWithTag" | "findEntitiesWithTag")
}

pub(super) fn is_write(op: &str) -> bool {
    !matches!(op, "getPrefabSpawnResult" | "getEntityCreateResult" | "hasComponent" | "findEntityWithTag" | "findEntitiesWithTag")
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::host_api::{Invocation, StagedOp, entity_object};
    use crate::physics_3d::{RaycastScope, SCRIPT_ENTITY_WORLD};
    use me_ecs::{HierarchyOrder, ParentEntity, Resource};
    use rquickjs::{Array, Ctx, Exception, IntoJs, Object, Value, object::Property};
    use std::{cell::RefCell, collections::{HashMap, HashSet, VecDeque}, sync::atomic::{AtomicU32, Ordering}};

    const MAX_OPERATIONS: usize = 1024;
    const MAX_RESULTS: usize = 1024;
    const MAX_NAME_BYTES: usize = 256;
    static LAST_REQUEST: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    pub(crate) enum RuntimeEntityTarget { Live(Entity), Pending(u32) }

    impl RuntimeEntityTarget {
        pub fn resolve(self, world: &World, adapter: &dyn crate::ScriptHostAdapter) -> Option<Entity> {
            let entity = match self {
                Self::Live(entity) => entity,
                Self::Pending(request) => *world.get_resource::<RuntimeEntityQueue>()?.result(request, false)?.as_ref().ok()?,
            };
            adapter.is_runtime_scene_entity(world, entity).then_some(entity)
        }
    }

    pub(crate) enum RuntimeEntityCommand {
        Spawn(u32, Option<Entity>, String, PreparedScriptPrefab),
        Create(u32, Option<Entity>, Option<RuntimeEntityTarget>, ScriptEntityCreate),
        Clone(u32, RuntimeEntityTarget, Option<RuntimeEntityTarget>, Option<String>),
        Destroy(RuntimeEntityTarget),
        Reparent(RuntimeEntityTarget, Option<RuntimeEntityTarget>),
        Component(RuntimeEntityTarget, ScriptRuntimeComponent, bool),
    }

    impl RuntimeEntityCommand {
        fn parent_change(&self) -> Option<(RuntimeEntityTarget, Option<RuntimeEntityTarget>)> {
            match *self {
                Self::Create(id, _, parent, _) | Self::Clone(id, _, parent, _) => Some((RuntimeEntityTarget::Pending(id), parent)),
                Self::Reparent(child, parent) => Some((child, parent)),
                _ => None,
            }
        }
        fn creates(&self, request: u32) -> bool {
            matches!(self, Self::Create(id, ..) | Self::Clone(id, ..) if *id == request)
        }
    }

    #[derive(Default, Resource)]
    pub(crate) struct RuntimeEntityQueue {
        pub operations: Vec<RuntimeEntityCommand>,
        pub tearing_down: bool,
        results: VecDeque<(u32, bool, Result<Entity, String>)>,
    }

    impl RuntimeEntityQueue {
        pub fn record(&mut self, request: u32, prefab: bool, result: Result<Entity, String>) {
            if self.results.len() == MAX_RESULTS { self.results.pop_front(); }
            self.results.push_back((request, prefab, result));
        }

        fn result(&self, request: u32, prefab: bool) -> Option<&Result<Entity, String>> {
            self.results.iter().rev().find_map(|(id, is_prefab, result)| (*id == request && *is_prefab == prefab).then_some(result))
        }
    }

    fn queued_and_staged<'a>(queue: &'a RuntimeEntityQueue, ops: &'a [StagedOp]) -> impl Iterator<Item = &'a RuntimeEntityCommand> {
        queue.operations.iter().chain(ops.iter().filter_map(|op| match op { StagedOp::RuntimeEntity(command) => Some(command), _ => None }))
    }

    pub(crate) fn pending_destruction(world: &World, ops: &[StagedOp], entity: Entity) -> bool {
        let Some(queue) = world.get_resource::<RuntimeEntityQueue>() else { return false; };
        let mut cursor = Some(entity);
        let mut steps = 0usize;
        while let Some(current) = cursor {
            if steps >= 256 { break; }
            let target = RuntimeEntityTarget::Live(current);
            if queued_and_staged(queue, ops)
                .any(|command| matches!(command, RuntimeEntityCommand::Destroy(other) if *other == target))
            {
                return true;
            }
            cursor = world.get::<ParentEntity>(current).map(|parent| parent.0);
            steps += 1;
        }
        false
    }

    pub(crate) fn dispatch<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, op: &str, a: Value<'js>, b: Option<Value<'js>>, caller: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        if matches!(op, "getPrefabSpawnResult" | "getEntityCreateResult") {
            let Some(request) = a.as_number().and_then(crate::host_api::particle_emit::unsigned_integer) else { return Ok(Value::new_null(ctx.clone())); };
            let result = scope.read(|world, adapter| {
                let result = world.get_resource::<RuntimeEntityQueue>()?.result(request, op == "getPrefabSpawnResult")?;
                Some(match result {
                    Ok(entity) if !adapter.is_runtime_scene_entity(world, *entity) => Err("TargetMissing".into()),
                    result => result.clone(),
                })
            }).flatten();
            return match result {
                None => Ok(Value::new_null(ctx.clone())),
                Some(Err(reason)) => failure(ctx, &reason),
                Some(Ok(entity)) => {
                    let object = Object::new(ctx.clone())?;
                    object.prop("ok", Property::from(true).enumerable())?;
                    object.prop("entity", Property::from(entity_object(ctx, entity)?).enumerable())?;
                    Ok(object.into_value())
                }
            };
        }
        if op == "hasComponent" { return has_component(ctx, current, scope, a, b, caller); }
        if matches!(op, "findEntityWithTag" | "findEntitiesWithTag") { return find_tag(ctx, current, scope, op, a); }
        let command = match parse_request(ctx, op, a, b, caller) { Ok(command) => command, Err(reason) => return failure(ctx, reason) };
        let mut active = current.borrow_mut();
        let invocation = active.as_mut().expect("active script invocation");
        if invocation.reload.is_some() { return failure(ctx, "UnavailableDuringReload"); }
        let result: Result<_, String> = scope.read(|world, adapter| {
            let queue = world.get_resource::<RuntimeEntityQueue>().ok_or("Unavailable")?;
            if queue.tearing_down || world.get_resource::<crate::SceneSwitchQueue>().is_some_and(|queue| queue.is_tearing_down()) { return Err("UnavailableDuringTeardown".into()); }
            let commands = || queued_and_staged(queue, &invocation.ops);
            if commands().count() >= MAX_OPERATIONS { return Err("QueueFull".into()); }
            let validate = |target: RuntimeEntityTarget, reason: &'static str| {
                let target = match target {
                    RuntimeEntityTarget::Live(_) => target.resolve(world, adapter).map(RuntimeEntityTarget::Live),
                    RuntimeEntityTarget::Pending(id) => target.resolve(world, adapter).map(RuntimeEntityTarget::Live)
                        .or_else(|| commands().any(|command| command.creates(id)).then_some(target)),
                }.ok_or(reason)?;
                if commands().any(|command| matches!(command, RuntimeEntityCommand::Destroy(other) if *other == target)) { return Err(reason); }
                Ok(target)
            };
            let parent_target = |parent: Option<RuntimeEntityTarget>| parent.map(|parent| validate(parent, "ParentMissing")).transpose();
            if !matches!(command, Request::Spawn(..) | Request::Destroy(..)) && !adapter.supports_runtime_entity_edits() { return Err("UnsupportedHost".into()); }
            match command {
                Request::Destroy(entity) => Ok((RuntimeEntityCommand::Destroy(validate(entity, "TargetMissing")?), None, false)),
                Request::Spawn(path, parent, offset) => {
                    if parent.is_some_and(|parent| !adapter.is_runtime_scene_entity(world, parent)) { return Err("ParentMissing".into()); }
                    let spawn = adapter.prepare_prefab_spawn(world, &path, parent, offset, caller)?;
                    let request = next_request()?;
                    Ok((RuntimeEntityCommand::Spawn(request, caller, path, spawn), Some(request), false))
                }
                Request::Create(parent, options) => {
                    let parent = parent_target(parent)?;
                    let request = next_request()?;
                    Ok((RuntimeEntityCommand::Create(request, caller, parent, options), Some(request), true))
                }
                Request::Clone(source, parent, name) => {
                    let source = validate(source, "TargetMissing")?;
                    let parent = parent_target(parent)?;
                    let request = next_request()?;
                    Ok((RuntimeEntityCommand::Clone(request, source, parent, name), Some(request), true))
                }
                Request::Reparent(target, parent) => {
                    let target = validate(target, "TargetMissing")?;
                    let parent = parent_target(parent)?;
                    if let (RuntimeEntityTarget::Live(target), Some(RuntimeEntityTarget::Live(parent))) = (target, parent)
                        && adapter.runtime_scene_owner(world, Some(target)) != adapter.runtime_scene_owner(world, Some(parent)) { return Err("CrossSceneParent".into()); }
                    let parents: HashMap<_, _> = commands().filter_map(RuntimeEntityCommand::parent_change).collect();
                    let mut visited = HashSet::new();
                    let mut cursor = parent;
                    while let Some(node) = cursor {
                        if node == target || !visited.insert(node) { return Err("HierarchyCycle".into()); }
                        cursor = parents.get(&node).copied().unwrap_or_else(|| match node {
                            RuntimeEntityTarget::Live(entity) => world.get::<ParentEntity>(entity).map(|parent| RuntimeEntityTarget::Live(parent.0)),
                            RuntimeEntityTarget::Pending(_) => None,
                        });
                    }
                    Ok((RuntimeEntityCommand::Reparent(target, parent), None, false))
                }
                Request::Component(target, component, add) => {
                    if !adapter.supports_runtime_component(component) { return Err("UnsupportedComponent".into()); }
                    Ok((RuntimeEntityCommand::Component(validate(target, "TargetMissing")?, component, add), None, false))
                }
            }
        }).unwrap_or_else(|| Err("Unavailable".into()));
        let (command, request, pending) = match result { Ok(result) => result, Err(reason) => return failure(ctx, &reason) };
        let object = Object::new(ctx.clone())?;
        object.prop("ok", Property::from(true).enumerable())?;
        if let Some(request) = request {
            object.prop("requestId", Property::from(request).enumerable())?;
            if pending {
                let token = Object::new(ctx.clone())?;
                token.prop("__meWorld", Property::from(Value::new_undefined(ctx.clone())))?;
                token.prop("__meRuntimeRequest", Property::from(request))?;
                object.prop("pending", Property::from(token).enumerable().writable())?;
            }
        }
        invocation.ops.push(StagedOp::RuntimeEntity(command));
        Ok(object.into_value())
    }

    fn next_request() -> Result<u32, &'static str> {
        LAST_REQUEST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1)).map(|id| id + 1).map_err(|_| "RequestLimit")
    }

    fn resolve_pending_component(
        world: &World,
        adapter: &dyn crate::ScriptHostAdapter,
        commands: &[&RuntimeEntityCommand],
        target: RuntimeEntityTarget,
        component: ScriptRuntimeComponent,
        depth: usize,
    ) -> bool {
        if depth >= 64 { return false; }
        for (idx, cmd) in commands.iter().enumerate().rev() {
            match cmd {
                RuntimeEntityCommand::Component(other, kind, add) if *other == target && *kind == component => return *add,
                RuntimeEntityCommand::Clone(id, source, ..) if RuntimeEntityTarget::Pending(*id) == target => {
                    return resolve_pending_component(world, adapter, &commands[..idx], *source, component, depth + 1);
                }
                RuntimeEntityCommand::Create(id, ..) if RuntimeEntityTarget::Pending(*id) == target => return false,
                _ => {}
            }
        }
        match target.resolve(world, adapter) {
            Some(entity) => adapter.has_runtime_component(world, entity, component),
            None => false,
        }
    }

    fn pending_or_ancestor_destroyed(world: &World, commands: &[&RuntimeEntityCommand], target: RuntimeEntityTarget) -> bool {
        let parents: HashMap<_, _> = commands.iter().filter_map(|cmd| cmd.parent_change()).collect();
        let mut cursor = Some(target);
        let mut steps = 0usize;
        while let Some(node) = cursor {
            if steps >= 256 { break; }
            if commands.iter().any(|cmd| matches!(cmd, RuntimeEntityCommand::Destroy(other) if *other == node)) {
                return true;
            }
            cursor = parents.get(&node).copied().unwrap_or_else(|| match node {
                RuntimeEntityTarget::Live(entity) => world.get::<ParentEntity>(entity).map(|parent| RuntimeEntityTarget::Live(parent.0)),
                RuntimeEntityTarget::Pending(_) => None,
            });
            steps += 1;
        }
        false
    }

    fn has_component<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, a: Value<'js>, b: Option<Value<'js>>, caller: Option<Entity>) -> rquickjs::Result<Value<'js>> {
        if current.borrow().as_ref().expect("active script invocation").reload.is_some() {
            return Err(Exception::throw_type(ctx, "UnavailableDuringReload"));
        }
        let component_name = b.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
        let Some(component) = bounded_string(&component_name, 32).and_then(|name| ScriptRuntimeComponent::parse(&name)) else {
            return Err(Exception::throw_range(ctx, "UnsupportedComponent"));
        };
        let active = current.borrow();
        let invocation = active.as_ref().expect("active script invocation");
        let Ok(Some(target)) = target(ctx, a, caller) else {
            return false.into_js(ctx);
        };
        let found = scope.read(|world, adapter| {
            if !adapter.supports_runtime_component(component) { return false; }
            match target.resolve(world, adapter) {
                Some(entity) => adapter.has_runtime_component(world, entity, component),
                None => {
                    let RuntimeEntityTarget::Pending(id) = target else { return false; };
                    let Some(queue) = world.get_resource::<RuntimeEntityQueue>() else { return false; };
                    let commands: Vec<_> = queued_and_staged(queue, &invocation.ops).collect();
                    if !commands.iter().any(|cmd| cmd.creates(id)) || pending_or_ancestor_destroyed(world, &commands, target) {
                        return false;
                    }
                    resolve_pending_component(world, adapter, &commands, target, component, 0)
                }
            }
        }).unwrap_or(false);
        found.into_js(ctx)
    }

    fn find_tag<'js>(ctx: &Ctx<'js>, current: &RefCell<Option<Invocation>>, scope: &RaycastScope, op: &str, tag: Value<'js>) -> rquickjs::Result<Value<'js>> {
        let all = op == "findEntitiesWithTag";
        let matches: Vec<Entity> = tag.as_string().and_then(|tag| tag.to_string().ok()).and_then(|tag| scope.read(|world, adapter| {
            let active = current.borrow();
            let entities = active.as_ref().expect("active script invocation").snapshot.entities.keys();
            let ordered = entities.filter(|&&entity| adapter.is_runtime_scene_entity(world, entity) && adapter.runtime_entity_tag(world, entity) == Some(tag.as_str()))
                .map(|&entity| (world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0), entity.to_bits(), entity));
            if all {
                let mut entities: Vec<_> = ordered.collect();
                entities.sort_unstable_by_key(|&(order, bits, _)| (order, bits));
                entities.into_iter().map(|(_, _, entity)| entity).collect()
            } else {
                ordered.min_by_key(|&(order, bits, _)| (order, bits)).map(|(_, _, entity)| entity).into_iter().collect()
            }
        })).unwrap_or_default();
        if !all { return matches.first().map_or_else(|| Ok(Value::new_null(ctx.clone())), |&entity| entity_object(ctx, entity).map(Object::into_value)); }
        let array = Array::new(ctx.clone())?;
        for (i, entity) in matches.into_iter().enumerate() { array.set(i, entity_object(ctx, entity)?)?; }
        Ok(array.into_value())
    }

    enum Request {
        Destroy(RuntimeEntityTarget),
        Spawn(String, Option<Entity>, [f32; 3]),
        Create(Option<RuntimeEntityTarget>, ScriptEntityCreate),
        Clone(RuntimeEntityTarget, Option<RuntimeEntityTarget>, Option<String>),
        Reparent(RuntimeEntityTarget, Option<RuntimeEntityTarget>),
        Component(RuntimeEntityTarget, ScriptRuntimeComponent, bool),
    }

    fn bounded_string(value: &Value<'_>, max: usize) -> Option<String> {
        value.as_string()?.to_string().ok().filter(|text| text.len() <= max && !text.contains('\0'))
    }

    fn parse_request<'js>(ctx: &Ctx<'js>, op: &str, a: Value<'js>, b: Option<Value<'js>>, caller: Option<Entity>) -> Result<Request, &'static str> {
        let target_only = |value| target(ctx, value, caller).and_then(|target| target.ok_or("InvalidTarget"));
        let value = |value: Option<Value<'js>>| value.unwrap_or_else(|| Value::new_undefined(ctx.clone()));
        match op {
            "instantiatePrefab" => {
                let path = bounded_string(&a, 4096).filter(|text| !text.is_empty()).ok_or("InvalidPrefabPath")?;
                let (parent, offset) = prefab_options(ctx, b)?;
                Ok(Request::Spawn(path, parent, offset))
            }
            "createEntity" => {
                let (parent, name, tag) = entity_options(ctx, a, true)?;
                Ok(Request::Create(parent, ScriptEntityCreate { name: name.unwrap_or_else(|| "Entity".into()), tag: tag.unwrap_or_default() }))
            }
            "cloneEntity" => {
                let source = target_only(a)?;
                let (parent, name, _) = entity_options(ctx, value(b), false)?;
                Ok(Request::Clone(source, parent, name))
            }
            "destroyEntity" => Ok(Request::Destroy(target_only(a)?)),
            "setEntityParent" => {
                let parent = b.filter(|value| !value.is_undefined()).ok_or("InvalidParent")?;
                Ok(Request::Reparent(target_only(a)?, target(ctx, parent, None).map_err(|_| "InvalidParent")?))
            }
            "addComponent" | "removeComponent" => {
                let component = bounded_string(&value(b), 32).and_then(|name| ScriptRuntimeComponent::parse(&name)).ok_or("UnsupportedComponent")?;
                Ok(Request::Component(target_only(a)?, component, op == "addComponent"))
            }
            _ => unreachable!("runtime entity operation"),
        }
    }

    fn entity_options<'js>(ctx: &Ctx<'js>, value: Value<'js>, create: bool) -> Result<(Option<RuntimeEntityTarget>, Option<String>, Option<String>), &'static str> {
        if value.is_undefined() { return Ok((None, None, None)); }
        let options = value.as_object().filter(|object| !object.is_array()).ok_or("InvalidEntityOptions")?;
        let get = |key| options.get::<_, Value>(key).map_err(|_| { ctx.catch(); "InvalidEntityOptions" });
        let text = |value: Value<'js>, error| if value.is_undefined() { Ok(None) } else { bounded_string(&value, MAX_NAME_BYTES).map(Some).ok_or(error) };
        let parent = target(ctx, get("parent")?, None).map_err(|_| "InvalidParent")?;
        let name = text(get("name")?, "InvalidEntityName")?;
        let tag = if create { text(get("tag")?, "InvalidEntityTag")? } else { None };
        Ok((parent, name, tag))
    }

    fn prefab_options<'js>(ctx: &Ctx<'js>, options: Option<Value<'js>>) -> Result<(Option<Entity>, [f32; 3]), &'static str> {
        let Some(options) = options.filter(|options| !options.is_undefined()) else { return Ok((None, [0.0; 3])); };
        let options = options.as_object().filter(|object| !object.is_array()).ok_or("InvalidPrefabOptions")?;
        let get = |key| options.get::<_, Value>(key).map_err(|_| { ctx.catch(); "InvalidPrefabOptions" });
        let parent = match target(ctx, get("parent")?, None)? {
            Some(RuntimeEntityTarget::Live(parent)) => Some(parent),
            Some(RuntimeEntityTarget::Pending(_)) => return Err("InvalidTarget"),
            None => None,
        };
        let offset = get("offset")?;
        if offset.is_undefined() { return Ok((parent, [0.0; 3])); }
        let array = offset.as_array().filter(|array| array.len() == 3).ok_or("InvalidPrefabOffset")?;
        let number = |index| array.get::<Value>(index).map_err(|_| { ctx.catch(); "InvalidPrefabOffset" })?.as_number()
            .map(|number| number as f32).filter(|number| number.is_finite()).ok_or("InvalidPrefabOffset");
        Ok((parent, [number(0)?, number(1)?, number(2)?]))
    }

    fn target<'js>(ctx: &Ctx<'js>, value: Value<'js>, default: Option<Entity>) -> Result<Option<RuntimeEntityTarget>, &'static str> {
        if value.is_undefined() { return Ok(default.map(RuntimeEntityTarget::Live)); }
        if value.is_null() { return Ok(None); }
        let object = value.as_object().ok_or("InvalidTarget")?;
        let world: Value = object.get("__meWorld").map_err(|_| { ctx.catch(); "InvalidTarget" })?;
        if !world.is_undefined() {
            let owner = world.as_string().and_then(|world| world.to_string().ok()).and_then(|world| world.parse::<usize>().ok()).ok_or("InvalidTarget")?;
            if SCRIPT_ENTITY_WORLD.get() != Some(owner) { return Err("InvalidTarget"); }
        }
        let pending: Value = object.get("__meRuntimeRequest").map_err(|_| { ctx.catch(); "InvalidTarget" })?;
        if !pending.is_undefined() {
            return pending.as_number().and_then(crate::host_api::particle_emit::unsigned_integer)
                .filter(|&id| id != 0).map(|id| Some(RuntimeEntityTarget::Pending(id))).ok_or("InvalidTarget");
        }
        crate::host_api::dispatch::parse_target(ctx, value, None).map_err(|_| { ctx.catch(); "InvalidTarget" })?
            .map(|entity| Some(RuntimeEntityTarget::Live(entity))).ok_or("InvalidTarget")
    }

    fn failure<'js>(ctx: &Ctx<'js>, reason: &str) -> rquickjs::Result<Value<'js>> {
        let object = Object::new(ctx.clone())?;
        object.prop("ok", Property::from(false).enumerable())?;
        object.prop("reason", Property::from(reason).enumerable())?;
        Ok(object.into_value())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{RuntimeEntityCommand, RuntimeEntityQueue, RuntimeEntityTarget};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::{dispatch, pending_destruction};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::host_api::{HostBridge, entity_object};

    struct StubAdapter;
    impl crate::ScriptHostAdapter for StubAdapter {
        fn is_runtime_scene_entity(&self, _: &World, _: Entity) -> bool { true }
        fn supports_runtime_entity_edits(&self) -> bool { true }
        fn supports_runtime_component(&self, kind: ScriptRuntimeComponent) -> bool { kind != ScriptRuntimeComponent::NavAgent3D }
        fn has_runtime_component(&self, _: &World, _: Entity, kind: ScriptRuntimeComponent) -> bool { kind == ScriptRuntimeComponent::PointLight }
    }

    #[test]
    fn pending_has_component_inherits_clone_and_respects_ancestor_destroy() {
        let mut world = World::new();
        world.insert_resource(RuntimeEntityQueue::default());
        let live_parent = world.spawn_empty().id();
        let live_child = world.spawn(me_ecs::ParentEntity(live_parent)).id();
        let adapter = StubAdapter;
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();

        let mut host = HostBridge::default();
        host.begin(&mut world, &adapter, Some(live_child));
        host.raycast_scope.run(&world, &adapter, || context.with(|ctx| {
            let _bridge = host.install(&ctx).unwrap();
            ctx.globals().set("liveParent", entity_object(&ctx, live_parent).unwrap()).unwrap();
            ctx.globals().set("liveChild", entity_object(&ctx, live_child).unwrap()).unwrap();
            assert!(ctx.eval::<bool, _>(r#"
                // Clone from live entity inherits PointLight from world
                const fromLive = ME.cloneEntity(liveChild);
                const liveInherited = ME.hasComponent(fromLive.pending, 'PointLight') === true
                    && ME.hasComponent(fromLive.pending, 'MeshRenderer') === false;

                // Clone from pending entity inherits staged component before subsequent removal
                const src = ME.createEntity({ name: 'Src' });
                ME.addComponent(src.pending, 'MeshRenderer');
                const copy1 = ME.cloneEntity(src.pending);
                ME.removeComponent(src.pending, 'MeshRenderer');
                const copy2 = ME.cloneEntity(copy1.pending);
                ME.addComponent(copy1.pending, 'UiText');
                const pendingInherited = ME.hasComponent(src.pending, 'MeshRenderer') === false
                    && ME.hasComponent(copy1.pending, 'MeshRenderer') === true
                    && ME.hasComponent(copy2.pending, 'MeshRenderer') === true
                    && ME.hasComponent(copy2.pending, 'UiText') === false;

                // Destroying pending parent invalidates child pending hasComponent
                const p = ME.createEntity({ name: 'P' });
                const c = ME.createEntity({ name: 'C', parent: p.pending });
                ME.addComponent(c.pending, 'MeshRenderer');
                const beforeDestroy = ME.hasComponent(c.pending, 'MeshRenderer') === true;
                ME.destroyEntity(p.pending);
                const afterDestroy = ME.hasComponent(c.pending, 'MeshRenderer') === false;

                // Destroying live ancestor of pending child invalidates pending hasComponent
                const underLive = ME.createEntity({ name: 'UnderLive', parent: liveChild });
                ME.addComponent(underLive.pending, 'MeshRenderer');
                const beforeLiveDestroy = ME.hasComponent(underLive.pending, 'MeshRenderer') === true;
                ME.destroyEntity(liveParent);
                const afterLiveDestroy = ME.hasComponent(underLive.pending, 'MeshRenderer') === false;

                liveInherited && pendingInherited && beforeDestroy && afterDestroy && beforeLiveDestroy && afterLiveDestroy
            "#).unwrap());
        }));
        host.finish();
    }

    #[test]
    fn controlled_components_round_trip_and_has_component_respects_read_only_and_reload() {
        assert_eq!(ScriptRuntimeComponent::ALL.len(), 28);
        for &kind in &ScriptRuntimeComponent::ALL {
            assert_eq!(ScriptRuntimeComponent::parse(kind.as_str()), Some(kind));
        }
        assert!(handles("hasComponent") && !is_write("hasComponent"));

        let mut world = World::new();
        world.insert_resource(RuntimeEntityQueue::default());
        let entity = world.spawn_empty().id();
        let adapter = StubAdapter;
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();

        let mut host = HostBridge::default();
        host.read_only.set(true);
        host.begin(&mut world, &adapter, Some(entity));
        host.raycast_scope.run(&world, &adapter, || context.with(|ctx| {
            let _bridge = host.install(&ctx).unwrap();
            ctx.globals().set("target", entity_object(&ctx, entity).unwrap()).unwrap();
            assert!(ctx.eval::<bool, _>(r#"
                ME.hasComponent('PointLight') === true &&
                ME.hasComponent(target, 'PointLight') === true &&
                ME.hasComponent('NavAgent3D') === false &&
                ME.hasComponent(null, 'PointLight') === false &&
                ME.hasComponent('MeshRenderer') === false &&
                (() => { try { ME.hasComponent('Bogus'); return false; } catch (e) { return e instanceof RangeError; } })()
            "#).unwrap());
        }));
        host.finish();

        host.read_only.set(false);
        host.begin(&mut world, &adapter, Some(entity));
        host.current.borrow_mut().as_mut().unwrap().reload = Some(crate::host_api::reload::ReloadAccess::Retirement);
        host.raycast_scope.run(&world, &adapter, || context.with(|ctx| {
            assert!(ctx.eval::<bool, _>(r#"
                (() => { try { ME.hasComponent('PointLight'); return false; } catch (e) { return e.message.includes('UnavailableDuringReload'); } })() &&
                (() => { try { ME.hasComponent('Bogus'); return false; } catch (e) { return !(e instanceof RangeError) && e.message.includes('UnavailableDuringReload'); } })()
            "#).unwrap());
        }));
        assert!(host.current.borrow().as_ref().unwrap().invalid().is_some());
        host.finish();
    }
}
