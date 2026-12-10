//! Test-only event counters for synchronous Canvas layout replay.

#[cfg(feature = "canvas-layout-replay")]
use std::cell::Cell;

#[cfg(feature = "canvas-layout-replay")]
thread_local! {
    static COUNTS: Cell<Counts> = const { Cell::new(Counts {
        render_submissions: 0,
        input_dispatches: 0,
        script_callbacks: 0,
    }) };
}

#[cfg(feature = "canvas-layout-replay")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Counts {
    pub render_submissions: u64,
    pub input_dispatches: u64,
    pub script_callbacks: u64,
}

#[cfg(feature = "canvas-layout-replay")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Window {
    pub before: Counts,
    pub after: Counts,
    pub delta: Counts,
}

#[cfg(feature = "canvas-layout-replay")]
impl Counts {
    pub fn snapshot() -> Self { COUNTS.get() }
}

#[cfg(feature = "canvas-layout-replay")]
impl Window {
    pub fn since(before: Counts) -> Self {
        let after = Counts::snapshot();
        let delta = Counts {
            render_submissions: after.render_submissions - before.render_submissions,
            input_dispatches: after.input_dispatches - before.input_dispatches,
            script_callbacks: after.script_callbacks - before.script_callbacks,
        };
        Self { before, after, delta }
    }
}

#[inline]
pub fn render_submit() {
    #[cfg(feature = "canvas-layout-replay")]
    COUNTS.with(|counts| counts.set(Counts { render_submissions: counts.get().render_submissions + 1, ..counts.get() }));
}

#[inline]
pub fn input_dispatch() {
    #[cfg(feature = "canvas-layout-replay")]
    COUNTS.with(|counts| counts.set(Counts { input_dispatches: counts.get().input_dispatches + 1, ..counts.get() }));
}

#[inline]
pub fn script_callback() {
    #[cfg(feature = "canvas-layout-replay")]
    COUNTS.with(|counts| counts.set(Counts { script_callbacks: counts.get().script_callbacks + 1, ..counts.get() }));
}
