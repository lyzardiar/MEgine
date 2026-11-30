use crate::{DebugFrameId, DebugScope, DebugStackFrame, DebugVariable, DebugVariablesId, JsStackInspector, debug_eval, debug_watchdog::Watchdog};
use rquickjs::{Array, Coerced, Ctx, Error, Function, Object, Persistent, Value, object::Filter};
use std::{cell::{Cell, RefCell}, collections::HashMap, time::Duration};

const LIMIT: Duration = Duration::from_millis(25);
const MAX_PROPERTIES: usize = 256;
const DEFAULT_INDEXED_PAGE: usize = 100;
const TDZ: &str = "<uninitialized (TDZ)>";

#[derive(Clone)]
pub(crate) struct Frame {
    pub token: u32,
    pub module: u32,
    pub function: u32,
    pub site: Option<u32>,
    pub read: Persistent<Function<'static>>,
}

pub(crate) struct FrameView<'js> {
    pub info: DebugStackFrame,
    pub names: Vec<String>,
    pub read: Function<'js>,
}

pub(crate) struct Inspector<'js, 'a> {
    ctx: &'a Ctx<'js>,
    clock: &'a Watchdog,
    read_only: &'a Cell<bool>,
    intrinsic: Object<'js>,
    frames: Vec<FrameView<'js>>,
    next_id: &'a Cell<u64>,
    handles: RefCell<HashMap<DebugVariablesId, Handle<'js>>>,
}

#[derive(Clone)]
enum Handle<'js> { Locals(DebugFrameId), Global(DebugFrameId), Value(Value<'js>) }

#[derive(Clone, Copy)]
enum Indexed { Array, Typed, Bytes, Map, Set }

pub(crate) fn allocate(counter: &Cell<u64>) -> u64 {
    let id = counter.get().checked_add(1).expect("debug handle ID exhausted");
    counter.set(id);
    id
}

impl<'js, 'a> Inspector<'js, 'a> {
    pub fn new(ctx: &'a Ctx<'js>, clock: &'a Watchdog, read_only: &'a Cell<bool>, intrinsic: Object<'js>, frames: Vec<FrameView<'js>>, next_id: &'a Cell<u64>) -> Self {
        Self { ctx, clock, read_only, intrinsic, frames, next_id, handles: RefCell::new(HashMap::new()) }
    }

    pub fn condition(&self, expression: &str) -> Result<bool, String> {
        self.run(Duration::from_millis(10), || {
            let frame = self.frames.first().ok_or_else(|| "No current debug frame".to_owned())?;
            self.evaluate_frame(frame, expression, |value| {
                let Coerced(truth) = value.get::<Coerced<bool>>()?;
                Ok(truth)
            })
        })
    }

