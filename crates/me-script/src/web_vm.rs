//! Synchronous script VM for verified browser modules.

use crate::{LoadedScriptModule, ScriptError, ScriptFault, ScriptFaultKind, ScriptHostAdapter, ScriptSourceLoader, ScriptTickMetrics, ScriptVm, TRANSFORM_CMD_STRIDE_BYTES};
use crate::host_api::{CommitOutcome, HostBridge, Invocation, web_dispatch};
use crate::lifecycle::world_slots;
use crate::session::is_unassigned;
use crate::vm_runtime::fault;
use crate::web_value::*;
use js_sys::{Array, Function, Uint8Array, WeakMap};
use me_ecs::{PackedEntityTransform, World, pack_pod_transforms};
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

thread_local! {
    static COLLIDER_REFS: WeakMap = WeakMap::new();
}

#[derive(Clone, Default)]
pub struct WebJsModules {
    entries: HashMap<String, ([u8; 32], JsValue)>,
}

impl WebJsModules {
    /// The host calls this after asynchronous import of the verified executable
    /// bytes. The fingerprint is the BLAKE3 of those same original bytes.
    pub fn insert(&mut self, path: &str, fingerprint: [u8; 32], namespace: JsValue) -> Result<(), ScriptError> {
        let path = crate::loader::validate_project_path(path)?;
        if !namespace.is_object() || self.entries.contains_key(&path) {
            return Err(ScriptFault::new(ScriptFaultKind::ModuleEval, &path, "expected one prelinked namespace per module").into());
        }
        self.entries.insert(path, (fingerprint, namespace));
        Ok(())
    }

    pub(crate) fn resolve(&self, source: &LoadedScriptModule) -> Result<JsValue, ScriptFault> {
        let path = &source.module_specifier;
        let (fingerprint, namespace) = self.entries.get(path)
            .ok_or_else(|| ScriptFault::new(ScriptFaultKind::ScriptAssetMissing, path, "browser module was not prelinked"))?;
        if fingerprint != &source.content_blake3 {
            return Err(ScriptFault::new(ScriptFaultKind::ModuleEval, path, "prelinked module fingerprint differs from the VFS source"));
        }
        Ok(namespace.clone())
    }
}

#[derive(Default)]
pub(crate) struct WebRuntime {
    pub host: HostBridge,
}

pub(crate) type HostCall = dyn Fn(u32, String, JsValue, JsValue, JsValue) -> JsResult<JsValue>;

pub struct WebJsVm {
    pub(crate) script: WebRuntime,
    pub(crate) modules: WebJsModules,
    pub(crate) entry: Option<JsValue>,
    pub(crate) bridge: JsValue,
    pub(crate) context: Function,
    pub(crate) global_api: JsValue,
    pub(crate) clone_behavior: Function,
    pub(crate) inspect_behavior: Function,
    pub(crate) has_component_method: Function,
    pub(crate) scope_component_handler: Function,
    pub(crate) attach_component_instance: Function,
    pub(crate) detach_component_instance: Function,
    pub(crate) ignore_promise: Function,
    pub(crate) has_own: Function,
    pub(crate) freeze: Function,
    _host_call: Closure<HostCall>,
    packed: Vec<PackedEntityTransform>,
    writeback: Uint8Array,
    commands: Vec<u8>,
}

impl WebJsVm {
    pub fn new() -> Result<Self, ScriptError> {
        Self::create().map_err(|error| fault(error, "mengine:host", ScriptFaultKind::ModuleEval).into())
    }

    fn create() -> JsResult<Self> {
        let script = WebRuntime::default();
        let host_call = web_dispatch::bridge(&script.host);
        // Evaluate the same engine-owned bridge sources as the native VM.
        let factory = js_sys::eval(include_str!("host_api.js"))?.dyn_into::<Function>()?;
        let bridge = COLLIDER_REFS.with(|refs| {
            factory.call4(&JsValue::UNDEFINED, host_call.as_ref(), &JsValue::UNDEFINED, &JsValue::FALSE, refs.as_ref())
        })?;
        let context = get(&bridge, "context")?.dyn_into()?;
        let global_api = get(&bridge, "global")?;
        let ignore_promise = get(&bridge, "ignorePromise")?.dyn_into()?;
        let has_own = get(&bridge, "hasOwn")?.dyn_into()?;
        let freeze = get(&bridge, "freeze")?.dyn_into()?;
        let clone_behavior = js_sys::eval(include_str!("clone_behavior.js"))?.dyn_into::<Function>()?;
        let inspect_behavior = get(&clone_behavior, "inspect")?.dyn_into()?;
        let has_component_method = get(&clone_behavior, "hasMethod")?.dyn_into()?;
        let scope_component_handler = get(&clone_behavior, "scope")?.dyn_into()?;
        let attach_component_instance = get(&clone_behavior, "attach")?.dyn_into()?;
        let detach_component_instance = get(&clone_behavior, "detach")?.dyn_into()?;
        Ok(Self {
            script, modules: WebJsModules::default(), entry: None, bridge, context, global_api, clone_behavior, inspect_behavior,
            has_component_method, scope_component_handler, attach_component_instance, detach_component_instance, ignore_promise, has_own, freeze,
            _host_call: host_call, packed: Vec::new(), writeback: Uint8Array::new_with_length(0), commands: Vec::new(),
        })
    }

