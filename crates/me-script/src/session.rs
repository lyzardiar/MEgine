use crate::{
    CanvasValueEvent, MAX_UI_CALLBACK_DEPTH, NoScriptHostAdapter, PlatformScriptVm, ScriptError, ScriptFault, ScriptFaultKind,
    ScriptCanvasState, ScriptGameInput, ScriptHost, ScriptHostAdapter, ScriptInputSample, ScriptLog, ScriptLogLevel, ScriptLogOrigin, ScriptSourceLoader, StackFrameMapper,
    host_api::{Invocation, LOGS_PER_FRAME, ScriptTime},
    lifecycle::{PlaySession, SlotKey, world_slots},
    runtime_api::{CanvasLinkLayoutChanged, ScriptCanvasInputClaim},
    callback::SlotArgs,
};
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use crate::ScriptDebugHook;
#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;
use std::{collections::{HashMap, HashSet, VecDeque}, fmt, path::PathBuf, rc::Rc, sync::Arc};
use crate::canvas_group::missing_group_message;

mod execution_order;
pub(crate) use execution_order::{ExecutionOrder, stage_index};

const LEGACY_PATH: &str = "mengine:legacy";
const MAX_BUFFERED_LOGS: usize = 8192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptSessionMode { Editor, Player }

#[derive(Clone)]
pub struct ScriptSessionOptions {
    pub project_root: PathBuf,
    pub script_entry: Option<String>,
    pub mode: ScriptSessionMode,
    pub adapter: Rc<dyn ScriptHostAdapter>,
    pub loader: Option<Arc<dyn ScriptSourceLoader>>,
    pub stack_mapper: Option<Rc<dyn StackFrameMapper>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub debug_hook: Option<Rc<RefCell<dyn ScriptDebugHook>>>,
}

impl ScriptSessionOptions {
    pub fn editor(project_root: impl Into<PathBuf>, script_entry: Option<String>) -> Self {
        Self {
            project_root: project_root.into(), script_entry, mode: ScriptSessionMode::Editor,
            adapter: Rc::new(NoScriptHostAdapter), loader: None, stack_mapper: None,
            #[cfg(not(target_arch = "wasm32"))]
            debug_hook: None,
        }
    }

    pub fn player(project_root: impl Into<PathBuf>, script_entry: Option<String>) -> Self {
        Self { mode: ScriptSessionMode::Player, ..Self::editor(project_root, script_entry) }
    }

    /// The browser passes the same mount used to restore the scene.
    #[cfg(target_arch = "wasm32")]
    pub fn web_player(loader: crate::VfsScriptSourceLoader, script_entry: Option<String>) -> Self {
        Self { loader: Some(Arc::new(loader)), ..Self::player(PathBuf::new(), script_entry) }
    }

    pub fn with_adapter(mut self, adapter: impl ScriptHostAdapter + 'static) -> Self {
        self.adapter = Rc::new(adapter);
        self
    }

    fn source_loader(&self) -> Result<Arc<dyn ScriptSourceLoader>, ScriptError> {
        if let Some(loader) = &self.loader { return Ok(loader.clone()); }
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(Arc::new(crate::CachedTsTranspileLoader::new(&self.project_root)?));
        #[cfg(target_arch = "wasm32")]
        Err(ScriptError::Js("browser sessions require a VFS source loader".into()))
    }
}

#[derive(Debug)]
pub struct ScriptPreflightError {
    pub failures: Vec<ScriptLog>,
}

impl fmt::Display for ScriptPreflightError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(output, "script asset preflight failed")?;
        for failure in &self.failures {
            let origin = &failure.origin;
            write!(output, "  {}", failure.formatted_message())?;
            if let Some(bits) = origin.entity_bits {
                write!(output, " (entity {} bits={bits})", origin.entity_name.as_deref().unwrap_or("<unnamed>"))?;
            }
            writeln!(output)?;
        }
        Ok(())
    }
}
impl std::error::Error for ScriptPreflightError {}

