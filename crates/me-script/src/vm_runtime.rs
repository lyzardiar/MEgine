#[allow(dead_code, reason = "consumed by the companion hot-reload slot swap")]
pub(crate) mod reload;

pub(crate) use crate::callback::{Hook, ResolvedField, SlotArgs, SlotCallback};
use crate::{
    CanvasControlValue, LoadedScriptModule, ScriptError, ScriptFault, ScriptFaultKind, ScriptFieldValue, ScriptSchema, ScriptSourceLoader,
    callback::FieldTarget,
    debug_hook::DebugRuntime,
    diagnostics::js_fault,
    host_api::{HostBridge, array, context_object, entity_object, exception},
    loader::{ModuleSources, ProjectModuleLoader, ProjectResolver, WRAPPER_PREFIX, validate_project_path},
    schema,
    vm::QuickJsVm,
};
use crate::{ScriptSessionMode, runtime_api::optional_entity};
use me_ecs::Entity;
use rquickjs::{Array, Ctx, Function, IntoJs, Module, Object, Persistent, Value, function::This, object::Property};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone)]
pub(crate) struct Behavior {
    template: Persistent<Object<'static>>,
    is_class: bool,
    hooks: [Option<Persistent<Function<'static>>>; Hook::ALL.len()],
    pub schema: ScriptSchema,
    awake_budget: std::time::Duration,
}

impl Behavior {
    pub fn has_hook(&self, hook: Hook) -> bool { self.hooks[hook as usize].is_some() }
}

pub(crate) type Instance = Persistent<Object<'static>>;

#[derive(Default)]
pub(crate) struct VmRuntime {
    pub host: HostBridge,
    pub debug: Option<Rc<DebugRuntime>>,
    bridge: Option<Persistent<Object<'static>>>,
    context_fn: Option<Persistent<Function<'static>>>,
    has_own_fn: Option<Persistent<Function<'static>>>,
    freeze_fn: Option<Persistent<Function<'static>>>,
    clone_behavior: Option<Persistent<Function<'static>>>,
    reload_intrinsics: Option<Persistent<Object<'static>>>,
    reload_source: Option<Arc<dyn ScriptSourceLoader>>,
    reload_rejected: Cell<bool>,
    pending_loader: RefCell<Option<Arc<dyn ScriptSourceLoader>>>,
    sources: ModuleSources,
    modules: HashMap<String, Result<Behavior, ScriptFault>>,
    imported: Rc<Cell<bool>>,
    dependencies: Rc<RefCell<crate::source_revision::ScriptDependencyGraph>>,
}

impl VmRuntime {
    pub(crate) fn take_pending_loader(&self) -> Option<Arc<dyn ScriptSourceLoader>> {
        self.pending_loader.borrow_mut().take()
    }
}

impl QuickJsVm {
    pub(crate) fn install_host(&mut self) -> Result<(), ScriptError> {
        let (bridge, context_fn, has_own_fn, freeze_fn, clone_behavior, reload_intrinsics) = self.context().with(|ctx| {
            let result = || {
                let bridge = self.script.host.install(&ctx)?;
                let bridge_obj = bridge.clone().restore(&ctx)?;
                let context_fn: Function = bridge_obj.get("context")?;
                let has_own_fn: Function = bridge_obj.get("hasOwn")?;
                let freeze_fn: Function = bridge_obj.get("freeze")?;
                let clone_behavior: Function = ctx.eval(include_str!("clone_behavior.js"))?;
                let reload_intrinsics: Object = ctx.eval(include_str!("vm_runtime/reload_state.js"))?;
                Ok((
                    bridge,
                    Persistent::save(&ctx, context_fn),
                    Persistent::save(&ctx, has_own_fn),
                    Persistent::save(&ctx, freeze_fn),
                    Persistent::save(&ctx, clone_behavior),
                    Persistent::save(&ctx, reload_intrinsics),
                ))
            };
            result().map_err(|error| js_fault(&ctx, error, "mengine:host", ScriptFaultKind::RuntimeException))
        })?;
        self.script.bridge = Some(bridge);
        self.script.context_fn = Some(context_fn);
        self.script.has_own_fn = Some(has_own_fn);
        self.script.freeze_fn = Some(freeze_fn);
        self.script.clone_behavior = Some(clone_behavior);
        self.script.reload_intrinsics = Some(reload_intrinsics);
        Ok(())
    }

