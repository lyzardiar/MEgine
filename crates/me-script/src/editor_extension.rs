//! Isolated, synchronous JavaScript commands for the native editor.

use crate::{ScriptFault, ScriptFaultKind, debug_watchdog::{Budget, Watchdog}};
use rquickjs::{Context, Ctx, Error, Exception, Function, Object, Runtime, String as JsString, Value, context::{EvalOptions, intrinsic}, object::Property};
use std::{cell::{Cell, RefCell}, ptr::NonNull, rc::Rc, time::Duration};

const INPUT_LIMIT: usize = 64 * 1024;
const RESULT_LIMIT: usize = 2048;
pub const V2_RESULT_LIMIT: usize = 16 * 1024;
pub const MAX_PROJECT_IO_CALLS: usize = 12;
pub const MAX_PROJECT_WRITE_BYTES: usize = 256 * 1024;
const ERROR_DETAIL_LIMIT: usize = 512;
const COMMAND_BUDGET: Budget = Budget::Elapsed(Duration::from_millis(50));
const SOURCE_NAME: &str = "editor-extension.js";
const SYNC_ERROR: &str = "Editor extensions must complete synchronously";

/// Capability-gated host callbacks exposed to Editor Extension API v2 scripts via `MEExt`.
pub trait EditorExtensionHost {
    fn read_project_file(&mut self, _rel_path: &str) -> Result<String, String> {
        Err("project.read permission not granted".into())
    }
    fn write_project_file(&mut self, _rel_path: &str, _content: &str) -> Result<(), String> {
        Err("project.write permission not granted".into())
    }
}

/// Default host that denies all project file I/O permissions.
pub struct NoopExtensionHost;
impl EditorExtensionHost for NoopExtensionHost {}

struct HostSlot {
    ptr: RefCell<Option<NonNull<dyn EditorExtensionHost>>>,
    calls: Cell<usize>,
}

struct HostScopeGuard(Rc<HostSlot>);

impl Drop for HostScopeGuard {
    fn drop(&mut self) {
        self.0.ptr.borrow_mut().take();
    }
}

/// Run a classic script's `run(context)` with one JSON snapshot and return its UTF-8 text.
pub fn run(source: &str, context_json: &str) -> Result<String, String> {
    if source.len() > INPUT_LIMIT { return Err("Editor extension source exceeds 64 KiB".into()); }
    if context_json.len() > INPUT_LIMIT { return Err("Editor extension context exceeds 64 KiB".into()); }

    let (runtime, context, watchdog, promise_activity) = create_sandbox()?;
    watchdog.run(&runtime, SOURCE_NAME, COMMAND_BUDGET, || {
        let result = context.with(|ctx| execute(&ctx, source, "run", context_json, RESULT_LIMIT, false, &promise_activity));
        if runtime.is_job_pending() { return Err(fault(SYNC_ERROR)); }
        result
    }).map_err(|fault| fault.message)
}

/// Run an Editor Extension API v2 entry point with a capability-gated `MEExt` global.
pub fn call_entry_with_host(
    source: &str,
    entry_fn: &str,
    context_json: &str,
    result_limit: usize,
    host: &mut dyn EditorExtensionHost,
) -> Result<String, String> {
    if source.len() > INPUT_LIMIT { return Err("Editor extension source exceeds 64 KiB".into()); }
    if context_json.len() > INPUT_LIMIT { return Err("Editor extension context exceeds 64 KiB".into()); }
    if entry_fn.is_empty() || entry_fn.contains('\0') {
        return Err("Editor extension entry function name is invalid".into());
    }
    let effective_limit = result_limit.min(V2_RESULT_LIMIT);

    let (runtime, context, watchdog, promise_activity) = create_sandbox()?;
    // SAFETY: `HostScopeGuard` clears the raw pointer before `call_entry_with_host` returns
    // (including on panic), and both `runtime` and `context` are owned by this frame.
    let erased: NonNull<dyn EditorExtensionHost + 'static> =
        unsafe { std::mem::transmute(NonNull::from(host)) };
    let host_slot = Rc::new(HostSlot { ptr: RefCell::new(Some(erased)), calls: Cell::new(0) });
    let _guard = HostScopeGuard(Rc::clone(&host_slot));

    watchdog.run(&runtime, SOURCE_NAME, COMMAND_BUDGET, || {
        let result = context.with(|ctx| {
            install_me_ext(&ctx, &host_slot).map_err(|error| js_error(&ctx, error, "Could not install MEExt"))?;
            execute(&ctx, source, entry_fn, context_json, effective_limit, true, &promise_activity)
        });
        if runtime.is_job_pending() { return Err(fault(SYNC_ERROR)); }
        result
    }).map_err(|fault| fault.message)
}

