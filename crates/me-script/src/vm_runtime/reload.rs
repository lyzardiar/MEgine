//! Main-thread candidate VM boundary. Only Rust-owned values leave a running instance.

use super::{Behavior, Instance, ResolvedField, SlotCallback, VmRuntime};
use crate::{ScriptAssetSources, ScriptComponentType, ScriptEntityRef, ScriptError, ScriptFault, ScriptFaultKind, ScriptSlot, ScriptSourceLoader, SourceLocation, StackFrameMapper,
    callback::FieldTarget, debug_hook::{DebugRuntime, InstrumentedStackMapper}, diagnostics::js_fault, host_api::exception, lifecycle::{SlotKey, resolve_data_fields},
    loader::ModuleSources, session::to_fault, vm::QuickJsVm};
use rquickjs::{Array, Ctx, Function, IntoJs, Object, Value, object::Property};
use std::{cell::Cell, collections::BTreeMap, rc::Rc, sync::Arc};

#[cfg(test)]
mod tests;

const RELOAD_STATE_KEYS: usize = 32;
const RELOAD_STATE_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Kind { Boolean, Number, String }

enum Scalar { Boolean(bool), Number(f64), String(String) }
type Declaration = BTreeMap<String, Kind>;
type State = BTreeMap<String, Scalar>;

pub(crate) struct PreparedReloadSlot {
    pub(crate) instance: Instance,
    pub(crate) behavior: Behavior,
    pub(crate) fields: Vec<ResolvedField>,
}

struct LoadedStackMapper(ModuleSources, Option<Arc<dyn ScriptSourceLoader>>);

impl StackFrameMapper for LoadedStackMapper {
    fn map_location(&self, path: &str, line: u32, col: u32) -> SourceLocation {
        if let Some(loader) = &self.1 && self.0.borrow().get(path).is_some_and(|source| source.is_creator_bundle()) {
            return loader.map_frame(path, line, col);
        }
        self.0.borrow().get(path).map_or_else(|| SourceLocation { script_path: path.into(), line, col }, |source| source.map_quickjs_location(line, col))
    }

    fn map_module_location(&self, module: &crate::LoadedScriptModule, line: u32, col: u32) -> SourceLocation {
        module.map_location(line, col)
    }
}

impl VmRuntime {
    pub(crate) fn is_reload_candidate(&self) -> bool { self.reload_source.is_some() }
}

impl QuickJsVm {
    /// The loader must belong to the frozen revision. Keep each prepared slot alive only while its owning VM exists.
    pub(crate) fn new_reload_candidate(frozen: Arc<dyn ScriptSourceLoader>, live: &Self) -> Result<Self, ScriptError> {
        Self::reload_candidate_with_limit(frozen, live, 128 * 1024 * 1024)
    }

    fn reload_candidate_with_limit(frozen: Arc<dyn ScriptSourceLoader>, live: &Self, memory_limit: usize) -> Result<Self, ScriptError> {
        let mut candidate = Self::configured(memory_limit)?;
        candidate.script.reload_source = Some(frozen.clone());
        if let Some(debug) = &live.script.debug {
            let mapper = Rc::new(LoadedStackMapper(candidate.script.sources.clone(), Some(frozen.clone())));
            let watchdog = candidate.watchdog().clone();
            candidate.script.debug = Some(candidate.context().with(|ctx| {
                DebugRuntime::stage(&ctx, debug, mapper, watchdog, candidate.script.host.read_only_flag())
                    .map_err(|error| js_fault(&ctx, error, "mengine:reload", ScriptFaultKind::ModuleEval))
            })?);
        }
        candidate.configure_loader(frozen);
        Ok(candidate)
    }

    pub(crate) fn reload_stack_mapper(&self) -> Rc<dyn StackFrameMapper> {
        let mapper = Rc::new(LoadedStackMapper(self.script.sources.clone(), self.script.reload_source.clone()));
        match &self.script.debug {
            Some(debug) => Rc::new(InstrumentedStackMapper::new(debug, mapper)),
            None => mapper,
        }
    }

    /// hr-swap calls this inside `ReloadHostBatch::run_module` so caught host
    /// writes and asynchronous module work also poison the whole group.
    pub(crate) fn prepare_reload_slot(&mut self, key: SlotKey, author: &ScriptSlot, previous: Option<(&Self, &Behavior, &Instance)>,
        sources: Option<&ScriptAssetSources>, resolve: impl FnMut(ScriptEntityRef, Option<ScriptComponentType>) -> FieldTarget) -> Result<PreparedReloadSlot, ScriptFault>
    {
        let loader = self.script.reload_source.as_ref().expect("prepare requires a reload candidate").clone();
        let gate = self.script.host.read_only_flag();
        let _restore = RestoreReadOnly(&gate, gate.replace(true));
        self.prepare_slot(loader.as_ref(), key, author, previous, sources, resolve).inspect_err(|_| self.script.reload_rejected.set(true))
    }