    pub(crate) fn enable_debugger(&mut self, hook: Rc<RefCell<dyn crate::ScriptDebugHook>>, mapper: Option<Rc<dyn crate::StackFrameMapper>>) -> Result<(), ScriptError> {
        self.ensure_initialized()?;
        let watchdog = self.watchdog().clone();
        self.script.debug = Some(self.context().with(|ctx| {
            DebugRuntime::install(&ctx, hook, mapper, watchdog, self.script.host.read_only_flag(), None)
                .map_err(|error| js_fault(&ctx, error, "mengine:debugger", ScriptFaultKind::ModuleEval))
        })?);
        Ok(())
    }

    pub(crate) fn configure_loader(&self, loader: Arc<dyn ScriptSourceLoader>) {
        if !self.is_initialized() {
            *self.script.pending_loader.borrow_mut() = Some(loader);
            return;
        }
        *self.script.pending_loader.borrow_mut() = None;
        self.install_loader(loader);
    }

    pub(crate) fn install_loader(&self, loader: Arc<dyn ScriptSourceLoader>) {
        let sources = self.script.sources.clone();
        let imported = self.script.imported.clone();
        let resolver = ProjectResolver { loader, sources: sources.clone(), imported, graph: self.script.dependencies.clone() };
        if let Some(debug) = &self.script.debug {
            self.runtime().set_loader(resolver, crate::debug_hook::DebugModuleLoader { sources, debug: Rc::downgrade(debug) });
        } else {
            self.runtime().set_loader(resolver, ProjectModuleLoader(sources));
        }
    }

    pub fn dependency_graph(&self) -> crate::source_revision::ScriptDependencyGraph { self.script.dependencies.borrow().clone() }

    pub(crate) fn eval_loaded_entry(&mut self, source: &LoadedScriptModule) -> Result<(), ScriptFault> {
        self.ensure_initialized().map_err(|error| crate::session::to_fault(error, &source.module_specifier))?;
        if let Some(debug) = &self.script.debug {
            debug.poll();
            let executable = debug.rewrite(source)?;
            self.eval_named(&executable, &source.module_specifier)
        } else {
            self.eval_named(&source.executable_js, &source.module_specifier)
        }
    }

    pub(crate) fn load_behavior(&mut self, source: LoadedScriptModule) -> (Result<Behavior, ScriptFault>, bool) {
        let path = source.module_specifier.clone();
        if let Some(cached) = self.script.modules.get(&path) { return (cached.clone(), false); }
        if let Err(error) = self.ensure_initialized() {
            let fault = crate::session::to_fault(error, &path);
            self.script.modules.insert(path, Err(fault.clone()));
            return (Err(fault), true);
        }
        let result = self.evaluate_behavior(&source);
        self.script.modules.insert(path, result.clone());
        (result, true)
    }

