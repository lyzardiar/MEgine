//! Exclusive CPU timings for an opt-in render on the current thread.

use me_gpu::wgpu::{CommandEncoder, Device, PollType, Queue, SubmissionIndex};
use std::{cell::RefCell, marker::PhantomData, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq)]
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
    PresentationAssetSync,
    PresentationParticles,
    PresentationRenderTextures,
    PresentationCanvas,
    UrpForwardPsoCreate,
    UrpEncoderFinish,
    UrpQueueSubmit,
    Render2dEncoderFinish,
    Render2dQueueSubmit,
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

const DETAIL_PHASES: [(Phase, Phase, &str); 9] = [
    (Phase::PresentationAssetSync, Phase::PresentationPrepare, "presentation_asset_sync_ms"),
    (Phase::PresentationParticles, Phase::PresentationPrepare, "presentation_particles_ms"),
    (Phase::PresentationRenderTextures, Phase::PresentationPrepare, "presentation_render_textures_ms"),
    (Phase::PresentationCanvas, Phase::PresentationPrepare, "presentation_canvas_ms"),
    (Phase::UrpForwardPsoCreate, Phase::UrpEncode, "urp_forward_pso_create_ms"),
    (Phase::UrpEncoderFinish, Phase::EncoderFinish, "urp_encoder_finish_ms"),
    (Phase::UrpQueueSubmit, Phase::QueueSubmit, "urp_queue_submit_ms"),
    (Phase::Render2dEncoderFinish, Phase::EncoderFinish, "render_2d_encoder_finish_ms"),
    (Phase::Render2dQueueSubmit, Phase::QueueSubmit, "render_2d_queue_submit_ms"),
];

#[derive(Clone, Copy, Default)]
pub struct Timings {
    durations: [Duration; PHASES.len() + DETAIL_PHASES.len()],
    pub render_submissions: u32,
    pub urp_forward_pso_creations: u32,
    pub urp_transient_texture_allocations: u64,
    pub urp_finish_start_ns: Option<u64>,
    pub urp_finish_end_ns: Option<u64>,
    pub urp_finish_calls: u32,
    pub urp_pre_poll_time: Duration,
    pub urp_pre_poll_calls: u32,
    pub urp_pre_poll_errors: u32,
    pub forward_prewarm_workers: u32,
    pub forward_prewarm_creations: u32,
    pub forward_prewarm_compile_time: Duration,
    pub forward_prewarm_join_time: Duration,
    pub forward_prewarm_failures: u32,
}

impl Timings {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn forward_pso_create_time(&self) -> Duration { self.durations[Phase::UrpForwardPsoCreate as usize] }

    /// Report the original exclusive phases and their included detail timings.
    pub fn phases(&self) -> impl Iterator<Item = (&'static str, Duration)> + '_ {
        PHASES.into_iter().map(|(phase, name)| {
            let details = DETAIL_PHASES.iter().filter(|(_, parent, _)| *parent == phase)
                .map(|(detail, _, _)| self.durations[*detail as usize]).sum::<Duration>();
            (name, self.durations[phase as usize] + details)
        }).chain(DETAIL_PHASES.into_iter().map(|(phase, _, name)| (name, self.durations[phase as usize])))
    }
}

#[derive(Clone, Copy, Default)]
pub struct CaptureOptions {
    pub trace_urp_finish: bool,
    pub poll_before_urp_encode: bool,
    pub prewarm_visible_forward: bool,
}

struct Active {
    phase: Phase,
    since: Instant,
    timings: Timings,
    last_submission: Option<SubmissionIndex>,
    options: CaptureOptions,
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
    let (result, timings, _) = capture_with_submission(render);
    (result, timings)
}

/// Return the last 2D or URP submission for single-queue offscreen pacing, without an extra submit.
pub fn capture_with_submission<T>(render: impl FnOnce() -> T) -> (T, Timings, Option<SubmissionIndex>) {
    capture_with_options(CaptureOptions::default(), render)
}

pub fn capture_with_options<T>(options: CaptureOptions, render: impl FnOnce() -> T) -> (T, Timings, Option<SubmissionIndex>) {
    struct Restore(Option<Active>);
    impl Drop for Restore {
        fn drop(&mut self) { ACTIVE.with(|slot| { slot.replace(self.0.take()); }); }
    }
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(Some(Active { phase: Phase::Other, since: Instant::now(), timings: Timings::default(), last_submission: None, options }))));
    let result = render();
    let (timings, last_submission) = ACTIVE.with_borrow_mut(|slot| {
        let active = slot.as_mut().expect("render CPU capture is active");
        active.switch(Phase::Other, Instant::now());
        (active.timings, active.last_submission.take())
    });
    (result, timings, last_submission)
}

pub struct Scope(Option<Phase>, PhantomData<*const ()>);

impl Scope {
    pub(crate) fn is_active(&self) -> bool { self.0.is_some() }

    #[must_use]
    pub fn enter_detail(&self, phase: Phase) -> Scope {
        if self.is_active() { phase.enter() } else { Scope(None, PhantomData) }
    }
}

impl Phase {
    pub fn measure<T>(self, work: impl FnOnce() -> T) -> T {
        let _scope = self.enter();
        work()
    }