    fn prepare_slot(&mut self, loader: &dyn ScriptSourceLoader, key: SlotKey, author: &ScriptSlot, previous: Option<(&Self, &Behavior, &Instance)>,
        sources: Option<&ScriptAssetSources>, resolve: impl FnMut(ScriptEntityRef, Option<ScriptComponentType>) -> FieldTarget) -> Result<PreparedReloadSlot, ScriptFault>
    {
        // Frozen source preflight preserves typed dependency diagnostics, including original TS locations.
        let fault = |error| to_fault(error, &author.script_path);
        loader.preflight(author.script_guid, &author.script_path).map_err(fault)?;
        let source = loader.load(author.script_guid, &author.script_path).map_err(fault)?;
        let path = source.module_specifier.clone();
        let (behavior, _) = self.load_behavior(source);
        let behavior = behavior.map_err(|fault| self.map_reload_fault(fault))?;
        let declaration = self.reload_declaration(&behavior, author)?;
        let mut fields = behavior.schema.merge_for_reload(&author.fields)?;
        resolve_data_fields(&behavior.schema, &mut fields, sources)?;
        let fields = ResolvedField::collect(&behavior.schema, fields, resolve);
        let instance = self.instantiate(&behavior).map_err(|fault| self.map_reload_fault(fault))?;
        self.attach_component(&behavior, &instance, key.0, key.1).map_err(|fault| self.map_reload_fault(fault))?;
        self.inject_fields(&instance, &path, &fields).map_err(|fault| self.map_reload_fault(fault))?;
        let state = if let Some((vm, old_behavior, old_instance)) = previous {
            vm.capture_reload_state(old_behavior, old_instance, author, &declaration)?
        } else { State::new() };
        self.apply_reload_state(&instance, &path, &declaration, state)?;
        Ok(PreparedReloadSlot { instance, behavior, fields })
    }

    /// hr-swap opens a candidate host invocation against its staged batch before calling this.
    pub(crate) fn call_reload_hook(&self, slot: &PreparedReloadSlot, callback: SlotCallback<'_>) -> Result<bool, ScriptFault> {
        debug_assert!(self.script.is_reload_candidate());
        self.call_behavior(&slot.instance, &slot.behavior, callback).map_err(|fault| {
            self.script.reload_rejected.set(true);
            self.map_reload_fault(fault)
        })
    }

    pub(crate) fn can_publish_reload(&self, live: &Self) -> bool {
        self.script.is_reload_candidate() && !self.script.reload_rejected.get() && !self.is_job_pending() && !live.debugger_stopped()
            && match (&self.script.debug, &live.script.debug) {
                (Some(staged), Some(running)) => staged.can_publish(running),
                (None, None) => true,
                _ => false,
            }
    }

    /// Call on the main thread in the same commit as the checked host patch and slot table.
    /// Removed paths are previously loaded modules no published domain will retain.
    pub(crate) fn publish_reload(&mut self, live: &Self, removed: &[String]) {
        assert!(self.can_publish_reload(live), "reload candidate must be revalidated before publication");
        if let (Some(staged), Some(running)) = (&self.script.debug, &live.script.debug) { staged.publish(running, removed); }
        self.script.reload_source = None;
    }

    fn map_reload_fault(&self, mut fault: ScriptFault) -> ScriptFault {
        fault.map_stack(self.reload_stack_mapper().as_ref());
        fault
    }

    fn reload_declaration(&self, behavior: &Behavior, author: &ScriptSlot) -> Result<Declaration, ScriptFault> {
        let path = &behavior.schema.module_specifier;
        self.reload_budget(path, |ctx, intrinsics| {
            let template = behavior.template.clone().restore(ctx)?;
            if template.as_value().is_proxy() { return Err(exception(ctx, "reloadState cannot be read from a Proxy behavior")); }
            let data: Function = intrinsics.get("data")?;
            let value: Value = data.call((template, "reloadState"))?;
            if value.is_undefined() { return Ok(Declaration::new()); }
            let invalid = || exception(ctx, "reloadState must be a plain object of boolean, number or string declarations");
            let declaration = value.into_object().filter(|object| !object.as_value().is_proxy()).ok_or_else(invalid)?;
            let keys: Function = intrinsics.get("keys")?;
            let keys: Array = keys.call((declaration.clone(),))?;
            if keys.len() > RELOAD_STATE_KEYS { return Err(exception(ctx, "reloadState exceeds 32 keys")); }
            let mut result = Declaration::new();
            let mut bytes = 0;
            for key in keys.iter::<Value>() {
                let key = key?.into_string().ok_or_else(invalid)?.to_cstring()?.validate()?;
                add_bytes(ctx, &mut bytes, key.len())?;
                let key = key.as_str();
                if matches!(key, "fields" | "reloadState") || behavior.schema.fields.iter().any(|field| field.name == key)
                    || author.fields.iter().any(|field| field.name == key)
                {
                    return Err(exception(ctx, &format!("reloadState key {key:?} conflicts with an author field or behavior metadata")));
                }
                let kind: Value = data.call((declaration.clone(), key))?;
                let kind = kind.into_string().ok_or_else(invalid)?.to_cstring()?.validate()?;
                let kind = match kind.as_str() { "boolean" => Kind::Boolean, "number" => Kind::Number, "string" => Kind::String, _ => return Err(invalid()) };
                result.insert(key.to_owned(), kind);
            }
            Ok(result)
        })
    }

