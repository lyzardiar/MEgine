use crate::{
    DebugBreakpoint, DebugBreakpointBinding, DebugExceptionMode, DebugModule, DebugRequest, DebugResponse,
    DebugResumeAction, DebugTransport, ScriptDebugCommand, ScriptDebugEvent, StatementSite,
};
use rquickjs::ArrayBufferSource;
use std::{cell::Cell, collections::HashMap, rc::{Rc, Weak}, sync::{Arc, mpsc}};

/// JS receives an immutable view while Rust updates cells on the owning VM thread.
#[derive(Clone)]
pub(crate) struct Bitmap(Rc<[Cell<u8>]>);

// SAFETY: Cell<u8> is transparent over one byte. The Rc owns stable storage for the JS buffer's
// lifetime. JS cannot write or detach this immutable ArrayBuffer. We only touch it on the VM thread.
unsafe impl ArrayBufferSource for Bitmap {
    fn as_ptr(&self) -> *mut u8 { self.0.as_ptr().cast::<u8>().cast_mut() }
    fn len(&self) -> usize { self.0.len() }
}

impl Bitmap {
    fn new(len: usize) -> Self { Self((0..len).map(|_| Cell::new(0)).collect()) }

    fn set(&self, index: usize, value: bool) { self.0[index].set(u8::from(value)); }

    fn clear(&self) { for byte in self.0.iter() { byte.set(0); } }
}

pub(crate) struct ModuleState {
    pub info: Arc<DebugModule>,
    pub bitmap: Bitmap,
    pub site_order: Vec<usize>,
}

impl ModuleState {
    pub fn site(&self, id: u32) -> Option<&StatementSite> {
        let index = id.checked_sub(self.info.base)? as usize;
        self.site_order.get(index).map(|index| &self.info.sites[*index])
    }
}

pub(crate) struct BoundBreakpoint {
    pub request: DebugBreakpoint,
    pub hits: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum RunningStep {
    Into,
    Over(usize),
    Out(usize),
}

impl RunningStep {
    pub fn stops(self, depth: usize) -> bool {
        match self { Self::Into => true, Self::Over(base) => depth <= base, Self::Out(base) => depth < base }
    }
}

pub(crate) struct Control {
    pub transport: Option<DebugTransport>,
    pub attached: bool,
    pub pause: bool,
    pub stopped: bool,
    pub step: Option<RunningStep>,
    pub exceptions: DebugExceptionMode,
    pub flag: Bitmap,
    reload_flags: Vec<Weak<[Cell<u8>]>>,
    pub modules: HashMap<u32, ModuleState>,
    by_path: HashMap<String, u32>,
    requested: HashMap<String, Vec<DebugBreakpoint>>,
    pub bound: HashMap<u32, Vec<BoundBreakpoint>>,
    pub condition_notices: std::collections::HashSet<u32>,
    pub next_site: u32,
}

impl Control {
    pub fn new(transport: Option<DebugTransport>) -> Self {
        Self {
            transport, attached: true, pause: false, stopped: false, step: None, exceptions: DebugExceptionMode::None,
            flag: Bitmap::new(1), reload_flags: Vec::new(), modules: HashMap::new(), by_path: HashMap::new(), requested: HashMap::new(),
            bound: HashMap::new(), condition_notices: Default::default(), next_site: 1,
        }
    }

    pub fn send(&self, event: ScriptDebugEvent) {
        if let Some(transport) = &self.transport { transport.send(event); }
    }