fn create_sandbox() -> Result<(Runtime, Context, Watchdog, Rc<Cell<bool>>), String> {
    let runtime = Runtime::new().map_err(|error| format!("Could not create the editor extension runtime: {error}"))?;
    runtime.set_memory_limit(12 * 1024 * 1024);
    runtime.set_max_stack_size(256 * 1024);
    let watchdog = Watchdog::install(&runtime);
    // The TypedArrays group also installs SharedArrayBuffer and Atomics.wait.
    let context = Context::custom::<(intrinsic::Eval, intrinsic::Json, intrinsic::RegExpCompiler, intrinsic::RegExp, intrinsic::MapSet, intrinsic::Promise)>(&runtime)
        .map_err(|error| format!("Could not create the editor extension context: {error}"))?;
    let promise_activity = Rc::new(Cell::new(false));
    let listener = Rc::clone(&promise_activity);
    runtime.set_promise_hook(Some(Box::new(move |_, _, _, _| listener.set(true))));
    Ok((runtime, context, watchdog, promise_activity))
}

fn read_utf8_arg<'js>(ctx: &Ctx<'js>, value: Value<'js>, name: &str) -> rquickjs::Result<String> {
    let text = value.into_string().ok_or_else(|| Exception::throw_type(ctx, &format!("MEExt {name} must be a string")))?;
    let cstr = text.to_cstring()?;
    let valid = cstr.validate().map_err(|_| Exception::throw_type(ctx, &format!("MEExt {name} is not valid UTF-8")))?;
    Ok(valid.as_str().to_owned())
}

fn consume_io_quota(ctx: &Ctx<'_>, slot: &HostSlot) -> rquickjs::Result<()> {
    let next = slot.calls.get().saturating_add(1);
    if next > MAX_PROJECT_IO_CALLS {
        return Err(Exception::throw_range(
            ctx,
            &format!("Editor extension exceeded project I/O call limit ({MAX_PROJECT_IO_CALLS})"),
        ));
    }
    slot.calls.set(next);
    Ok(())
}

fn install_me_ext<'js>(ctx: &Ctx<'js>, host_slot: &Rc<HostSlot>) -> rquickjs::Result<()> {
    let me_ext = Object::new(ctx.clone())?;
    let read_slot = Rc::clone(host_slot);
    let read_fn = Function::new(ctx.clone(), move |ctx: Ctx<'js>, path: Value<'js>| -> rquickjs::Result<String> {
        let rel_path = read_utf8_arg(&ctx, path, "path")?;
        consume_io_quota(&ctx, &read_slot)?;
        let guard = read_slot.ptr.try_borrow_mut().map_err(|_| Exception::throw_type(&ctx, "MEExt host is busy"))?;
        let Some(mut ptr) = *guard else {
            return Err(Exception::throw_type(&ctx, "MEExt host is no longer active"));
        };
        // SAFETY: `HostScopeGuard` keeps `ptr` valid for the duration of this synchronous call.
        unsafe { ptr.as_mut() }.read_project_file(&rel_path).map_err(|err| Exception::throw_type(&ctx, &err))
    })?;
    let write_slot = Rc::clone(host_slot);
    let write_fn = Function::new(ctx.clone(), move |ctx: Ctx<'js>, path: Value<'js>, content: Value<'js>| -> rquickjs::Result<()> {
        let rel_path = read_utf8_arg(&ctx, path, "path")?;
        let body = read_utf8_arg(&ctx, content, "content")?;
        if body.len() > MAX_PROJECT_WRITE_BYTES {
            return Err(Exception::throw_range(
                &ctx,
                &format!("MEExt content exceeds {MAX_PROJECT_WRITE_BYTES} bytes"),
            ));
        }
        consume_io_quota(&ctx, &write_slot)?;
        let guard = write_slot.ptr.try_borrow_mut().map_err(|_| Exception::throw_type(&ctx, "MEExt host is busy"))?;
        let Some(mut ptr) = *guard else {
            return Err(Exception::throw_type(&ctx, "MEExt host is no longer active"));
        };
        // SAFETY: `HostScopeGuard` keeps `ptr` valid for the duration of this synchronous call.
        unsafe { ptr.as_mut() }.write_project_file(&rel_path, &body).map_err(|err| Exception::throw_type(&ctx, &err))
    })?;
    me_ext.set("readProjectFile", read_fn)?;
    me_ext.set("writeProjectFile", write_fn)?;
    let freeze: Function = ctx.globals().get::<_, Object>("Object")?.get("freeze")?;
    let frozen: Object = freeze.call((me_ext,))?;
    ctx.globals().prop("MEExt", Property::from(frozen))?;
    Ok(())
}