#[derive(Debug, thiserror::Error)]
pub enum ScriptSessionStartError {
    #[error(transparent)]
    Preflight(#[from] ScriptPreflightError),
    #[error(transparent)]
    Host(#[from] ScriptError),
}

/// Check project execution order, assigned assets and the resolved entry without evaluating JavaScript.
pub fn preflight(world: &mut World, options: &ScriptSessionOptions) -> Result<(), ScriptPreflightError> {
    ExecutionOrder::load(&options.project_root)?;
    let loader = options.source_loader().map_err(|error| ScriptPreflightError {
        failures: vec![fault_log(ScriptLogOrigin { script_path: options.project_root.display().to_string(), hook: "preflight".into(), ..Default::default() }, &to_fault(error, "project"))],
    })?;
    preflight_with(world, options, loader.as_ref())
}

fn preflight_with(world: &mut World, options: &ScriptSessionOptions, loader: &dyn ScriptSourceLoader) -> Result<(), ScriptPreflightError> {
    let mut failures = Vec::new();
    let slots = world_slots(world);
    let origin = |path: &str, entity, slot_id| origin(world, options.adapter.as_ref(), path, entity, slot_id, "preflight");
    if let Some(entry) = options.script_entry.as_deref().filter(|entry| !entry.is_empty())
        && let Err(error) = loader.preflight(None, entry)
    {
        failures.push(fault_log(origin(entry, None, None), &to_fault(error, entry)));
    }
    for (key, slot) in slots {
        if is_unassigned(&slot) { continue; }
        #[cfg(target_arch = "wasm32")]
        if !slot.enabled { continue; }
        if let Err(error) = loader.preflight(slot.script_guid, &slot.script_path) {
            failures.push(fault_log(origin(&slot.script_path, Some(key.0), Some(key.1)), &to_fault(error, &slot.script_path)));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(ScriptPreflightError { failures }) }
}

/// Create the Play VM and execute initial Awake/Enable before Canvas enters Play.
/// The project host supplies the validated root and its resolved optional entry.
pub fn begin_play_session(world: &mut World, options: ScriptSessionOptions) -> Result<(), ScriptSessionStartError> {
    prepare_play_session(world, options, false)?.install(world)
}

pub struct PreparedPlaySession {
    options: ScriptSessionOptions,
    loader: Arc<dyn ScriptSourceLoader>,
    execution_order: ExecutionOrder,
    #[cfg(not(target_arch = "wasm32"))]
    editor_loader: Option<Arc<crate::CachedTsTranspileLoader>>,
    mapper: Option<Rc<dyn StackFrameMapper>>,
    host: ScriptHost,
}

pub fn prepare_play_session(world: &mut World, options: ScriptSessionOptions, strict: bool) -> Result<PreparedPlaySession, ScriptSessionStartError> {
    let execution_order = ExecutionOrder::load(&options.project_root)?;
    #[cfg(not(target_arch = "wasm32"))]
    let (loader, editor_loader) = if options.mode == ScriptSessionMode::Editor && options.loader.is_none() {
        let project = Arc::new(crate::CachedTsTranspileLoader::new(&options.project_root)?);
        (project.clone() as Arc<dyn ScriptSourceLoader>, Some(project))
    } else { (options.source_loader()?, None) };
    #[cfg(target_arch = "wasm32")]
    let loader = options.source_loader()?;
    if strict || options.mode == ScriptSessionMode::Player { preflight_with(world, &options, loader.as_ref())?; }
    let mapper = options.stack_mapper.clone().or_else(|| Some(Rc::new(loader.clone())));
    let mut next = ScriptHost::new()?;
    #[cfg(target_arch = "wasm32")]
    next.vm.attach_modules(world, loader.as_ref(), options.script_entry.as_deref())?;
    #[cfg(not(target_arch = "wasm32"))]
    if options.mode == ScriptSessionMode::Editor {
        if let Some(hook) = options.debug_hook.clone() { next.vm.enable_debugger(hook, mapper.clone())?; }
    }
    Ok(PreparedPlaySession { options, loader, execution_order, mapper, host: next,
        #[cfg(not(target_arch = "wasm32"))]
        editor_loader,
    })
}

impl PreparedPlaySession {
pub fn install(self, world: &mut World) -> Result<(), ScriptSessionStartError> {
    let Self { options, loader, execution_order, mapper, host: mut next,
        #[cfg(not(target_arch = "wasm32"))]
        editor_loader,
    } = self;
    crate::ScriptCanvasCoordinates::invalidate(world);
    if let Some(mut previous) = world.remove_non_send::<ScriptHost>() {
        shutdown(world, &mut previous);
        next.diagnostics.queue = std::mem::take(&mut previous.diagnostics.queue);
        next.diagnostics.evicted_fault = previous.diagnostics.evicted_fault.take();
    }
    next.enabled = true;
    #[cfg(not(target_arch = "wasm32"))]
    next.vm.configure_loader(loader.clone());
    world.init_resource::<ScriptGameInput>();
    world.init_resource::<crate::mailbox::Mailbox>();
    next.diagnostics.mapper = mapper.map(|mapper| {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(runtime) = &next.vm.script.debug {
            return Rc::new(crate::debug_hook::InstrumentedStackMapper::new(runtime, mapper)) as Rc<dyn StackFrameMapper>;
        }
        mapper
    });
    options.adapter.prepare_physics_3d(world);
    options.adapter.prepare_navigation_3d(world, &options.project_root, options.mode == ScriptSessionMode::Editor);
    #[cfg(not(target_arch = "wasm32"))]
    {
        world.init_resource::<crate::host_api::runtime_entities::RuntimeEntityQueue>();
        options.adapter.prepare_runtime_prefabs(world, &options.project_root);
        options.adapter.prepare_quality(world, &options.project_root);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(project) = &editor_loader {
        next.hot_reload = Some(crate::hot_reload::PlayHotReload::new(options.project_root, options.script_entry.clone(), world, project));
    }
    let mut session = PlaySession::new(options.adapter, loader, execution_order, world);
    next.mode = options.mode;
    next.diagnostics.begin_frame(ScriptTime::read(world).frame);
    if let Some(entry) = options.script_entry.as_deref().filter(|entry| !entry.is_empty()) {
        session.global_path = entry.to_owned();
        let result = session.loader.load(None, entry).and_then(|source| {
            session.global_path.clone_from(&source.module_specifier);
            next.vm.eval_loaded_entry(&source).map_err(Into::into)
        });
        if let Err(error) = result && !next.vm.debugger_stopped() {
            let origin = origin(world, session.adapter.as_ref(), &session.global_path, None, None, "script_entry");
            next.diagnostics.fault(origin, to_fault(error, &session.global_path), true, false);
        }
    }
    session.synchronize(world, &mut next.vm, &mut next.diagnostics);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(project) = editor_loader { project.end_install(); }
    next.session = Some(session);
    #[cfg(target_arch = "wasm32")]
    if let Some(fault) = next.initialization_fault().cloned() {
        shutdown(world, &mut next);
        return Err(ScriptError::Fault(fault).into());
    }
    world.insert_non_send(next);
    Ok(())
}
}

/// Run reverse-order teardown, destroy the VM and retain pending logs for the host to drain.
pub fn end_play_session(world: &mut World) {
    crate::ScriptCanvasLayoutSource::invalidate(world);
    let Some(mut host) = world.remove_non_send::<ScriptHost>() else { return; };
    if !host.enabled {
        world.insert_non_send(host);
        return;
    }
    shutdown(world, &mut host);
    #[cfg(not(target_arch = "wasm32"))]
    {
        host.vm.reset_idle();
        host.quickjs_memory.set(None);
        host.enabled = false;
        host.last_metrics = Default::default();
        host.diagnostics.mapper = None;
        world.insert_non_send(host);
    }
    #[cfg(target_arch = "wasm32")]
    match PlatformScriptVm::new() {
        Ok(vm) => {
            host.vm = vm;
            host.enabled = false;
            host.last_metrics = Default::default();
            host.diagnostics.mapper = None;
            world.insert_non_send(host);
        }
        Err(error) => tracing::error!(%error, "failed to recreate idle script host"),
    }
}

fn shutdown(world: &mut World, host: &mut ScriptHost) {
    if let Some(mut queue) = world.get_resource_mut::<crate::SceneSwitchQueue>() { queue.take_request(); }
    #[cfg(not(target_arch = "wasm32"))]
    drop(host.hot_reload.take());
    host.vm.script.host.invalidate_snapshot();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(debug) = &host.vm.script.debug { debug.quiesce(); }
    if let Some(mut session) = host.session.take() {
        session.stop(world, &mut host.vm, &mut host.diagnostics);
        session.adapter.teardown_navigation_3d(world);
        #[cfg(not(target_arch = "wasm32"))]
        session.adapter.teardown_runtime_prefabs(world);
    }
    #[cfg(not(target_arch = "wasm32"))]
    world.remove_resource::<crate::host_api::runtime_entities::RuntimeEntityQueue>();
    crate::ScriptSceneGizmos::begin_frame(world);
    host.diagnostics.pause_requested = false;
    world.remove_resource::<ScriptGameInput>();
    world.remove_resource::<crate::mailbox::Mailbox>();
    world.remove_resource::<crate::canvas_sibling_order::CanvasSiblingOrderRevision>();
    let canvases: Vec<_> = world.query_filtered::<Entity, me_ecs::With<ScriptCanvasState>>().iter(world).collect();
    for canvas in canvases { world.entity_mut(canvas).remove::<ScriptCanvasState>(); }
}

/// Apply runtime field edits and reconcile activation immediately at an external mutation boundary.
pub fn sync_play_session(world: &mut World) {
    with_host(world, synchronize);
}

/// Initialize the selected scene slots in the current play session before they tick.
pub fn activate_scene_entities(world: &mut World, entities: &HashSet<Entity>) {
    if entities.is_empty() { return; }
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session { session.activate_entities(world, &mut host.vm, &mut host.diagnostics, entities); }
    });
}

/// Teardown the selected slots before their entities are despawned by the scene host.
pub fn destroy_scene_entities(world: &mut World, entities: &HashSet<Entity>) {
    if entities.is_empty() { return; }
    with_host(world, |host, world| {
        if let Some(session) = &mut host.session { session.destroy_entities(world, &mut host.vm, &mut host.diagnostics, entities); }
    });
}

/// Like `sync_play_session`, preserving cascade depth for lifecycle hooks triggered by a
/// declaration-side mutation such as changing an entity's activation.
pub fn sync_canvas_value_session(world: &mut World, event: &CanvasValueEvent) {
    with_canvas_event(world, event, synchronize);
}

fn synchronize(host: &mut ScriptHost, world: &mut World) {
    if let Some(session) = &mut host.session { session.synchronize(world, &mut host.vm, &mut host.diagnostics); }
}

pub fn call_canvas_global_callback(world: &mut World, entity: Entity, fn_name: &str, count: u32) -> Result<(), ScriptError> {
    with_host(world, |host, world| invoke_canvas_global(host, world, entity, fn_name, |vm, path| vm.invoke_global_click(fn_name, entity, count, path)))
        .unwrap_or(Ok(()))
}

pub fn call_canvas_global_input(world: &mut World, entity: Entity, fn_name: &str, text: &str, count: u32) -> Result<(), ScriptError> {
    with_host(world, |host, world| invoke_canvas_global(host, world, entity, fn_name, |vm, path| vm.invoke_global_input(fn_name, entity, text, count, path)))
        .unwrap_or(Ok(()))
}

pub fn call_canvas_entity_click(world: &mut World, entity: Entity, count: u32) {
    with_host(world, |host, world| invoke_entity(host, world, entity, SlotArgs::Click(count)));
}

/// Run the script branch of a control's declared binding. A caller can proceed to
/// `call_canvas_entity_value` even if this global callback fails.
pub fn call_canvas_global_value(world: &mut World, event: &CanvasValueEvent, fn_name: &str) -> Result<(), ScriptError> {
    with_canvas_event(world, event, |host, world| {
        invoke_canvas_global(host, world, event.entity(), fn_name, |vm, path| vm.invoke_global_value(fn_name, event.entity(), event.value(), path))
    }).unwrap_or(Ok(()))
}

/// Run healthy, active component slots in component vector order for a committed change.
pub fn call_canvas_entity_value(world: &mut World, event: &CanvasValueEvent) {
    with_canvas_event(world, event, |host, world| invoke_entity(host, world, event.entity(), SlotArgs::Canvas(event.value())));
}

/// Take committed script notifications in order, after the host is back in the World.
/// Dispatch the returned events directly so chained writes retain their cascade depth.
pub fn drain_canvas_value_events(world: &mut World) -> Vec<CanvasValueEvent> {
    world.get_non_send_mut::<ScriptHost>().filter(|host| host.enabled)
        .map_or_else(Vec::new, |mut host| host.vm.script.host.drain_canvas_events())
}

fn with_canvas_event<T>(world: &mut World, event: &CanvasValueEvent, call: impl FnOnce(&mut ScriptHost, &mut World) -> T) -> Option<T> {
    with_host(world, |host, world| {
        let previous = host.vm.script.host.replace_canvas_dispatch(Some(event.dispatch()));
        let result = call(host, world);
        host.vm.script.host.replace_canvas_dispatch(previous);
        result
    })
}

/// Route an authored Canvas action to the Canvas root's active behavior slots.
pub fn call_canvas_action(world: &mut World, canvas: Entity, action: &str, button: Entity, count: u32) -> bool {
    with_host(world, |host, world| {
        host.session.as_mut().is_some_and(|session| {
            session.canvas_callback(world, &mut host.vm, &mut host.diagnostics, canvas, SlotArgs::CanvasAction(action, button, count))
        })
    }).unwrap_or(false)
}

/// Give an opted-in Canvas first refusal on this input edge after text/dropdown priority.
pub fn call_canvas_input(world: &mut World, canvas: Entity, input: &ScriptInputSample, focused: Option<Entity>) -> bool {
    world.init_resource::<ScriptCanvasInputClaim>();
    with_host(world, |host, world| {
        invoke_entity(host, world, canvas, SlotArgs::CanvasInput(input, host.mode, focused));
    });
    world.remove_resource::<ScriptCanvasInputClaim>().is_some_and(|claim| claim.0)
}

/// Dispatch the legacy binding first, then all eligible component slots even when it fails.
pub fn dispatch_canvas_click(world: &mut World, entity: Entity, count: u32, fn_name: Option<&str>) -> Result<(), ScriptError> {
    with_host(world, |host, world| {
        let result = fn_name.map_or(Ok(()), |name| {
            invoke_canvas_global(host, world, entity, name, |vm, path| vm.invoke_global_click(name, entity, count, path))
        });
        invoke_entity(host, world, entity, SlotArgs::Click(count));
        result
    }).unwrap_or(Ok(()))
}

/// Dispatch one committed link click. The optional authored binding names a synchronous
/// method on the Canvas root's active behaviors with the same arguments as the entity hook.
/// The return value requests same-frame layout and pointer refresh after committed writes.
pub fn dispatch_canvas_link_click(
    world: &mut World, canvas: Entity, entity: Entity, link_id: &str, span_index: u32, count: u32, fn_name: Option<&str>,
) -> bool {
    with_host(world, |host, world| {
        world.init_resource::<CanvasLinkLayoutChanged>();
        if let Some(function) = fn_name.filter(|name| !name.is_empty() && !crate::is_reserved_animation_event_function(name)) {
            invoke_entity(host, world, canvas, SlotArgs::LinkClick { function: Some(function), link_id, span_index, count });
        }
        invoke_entity(host, world, entity, SlotArgs::LinkClick { function: None, link_id, span_index, count });
        world.remove_resource::<CanvasLinkLayoutChanged>().is_some_and(|changed| changed.0)
    }).unwrap_or(false)
}

fn invoke_entity(host: &mut ScriptHost, world: &mut World, entity: Entity, args: SlotArgs<'_>) {
    if let Some(session) = &mut host.session { session.canvas_callback(world, &mut host.vm, &mut host.diagnostics, entity, args); }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_virtual_list_row(world: &mut World, identity: &crate::virtual_list_api::ScriptVirtualRowIdentity, event: crate::virtual_list_api::VirtualListRowEvent<'_>, cause: Option<&crate::virtual_list_api::VirtualListCallbackCause>) -> bool {
    use crate::virtual_list_api::{VirtualListControlValue, VirtualListRowEvent};
    with_host(world, |host, world| {
        let Some(session) = &mut host.session else { return false; };
        let mut dispatch = cause.map(|cause| cause.0.clone()).unwrap_or_default();
        if dispatch.depth >= MAX_UI_CALLBACK_DEPTH {
            if dispatch.first_overflow() {
                let origin = origin(world, session.adapter.as_ref(), &session.global_path, Some(identity.list_entity), None, SlotArgs::VirtualRow(identity, event).name());
                host.diagnostics.diagnostic(origin, ScriptLogLevel::Warn, format!("Canvas callback depth limit ({MAX_UI_CALLBACK_DEPTH}) reached"));
            }
            return false;
        }
        let mask;
        let event = match event {
            VirtualListRowEvent::ValueChanged { control, control_name, value: VirtualListControlValue::InputText(text) } => {
                mask = session.adapter.virtual_row_password_mask(world, control, text);
                VirtualListRowEvent::ValueChanged { control, control_name, value: VirtualListControlValue::InputText(mask.as_deref().unwrap_or(text)) }
            }
            event => event,
        };
        dispatch.depth += 1;
        let previous = host.vm.script.host.replace_canvas_dispatch(Some(dispatch));
        let called = session.canvas_callback(world, &mut host.vm, &mut host.diagnostics, identity.list_entity, SlotArgs::VirtualRow(identity, event));
        host.vm.script.host.replace_canvas_dispatch(previous);
        called
    }).unwrap_or(false)
}

fn invoke_canvas_global(
    host: &mut ScriptHost, world: &mut World, entity: Entity, fn_name: &str,
    call: impl FnOnce(&PlatformScriptVm, &str) -> Result<(), ScriptFault>,
) -> Result<(), ScriptError> {
    let adapter: &dyn ScriptHostAdapter = host.session.as_ref().map_or(&NoScriptHostAdapter as &dyn ScriptHostAdapter, |session| session.adapter.as_ref());
    let path = host.session.as_ref().map_or(LEGACY_PATH, |session| session.global_path.as_str());
    #[cfg(not(target_arch = "wasm32"))]
    if !host.vm.is_initialized() {
        let origin = origin(world, adapter, path, Some(entity), None, fn_name);
        let fault = ScriptFault::new(ScriptFaultKind::RuntimeException, path, format!("{fn_name} is not defined"));
        return Err(host.diagnostics.fault(origin, fault, true, false).into());
    }
    let origin = origin(world, adapter, path, Some(entity), None, fn_name);
    host.vm.script.host.begin(world, adapter, Some(entity));
    let result = host.vm.script.host.with_raycast(world, adapter, || call(&host.vm, path));
    let invocation = host.vm.script.host.finish();
    let changed_active = finish_callback(world, &mut host.vm, &mut host.diagnostics, adapter, origin, invocation, result, false)?;
    if changed_active { synchronize(host, world); }
    Ok(())
}

pub(crate) fn with_host<T>(world: &mut World, call: impl FnOnce(&mut ScriptHost, &mut World) -> T) -> Option<T> {
    let mut host = world.remove_non_send::<ScriptHost>()?;
    let result = if host.enabled && !host.debugger_stopped() {
        host.vm.script.host.invalidate_snapshot();
        host.diagnostics.begin_frame(ScriptTime::read(world).frame);
        Some(call(&mut host, world))
    } else {
        None
    };
    world.insert_non_send(host);
    result
}

pub(crate) fn is_unassigned(slot: &crate::ScriptSlot) -> bool { slot.script_guid.is_none() && slot.script_path.is_empty() }

pub(crate) fn origin(world: &World, adapter: &dyn ScriptHostAdapter, path: &str, entity: Option<Entity>, slot_id: Option<u32>, hook: &str) -> ScriptLogOrigin {
    ScriptLogOrigin {
        frame: ScriptTime::read(world).frame,
        entity_stable_id: entity.and_then(|entity| adapter.entity_stable_id(world, entity)),
        entity_bits: entity.map(Entity::to_bits),
        entity_name: entity.and_then(|entity| adapter.entity_name(world, entity)).map(str::to_owned),
        slot_id,
        script_path: path.to_owned(),
        hook: hook.to_owned(),
        ..Default::default()
    }
}

pub(crate) fn to_fault(error: ScriptError, path: &str) -> ScriptFault {
    match error {
        ScriptError::Fault(fault) => fault,
        error => ScriptFault::new(ScriptFaultKind::RuntimeException, path, error.to_string()),
    }
}

pub(crate) fn fault_origin(mut origin: ScriptLogOrigin, fault: &ScriptFault) -> ScriptLogOrigin {
    if let Some(location) = &fault.location {
        origin.line = Some(location.line);
        origin.col = (location.col != 0).then_some(location.col);
    }
    origin.source_location = fault.location.clone();
    origin.stack_trace = fault.stack_trace.clone();
    origin
}

fn fault_log(origin: ScriptLogOrigin, fault: &ScriptFault) -> ScriptLog {
    ScriptLog { level: ScriptLogLevel::Error, message: fault.message.clone(), origin: fault_origin(origin, fault), fault_kind: Some(fault.kind) }
}

#[derive(Default)]
pub(crate) struct ScriptDiagnostics {
    queue: VecDeque<ScriptLog>,
    evicted_fault: Option<Box<ScriptLog>>,
    pub pause_requested: bool,
    frame: u64,
    log_counts: HashMap<(Option<u64>, Option<u32>), usize>,
    pub mapper: Option<Rc<dyn StackFrameMapper>>,
}

impl ScriptDiagnostics {
    pub fn drain(&mut self) -> Vec<ScriptLog> {
        self.evicted_fault = None;
        self.queue.drain(..).collect()
    }

    pub fn drain_faults(&mut self) -> impl Iterator<Item = ScriptLog> + '_ {
        self.evicted_fault.take().map(|log| *log).into_iter()
            .chain(self.queue.drain(..).filter(|log| log.fault_kind.is_some()))
    }

    pub fn with_mapper<T>(&mut self, mapper: Option<Rc<dyn StackFrameMapper>>, run: impl FnOnce(&mut Self) -> T) -> T {
        let Some(mapper) = mapper else { return run(self); };
        let previous = self.mapper.replace(mapper);
        let result = run(self);
        self.mapper = previous;
        result
    }

    pub fn begin_frame(&mut self, frame: u64) {
        if self.frame != frame {
            self.frame = frame;
            self.log_counts.clear();
        }
    }

    fn push(&mut self, log: ScriptLog) {
        let message = log.formatted_message();
        match log.level {
            ScriptLogLevel::Info => tracing::info!(%message),
            ScriptLogLevel::Warn => tracing::warn!(%message),
            ScriptLogLevel::Error => tracing::error!(%message, hook = %log.origin.hook, frame = log.origin.frame),
        }
        if self.queue.len() == MAX_BUFFERED_LOGS {
            let oldest = self.queue.pop_front().unwrap();
            if oldest.fault_kind.is_some() && self.evicted_fault.is_none() {
                self.evicted_fault = Some(Box::new(oldest));
            }
        }
        self.queue.push_back(log);
    }

    pub fn diagnostic(&mut self, origin: ScriptLogOrigin, level: ScriptLogLevel, message: String) {
        self.push(ScriptLog { level, origin, message, fault_kind: None });
    }

    pub fn canvas_group_warnings(&mut self, origin: &ScriptLogOrigin, targets: Vec<Entity>) {
        for target in targets {
            self.diagnostic(origin.clone(), ScriptLogLevel::Warn, missing_group_message(target));
        }
    }

    pub fn callback_logs(&mut self, origin: &ScriptLogOrigin, invocation: &mut Invocation) {
        self.publish_callback_logs(origin, invocation.logs.drain(..));
    }

    pub(crate) fn publish_callback_logs(&mut self, origin: &ScriptLogOrigin, logs: impl IntoIterator<Item = (ScriptLogLevel, String)>) {
        for (level, message) in logs {
            let key = (origin.entity_bits.filter(|_| origin.slot_id.is_some()), origin.slot_id);
            let count = self.log_counts.entry(key).or_default();
            if *count > LOGS_PER_FRAME { continue; }
            *count += 1;
            if *count == LOGS_PER_FRAME + 1 {
                self.diagnostic(origin.clone(), ScriptLogLevel::Warn, "Rate limit 64 logs/frame reached; remaining logs dropped this frame".into());
            } else {
                self.diagnostic(origin.clone(), level, message);
            }
        }
    }

    pub fn fault(&mut self, origin: ScriptLogOrigin, mut fault: ScriptFault, emit: bool, pause: bool) -> ScriptFault {
        if let Some(mapper) = &self.mapper && !matches!(fault.kind, ScriptFaultKind::TsUnsupportedSyntax { .. }) {
            fault.map_stack(mapper.as_ref());
        }
        if emit { self.mapped_fault(origin, &fault); }
        self.pause_requested |= pause;
        fault
    }

    pub fn mapped_fault(&mut self, origin: ScriptLogOrigin, fault: &ScriptFault) { self.push(fault_log(origin, fault)); }

}

pub(crate) fn finish_callback(
    world: &mut World, vm: &mut PlatformScriptVm, diagnostics: &mut ScriptDiagnostics,
    adapter: &dyn ScriptHostAdapter, origin: ScriptLogOrigin, mut invocation: Invocation,
    result: Result<(), ScriptFault>, pause: bool,
) -> Result<bool, ScriptFault> {
    if vm.debugger_stopped() {
        return Err(ScriptFault::new(ScriptFaultKind::DebuggerStopped, &origin.script_path, "Script execution stopped by debugger"));
    }
    diagnostics.callback_logs(&origin, &mut invocation);
    let result = result.and_then(|_| match invocation.invalid() {
        Some(reason) => Err(ScriptFault::new(ScriptFaultKind::RuntimeException, &origin.script_path, reason)),
        None => Ok(()),
    });
    match result {
        Ok(()) => {
            let outcome = vm.script.host.commit(invocation, world, adapter, origin.entity_bits.zip(origin.slot_id));
            diagnostics.canvas_group_warnings(&origin, outcome.missing_canvas_groups);
            if outcome.canvas_depth_exceeded {
                diagnostics.diagnostic(origin, ScriptLogLevel::Warn, format!("Canvas value callback depth limit ({MAX_UI_CALLBACK_DEPTH}) reached"));
            }
            Ok(outcome.active_changed)
        }
        Err(fault) => Err(diagnostics.fault(origin, fault, true, pause)),
    }
}

pub(crate) fn slot_origin(world: &World, adapter: &dyn ScriptHostAdapter, key: SlotKey, path: &str) -> ScriptLogOrigin {
    origin(world, adapter, path, Some(key.0), Some(key.1), "load")
}

#[test]
fn profile_fault_survives_console_overflow_until_a_single_drain() {
    let mut logs = ScriptDiagnostics::default();
    let ordinary = ScriptLog { level: ScriptLogLevel::Error, origin: ScriptLogOrigin::default(), message: String::new(), fault_kind: None };
    for check_faults in [true, false] {
        logs.push(ScriptLog { fault_kind: Some(ScriptFaultKind::ExecutionTimeout), ..ordinary.clone() });
        logs.queue.resize(MAX_BUFFERED_LOGS, ordinary.clone());
        logs.push(ordinary.clone());
        if check_faults {
            let faults: Vec<_> = logs.drain_faults().collect();
            assert_eq!(faults.len(), 1);
            assert_eq!(faults[0].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));
        } else {
            assert_eq!(logs.drain(), vec![ordinary.clone(); MAX_BUFFERED_LOGS]);
        }
        assert!(logs.drain_faults().next().is_none());
        assert!(logs.drain().is_empty());
    }
}