    fn evaluate_behavior(&self, source: &LoadedScriptModule) -> Result<Behavior, ScriptFault> {
        let path = &source.module_specifier;
        validate_project_path(path)?;
        let source = self.script.sources.borrow_mut().entry(path.clone()).or_insert_with(|| Rc::new(source.clone())).clone();
        let awake_budget = crate::debug_watchdog::startup_budget(&source);
        self.with_budget(path, awake_budget, || self.context().with(|ctx| {
            let exported = export_default(self, &ctx, path)?;
            let mut phase = ScriptFaultKind::ModuleEval;
            let result = || {
                let is_class = exported.is_function();
                let methods = if is_class {
                    let factory = self.script.clone_behavior.as_ref().unwrap().clone().restore(&ctx)?;
                    factory.get::<_, Function>("inspect")?.call::<_, Object>((exported.clone(),))?
                } else { exported.clone() };
                let schema = schema::extract(&ctx, &exported, &source, &mut phase)?;
                let mut hooks = std::array::from_fn(|_| None);
                for hook in Hook::ALL {
                    let value: Value = methods.get(hook.name())?;
                    if !value.is_undefined() && !value.is_null() {
                        let function = value.into_function().ok_or_else(|| exception(&ctx, &format!("{} must be a function", hook.name())))?;
                        hooks[hook as usize] = Some(Persistent::save(&ctx, function));
                    }
                }
                Ok(Behavior { template: Persistent::save(&ctx, exported), is_class, hooks, schema, awake_budget })
            };
            result().map_err(|error| js_fault(&ctx, error, path, phase))
        }))
    }