    pub fn poll(&mut self) {
        let Some(transport) = self.transport.clone() else { return; };
        // Keep the QuickJS interrupt callback bounded even when a client floods its queue.
        for _ in 0..64 {
            match transport.try_recv() {
                Ok(request) => {
                    let result = self.apply_running(request.command);
                    self.send(ScriptDebugEvent::Response { id: request.id, result });
                    if self.stopped { break; }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => { self.detach(); break; }
            }
        }
    }

    pub fn apply_running(&mut self, command: ScriptDebugCommand) -> Result<DebugResponse, String> {
        if self.stopped { return Err("Script execution has stopped".into()); }
        match command {
            ScriptDebugCommand::Attach => self.attached = true,
            ScriptDebugCommand::SetBreakpoints { path, breakpoints } if self.attached => {
                let path = crate::loader::validate_project_path(&path).map_err(|fault| fault.to_string())?;
                let result = self.set_breakpoints(path, breakpoints);
                return Ok(DebugResponse::Breakpoints(result));
            }
            ScriptDebugCommand::SetExceptionBreakpoints(mode) if self.attached => self.exceptions = mode,
            ScriptDebugCommand::Pause if self.attached => self.pause = true,
            ScriptDebugCommand::Stop => self.stop(),
            ScriptDebugCommand::Disconnect => self.detach(),
            _ => return Err("Command requires an attached client or a paused script".into()),
        }
        self.refresh_flag();
        Ok(DebugResponse::Ack)
    }

    pub fn register(&mut self, info: DebugModule) {
        let base = info.base;
        let mut site_order = vec![0; info.sites.len()];
        for (index, site) in info.sites.iter().enumerate() { site_order[(site.id - base) as usize] = index; }
        self.next_site = base.checked_add(info.sites.len().max(1) as u32).expect("debug site ID exhausted");
        let info = Arc::new(info);
        self.install_module(base, ModuleState { bitmap: Bitmap::new(info.sites.len().max(1)), info, site_order });
    }

    fn install_module(&mut self, base: u32, state: ModuleState) {
        let info = state.info.clone();
        if let Some(previous) = self.by_path.insert(info.path.clone(), base) { self.clear_module(previous); }
        self.modules.insert(base, state);
        self.send(ScriptDebugEvent::ModuleDeclared(info.clone()));
        if let Some(requests) = self.requested.get(&info.path).cloned() {
            let bindings = self.set_breakpoints(info.path.clone(), requests);
            self.send(ScriptDebugEvent::BreakpointsChanged { path: info.path.clone(), bindings });
        }
    }

    pub fn publish_stage(&mut self, stage: &mut Self, removed: &[String]) {
        for path in removed.iter().filter(|path| !stage.by_path.contains_key(*path)) {
            let Some(base) = self.by_path.remove(path) else { continue; };
            self.clear_module(base);
            self.modules.remove(&base);
            self.send(ScriptDebugEvent::ModuleRemoved { path: path.clone() });
            if let Some(requests) = self.requested.get(path).cloned() {
                let bindings = self.set_breakpoints(path.clone(), requests);
                self.send(ScriptDebugEvent::BreakpointsChanged { path: path.clone(), bindings });
            }
        }
        self.next_site = stage.next_site;
        let mut modules = stage.modules.drain().collect::<Vec<_>>();
        modules.sort_unstable_by_key(|(base, _)| *base);
        for (base, module) in modules {
            let previous = self.by_path.get(&module.info.path).copied();
            self.install_module(base, module);
            if let Some(previous) = previous { self.modules.remove(&previous); }
        }
        self.reload_flags.retain(|flag| flag.strong_count() != 0);
        self.reload_flags.push(Rc::downgrade(&stage.flag.0));
        self.refresh_flag();
    }

    fn set_breakpoints(&mut self, path: String, requests: Vec<DebugBreakpoint>) -> Vec<DebugBreakpointBinding> {
        if requests.is_empty() { self.requested.remove(&path); }
        else { self.requested.insert(path.clone(), requests.clone()); }
        let Some(&base) = self.by_path.get(&path) else {
            return requests.into_iter().map(|requested| DebugBreakpointBinding {
                requested, site_id: None, location: None, message: Some("Module has not been declared yet".into()),
            }).collect();
        };
        let previous = self.clear_module(base);
        let module = &self.modules[&base];
        requests.into_iter().map(|requested| {
            if let Some(site) = module.info.resolve(requested.line, requested.column) {
                module.bitmap.set((site.id - base) as usize, true);
                let hits = previous.get(&site.id).and_then(|items| items.iter().find(|item| item.request == requested)).map_or(0, |item| item.hits);
                self.bound.entry(site.id).or_default().push(BoundBreakpoint { request: requested.clone(), hits });
                DebugBreakpointBinding { requested, site_id: Some(site.id), location: Some(site.location.clone()), message: None }
            } else {
                let message = format!("No executable statement at or after line {}", requested.line);
                DebugBreakpointBinding { requested, site_id: None, location: None, message: Some(message) }
            }
        }).collect()
    }

    fn clear_module(&mut self, base: u32) -> HashMap<u32, Vec<BoundBreakpoint>> {
        let Some(module) = self.modules.get(&base) else { return HashMap::new(); };
        module.bitmap.clear();
        module.info.sites.iter().filter_map(|site| {
            self.condition_notices.remove(&site.id);
            self.bound.remove(&site.id).map(|bound| (site.id, bound))
        }).collect()
    }

    pub fn refresh_flag(&self) {
        let enabled = self.attached && (self.pause || self.step.is_some() || self.exceptions != DebugExceptionMode::None);
        self.flag.set(0, enabled);
        for flag in self.reload_flags.iter().filter_map(Weak::upgrade) { flag[0].set(u8::from(enabled)); }
    }

    pub fn resume(&mut self, action: DebugResumeAction, depth: usize) {
        self.pause = false;
        self.step = match action {
            DebugResumeAction::StepInto => Some(RunningStep::Into),
            DebugResumeAction::StepOver => Some(RunningStep::Over(depth)),
            DebugResumeAction::StepOut => Some(RunningStep::Out(depth)),
            _ => None,
        };
        if action == DebugResumeAction::Stop { self.stop(); }
        self.refresh_flag();
    }

    fn stop(&mut self) {
        self.stopped = true;
        self.pause = false;
        self.step = None;
        self.refresh_flag();
    }

    pub fn detach(&mut self) {
        if !self.attached { return; }
        self.attached = false;
        self.pause = false;
        self.step = None;
        self.exceptions = DebugExceptionMode::None;
        self.requested.clear();
        self.bound.clear();
        self.condition_notices.clear();
        for module in self.modules.values() { module.bitmap.clear(); }
        self.refresh_flag();
    }

    pub fn respond(&self, request: &DebugRequest, result: Result<DebugResponse, String>) {
        self.send(ScriptDebugEvent::Response { id: request.id, result });
    }
}