fn execute(
    ctx: &Ctx<'_>,
    source: &str,
    entry_fn: &str,
    context_json: &str,
    result_limit: usize,
    allow_json_return: bool,
    promise_activity: &Cell<bool>,
) -> Result<String, ScriptFault> {
    let snapshot = ctx.json_parse(context_json).map_err(|error| js_error(ctx, error, "Invalid editor extension context JSON"))?;
    let mut options = EvalOptions::default();
    options.filename = Some(SOURCE_NAME.into());
    ctx.eval_with_options::<Value, _>(source, options).map_err(|error| js_error(ctx, error, "Editor extension source failed"))?;
    if promise_activity.get() { return Err(fault(SYNC_ERROR)); }

    let entry = ctx.globals().get::<_, Value>(entry_fn).map_err(|error| js_error(ctx, error, "Could not read the editor extension entry point"))?;
    let entry: Function = entry.into_function().ok_or_else(|| fault(format!("Editor extension must define function {entry_fn}(context)")))?;
    if promise_activity.get() { return Err(fault(SYNC_ERROR)); }
    let value: Value = entry.call((snapshot,)).map_err(|error| js_error(ctx, error, &format!("Editor extension {entry_fn}(context) failed")))?;
    if value.is_promise() || promise_activity.get() { return Err(fault(SYNC_ERROR)); }

    let text = if value.is_string() {
        value.into_string().expect("checked is_string")
    } else if allow_json_return && !value.is_function() && (value.is_array() || value.is_object()) {
        let stringified = ctx.json_stringify(value).map_err(|error| js_error(ctx, error, "Could not serialize editor extension result"))?;
        if promise_activity.get() { return Err(fault(SYNC_ERROR)); }
        stringified.ok_or_else(|| fault(format!("Editor extension {entry_fn}(context) must return a string, object, or array")))?
    } else if allow_json_return {
        return Err(fault(format!("Editor extension {entry_fn}(context) must return a string, object, or array")));
    } else {
        return Err(fault(format!("Editor extension {entry_fn}(context) must return a string")));
    };

    let text = text.to_cstring().map_err(|error| js_error(ctx, error, "Could not read the editor extension result"))?;
    if text.len() > result_limit { return Err(fault(format!("Editor extension result exceeds {result_limit} UTF-8 bytes"))); }
    let text = text.validate().map_err(|_| fault("Editor extension result is not valid UTF-8"))?;
    Ok(text.as_str().to_owned())
}

fn fault(message: impl Into<String>) -> ScriptFault { ScriptFault::new(ScriptFaultKind::RuntimeException, SOURCE_NAME, message) }

fn js_error(ctx: &Ctx<'_>, error: Error, stage: &str) -> ScriptFault {
    if matches!(error, Error::Allocation) { return ScriptFault::new(ScriptFaultKind::OutOfMemory, SOURCE_NAME, "Editor extension ran out of memory"); }
    if !matches!(error, Error::Exception) { return fault(format!("{stage}: {error}")); }

    let thrown = ctx.catch();
    let message = if let Some(error) = thrown.as_exception() { error.as_object().get::<_, JsString>("message").ok() } else { thrown.into_string() };
    let Some(text) = message.and_then(|text| text.to_cstring().ok()) else { return fault(format!("{stage}: JavaScript exception")); };
    let detail = String::from_utf8_lossy(&text.as_bytes()[..text.len().min(ERROR_DETAIL_LIMIT)]);
    fault(format!("{stage}: {detail}"))
}

#[cfg(test)]
mod tests;