    pub(crate) fn extract_schema(loader: Arc<dyn ScriptSourceLoader>, source: LoadedScriptModule) -> Result<(Result<ScriptSchema, ScriptFault>, bool), ScriptError> {
        let sandbox = Self::with_memory_limit(16 * 1024 * 1024)?;
        sandbox.configure_loader(loader);
        let path = &source.module_specifier;
        validate_project_path(path)?;
        sandbox.script.sources.borrow_mut().insert(path.clone(), Rc::new(source.clone()));
        let result = sandbox.with_budget(path, crate::debug_watchdog::startup_budget(&source), || sandbox.context().with(|ctx| {
            // Capture intrinsics before evaluating project code. The schema VM has no host bridge.
            let inspect = ctx.eval::<Function, _>(include_str!("clone_behavior.js")).and_then(|factory| factory.get::<_, Function>("inspect"))
                .map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::ModuleEval))?;
            let exported = export_default(&sandbox, &ctx, path)?;
            if exported.is_function() {
                inspect.call::<_, Object>((exported.clone(),)).map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::ModuleEval))?;
            }
            let mut phase = ScriptFaultKind::ModuleEval;
            schema::extract(&ctx, &exported, &source, &mut phase).map_err(|error| js_fault(&ctx, error, path, phase))
        }));
        Ok((result, sandbox.script.imported.get()))
    }

    pub(crate) fn instantiate(&self, behavior: &Behavior) -> Result<Instance, ScriptFault> {
        let path = &behavior.schema.module_specifier;
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let template = behavior.template.clone().restore(&ctx)?;
                let clone_behavior = self.script.clone_behavior.as_ref().unwrap().clone().restore(&ctx)?;
                let instance: Object = clone_behavior.call((template,))?;
                Ok(Persistent::save(&ctx, instance))
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::ModuleEval))
        }))
    }

    pub(crate) fn attach_component(&self, behavior: &Behavior, instance: &Instance, entity: Entity, slot_id: u32) -> Result<(), ScriptFault> {
        self.bind_component(behavior, instance, entity, slot_id, true)
    }

    pub(crate) fn detach_component(&self, behavior: &Behavior, instance: &Instance, entity: Entity, slot_id: u32) -> Result<(), ScriptFault> {
        self.bind_component(behavior, instance, entity, slot_id, false)
    }

    fn bind_component(&self, behavior: &Behavior, instance: &Instance, entity: Entity, slot_id: u32, attach: bool) -> Result<(), ScriptFault> {
        if !behavior.is_class { return Ok(()); }
        let path = &behavior.schema.module_specifier;
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let factory = self.script.clone_behavior.as_ref().unwrap().clone().restore(&ctx)?;
                let instance = instance.clone().restore(&ctx)?;
                let entity = entity_object(&ctx, entity)?;
                if attach {
                    let template = behavior.template.clone().restore(&ctx)?;
                    factory.get::<_, Function>("attach")?.call((instance, template, entity, slot_id))
                } else {
                    factory.get::<_, Function>("detach")?.call((instance, entity, slot_id))
                }
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    pub(crate) fn inject_fields(&self, instance: &Instance, path: &str, fields: &[ResolvedField]) -> Result<(), ScriptFault> {
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let instance = instance.clone().restore(&ctx)?;
                let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                for field in fields {
                    let value = match field.target {
                        FieldTarget::Component { entity, attached: Some(kind) } => {
                            let factory = self.script.clone_behavior.as_ref().unwrap().clone().restore(&ctx)?;
                            factory.get::<_, Function>("componentField")?.call((instance.clone(), entity_object(&ctx, entity)?, kind.as_str()))?
                        }
                        FieldTarget::Entity(entity) => freeze.call((entity_object(&ctx, entity)?,))?,
                        FieldTarget::Entities(ref targets) => {
                            let array = Array::new(ctx.clone())?;
                            for (i, target) in targets.iter().enumerate() {
                                let value = match target {
                                    Some(entity) => freeze.call((entity_object(&ctx, *entity)?,))?,
                                    None => Value::new_null(ctx.clone()),
                                };
                                array.set(i, value)?;
                            }
                            array.into_value()
                        }
                        _ => js_field(&ctx, &freeze, &field.field.value)?,
                    };
                    instance.prop(field.field.name.as_str(), Property::from(value).writable().configurable().enumerable())?;
                }
                Ok(())
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }

    pub(crate) fn call_behavior(&self, instance: &Instance, behavior: &Behavior, callback: SlotCallback) -> Result<bool, ScriptFault> {
        let path = &behavior.schema.module_specifier;
        if let Some(debug) = &self.script.debug { debug.entity.set(Some(callback.entity)); }
        use crate::debug_watchdog::{Budget, CALL_BUDGET};
        let limit = match callback.args.hook() {
            Some(Hook::Awake) => Budget::Elapsed(behavior.awake_budget),
            // Frame work keeps its 50 ms CPU limit even when Android deschedules the VM.
            #[cfg(target_os = "android")]
            Some(Hook::Update | Hook::FixedUpdate) => Budget::FrameCpu,
            #[cfg(not(target_os = "android"))]
            Some(Hook::Update) if behavior.awake_budget > CALL_BUDGET => Budget::FrameCpu,
            _ => Budget::Elapsed(CALL_BUDGET),
        };
        #[cfg(target_os = "android")]
        let (started, setup) = (std::time::Instant::now(), Cell::new(None));
        let result = self.with_budget(path, limit, || self.context().with(|ctx| {
            let result = || {
                let instance = instance.clone().restore(&ctx)?;
                let factory = if behavior.is_class { Some(self.script.clone_behavior.as_ref().unwrap().clone().restore(&ctx)?) } else { None };
                let function = if let SlotArgs::Asset(completion) = callback.args {
                    completion.callback.clone().restore(&ctx)?
                } else if let SlotArgs::TimerCallback(handler) = callback.args {
                    handler.clone().restore(&ctx)?
                } else if let Some(function) = callback.args.named_function() {
                    let has_own = if let Some(factory) = &factory { factory.get::<_, Function>("hasMethod")? }
                        else { self.script.has_own_fn.as_ref().unwrap().clone().restore(&ctx)? };
                    if !has_own.call::<_, bool>((instance.clone(), function))? { return Ok(false); }
                    let handler: Value = instance.get(function)?;
                    if handler.is_undefined() || handler.is_null() { return Ok(false); }
                    if matches!(callback.args, SlotArgs::CanvasTrigger { .. }) && !handler.is_function() { return Ok(false); }
                    handler.into_function().ok_or_else(|| exception(&ctx, &format!("script event handler {function} must be a function")))?
                } else {
                    let hook = callback.args.hook().unwrap();
                    let Some(handler) = &behavior.hooks[hook as usize] else { return Ok(false); };
                    handler.clone().restore(&ctx)?
                };
                let make = self.script.context_fn.as_ref().unwrap().clone().restore(&ctx)?;
                let arg = context_object(&ctx, &make, callback.token, callback.entity, callback.slot_id, callback.time)?;
                let function = if let Some(factory) = factory {
                    factory.get::<_, Function>("scope")?.call::<_, Function>((function, arg.clone()))?
                } else { function };
                #[cfg(target_os = "android")]
                setup.set(Some(started.elapsed()));
                me_base::canvas_layout_probe::script_callback();
                let value: Value = match callback.args {
                    SlotArgs::Asset(completion) => {
                        let (code, message, text) = completion.arguments();
                        function.call((This(instance), arg, code, message, text))?
                    }
                    SlotArgs::Lifecycle(Hook::Update) => function.call((This(instance), arg, callback.time.dt))?,
                    SlotArgs::Lifecycle(Hook::FixedUpdate) => function.call((This(instance), arg, callback.time.fixed_dt))?,
                    SlotArgs::Lifecycle(_) | SlotArgs::TimerCallback(_) => function.call((This(instance), arg))?,
                    SlotArgs::Event(event) => {
                        let bridge = self.script.bridge.as_ref().unwrap().clone().restore(&ctx)?;
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        let parse: Function = bridge.get("parseMessage")?;
                        let payload = Object::new(ctx.clone())?;
                        let source: Value = freeze.call((entity_object(&ctx, event.source.key.0)?,))?;
                        payload.set("source", source)?;
                        payload.set("sourceSlotId", event.source.key.1)?;
                        payload.set("name", event.name.as_str())?;
                        payload.set("data", parse.call::<_, Value>((event.data.as_str(),))?)?;
                        function.call((This(instance), arg, freeze.call::<_, Value>((payload,))?))?
                    }
                    SlotArgs::Timer(id, data) => {
                        let bridge = self.script.bridge.as_ref().unwrap().clone().restore(&ctx)?;
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        let parse: Function = bridge.get("parseMessage")?;
                        let payload = Object::new(ctx.clone())?;
                        payload.set("id", id)?;
                        payload.set("data", parse.call::<_, Value>((data,))?)?;
                        function.call((This(instance), arg, freeze.call::<_, Value>((payload,))?))?
                    }
                    SlotArgs::Click(count) => function.call((This(instance), arg, f64::from(count)))?,
                    SlotArgs::LinkClick { link_id, span_index, count, .. } => function.call((This(instance), arg, link_id, f64::from(span_index), f64::from(count)))?,
                    SlotArgs::Canvas(value) => call_canvas_value(&function, instance, arg, value)?,
                    SlotArgs::VirtualRow(identity, event) => {
                        let bridge = self.script.bridge.as_ref().unwrap().clone().restore(&ctx)?;
                        crate::virtual_list_api::quickjs::call(&ctx, &bridge, &function, instance, arg, identity, event)?
                    }
                    SlotArgs::Physics2D(crate::ScriptPhysicsEvent2D::Trigger { sensor, other, .. }) => {
                        function.call((This(instance), arg, entity_object(&ctx, sensor)?, entity_object(&ctx, other)?))?
                    }
                    SlotArgs::Physics2D(event) => {
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        function.call((This(instance), arg, event.collision_js(&ctx, &freeze)?))?
                    }
                    SlotArgs::Physics3D(event, sequence) => {
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        function.call((This(instance), arg, event.to_js(&ctx, &freeze, sequence)?))?
                    }
                    SlotArgs::CanvasAction(action, source, count) => function.call((This(instance), arg, action, entity_object(&ctx, source)?, f64::from(count)))?,
                    SlotArgs::CanvasTrigger { event, entered, .. } => {
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        let event = event.to_js(&ctx, &freeze)?;
                        entered.set(true);
                        function.call((This(instance), arg, event))?
                    }
                    SlotArgs::DragDrop(event, route) => {
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        let event = crate::drag_drop::js::event(&ctx, &freeze, event)?;
                        match route {
                            Some(name) => function.call((This(instance), arg, name, event))?,
                            None => function.call((This(instance), arg, event))?,
                        }
                    }
                    SlotArgs::CanvasInput(input, mode, focused) => {
                        let mode = match mode { ScriptSessionMode::Editor => "editor", ScriptSessionMode::Player => "player" };
                        function.call((This(instance), arg, input.to_js(&ctx)?, mode, optional_entity(&ctx, focused)?))?
                    }
                    SlotArgs::Animation { param, context, .. } => {
                        let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                        function.call((This(instance), param.to_js(&ctx)?, context.to_js(&ctx, &freeze)?, arg))?
                    }
                };
                if callback.args.is_drop() && value.as_bool() == Some(false) {
                    return Err(exception(&ctx, "Canvas drop rejected by script"));
                }
                ensure_synchronous(&ctx, value)?;
                Ok(true)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }));
        if let Some(debug) = &self.script.debug { debug.entity.set(None); }
        #[cfg(target_os = "android")]
        if matches!(&result, Err(fault) if fault.kind == ScriptFaultKind::ExecutionTimeout) {
            tracing::warn!(path, setup_us = ?setup.get().map(|t| t.as_micros() as u64), total_us = started.elapsed().as_micros() as u64, "Script callback deadline exceeded");
        }
        result
    }

    pub(crate) fn invoke_global_value(&self, fn_name: &str, entity: Entity, value: &CanvasControlValue, path: &str) -> Result<(), ScriptFault> {
        if !self.is_initialized() {
            return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, format!("{fn_name} is not defined")));
        }
        self.budget(path, || self.context().with(|ctx| {
            let result = || {
                let globals = ctx.globals();
                let function: Function = globals.get(fn_name)?;
                let freeze = self.script.freeze_fn.as_ref().unwrap().clone().restore(&ctx)?;
                let entity = freeze.call((entity_object(&ctx, entity)?,))?;
                me_base::canvas_layout_probe::script_callback();
                ensure_synchronous(&ctx, call_canvas_value(&function, globals, entity, value)?)
            };
            result().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }
}

fn call_canvas_value<'js>(function: &Function<'js>, receiver: Object<'js>, first: Object<'js>, value: &CanvasControlValue) -> rquickjs::Result<Value<'js>> {
    match value {
        CanvasControlValue::Slider(value) => function.call((This(receiver), first, *value)),
        CanvasControlValue::Toggle(is_on) => function.call((This(receiver), first, *is_on)),
        CanvasControlValue::Dropdown { index, option_text } => function.call((This(receiver), first, *index, option_text.as_str())),
    }
}

