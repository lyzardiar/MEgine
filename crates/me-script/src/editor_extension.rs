//! Isolated, synchronous JavaScript commands for the native editor.

use crate::{ScriptFault, ScriptFaultKind, debug_watchdog::{Budget, Watchdog}};
use rquickjs::{Context, Ctx, Error, Function, Runtime, String as JsString, Value, context::{EvalOptions, intrinsic}};
use std::{cell::Cell, rc::Rc, time::Duration};

const INPUT_LIMIT: usize = 64 * 1024;
const RESULT_LIMIT: usize = 2048;
const ERROR_DETAIL_LIMIT: usize = 512;
const COMMAND_BUDGET: Budget = Budget::Elapsed(Duration::from_millis(50));
const SOURCE_NAME: &str = "editor-extension.js";
const SYNC_ERROR: &str = "Editor extensions must complete synchronously";

/// Run a classic script's `run(context)` with one JSON snapshot and return its UTF-8 text.
pub fn run(source: &str, context_json: &str) -> Result<String, String> {
    if source.len() > INPUT_LIMIT { return Err("Editor extension source exceeds 64 KiB".into()); }
    if context_json.len() > INPUT_LIMIT { return Err("Editor extension context exceeds 64 KiB".into()); }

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

    watchdog.run(&runtime, SOURCE_NAME, COMMAND_BUDGET, || {
        let result = context.with(|ctx| execute(&ctx, source, context_json, &promise_activity));
        if runtime.is_job_pending() { return Err(fault(SYNC_ERROR)); }
        result
    }).map_err(|fault| fault.message)
}

fn execute(ctx: &Ctx<'_>, source: &str, context_json: &str, promise_activity: &Cell<bool>) -> Result<String, ScriptFault> {
    let snapshot = ctx.json_parse(context_json).map_err(|error| js_error(ctx, error, "Invalid editor extension context JSON"))?;
    let mut options = EvalOptions::default();
    options.filename = Some(SOURCE_NAME.into());
    ctx.eval_with_options::<Value, _>(source, options).map_err(|error| js_error(ctx, error, "Editor extension source failed"))?;
    if promise_activity.get() { return Err(fault(SYNC_ERROR)); }

    let entry = ctx.globals().get::<_, Value>("run").map_err(|error| js_error(ctx, error, "Could not read the editor extension entry point"))?;
    let entry: Function = entry.into_function().ok_or_else(|| fault("Editor extension must define function run(context)"))?;
    if promise_activity.get() { return Err(fault(SYNC_ERROR)); }
    let value: Value = entry.call((snapshot,)).map_err(|error| js_error(ctx, error, "Editor extension run(context) failed"))?;
    if value.is_promise() || promise_activity.get() { return Err(fault(SYNC_ERROR)); }
    let text = value.into_string().ok_or_else(|| fault("Editor extension run(context) must return a string"))?;
    let text = text.to_cstring().map_err(|error| js_error(ctx, error, "Could not read the editor extension result"))?;
    if text.len() > RESULT_LIMIT { return Err(fault("Editor extension result exceeds 2048 UTF-8 bytes")); }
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