    fn frame(&self, id: DebugFrameId) -> Result<&FrameView<'js>, String> {
        self.frames.iter().find(|f| f.info.id == id).ok_or_else(|| "Unknown stack frame for this pause".into())
    }

    fn handle(&self, handle: Handle<'js>) -> u64 {
        let id = allocate(self.next_id);
        self.handles.borrow_mut().insert(id, handle);
        id
    }

    fn run<T>(&self, limit: Duration, call: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let _guard = ReadOnly(self.read_only, self.read_only.replace(true));
        match self.clock.eval(limit, call) {
            Ok(result) => result,
            Err(timeout) => {
                self.ctx.catch();
                Err(timeout.to_owned())
            }
        }
    }

    fn js<T>(&self, result: rquickjs::Result<T>) -> Result<T, String> {
        result.map_err(|err| message(self.ctx, &self.intrinsic, err))
    }

    fn evaluate_frame<T>(&self, frame: &FrameView<'js>, expression: &str, result: impl FnOnce(Value<'js>) -> rquickjs::Result<T>) -> Result<T, String> {
        let source = debug_eval::compile(expression)?;
        let read = frame.read.clone();
        let intrinsic = self.intrinsic.clone();
        let properties = self.intrinsic.clone();
        let names = frame.names.clone();
        self.js((|| {
            let read = Function::new(self.ctx.clone(), move |ctx: Ctx<'js>, name: String| {
                read_binding(&ctx, &intrinsic, &names, &read, &name)
            })?;
            let property = Function::new(self.ctx.clone(), move |ctx: Ctx<'js>, receiver: Value<'js>, key: Value<'js>| {
                if !key.is_string() && !key.is_number() { return Err(read_error(&ctx, "Expected a string or numeric debugger property key")); }
                let Coerced(key) = key.get::<Coerced<String>>()?;
                data_property(&ctx, &properties, receiver, &key)
            })?;
            let scalar = Function::new(self.ctx.clone(), |ctx: Ctx<'js>, value: Value<'js>| {
                if value.is_object() { return Err(read_error(&ctx, "Object coercion is disabled during debugger evaluation")); }
                Ok(value)
            })?;
            let evaluate: Function = self.ctx.eval(source)?;
            result(evaluate.call((read, property, scalar))?)
        })())
    }

    fn indexed(&self, value: &Value<'js>) -> rquickjs::Result<Option<(Indexed, usize)>> {
        if value.is_proxy() || !value.is_object() { return Ok(None); }
        if let Some(array) = value.as_array() { return Ok(Some((Indexed::Array, array.len()))); }
        if let Some(buffer) = value.as_object().and_then(|object| object.as_array_buffer()) { return Ok(Some((Indexed::Bytes, buffer.len()))); }
        for (kind, name) in [(Indexed::Typed, "typedLength"), (Indexed::Map, "mapSize"), (Indexed::Set, "setSize")] {
            let size: Function = self.intrinsic.get(name)?;
            let len: f64 = size.call((value.clone(),))?;
            if len >= 0.0 { return Ok(Some((kind, len as usize))); }
        }
        Ok(None)
    }

    fn variable(&self, name: String, value: Value<'js>) -> rquickjs::Result<DebugVariable> {
        let indexed = self.indexed(&value)?;
        let (text, type_name) = match indexed {
            Some((kind, len)) => {
                let kind = match kind { Indexed::Array => "Array", Indexed::Typed => "TypedArray", Indexed::Bytes => "ArrayBuffer", Indexed::Map => "Map", Indexed::Set => "Set" };
                (format!("{kind}({len})"), kind)
            }
            None if value.is_proxy() => ("<proxy>".into(), "Proxy"),
            None if value.is_function() => ("<function>".into(), "function"),
            None if value.is_object() => ("Object".into(), "Object"),
            None => primitive(&value),
        };
        let variables_reference = (value.is_object() && !value.is_proxy() && !value.is_function())
            .then(|| self.handle(Handle::Value(value)));
        Ok(DebugVariable { name, value: text, type_name, variables_reference, indexed_variables: indexed.map(|(_, len)| len) })
    }

    fn local(&self, frame: &FrameView<'js>, name: &str) -> rquickjs::Result<DebugVariable> {
        match lexical_read(self.ctx, &self.intrinsic, &frame.read, name) {
            Ok(value) => self.variable(name.into(), value),
            Err(Error::Exception) => {
                let thrown = self.ctx.catch();
                let message = thrown_message(&self.intrinsic, &thrown);
                let value = if message.contains("not initialized") { TDZ } else { "<unavailable>" };
                Ok(DebugVariable { name: name.into(), value: value.into(), type_name: "unavailable", variables_reference: None, indexed_variables: None })
            }
            Err(error) => Err(error),
        }
    }

    fn expand(&self, value: Value<'js>, start: usize, count: Option<usize>) -> rquickjs::Result<Vec<DebugVariable>> {
        if let Some((kind, len)) = self.indexed(&value)? {
            let end = start.saturating_add(count.unwrap_or(DEFAULT_INDEXED_PAGE).min(MAX_PROPERTIES)).min(len);
            if start >= end { return Ok(Vec::new()); }
            let object = value.as_object().unwrap();
            return match kind {
                Indexed::Bytes => {
                    // No JS runs while the VM copies this page; all resulting values are owned.
                    let buffer = value.as_object().and_then(|object| object.as_array_buffer()).unwrap();
                    let bytes = unsafe { buffer.as_bytes() }.and_then(|bytes| bytes.get(start..end)).unwrap_or_default().to_vec();
                    Ok(bytes.into_iter().enumerate().map(|(i, byte)| DebugVariable {
                        name: (start + i).to_string(), value: byte.to_string(), type_name: "number", variables_reference: None, indexed_variables: None,
                    }).collect())
                }
                Indexed::Map | Indexed::Set => {
                    let page: Function = self.intrinsic.get("page")?;
                    let items: Array = page.call((object.clone(), matches!(kind, Indexed::Map), start as f64, end as f64))?;
                    items.iter::<Value>().enumerate().map(|(i, item)| self.variable((start + i).to_string(), item?)).collect()
                }
                Indexed::Array | Indexed::Typed => (start..end).map(|index| {
                    let key = index.to_string();
                    descriptor_variable(self, object, key)
                }).collect(),
            };
        }
        let object = value.as_object().unwrap();
        object.own_keys::<String>(Filter::new().string()).skip(start).take(count.unwrap_or(MAX_PROPERTIES).min(MAX_PROPERTIES))
            .map(|name| descriptor_variable(self, object, name?)).collect()
    }
}