fn export_default<'js>(vm: &QuickJsVm, ctx: &Ctx<'js>, path: &str) -> Result<Object<'js>, ScriptFault> {
    // QuickJS resolves canonical modules through its own cache, including direct slots also imported by another script.
    let wrapper = format!("import * as behavior from {path:?}; export default behavior.default;");
    // Declaration resolves and compiles static imports, including host I/O and TypeScript
    // translation. Resume the watchdog before error conversion or running any module code.
    let declare = || Module::declare(ctx.clone(), format!("{WRAPPER_PREFIX}{path}"), wrapper);
    let declared = if vm.script.is_reload_candidate() { declare() } else { vm.watchdog().paused(declare) }
        .map_err(|error| js_fault(ctx, error, path, ScriptFaultKind::SyntaxError))?;
    let evaluate = || {
        let (module, promise) = declared.eval()?;
        promise.result::<()>().ok_or_else(|| exception(ctx, "top-level await is not supported in component scripts"))??;
        let export: Value = module.get("default")?;
        export.into_object().filter(|object| !object.is_array())
            .ok_or_else(|| exception(ctx, "expected a default behavior object"))
    };
    evaluate().map_err(|error| js_fault(ctx, error, path, ScriptFaultKind::ModuleEval))
}

pub(crate) fn ensure_synchronous<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<()> {
    if value.is_promise() { return Err(exception(ctx, "callbacks must complete synchronously")); }
    Ok(())
}

