use crate::{
    DebugExceptionMode, DebugRequest, DebugResponse, DebugResumeAction, DebugStackFrame, DebugStop, DebugStopReason,
    JsStackInspector, LoadedScriptModule, ScriptDebugCommand, ScriptDebugEvent, ScriptDebugHook, ScriptFault, SourceLocation, StackFrameMapper,
    debug_control::{Bitmap, Control}, debug_inspect::{Frame, FrameView, Inspector, allocate, thrown_message},
    debug_rewrite::{DEBUG_GLOBAL, rewrite_script_module}, debug_watchdog::Watchdog,
};
use rquickjs::{ArrayBuffer, Ctx, Exception, Function, Module, Object, Persistent, TypedArray, Value, module::Declared, object::Property};
use std::{cell::{Cell, OnceCell, RefCell}, collections::HashMap, rc::{Rc, Weak}, sync::mpsc, time::{Duration, Instant}};

const KEEP_ALIVE: Duration = Duration::from_millis(16);

pub(crate) struct DebugRuntime {
    local_control: Rc<RefCell<Control>>,
    published_control: OnceCell<Rc<RefCell<Control>>>,
    stage: Option<(Weak<RefCell<Control>>, u32)>,
    hook: Rc<RefCell<dyn ScriptDebugHook>>,
    mapper: Option<Rc<dyn StackFrameMapper>>,
    watch: Watchdog,
    read_only: Rc<Cell<bool>>,
    stack: RefCell<Vec<Frame>>,
    pending: RefCell<Option<Thrown>>,
    intrinsic: Persistent<Object<'static>>,
    next_token: Cell<u32>,
    next_handle: Rc<Cell<u64>>,
    stop_reported: Rc<Cell<bool>>,
    pub(crate) entity: Cell<Option<me_ecs::Entity>>,
    inserted: RefCell<HashMap<String, InsertedColumns>>,
}

type InsertedColumns = HashMap<u32, Vec<(u32, u32)>>;

pub(crate) struct InstrumentedStackMapper {
    runtime: Weak<DebugRuntime>,
    source: Rc<dyn StackFrameMapper>,
}

impl InstrumentedStackMapper {
    pub fn new(runtime: &Rc<DebugRuntime>, source: Rc<dyn StackFrameMapper>) -> Self {
        Self { runtime: Rc::downgrade(runtime), source }
    }
}

impl StackFrameMapper for InstrumentedStackMapper {
    fn map_location(&self, module: &str, line: u32, col: u32) -> SourceLocation {
        let shift = self.runtime.upgrade().map_or(0, |runtime| {
            let inserted = runtime.inserted.borrow();
            inserted.get(module).and_then(|lines| lines.get(&line)).map_or(0, |columns| {
                columns.iter().map_while(|&(start, len)| (start < col).then(|| len.min(col - start))).sum()
            })
        });
        self.source.map_location(module, line, col - shift)
    }
}

struct Thrown {
    value: Persistent<Value<'static>>,
    frames: Vec<Frame>,
    reported: bool,
}