impl JsStackInspector for Inspector<'_, '_> {
    fn stack_trace(&self, start: usize, count: Option<usize>) -> (Vec<DebugStackFrame>, usize) {
        (self.frames.iter().skip(start).take(count.unwrap_or(usize::MAX)).map(|frame| frame.info.clone()).collect(), self.frames.len())
    }

    fn scopes(&self, id: DebugFrameId) -> Result<Vec<DebugScope>, String> {
        let frame = self.frame(id)?;
        self.run(LIMIT, || {
            let mut scopes = vec![DebugScope { name: "Locals", variables_reference: self.handle(Handle::Locals(id)) }];
            let this = self.js(lexical_read(self.ctx, &self.intrinsic, &frame.read, "this"));
            if let Ok(value) = this {
                if value.is_object() && !value.is_proxy() {
                    scopes.push(DebugScope { name: "Instance (this)", variables_reference: self.handle(Handle::Value(value)) });
                }
            }
            scopes.push(DebugScope { name: "Global (ME)", variables_reference: self.handle(Handle::Global(id)) });
            Ok(scopes)
        })
    }

    fn variables(&self, id: DebugVariablesId, start: usize, count: Option<usize>) -> Result<Vec<DebugVariable>, String> {
        let handle = self.handles.borrow().get(&id).cloned().ok_or_else(|| "Unknown variables reference for this pause".to_owned())?;
        self.run(LIMIT, || match handle {
            Handle::Locals(id) => {
                let frame = self.frame(id)?;
                self.js(frame.names.iter().skip(start).take(count.unwrap_or(MAX_PROPERTIES).min(MAX_PROPERTIES)).map(|name| self.local(frame, name)).collect())
            }
            Handle::Value(value) => self.js(self.expand(value, start, count)),
            Handle::Global(id) => {
                let frame = self.frame(id)?;
                self.js((|| {
                    let globals = self.ctx.globals().into_value();
                    let me = data_property(self.ctx, &self.intrinsic, globals, "ME")?;
                    let mut entries = vec![self.variable("ME".into(), me)?];
                    if frame.names.iter().any(|name| name == "ctx") {
                        let ctx = lexical_read(self.ctx, &self.intrinsic, &frame.read, "ctx")?;
                        let time = data_property(self.ctx, &self.intrinsic, ctx, "time")?;
                        entries.push(self.variable("time".into(), time)?);
                    }
                    Ok(entries.into_iter().skip(start).take(count.unwrap_or(MAX_PROPERTIES)).collect())
                })())
            }
        })
    }

    fn evaluate(&self, frame: DebugFrameId, expression: &str) -> Result<DebugVariable, String> {
        let frame = self.frame(frame)?;
        self.run(LIMIT, || self.evaluate_frame(frame, expression, |value| self.variable(expression.into(), value)))
    }
}

fn read_binding<'js>(ctx: &Ctx<'js>, intrinsic: &Object<'js>, names: &[String], read: &Function<'js>, name: &str) -> rquickjs::Result<Value<'js>> {
    if name == "this" || names.iter().any(|local| local == name) { return lexical_read(ctx, intrinsic, read, name); }
    data_property(ctx, intrinsic, ctx.globals().into_value(), name)
}

fn lexical_read<'js>(ctx: &Ctx<'js>, intrinsic: &Object<'js>, read: &Function<'js>, name: &str) -> rquickjs::Result<Value<'js>> {
    let globals = ctx.globals();
    let current = descriptor(intrinsic, &globals, "eval")?.flatten();
    if current.as_ref() != Some(&intrinsic.get::<_, Value>("eval")?) { return Err(read_error(ctx, "Original eval is unavailable")); }
    // Legacy script var bindings may be backed by properties on the global object.
    if name != "this" && descriptor(intrinsic, &globals, name)?.is_some_and(|value| value.is_none()) {
        return Err(read_error(ctx, "Accessors are disabled during debugger evaluation"));
    }
    read.call((name,))
}