impl QuickJsVm {
    pub(crate) fn call_async_load(
        &self,
        callback: &Persistent<Function<'static>>,
        event: &crate::async_load::LoadEventKind,
        token: u32,
        owner: Option<(Entity, u32)>,
        time: crate::host_api::ScriptTime,
        path: &str,
    ) -> Result<(), ScriptFault> {
        self.budget(path, || self.context().with(|ctx| {
            let run = || {
                let func = callback.clone().restore(&ctx)?;
                let (kind, payload) = crate::async_load::bridge::event_to_js(&ctx, event)?;
                let context: Value = if let Some((entity, slot_id)) = owner {
                    let make = self.script.context_fn.as_ref().unwrap().clone().restore(&ctx)?;
                    context_object(&ctx, &make, token, entity, slot_id, time)?.into_value()
                } else {
                    self.script.bridge.as_ref().unwrap().clone().restore(&ctx)?.get::<_, Object>("global")?.into_value()
                };
                me_base::canvas_layout_probe::script_callback();
                let thrown = match func.call::<_, Value>((kind, payload, context)) {
                    Ok(woke) if woke.as_bool() == Some(true) => None,
                    Ok(_) => return Ok(()),
                    // The JS adapter settles the Promise before calling the user handler.
                    // Run its continuations before the old VM exits, preserving the handler fault.
                    Err(rquickjs::Error::Exception) if !matches!(event, crate::async_load::LoadEventKind::Progress { .. }) => Some(ctx.catch()),
                    Err(error) => return Err(error),
                };
                let jobs = ctx.drain_jobs();
                if let Some(error) = thrown { return Err(ctx.throw(error)); }
                if let Err(error) = jobs { return Err(ctx.throw(error.into_value(&ctx)?)); }
                Ok(())
            };
            run().map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::RuntimeException))
        }))
    }
}

