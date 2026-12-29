use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use crate::{DebugFrameId, DebugScope, DebugStackFrame, DebugStop, DebugTransport, DebugVariable, DebugVariablesId};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Error};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptFaultKind {
    ScriptAssetMissing,
    InvalidScriptPath,
    TypeScriptTranspilerUnavailable,
    TsUnsupportedSyntax { feature: &'static str },
    SyntaxError,
    InvalidDataSchema,
    ModuleEval,
    RuntimeException,
    ExecutionTimeout,
    DebuggerStopped,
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

    /// Debug rewrites pass the original loader record, including its optional SourceMap v3.
    fn map_module_location(&self, module: &crate::LoadedScriptModule, line: u32, col: u32) -> SourceLocation {
        self.map_location(&module.module_specifier, line, col)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub trait JsStackInspector {
    fn stack_trace(&self, _start: usize, _count: Option<usize>) -> (Vec<DebugStackFrame>, usize) { (Vec::new(), 0) }
    fn scopes(&self, _frame: DebugFrameId) -> Result<Vec<DebugScope>, String> { Err("Stack inspection unavailable".into()) }
    fn variables(&self, _reference: DebugVariablesId, _start: usize, _count: Option<usize>) -> Result<Vec<DebugVariable>, String> {
        Err("Stack inspection unavailable".into())
    }
    fn evaluate(&self, _frame: DebugFrameId, _expression: &str) -> Result<DebugVariable, String> { Err("Stack inspection unavailable".into()) }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DebugResumeAction { Continue, StepInto, StepOver, StepOut, Stop }

#[cfg(not(target_arch = "wasm32"))]
pub trait ScriptDebugHook {
    fn transport(&self) -> Option<DebugTransport> { None }
    fn on_paused(&mut self) {}
    fn on_keep_alive(&mut self, _stop: &DebugStop) -> Option<DebugResumeAction> { None }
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
        let mut first_author = None;
        for line in self.stack_trace.lines() {
            if let Some((prefix, loc, suffix)) = stack_frame(line) {
                let loc = mapper.map_location(&loc.script_path, loc.line, loc.col);
                if first_author.is_none() && loc.script_path.starts_with("CreatorScripts/") {
                    first_author = Some(loc.clone());
                }
                stack.push(format!("{prefix}{}:{}:{}{suffix}", loc.script_path, loc.line, loc.col));
            } else {
                stack.push(line.to_owned());
            }
        }
        self.stack_trace = stack.join("\n");
        if let Some(loc) = self.location.as_mut() {
            *loc = mapper.map_location(&loc.script_path, loc.line, loc.col);
        }
        // A failed host operation can put the bridge above the caller. Keep the
        // full stack, but navigate to the nearest source in the authoring tree.
        if let Some(author) = first_author && self.location.as_ref().is_none_or(|loc| loc.script_path == self.script_path) {
            self.location = Some(author);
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
        let mut message = match self.origin.slot_id {
            Some(slot) => format!("[Script {path}#{slot}] {}", self.message),
            None => format!("[Script {path}] {}", self.message),
        };
        if self.fault_kind.is_some() && let Some(loc) = &self.origin.source_location
            && loc.line > 0
            && (loc.script_path.starts_with("CreatorScripts/") || loc.script_path.starts_with("assets/"))
            && !loc.script_path.chars().any(char::is_control) {
            use std::fmt::Write;
            let _ = write!(message, " ({}:{}", loc.script_path, loc.line);
            if loc.col > 0 { let _ = write!(message, ":{}", loc.col); }
            message.push(')');
        }
        message
    }
}

#[cfg(not(target_arch = "wasm32"))]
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
    // QuickJS labels the engine's evaluated host API wrappers "eval_script".
    // Keep those frames in the stack while selecting the first author frame for navigation.
    let location = stack_trace.lines().filter_map(|line| stack_frame(line).map(|(_, location, _)| location))
        .find(|location| location.script_path != "eval_script" && !location.script_path.starts_with('<') && !location.script_path.starts_with("mengine:"));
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