    #[must_use]
    pub fn enter(self) -> Scope {
        Scope(ACTIVE.with_borrow_mut(|slot| {
            let active = slot.as_mut()?;
            let previous = active.phase;
            active.switch(self, Instant::now());
            match self {
                Phase::QueueSubmit | Phase::UrpQueueSubmit | Phase::Render2dQueueSubmit => active.timings.render_submissions += 1,
                Phase::UrpForwardPsoCreate => active.timings.urp_forward_pso_creations += 1,
                _ => {}
            }
            Some(previous)
        }), PhantomData)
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

pub(crate) fn record_urp_transient_allocations(allocations: u64) {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot { active.timings.urp_transient_texture_allocations += allocations; }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wants_forward_prewarm() -> bool {
    ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.prewarm_visible_forward))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn record_forward_prewarm(creations: u32, compile_time: Duration, join_time: Duration) {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot {
            active.timings.forward_prewarm_workers += 1;
            active.timings.forward_prewarm_creations += creations;
            active.timings.forward_prewarm_compile_time += compile_time;
            active.timings.forward_prewarm_join_time += join_time;
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn record_forward_prewarm_failure() {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot { active.timings.forward_prewarm_failures += 1; }
    });
}

pub(crate) enum Submission { Urp, Render2d }

pub(crate) fn poll_before_urp_encode(device: &Device) {
    if !ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.poll_before_urp_encode)) { return; }
    let start = Instant::now();
    let failed = device.poll(PollType::Poll).is_err();
    let elapsed = start.elapsed();
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot {
            active.timings.urp_pre_poll_time += elapsed;
            active.timings.urp_pre_poll_calls += 1;
            active.timings.urp_pre_poll_errors += u32::from(failed);
        }
    });
}

pub(crate) fn submit(queue: &Queue, encoder: CommandEncoder, submission: Submission) {
    let (finish, submit) = match submission {
        Submission::Urp => (Phase::UrpEncoderFinish, Phase::UrpQueueSubmit),
        Submission::Render2d => (Phase::Render2dEncoderFinish, Phase::Render2dQueueSubmit),
    };
    let finish = finish.enter();
    #[cfg(not(target_arch = "wasm32"))]
    let traced_start = (matches!(submission, Submission::Urp) && finish.is_active()
        && ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.trace_urp_finish)))
        .then(me_gpu::wgpu::wgc::readback_trace::readback_trace_time_ns);
    let commands = encoder.finish();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(start_ns) = traced_start {
        let end_ns = me_gpu::wgpu::wgc::readback_trace::readback_trace_time_ns();
        ACTIVE.with_borrow_mut(|slot| {
            if let Some(active) = slot {
                active.timings.urp_finish_start_ns.get_or_insert(start_ns);
                active.timings.urp_finish_end_ns = Some(end_ns);
                active.timings.urp_finish_calls += 1;
            }
        });
    }
    drop(finish);
    let submit_scope = submit.enter();
    let index = me_gpu::submit_render_commands(queue, Some(commands));
    if submit_scope.is_active() {
        ACTIVE.with_borrow_mut(|slot| {
            if let Some(active) = slot { active.last_submission = Some(index); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_phases_are_exclusive_and_restore_prior_phase() {
        let start = Instant::now();
        let mut active = Active { phase: Phase::Other, since: start, timings: Timings::default(), last_submission: None, options: CaptureOptions::default() };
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

    #[test]
    fn details_preserve_parent_phase_totals() {
        let start = Instant::now();
        let mut active = Active { phase: Phase::PresentationPrepare, since: start, timings: Timings::default(), last_submission: None, options: CaptureOptions::default() };
        for (ms, phase) in [
            (1, Phase::PresentationAssetSync), (3, Phase::PresentationParticles), (6, Phase::UrpEncode),
            (7, Phase::UrpForwardPsoCreate), (9, Phase::UrpEncode), (10, Phase::UrpEncoderFinish),
            (14, Phase::UrpQueueSubmit), (15, Phase::Render2dEncoderFinish), (17, Phase::Render2dQueueSubmit), (20, Phase::Other),
        ] {
            active.switch(phase, start + Duration::from_millis(ms));
        }
        let phases = active.timings.phases().collect::<std::collections::HashMap<_, _>>();
        let ms = |name| phases[name].as_millis();
        assert_eq!(ms("presentation_prepare_ms"), 6);
        assert_eq!(ms("presentation_asset_sync_ms"), 2);
        assert_eq!(ms("presentation_particles_ms"), 3);
        assert_eq!(ms("urp_encode_ms"), 4);
        assert_eq!(ms("urp_forward_pso_create_ms"), 2);
        assert_eq!(ms("encoder_finish_ms"), ms("urp_encoder_finish_ms") + ms("render_2d_encoder_finish_ms"));
        assert_eq!(ms("queue_submit_ms"), ms("urp_queue_submit_ms") + ms("render_2d_queue_submit_ms"));
        assert_eq!(PHASES.iter().map(|(_, name)| ms(*name)).sum::<u128>(), 20);
    }

    #[test]
    fn details_count_capture_events_once() {
        let parent = Phase::PresentationPrepare.enter();
        assert!(!parent.enter_detail(Phase::PresentationAssetSync).is_active());
        let (_, timings) = capture(|| {
            Phase::UrpForwardPsoCreate.measure(|| {});
            Phase::UrpQueueSubmit.measure(|| {});
            Phase::Render2dQueueSubmit.measure(|| {});
            record_urp_transient_allocations(3);
            record_urp_transient_allocations(2);
        });
        assert_eq!(timings.render_submissions, 2);
        assert_eq!(timings.urp_forward_pso_creations, 1);
        assert_eq!(timings.urp_transient_texture_allocations, 5);
    }
}