    fn capture_reload_state(&self, behavior: &Behavior, instance: &Instance, author: &ScriptSlot, requested: &Declaration) -> Result<State, ScriptFault> {
        let declaration = self.reload_declaration(behavior, author)?;
        self.reload_budget(&behavior.schema.module_specifier, |ctx, intrinsics| {
            let instance = instance.clone().restore(ctx)?;
            let data: Function = intrinsics.get("data")?;
            let mut state = State::new();
            let mut bytes = declaration.keys().map(String::len).sum();
            for (key, kind) in &declaration {
                let value: Value = data.call((instance.clone(), key.as_str()))?;
                if let Some(scalar) = scalar(ctx, value, *kind, &mut bytes)? && requested.get(key) == Some(kind) {
                    state.insert(key.clone(), scalar);
                }
            }
            Ok(state)
        })
    }

    fn apply_reload_state(&self, instance: &Instance, path: &str, declaration: &Declaration, state: State) -> Result<(), ScriptFault> {
        self.reload_budget(path, |ctx, intrinsics| {
            let instance = instance.clone().restore(ctx)?;
            let data: Function = intrinsics.get("data")?;
            let mut bytes = declaration.keys().map(String::len).sum();
            for (key, kind) in declaration {
                let value: Value = data.call((instance.clone(), key.as_str()))?;
                if !state.contains_key(key) { scalar(ctx, value, *kind, &mut bytes)?; }
            }
            for (key, value) in state {
                add_bytes(ctx, &mut bytes, value.bytes())?;
                let value = match value {
                    Scalar::Boolean(value) => value.into_js(ctx)?,
                    Scalar::Number(value) => value.into_js(ctx)?,
                    Scalar::String(value) => value.into_js(ctx)?,
                };
                instance.prop(key.as_str(), Property::from(value).writable().configurable().enumerable())?;
            }
            Ok(())
        })
    }

    fn reload_budget<T>(&self, path: &str, call: impl for<'js> FnOnce(&Ctx<'js>, Object<'js>) -> rquickjs::Result<T>) -> Result<T, ScriptFault> {
        self.budget(path, || self.context().with(|ctx| {
            let result = self.script.reload_intrinsics.as_ref().expect("configured VM").clone().restore(&ctx).and_then(|intrinsics| call(&ctx, intrinsics));
            result.map_err(|error| js_fault(&ctx, error, path, ScriptFaultKind::ModuleEval))
        })).map_err(|fault| self.map_reload_fault(fault))
    }
}

impl Scalar {
    fn bytes(&self) -> usize {
        match self { Self::Boolean(_) => 1, Self::Number(_) => 8, Self::String(text) => text.len() }
    }
}

fn scalar(ctx: &Ctx<'_>, value: Value<'_>, kind: Kind, bytes: &mut usize) -> rquickjs::Result<Option<Scalar>> {
    let value = match kind {
        Kind::Boolean => value.as_bool().map(Scalar::Boolean),
        Kind::Number => value.as_number().filter(|value| value.is_finite()).map(Scalar::Number),
        Kind::String => {
            let Some(string) = value.into_string() else { return Ok(None); };
            let text = string.to_cstring()?.validate()?;
            add_bytes(ctx, bytes, text.len())?;
            return Ok(Some(Scalar::String(text.as_str().into())));
        }
    };
    if let Some(value) = &value { add_bytes(ctx, bytes, value.bytes())?; }
    Ok(value)
}

fn add_bytes(ctx: &Ctx<'_>, total: &mut usize, bytes: usize) -> rquickjs::Result<()> {
    *total = total.saturating_add(bytes);
    if *total > RELOAD_STATE_BYTES { return Err(exception(ctx, "reloadState exceeds 16 KiB per slot")); }
    Ok(())
}

struct RestoreReadOnly<'a>(&'a Cell<bool>, bool);
impl Drop for RestoreReadOnly<'_> {
    fn drop(&mut self) { self.0.set(self.1); }
}
