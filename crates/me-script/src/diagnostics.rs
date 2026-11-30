use me_ecs::Entity;
use rquickjs::{Ctx, Error, Runtime};
use std::{cell::Cell, rc::Rc, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptFaultKind {
    ScriptAssetMissing,
    InvalidScriptPath,
    TypeScriptTranspilerUnavailable,
    TsUnsupportedSyntax { feature: &'static str },
    SyntaxError,
    ModuleEval,
    RuntimeException,
    ExecutionTimeout,
    OutOfMemory,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLocation {
    pub script_path: String,
    pub line: u32,
    pub col: u32,
}

pub trait StackFrameMapper {
    fn map_location(&self, module_specifier: &str, line: u32, col: u32) -> SourceLocation;
}

pub trait JsStackInspector {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugResumeAction { Continue, StepInto, StepOver, StepOut }

pub trait ScriptDebugHook {
    fn on_module_evaluated(&mut self, _module_specifier: &str, _line_range: (u32, u32)) {}
    fn on_breakpoint_or_step(&mut self, _loc: &SourceLocation, _inspector: &dyn JsStackInspector) -> DebugResumeAction {
        DebugResumeAction::Continue
    }
    fn on_exception_thrown(&mut self, _loc: Option<&SourceLocation>, _msg: &str, _uncaught: bool, _inspector: &dyn JsStackInspector) -> DebugResumeAction {
        DebugResumeAction::Continue
    }
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("{kind:?} in {script_path}: {message}")]
pub struct ScriptFault {
    pub kind: ScriptFaultKind,
    pub script_path: String,
    pub message: String,
    pub location: Option<SourceLocation>,
    pub stack_trace: String,
}

impl ScriptFault {
    pub(crate) fn new(kind: ScriptFaultKind, path: &str, message: impl Into<String>) -> Self {
        Self { kind, script_path: path.into(), message: message.into(), location: None, stack_trace: String::new() }
    }

    pub(crate) fn map_stack(&mut self, mapper: &dyn StackFrameMapper) {
        let mut stack = Vec::new();
        for line in self.stack_trace.lines() {
            if let Some((prefix, loc, suffix)) = stack_frame(line) {
                let loc = mapper.map_location(&loc.script_path, loc.line, loc.col);
                stack.push(format!("{prefix}{}:{}:{}{suffix}", loc.script_path, loc.line, loc.col));
            } else {
                stack.push(line.to_owned());
            }
        }
        self.stack_trace = stack.join("\n");
        if let Some(loc) = self.location.as_mut() {
            *loc = mapper.map_location(&loc.script_path, loc.line, loc.col);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptLogLevel { Info, Warn, Error }

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ScriptLogOrigin {
    pub frame: u64,
    pub entity_stable_id: Option<u64>,
    pub entity_bits: Option<u64>,
    pub entity_name: Option<String>,
    pub slot_id: Option<u32>,
    pub script_path: String,
    pub line: Option<u32>,
    pub col: Option<u32>,
    pub hook: String,
    pub source_location: Option<SourceLocation>,
    pub stack_trace: String,
}

impl ScriptLogOrigin {
    pub fn entity(&self) -> Option<Entity> { self.entity_bits.and_then(Entity::try_from_bits) }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptLog {
    pub level: ScriptLogLevel,
    pub message: String,
    pub origin: ScriptLogOrigin,
    pub fault_kind: Option<ScriptFaultKind>,
}

impl ScriptLog {
    pub fn formatted_message(&self) -> String {
        let path = &self.origin.script_path;
        match self.origin.slot_id {
            Some(slot) => format!("[Script {path}#{slot}] {}", self.message),
            None => format!("[Script {path}] {}", self.message),
        }
    }
}

const CALL_BUDGET: Duration = Duration::from_millis(50);

pub(crate) struct Watchdog(Rc<Cell<Option<Instant>>>);

impl Watchdog {
    pub fn install(runtime: &Runtime) -> Self {
        let deadline = Rc::new(Cell::new(None));
        let state = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || state.get().is_some_and(|deadline| Instant::now() >= deadline))));
        Self(deadline)
    }

    pub fn run<T>(&self, runtime: &Runtime, path: &str, call: impl FnOnce() -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        let deadline = Instant::now() + CALL_BUDGET;
        self.0.set(Some(deadline));
        let result = call();
        self.0.set(None);
        if matches!(&result, Err(fault) if fault.kind == ScriptFaultKind::OutOfMemory) {
            runtime.run_gc();
            return result;
        }
        if Instant::now() >= deadline {
            let mut fault = ScriptFault::new(ScriptFaultKind::ExecutionTimeout, path, "JavaScript execution exceeded 50 ms");
            if let Err(original) = result {
                fault.location = original.location;
                fault.stack_trace = original.stack_trace;
            }
            return Err(fault);
        }
        result
    }
}

pub(crate) fn js_fault(ctx: &Ctx<'_>, error: Error, path: &str, phase: ScriptFaultKind) -> ScriptFault {
    let parsing = phase == ScriptFaultKind::SyntaxError;
    let phase = if parsing { ScriptFaultKind::ModuleEval } else { phase };
    if matches!(error, Error::Allocation) {
        return ScriptFault::new(ScriptFaultKind::OutOfMemory, path, "QuickJS allocation failed");
    }
    if !matches!(error, Error::Exception) {
        return ScriptFault::new(phase, path, error.to_string());
    }
    let thrown = ctx.catch();
    let Some(object) = thrown.as_object() else {
        let message = thrown.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| format!("JavaScript threw {thrown:?}"));
        return ScriptFault::new(phase, path, message);
    };
    let read = |key| match object.get::<_, String>(key) {
        Ok(value) => Some(value),
        Err(error) => {
            if matches!(error, Error::Exception) { ctx.catch(); }
            None
        }
    };
    let name = read("name").unwrap_or_default();
    let message = read("message").unwrap_or_else(|| "JavaScript exception".into());
    let stack_trace = read("stack").unwrap_or_default();
    let kind = match (name.as_str(), message.as_str(), phase) {
        ("InternalError", "out of memory", _) => ScriptFaultKind::OutOfMemory,
        ("SyntaxError", _, _) if parsing => ScriptFaultKind::SyntaxError,
        _ => phase,
    };
    let location = stack_trace.lines().filter_map(|line| stack_frame(line).map(|(_, location, _)| location))
        .find(|location| !location.script_path.starts_with('<') && !location.script_path.starts_with("mengine:"));
    ScriptFault { kind, script_path: path.into(), message, location, stack_trace }
}

fn stack_frame(text: &str) -> Option<(&str, SourceLocation, &str)> {
    let trimmed = text.trim_end();
    let end = trimmed.strip_suffix(')').unwrap_or(trimmed);
    let (body, last) = end.rsplit_once(':')?;
    let last = last.parse().ok()?;
    let (body, line, col) = match body.rsplit_once(':').and_then(|(path, line)| Some((path, line.parse().ok()?))) {
        Some((path, line)) => (path, line, last),
        None => (body, last, 0),
    };
    let start = body.rfind(" (").map(|index| index + 2)
        .or_else(|| body.find("at ").map(|index| index + 3))
        .unwrap_or_else(|| body.len() - body.trim_start().len());
    let script_path = body.get(start..)?.to_owned();
    Some((&text[..start], SourceLocation { script_path, line, col }, &text[end.len()..]))
}
