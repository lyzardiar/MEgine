//! Test-only continuation from Canvas measurement back into the active script invocation.

use std::cell::Cell;

scoped_tls_hkt::scoped_thread_local!(static PROBE: for<'a> &'a (dyn Fn() -> bool + 'a));

pub(crate) const PROBE_GLOBAL: &str = "__meCanvasLayoutReplayProbe";

pub(crate) fn with_probe<T, E>(call: impl FnOnce() -> Result<(), E>, flush: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let call = Cell::new(Some(call));
    let result = Cell::new(Ok(()));
    let probe = || {
        let Some(call) = call.take() else { return false; };
        result.set(call());
        true
    };
    let status = PROBE.set(&probe, flush);
    result.into_inner()?;
    status
}

/// Execute the armed continuation once, on the same thread as the outer flush.
pub fn run_probe() -> bool { PROBE.is_set() && PROBE.with(|probe| probe()) }
