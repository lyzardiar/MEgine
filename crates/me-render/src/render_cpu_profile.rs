//! Exclusive CPU timings for an opt-in render on the current thread.

use me_gpu::wgpu::{CommandEncoder, Queue};
use std::{cell::RefCell, time::{Duration, Instant}};

#[derive(Clone, Copy)]
pub enum Phase {
    Other,
    ProfilerBegin,
    PresentationPrepare,
    Composition,
    UrpPrepare,
    UrpEncode,
    IndirectUpload,
    EncoderFinish,
    QueueSubmit,
    UrpCleanup,
    ProfilerFinish,
}

const PHASES: [(Phase, &str); 11] = [
    (Phase::Other, "other_ms"),
    (Phase::ProfilerBegin, "profiler_begin_ms"),
    (Phase::PresentationPrepare, "presentation_prepare_ms"),
    (Phase::Composition, "composition_ms"),
    (Phase::UrpPrepare, "urp_prepare_ms"),
    (Phase::UrpEncode, "urp_encode_ms"),
    (Phase::IndirectUpload, "indirect_upload_ms"),
    (Phase::EncoderFinish, "encoder_finish_ms"),
    (Phase::QueueSubmit, "queue_submit_ms"),
    (Phase::UrpCleanup, "urp_cleanup_ms"),
    (Phase::ProfilerFinish, "profiler_finish_ms"),
];

#[derive(Clone, Copy, Default)]
pub struct Timings {
    durations: [Duration; PHASES.len()],
    pub render_submissions: u32,
}

impl Timings {
    pub fn phases(&self) -> impl Iterator<Item = (&'static str, Duration)> + '_ {
        PHASES.into_iter().map(|(phase, name)| (name, self.durations[phase as usize]))
    }
}

struct Active {
    phase: Phase,
    since: Instant,
    timings: Timings,
}

impl Active {
    fn switch(&mut self, phase: Phase, now: Instant) {
        self.timings.durations[self.phase as usize] += now - self.since;
        self.phase = phase;
        self.since = now;
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Capture exclusive wall time inside the render closure, including CPU waits.
pub fn capture<T>(render: impl FnOnce() -> T) -> (T, Timings) {
    struct Restore(Option<Active>);
    impl Drop for Restore {
        fn drop(&mut self) { ACTIVE.with(|slot| { slot.replace(self.0.take()); }); }
    }
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(Some(Active { phase: Phase::Other, since: Instant::now(), timings: Timings::default() }))));
    let result = render();
    let timings = ACTIVE.with_borrow_mut(|slot| {
        let active = slot.as_mut().expect("render CPU capture is active");
        active.switch(Phase::Other, Instant::now());
        active.timings
    });
    (result, timings)
}

pub(crate) struct Scope(Option<Phase>);

impl Phase {
    pub fn measure<T>(self, work: impl FnOnce() -> T) -> T {
        let _scope = self.enter();
        work()
    }

    #[must_use]
    pub(crate) fn enter(self) -> Scope {
        Scope(ACTIVE.with_borrow_mut(|slot| {
            let active = slot.as_mut()?;
            let previous = active.phase;
            active.switch(self, Instant::now());
            if matches!(self, Phase::QueueSubmit) { active.timings.render_submissions += 1; }
            Some(previous)
        }))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(active) = slot { active.switch(previous, Instant::now()); }
            });
        }
    }
}

pub(crate) fn submit(queue: &Queue, encoder: CommandEncoder) {
    let finish = Phase::EncoderFinish.enter();
    let commands = encoder.finish();
    drop(finish);
    let _submit = Phase::QueueSubmit.enter();
    me_gpu::submit_render_commands(queue, Some(commands));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_phases_are_exclusive_and_restore_prior_phase() {
        let start = Instant::now();
        let mut active = Active { phase: Phase::Other, since: start, timings: Timings::default() };
        let at = |ms| start + Duration::from_millis(ms);
        active.switch(Phase::Composition, at(1));
        active.switch(Phase::UrpEncode, at(3));
        active.switch(Phase::Composition, at(7));
        active.switch(Phase::Other, at(10));
        active.switch(Phase::Other, at(11));
        let times = active.timings.durations;
        assert_eq!(times[Phase::Composition as usize], Duration::from_millis(5));
        assert_eq!(times[Phase::UrpEncode as usize], Duration::from_millis(4));
        assert_eq!(times[Phase::Other as usize], Duration::from_millis(2));
        assert_eq!(times.into_iter().sum::<Duration>(), Duration::from_millis(11));
        assert!(Phase::QueueSubmit.enter().0.is_none());
        let (_, outer) = capture(|| {
            let _composition = Phase::Composition.enter();
            let (_, inner) = capture(|| { let _submit = Phase::QueueSubmit.enter(); });
            assert_eq!(inner.render_submissions, 1);
            let _submit = Phase::QueueSubmit.enter();
        });
        assert_eq!(outer.render_submissions, 1);
        assert!(Phase::QueueSubmit.enter().0.is_none());
    }
}