impl DebugRuntime {
    pub fn install<'js>(ctx: &Ctx<'js>, hook: Rc<RefCell<dyn ScriptDebugHook>>, mapper: Option<Rc<dyn StackFrameMapper>>, watch: Watchdog,
        read_only: Rc<Cell<bool>>, stage_from: Option<&Self>) -> rquickjs::Result<Rc<Self>> {
        let intrinsic = Persistent::save(ctx, ctx.eval::<Object, _>(include_str!("debug_intrinsics.js"))?);
        let (control, stage) = if let Some(live) = stage_from {
            let shared = live.shared_control();
            let next_site = shared.borrow().next_site;
            let mut staged = Control::new(None);
            staged.attached = false;
            staged.next_site = next_site;
            (staged, Some((Rc::downgrade(shared), next_site)))
        } else { (Control::new(hook.borrow().transport()), None) };
        let debug = Rc::new(Self {
            local_control: Rc::new(RefCell::new(control)), published_control: OnceCell::new(), stage,
            hook, mapper, watch, read_only, intrinsic,
            stack: RefCell::new(Vec::new()), pending: RefCell::new(None), next_token: Cell::new(0),
            next_handle: stage_from.map_or_else(Rc::default, |live| live.next_handle.clone()),
            stop_reported: stage_from.map_or_else(Rc::default, |live| live.stop_reported.clone()),
            entity: Cell::new(None), inserted: RefCell::new(HashMap::new()),
        });
        let api = Object::new(ctx.clone())?;
        let call = Rc::downgrade(&debug);
        api.set("bitmap", Function::new(ctx.clone(), move |ctx: Ctx<'js>, module: u32| {
            let debug = call.upgrade().ok_or(rquickjs::Error::Unknown)?;
            let bitmap = debug.shared_control().borrow().modules.get(&module).ok_or(rquickjs::Error::Unknown)?.bitmap.clone();
            view(&ctx, bitmap)
        })?)?;
        api.set("control", view(ctx, debug.shared_control().borrow().flag.clone())?)?;

        let call = Rc::downgrade(&debug);
        api.set("enter", Function::new(ctx.clone(), move |module: u32, function: u32, read: Persistent<Function<'static>>| {
            call.upgrade().map_or(0, |debug| debug.enter(module, function, read))
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("leave", Function::new(ctx.clone(), move |token: u32| {
            if let Some(debug) = call.upgrade() { debug.leave(token); }
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("site", Function::new(ctx.clone(), move |token: u32, site: u32, read: Persistent<Function<'static>>| {
            if let Some(debug) = call.upgrade() { debug.site(token, site, read); }
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("hit", Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, site: u32, read: Persistent<Function<'static>>, hard: bool| {
            call.upgrade().is_some_and(|debug| debug.hit(&ctx, token, site, read, hard))
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("exception", Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, value: Persistent<Value<'static>>, boundary: bool| {
            call.upgrade().is_some_and(|debug| debug.exception(&ctx, token, None, value, boundary))
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("raise", Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: u32, read: Persistent<Function<'static>>, value: Persistent<Value<'static>>| {
            call.upgrade().is_some_and(|debug| debug.exception(&ctx, token, Some(read), value, false))
        })?)?;
        let call = Rc::downgrade(&debug);
        api.set("caught", Function::new(ctx.clone(), move || {
            if let Some(debug) = call.upgrade() { debug.pending.borrow_mut().take(); }
        })?)?;

        let setup: Function = ctx.eval(include_str!("debug_bridge.js"))?;
        let api: Object = setup.call((api,))?;
        ctx.globals().prop(DEBUG_GLOBAL, Property::from(api))?;
        let call = Rc::downgrade(&debug);
        debug.watch.set_poll(move || {
            if let Some(debug) = call.upgrade() { debug.poll(); }
        });
        Ok(debug)
    }

    fn shared_control(&self) -> &Rc<RefCell<Control>> {
        self.published_control.get().unwrap_or(&self.local_control)
    }

    fn is_staged(&self) -> bool { self.stage.is_some() && self.published_control.get().is_none() }

    pub fn stage<'js>(ctx: &Ctx<'js>, live: &Self, mapper: Rc<dyn StackFrameMapper>, watch: Watchdog, read_only: Rc<Cell<bool>>) -> rquickjs::Result<Rc<Self>> {
        Self::install(ctx, live.hook.clone(), Some(mapper), watch, read_only, Some(live))
    }

    pub fn can_publish(&self, live: &Self) -> bool {
        self.is_staged() && self.stack.borrow().is_empty() && live.stack.borrow().is_empty()
            && self.stage.as_ref().is_some_and(|(origin, first_site)| {
                let control = live.shared_control().borrow();
                origin.ptr_eq(&Rc::downgrade(live.shared_control())) && control.next_site == *first_site
                    && !control.stopped && !control.pause && control.step.is_none()
            })
    }

    pub fn publish(&self, live: &Self, removed: &[String]) {
        assert!(self.can_publish(live), "debug reload candidate must be revalidated before publication");
        live.shared_control().borrow_mut().publish_stage(&mut self.local_control.borrow_mut(), removed);
        self.published_control.set(live.shared_control().clone()).ok().expect("debug reload candidate already published");
    }

    pub fn poll(&self) {
        if let Ok(mut control) = self.shared_control().try_borrow_mut() {
            control.poll();
            if control.stopped { self.watch.stop(); }
        }
    }

    pub fn reload_gate(&self) -> Option<crate::ScriptReloadGate> {
        let control = self.shared_control().borrow();
        if control.pause { Some(crate::ScriptReloadGate::DebuggerPaused) }
        else if control.step.is_some() { Some(crate::ScriptReloadGate::DebuggerStep) }
        else { None }
    }

    pub fn quiesce(&self) {
        let mut control = self.shared_control().borrow_mut();
        control.detach();
        control.transport = None;
    }

    pub fn finish_call(&self) {
        self.stack.borrow_mut().clear();
        self.pending.borrow_mut().take();
        if self.watch.stopped() && !self.stop_reported.replace(true) {
            self.shared_control().borrow().send(ScriptDebugEvent::SessionStopped);
        }
    }

    pub fn rewrite(&self, source: &LoadedScriptModule) -> Result<String, ScriptFault> {
        let rewrite = || {
            let base = self.shared_control().borrow().next_site;
            let output = rewrite_script_module(source, self.mapper.as_deref(), base)?;
            self.inserted.borrow_mut().insert(source.module_specifier.clone(), output.inserted);
            let module = output.module;
            let range = (module.functions[0].start.line, module.functions[0].end.line);
            self.shared_control().borrow_mut().register(module);
            if !self.is_staged() { self.hook.borrow_mut().on_module_evaluated(&source.module_specifier, range); }
            Ok(output.javascript)
        };
        if self.is_staged() { rewrite() } else { self.watch.paused(rewrite) }
    }

    /// Loader handoff after TS stripping and SourceMap registration.
    pub fn declare<'js>(&self, ctx: &Ctx<'js>, name: &str, source: &LoadedScriptModule) -> rquickjs::Result<Module<'js, Declared>> {
        let js = self.rewrite(source).map_err(|fault| Exception::throw_syntax(ctx, &fault.message))?;
        Module::declare(ctx.clone(), name, js)
    }

    fn enter(&self, module: u32, function: u32, read: Persistent<Function<'static>>) -> u32 {
        if self.shared_control().borrow().modules.get(&module).is_none_or(|state| state.info.functions.get(function as usize).is_none()) { return 0; }
        let token = self.next_token.get().checked_add(1).expect("debug activation ID exhausted");
        self.next_token.set(token);
        self.stack.borrow_mut().push(Frame { token, module, function, site: None, read });
        token
    }

    fn leave(&self, token: u32) {
        let mut stack = self.stack.borrow_mut();
        if stack.last().is_some_and(|frame| frame.token == token) { stack.pop(); }
    }

    fn site(&self, token: u32, site: u32, read: Persistent<Function<'static>>) {
        if let Some(frame) = self.stack.borrow_mut().last_mut().filter(|frame| frame.token == token) {
            frame.site = Some(site);
            frame.read = read;
        }
    }

    fn hit<'js>(&self, ctx: &Ctx<'js>, token: u32, site: u32, read: Persistent<Function<'static>>, hard: bool) -> bool {
        self.site(token, site, read);
        let (reason, candidates) = {
            let depth = self.stack.borrow().len();
            let mut control = self.shared_control().borrow_mut();
            if control.stopped { return true; }
            if !control.attached { return false; }
            let reason = if hard { Some(DebugStopReason::Debugger) }
                else if control.pause { Some(DebugStopReason::Pause) }
                else if control.step.is_some_and(|step| step.stops(depth)) { Some(DebugStopReason::Step) }
                else { None };
            let candidates = control.bound.get_mut(&site).into_iter().flatten().filter_map(|binding| {
                binding.hits = binding.hits.saturating_add(1);
                binding.request.hit_condition.is_none_or(|when| when.matches(binding.hits)).then(|| binding.request.condition.clone())
            }).collect::<Vec<_>>();
            (reason, candidates)
        };
        if reason.is_none() && candidates.is_empty() { return false; }
        let hit_at = Instant::now();
        self.watch.paused(|| {
            let frames = self.stack.borrow().clone();
            let Some(inspector) = self.inspect(ctx, &frames) else { return false; };
            let matched = candidates.into_iter().any(|candidate| match candidate {
                None => true,
                Some(expression) => match inspector.condition(&expression) {
                    Ok(true) => true,
                    Ok(false) => {
                        let mut control = self.shared_control().borrow_mut();
                        if control.condition_notices.insert(site) {
                            control.send(ScriptDebugEvent::Output("Breakpoint condition evaluated to false".into()));
                        }
                        false
                    }
                    Err(error) => {
                        self.shared_control().borrow().send(ScriptDebugEvent::Output(format!("Breakpoint condition: {error}")));
                        false
                    }
                },
            });
            let reason = if matched && reason != Some(DebugStopReason::Debugger) { Some(DebugStopReason::Breakpoint) } else { reason };
            reason.is_some_and(|reason| self.pause(&inspector, &frames, reason, hit_at, None, false))
        })
    }

    fn exception<'js>(&self, ctx: &Ctx<'js>, token: u32, read: Option<Persistent<Function<'static>>>, value: Persistent<Value<'static>>, boundary: bool) -> bool {
        let control = self.shared_control().borrow();
        if control.stopped { return true; }
        let mode = control.exceptions;
        if !control.attached || (mode == DebugExceptionMode::None && control.transport.is_some()) { return false; }
        let mut stack = self.stack.borrow().clone();
        let Some(current) = stack.last_mut().filter(|frame| frame.token == token) else { return false; };
        let explicit = read.is_some();
        if let Some(read) = read { current.read = read; }
        let current_module = current.function == 0;
        let covered = stack.iter().any(|frame| {
            if boundary && frame.token == token { return false; }
            let Some(id) = frame.site else { return false; };
            control.modules.get(&frame.module).and_then(|module| module.site(id)).is_some_and(|site| site.handled)
        });
        let outer_boundary = stack.iter().filter(|frame| frame.function != 0).count() == 1;
        let uncaught = !covered && (boundary && outer_boundary || explicit && current_module);
        drop(control);

        let Ok(thrown) = value.clone().restore(ctx) else { return false; };
        let mut pending = self.pending.borrow_mut();
        let same = pending.as_ref().and_then(|earlier| earlier.value.clone().restore(ctx).ok()).is_some_and(|earlier| earlier == thrown);
        if explicit || !same { *pending = Some(Thrown { value, frames: stack, reported: false }); }
        let original = pending.as_mut().unwrap();
        if original.reported || mode != DebugExceptionMode::All && !uncaught { return false; }
        original.reported = true;
        let frames = original.frames.clone();
        drop(pending);
        let hit_at = Instant::now();
        self.watch.paused(|| {
            let Some(inspector) = self.inspect(ctx, &frames) else { return false; };
            let Ok(intrinsic) = self.intrinsic.clone().restore(ctx) else { return false; };
            self.pause(&inspector, &frames, DebugStopReason::Exception, hit_at, Some(thrown_message(&intrinsic, &thrown)), uncaught)
        })
    }

    fn inspect<'js, 'a>(&'a self, ctx: &'a Ctx<'js>, frames: &[Frame]) -> Option<Inspector<'js, 'a>> {
        let control = self.shared_control().borrow();
        let frames = frames.iter().rev().map(|frame| {
            let module = control.modules.get(&frame.module)?;
            let function = module.info.functions.get(frame.function as usize)?;
            let site = frame.site.and_then(|id| module.site(id));
            let info = DebugStackFrame {
                id: allocate(&self.next_handle), name: function.name.clone(),
                location: site.map_or_else(|| function.start.clone(), |site| site.location.clone()),
            };
            let names = site.map_or_else(|| function.parameters.clone(), |site| site.locals.clone());
            Some(FrameView { info, names, read: frame.read.clone().restore(ctx).ok()? })
        }).collect::<Option<Vec<_>>>()?;
        Some(Inspector::new(ctx, &self.watch, &self.read_only, self.intrinsic.clone().restore(ctx).ok()?, frames, &self.next_handle))
    }

    fn pause(&self, inspector: &dyn JsStackInspector, frames: &[Frame], reason: DebugStopReason, hit_at: Instant, exception: Option<String>, uncaught: bool) -> bool {
        let (top, _) = inspector.stack_trace(0, Some(1));
        let Some(frame) = top.first() else { return false; };
        let pause_id = allocate(&self.next_handle);
        self.hook.borrow_mut().on_paused();
        let (stop, transport) = {
            let mut control = self.shared_control().borrow_mut();
            control.pause = false;
            control.step = None;
            control.refresh_flag();
            let stop = DebugStop { pause_id, reason, location: frame.location.clone(), hit_at, emitted_at: Instant::now(), function: frame.name.clone(), entity: self.entity.get(), site_id: frames.last().and_then(|frame| frame.site), exception, uncaught };
            control.send(ScriptDebugEvent::Stopped(stop.clone()));
            (stop, control.transport.clone())
        };
        let action = if let Some(transport) = transport {
            let mut heartbeat = Instant::now() + KEEP_ALIVE;
            loop {
                if Instant::now() >= heartbeat {
                    if let Some(action) = self.hook.borrow_mut().on_keep_alive(&stop) { break action; }
                    heartbeat = Instant::now() + KEEP_ALIVE;
                }
                match transport.recv_timeout(heartbeat.saturating_duration_since(Instant::now())) {
                    Ok(request) => if let Some(action) = self.paused_command(request, inspector) { break action; },
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        self.shared_control().borrow_mut().detach();
                        break DebugResumeAction::Continue;
                    }
                }
            }
        } else if let Some(message) = &stop.exception {
            self.hook.borrow_mut().on_exception_thrown(Some(&stop.location), message, uncaught, inspector)
        } else {
            self.hook.borrow_mut().on_breakpoint_or_step(&stop.location, inspector)
        };
        let mut control = self.shared_control().borrow_mut();
        control.resume(action, self.stack.borrow().len());
        control.send(ScriptDebugEvent::Resumed { pause_id, action });
        if control.stopped { self.watch.stop(); }
        control.stopped
    }

    fn paused_command(&self, request: DebugRequest, inspector: &dyn JsStackInspector) -> Option<DebugResumeAction> {
        let mut action = None;
        let result = match &request.command {
            ScriptDebugCommand::StackTrace { start, count } => {
                let (frames, total) = inspector.stack_trace(*start, *count);
                Ok(DebugResponse::StackTrace { frames, total })
            }
            ScriptDebugCommand::Scopes { frame } => inspector.scopes(*frame).map(DebugResponse::Scopes),
            ScriptDebugCommand::Variables { reference, start, count } => inspector.variables(*reference, *start, *count).map(DebugResponse::Variables),
            ScriptDebugCommand::Evaluate { frame, expression } => {
                let frame = if *frame == 0 { inspector.stack_trace(0, Some(1)).0.first().map_or(0, |frame| frame.id) } else { *frame };
                inspector.evaluate(frame, expression).map(DebugResponse::Evaluated)
            }
            ScriptDebugCommand::Resume(resume) => { action = Some(*resume); Ok(DebugResponse::Ack) }
            ScriptDebugCommand::Stop => { action = Some(DebugResumeAction::Stop); Ok(DebugResponse::Ack) }
            ScriptDebugCommand::Pause => Ok(DebugResponse::Ack),
            ScriptDebugCommand::Disconnect => {
                self.shared_control().borrow_mut().detach();
                action = Some(DebugResumeAction::Continue);
                Ok(DebugResponse::Ack)
            }
            command => self.shared_control().borrow_mut().apply_running(command.clone()),
        };
        self.shared_control().borrow().respond(&request, result);
        action
    }
}

pub(crate) struct DebugModuleLoader {
    pub sources: crate::loader::ModuleSources,
    pub debug: std::rc::Weak<DebugRuntime>,
}

impl rquickjs::loader::Loader for DebugModuleLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _attributes: Option<rquickjs::loader::ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        if name == crate::BEHAVIOUR_SDK_MODULE { return Module::declare(ctx.clone(), name, crate::BEHAVIOUR_SDK_JS.as_str()); }
        let source = self.sources.borrow().get(name).cloned().ok_or_else(|| rquickjs::Error::new_loading(name))?;
        let debug = self.debug.upgrade().ok_or_else(|| rquickjs::Error::new_loading(name))?;
        debug.declare(ctx, name, &source)
    }
}

fn view<'js>(ctx: &Ctx<'js>, bitmap: Bitmap) -> rquickjs::Result<TypedArray<'js, u8>> {
    TypedArray::from_arraybuffer(ArrayBuffer::from_source_immutable(ctx.clone(), bitmap)?)
}