fn descriptor<'js>(intrinsic: &Object<'js>, object: &Object<'js>, key: &str) -> rquickjs::Result<Option<Option<Value<'js>>>> {
    let own: Function = intrinsic.get("own")?;
    let value: Value = own.call((object.clone(), key))?;
    let Some(desc) = value.as_object() else { return Ok(None); };
    // The returned descriptor has own "value" only for data properties.
    for name in desc.own_keys::<String>(Filter::new().string()) {
        if name? == "value" { return desc.get("value").map(|value| Some(Some(value))); }
    }
    Ok(Some(None))
}

fn descriptor_variable<'js>(inspector: &Inspector<'js, '_>, object: &Object<'js>, key: String) -> rquickjs::Result<DebugVariable> {
    match descriptor(&inspector.intrinsic, object, &key)? {
        Some(Some(value)) => inspector.variable(key, value),
        Some(None) => Ok(DebugVariable { name: key, value: "<accessor>".into(), type_name: "accessor", variables_reference: None, indexed_variables: None }),
        None => inspector.variable(key, Value::new_undefined(inspector.ctx.clone())),
    }
}

fn data_property<'js>(ctx: &Ctx<'js>, intrinsic: &Object<'js>, receiver: Value<'js>, key: &str) -> rquickjs::Result<Value<'js>> {
    if let Some(string) = receiver.as_string().filter(|_| key == "length") {
        return Ok(Value::new_number(ctx.clone(), string.to_string()?.encode_utf16().count() as f64));
    }
    if key == "length" && receiver.is_object() && !receiver.is_proxy() {
        let length: Function = intrinsic.get("typedLength")?;
        let len: f64 = length.call((receiver.clone(),))?;
        if len >= 0.0 { return Ok(Value::new_number(ctx.clone(), len)); }
    }
    let mut object = receiver.into_object();
    for _ in 0..64 {
        let Some(current) = object else { return Ok(Value::new_undefined(ctx.clone())); };
        if current.as_value().is_proxy() { return Err(read_error(ctx, "Proxy inspection is disabled")); }
        match descriptor(intrinsic, &current, key)? {
            Some(Some(value)) => return Ok(value),
            Some(None) => return Err(read_error(ctx, "Accessors are disabled during debugger evaluation")),
            None => object = current.get_prototype(),
        }
    }
    Err(read_error(ctx, "Debugger property lookup exceeded the prototype limit"))
}

fn primitive(value: &Value<'_>) -> (String, &'static str) {
    if value.is_undefined() { ("undefined".into(), "undefined") }
    else if value.is_null() { ("null".into(), "null") }
    else if let Some(number) = value.as_number() { (number.to_string(), "number") }
    else if let Some(boolean) = value.as_bool() { (boolean.to_string(), "boolean") }
    else if let Some(string) = value.as_string() { (string.to_string().unwrap_or_default(), "string") }
    else if value.is_big_int() { (value.get::<Coerced<String>>().map(|Coerced(s)| s).unwrap_or_default(), "bigint") }
    else { ("<symbol>".into(), "symbol") }
}

pub(crate) fn thrown_message<'js>(intrinsic: &Object<'js>, value: &Value<'js>) -> String {
    if let Some(object) = value.as_object().filter(|_| !value.is_proxy()) {
        if let Ok(Some(Some(message))) = descriptor(intrinsic, object, "message") {
            if let Some(text) = message.as_string().and_then(|value| value.to_string().ok()) { return text; }
        }
        return "JavaScript threw an object".into();
    }
    primitive(value).0
}

fn message<'js>(ctx: &Ctx<'js>, intrinsic: &Object<'js>, error: Error) -> String {
    if matches!(error, Error::Exception) { return thrown_message(intrinsic, &ctx.catch()); }
    error.to_string()
}

fn read_error(ctx: &Ctx<'_>, message: &str) -> Error { rquickjs::Exception::throw_type(ctx, message) }

struct ReadOnly<'a>(&'a Cell<bool>, bool);
impl Drop for ReadOnly<'_> {
    fn drop(&mut self) { self.0.set(self.1); }
}