fn js_field<'js>(ctx: &Ctx<'js>, freeze: &Function<'js>, field: &ScriptFieldValue) -> rquickjs::Result<Value<'js>> {
    use ScriptFieldValue as Field;
    match field {
        Field::Bool(value) => value.into_js(ctx),
        Field::I32(value) => value.into_js(ctx),
        Field::F32(value) => value.into_js(ctx),
        Field::Vec2(value) => Ok(array(ctx, *value)?.into_value()),
        Field::Vec3(value) => Ok(array(ctx, *value)?.into_value()),
        Field::Color(value) => Ok(array(ctx, *value)?.into_value()),
        Field::Str(value) => value.as_str().into_js(ctx),
        Field::EntityRef(_) => Ok(Value::new_null(ctx.clone())),
        Field::AssetRef { guid, path } => {
            if guid.is_none() && path.is_empty() { return Ok(Value::new_null(ctx.clone())); }
            let asset = Object::new(ctx.clone())?;
            let guid = match guid {
                Some(guid) => guid.to_string().into_js(ctx)?,
                None => Value::new_null(ctx.clone()),
            };
            asset.prop("guid", Property::from(guid).enumerable())?;
            asset.prop("path", Property::from(path.as_str()).enumerable())?;
            freeze.call((asset,))
        }
        list => {
            let array = Array::new(ctx.clone())?;
            for i in 0..list.list_len().unwrap() {
                array.set(i, js_field(ctx, freeze, &list.list_get(i).unwrap())?)?;
            }
            Ok(array.into_value())
        }
    }
}
