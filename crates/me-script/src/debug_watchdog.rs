mod deadline;
pub(crate) use deadline::Budget;
use deadline::Deadline;

use crate::{ScriptFault, ScriptFaultKind};
use rquickjs::Runtime;
use std::{cell::{Cell, RefCell}, rc::Rc, time::{Duration, Instant}};

pub(crate) const CALL_BUDGET: Duration = Duration::from_millis(50);

// A generated module can include several hundred KiB of JSON. QuickJS parses
// the complete module on declaration and initializes the graph in onAwake.
// Bound both cold phases separately. Ordinary callbacks keep the frame limit.
pub(crate) fn startup_budget(source: &crate::LoadedScriptModule) -> Duration {
    if !source.is_creator_bundle() { return CALL_BUDGET; }
    budget_for_bytes(source.executable_js.len())
}

fn budget_for_bytes(bytes: usize) -> Duration {
    let blocks = (bytes / (128 * 1024)).min(18);
    if blocks < 2 { CALL_BUDGET } else { CALL_BUDGET + Duration::from_millis(25 * blocks as u64) }
}

#[test]
fn startup_allowance_is_bounded_and_small_modules_keep_the_frame_budget() {
    assert_eq!(budget_for_bytes(255 * 1024), CALL_BUDGET);
    assert_eq!(budget_for_bytes(1024 * 1024), Duration::from_millis(250));
    assert_eq!(budget_for_bytes(usize::MAX), Duration::from_millis(500));
}

#[derive(Default)]
struct State {
    outer: Cell<Option<Deadline>>,
    eval: Cell<Option<Instant>>,
    stopped: Cell<bool>,
    paused: Cell<bool>,
    poll: RefCell<Option<Box<dyn Fn()>>>,
}

#[derive(Clone)]
pub(crate) struct Watchdog(Rc<State>);

impl Watchdog {
    pub fn install(runtime: &Runtime) -> Self {
        let state = Rc::new(State::default());
        let clock = state.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            if let Some(deadline) = clock.eval.get() { return Instant::now() >= deadline; }
            if clock.paused.get() { return false; }
            if let Some(poll) = clock.poll.borrow().as_ref() { poll(); }
            clock.stopped.get() || clock.outer.get().is_some_and(Deadline::expired)
        })));
        Self(state)
    }

    pub fn set_poll(&self, poll: impl Fn() + 'static) { *self.0.poll.borrow_mut() = Some(Box::new(poll)); }

    pub fn stopped(&self) -> bool { self.0.stopped.get() }

    pub fn stop(&self) { self.0.stopped.set(true); }

    pub fn paused<T>(&self, call: impl FnOnce() -> T) -> T {
        let prior = self.0.paused.replace(true);
        let cpu = self.0.outer.get().and_then(Deadline::pause_cpu);
        let _guard = Pause { state: &self.0, entered: Instant::now(), cpu, prior };
        call()
    }

    pub fn eval<T>(&self, limit: Duration, call: impl FnOnce() -> T) -> Result<T, &'static str> {
        let deadline = Instant::now() + limit;
        let prior = self.0.eval.replace(Some(deadline));
        let _guard = Restore(&self.0.eval, prior);
        let result = call();
        if expired(deadline) { return Err("Debugger evaluation timed out"); }
        Ok(result)
    }

    pub fn run<T>(&self, runtime: &Runtime, path: &str, budget: Budget, call: impl FnOnce() -> Result<T, ScriptFault>) -> Result<T, ScriptFault> {
        if self.stopped() { return Err(stop_fault(path)); }
        let limit = budget.limit();
        let interval = self.0.outer.replace(Some(budget.start()));
        let guard = Restore(&self.0.outer, interval);
        let result = call();
        let timed_out = self.0.outer.get().is_some_and(|deadline| deadline.finish(path));
        drop(guard);
        if self.stopped() { return Err(stop_fault(path)); }
        if matches!(&result, Err(fault) if fault.kind == ScriptFaultKind::OutOfMemory) {
            runtime.run_gc();
            return result;
        }
        if timed_out {
            let mut fault = ScriptFault::new(ScriptFaultKind::ExecutionTimeout, path, format!("JavaScript execution exceeded {} ms", limit.as_millis()));
            if let Err(original) = result {
                fault.location = original.location;
                fault.stack_trace = original.stack_trace;
            }
            return Err(fault);
        }
        result
    }
}

fn expired(deadline: Instant) -> bool { Instant::now() >= deadline }

fn stop_fault(path: &str) -> ScriptFault {
    ScriptFault::new(ScriptFaultKind::DebuggerStopped, path, "Script execution stopped by debugger")
}

struct Restore<'a, T: Copy>(&'a Cell<Option<T>>, Option<T>);
impl<T: Copy> Drop for Restore<'_, T> {
    fn drop(&mut self) { self.0.set(self.1); }
}

struct Pause<'a> {
    state: &'a State,
    entered: Instant,
    cpu: Option<Duration>,
    prior: bool,
}

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        if !self.prior {
            self.state.outer.set(self.state.outer.get().map(|deadline| deadline.resume(self.entered.elapsed(), self.cpu)));
        }
        self.state.paused.set(self.prior);
    }
}