    pub(crate) fn attach_modules(&mut self, world: &mut World, loader: &dyn ScriptSourceLoader, entry: Option<&str>) -> Result<(), ScriptError> {
        self.modules = world.get_non_send::<WebJsModules>().cloned().unwrap_or_default();
        if let Some(path) = entry.filter(|path| !path.is_empty()) {
            self.modules.resolve(&loader.load(None, path)?)?;
        }
        for (_, slot) in world_slots(world).into_iter().filter(|(_, slot)| !is_unassigned(slot) && slot.enabled) {
            self.modules.resolve(&loader.load(slot.script_guid, &slot.script_path)?)?;
        }
        Ok(())
    }

    pub(crate) fn debugger_stopped(&self) -> bool { false }

    pub(crate) fn tick_batch(&mut self, world: &mut World, dt: f32, adapter: &dyn ScriptHostAdapter, path: &str, collect_logs: impl FnOnce(&mut Invocation)) -> Result<(ScriptTickMetrics, CommitOutcome), ScriptError> {
        let to_fault = |error| fault(error, path, ScriptFaultKind::RuntimeException);
        let Some(callback) = self.global_function("onBatchUpdate").map_err(to_fault)? else { return Ok(Default::default()); };
        let count = pack_pod_transforms(world, &mut self.packed);
        if count == 0 { return Ok(Default::default()); }
        let capacity = count.checked_mul(TRANSFORM_CMD_STRIDE_BYTES).and_then(|len| u32::try_from(len).ok())
            .ok_or_else(|| ScriptError::Js("command ring exceeds ArrayBuffer capacity".into()))?;
        let global = js_sys::global();
        for (name, value) in crate::codegen::SDK_CONSTANTS { set(&global, name, value).map_err(to_fault)?; }
        let input = Uint8Array::from(bytemuck::cast_slice::<PackedEntityTransform, u8>(&self.packed));
        if self.writeback.length() != capacity { self.writeback = Uint8Array::new_with_length(capacity); }
        let output = &self.writeback;
        output.fill(0, 0, capacity);
        let args = Array::of4(&dt.into(), &(count as u32).into(), &input.buffer(), &output.buffer());

        self.script.host.begin(world, adapter, None);
        let result = self.script.host.with_raycast(world, adapter, || self.call(&callback, &global, &args));
        let mut invocation = self.script.host.finish();
        collect_logs(&mut invocation);
        let value = result.map_err(to_fault)?;
        if let Some(reason) = invocation.invalid() { return Err(ScriptFault::new(ScriptFaultKind::RuntimeException, path, reason).into()); }
        let length = number(&value).map_err(to_fault)?;
        if length < 0.0 || length.fract() != 0.0 { return Err(to_fault(range_error("invalid command writeback length")).into()); }
        let written = length as usize;
        if written > capacity as usize || output.length() != capacity {
            return Err(ScriptError::InvalidCommandLength { written, capacity: output.length() as usize });
        }
        self.commands.resize(written, 0);
        output.subarray(0, written as u32).copy_to(&mut self.commands);
        let commands_applied = invocation.stage_pod(&self.commands)?;
        let commit = self.script.host.commit(invocation, world, adapter, None);
        Ok((ScriptTickMetrics { entity_count: count, command_bytes: written, commands_applied, ..Default::default() }, commit))
    }
}

impl ScriptVm for WebJsVm {
    fn backend_name(&self) -> &'static str { "web-js" }

    fn load_module(&mut self, _source: &str) -> Result<(), ScriptError> {
        Err(ScriptError::Js("browser scripts require a prelinked WebJsModules namespace".into()))
    }

    fn reload_module(&mut self, source: &str) -> Result<(), ScriptError> { self.load_module(source) }

    fn tick_batch_transforms(&mut self, world: &mut World, dt: f32) -> Result<ScriptTickMetrics, ScriptError> {
        self.tick_batch(world, dt, &crate::NoScriptHostAdapter, "mengine:legacy", |_| {}).map(|(metrics, _)| metrics)
    }

    fn tick_per_entity_callback(&mut self, _world: &mut World, _dt: f32) -> Result<ScriptTickMetrics, ScriptError> {
        Err(ScriptError::Js("browser entity scripts require a Play session".into()))
    }
}
